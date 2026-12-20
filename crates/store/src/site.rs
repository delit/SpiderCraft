//! What a crawl read about the website for AI services at its start: robots.txt and llms.txt
//! as they were, and how the server answered the start page when asked as each AI crawler.

use crate::Store;
use anyhow::Result;
use rusqlite::{Transaction, params};

/// A file at the website's root, such as `robots.txt` or `llms.txt`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteFile {
    pub url: String,
    /// `robots` or `llms`.
    pub kind: String,
    /// `None` when there was no answer.
    pub status: Option<u16>,
    /// The text, when it answered 2xx.
    pub body: Option<String>,
    pub content_type: Option<String>,
    /// Why there was no answer, or something to know about it.
    pub note: Option<String>,
}

/// How the server answered one request for the start page, as a browser or as an AI crawler.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BotProbe {
    /// The crawler's robots.txt name, or `browser` for the request made as a web browser.
    pub bot: String,
    pub url: String,
    /// `None` when there was no answer.
    pub status: Option<u16>,
    pub bytes: Option<u64>,
    /// The answer looked like a robot check (captcha or challenge page).
    pub challenge: bool,
    /// Why there was no answer.
    pub note: Option<String>,
}

pub(crate) fn write_file(tx: &Transaction, f: &SiteFile) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT OR REPLACE INTO site_files (url, kind, status, body, content_type, note)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![f.url, f.kind, f.status, f.body, f.content_type, f.note],
    )?;
    Ok(())
}

pub(crate) fn write_probe(tx: &Transaction, p: &BotProbe) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO bot_probes (bot, url, status, bytes, challenge, note)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            p.bot,
            p.url,
            p.status,
            p.bytes.map(|b| b as i64),
            p.challenge,
            p.note
        ],
    )?;
    Ok(())
}

impl Store {
    /// The root files the crawl read, in order. Empty when it didn't look for them.
    pub fn site_files(&self) -> Result<Vec<SiteFile>> {
        let mut stmt = self.conn.prepare(
            "SELECT url, kind, status, body, content_type, note FROM site_files ORDER BY rowid",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(SiteFile {
                url: r.get(0)?,
                kind: r.get(1)?,
                status: r.get(2)?,
                body: r.get(3)?,
                content_type: r.get(4)?,
                note: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The answers to the start page as a browser and as each AI crawler, in order.
    pub fn bot_probes(&self) -> Result<Vec<BotProbe>> {
        let mut stmt = self.conn.prepare(
            "SELECT bot, url, status, bytes, challenge, note FROM bot_probes ORDER BY rowid",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(BotProbe {
                bot: r.get(0)?,
                url: r.get(1)?,
                status: r.get(2)?,
                bytes: r.get::<_, Option<i64>>(3)?.map(|b| b as u64),
                challenge: r.get(4)?,
                note: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
