//! The website's own sitemaps, as read at the start of a crawl, and the addresses they list.

use crate::Store;
use anyhow::Result;
use rusqlite::{Transaction, params};

/// One sitemap file the crawl tried to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SitemapFile {
    pub url: String,
    /// The file's own row among the crawl's addresses, when it was read.
    pub url_id: Option<i64>,
    /// `None` when there was no answer.
    pub status: Option<u16>,
    /// How many addresses it listed.
    pub listed: u64,
    /// Why it wasn't read, or something to know about it.
    pub note: Option<String>,
}

impl SitemapFile {
    /// The file answered and was read.
    pub fn was_read(&self) -> bool {
        self.status.is_some_and(|s| (200..300).contains(&s)) && self.note.is_none()
    }
}

pub(crate) fn write(
    tx: &Transaction,
    file: &SitemapFile,
    listed: &[String],
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO sitemaps (url, url_id, status, listed, note) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            file.url,
            file.url_id,
            file.status,
            listed.len() as i64,
            file.note
        ],
    )?;
    let mut add =
        tx.prepare_cached("INSERT OR IGNORE INTO sitemap_urls (url, sitemap) VALUES (?1, ?2)")?;
    for url in listed {
        add.execute(params![url, file.url])?;
    }
    Ok(())
}

impl Store {
    /// The sitemap files the crawl tried to read, in order. Empty when it didn't look for any.
    pub fn sitemap_files(&self) -> Result<Vec<SitemapFile>> {
        let mut stmt = self
            .conn
            .prepare("SELECT url, url_id, status, listed, note FROM sitemaps ORDER BY rowid")?;
        let rows = stmt.query_map([], |r| {
            Ok(SitemapFile {
                url: r.get(0)?,
                url_id: r.get(1)?,
                status: r.get(2)?,
                listed: r.get::<_, i64>(3)? as u64,
                note: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Each address a sitemap lists, with the sitemap that lists it first.
    pub fn sitemap_urls(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT url, sitemap FROM sitemap_urls ORDER BY rowid")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
