//! Reading crawl data for the checks, and storing and reading what the checks found.

use crate::{Side, Store, now_rfc3339};
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashMap;
use std::path::Path;

/// One URL with the parts of its response that the checks look at.
#[derive(Debug, Clone, Default)]
pub struct AuditUrl {
    pub id: i64,
    pub url: String,
    pub is_internal: bool,
    pub depth: u32,
    pub found_via: String,
    /// `None`: known but never requested.
    pub outcome: Option<String>,
    pub outcome_detail: Option<String>,
    pub status: Option<u16>,
    pub reason: Option<String>,
    pub content_type: Option<String>,
    pub sniffed_type: Option<String>,
    pub size: Option<u64>,
    pub redirect_kind: Option<String>,
    pub content_hash: Option<String>,
    pub has_facts: bool,
    /// See [`crate::ResponseRow::not_found`].
    pub not_found: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct AuditLink {
    pub source_id: i64,
    pub target_id: i64,
    pub kind: String,
    pub anchor: Option<String>,
    pub alt: Option<String>,
    pub rel: Option<String>,
    pub target_attr: Option<String>,
    pub raw_href: String,
    pub label: Option<String>,
}

/// The effective settings of one check in the latest analysis.
#[derive(Debug, Clone)]
pub struct CheckRow {
    pub check_id: String,
    pub kind: String,
    pub priority: String,
    pub enabled: bool,
    /// Distinct URLs found and total findings (read only).
    pub urls: u64,
    pub findings: u64,
    /// Distinct internal URLs found.
    pub internal_urls: u64,
}

impl CheckRow {
    /// The URLs found on one side.
    pub fn urls_on(&self, side: Side) -> u64 {
        side.pick(self.urls, self.internal_urls)
    }
}

#[derive(Debug, Clone)]
pub struct FindingRow {
    pub check_id: String,
    pub kind: String,
    pub priority: String,
    pub url: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ChainRow {
    pub start: String,
    pub hops: u32,
    pub is_loop: bool,
    pub final_url: String,
    pub final_status: Option<u16>,
    /// Every URL in order, separated by ` → `.
    pub path: String,
}

/// Links to leave out by where they sit on the page and by their kind. Any number of places and
/// kinds can be left out at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Leave {
    /// One bit for each of [`Leave::PLACES`].
    pub places: u8,
    /// One bit for each of [`Leave::KINDS`].
    pub kinds: u16,
}

impl Leave {
    /// Where a link can sit on its page, as the links table says it.
    pub const PLACES: [&'static str; 6] = ["head", "header", "nav", "content", "aside", "footer"];
    /// The kinds of links. "refresh" stands for both kinds of refresh.
    pub const KINDS: [&'static str; 10] = [
        "hyperlink",
        "image",
        "css",
        "script",
        "canonical",
        "pagination",
        "hreflang",
        "iframe",
        "redirect",
        "refresh",
    ];

    /// The same, leaving out one more place.
    pub fn without_place(mut self, place: &str) -> Leave {
        if let Some(i) = Self::PLACES.iter().position(|p| *p == place) {
            self.places |= 1 << i;
        }
        self
    }

    /// The same, leaving out one more kind.
    pub fn without_kind(mut self, kind: &str) -> Leave {
        if let Some(i) = Self::KINDS.iter().position(|k| *k == kind) {
            self.kinds |= 1 << i;
        }
        self
    }

    pub fn leaves_place(&self, i: usize) -> bool {
        self.places & (1 << i) != 0
    }

    pub fn leaves_kind(&self, i: usize) -> bool {
        self.kinds & (1 << i) != 0
    }

    pub fn set_place(&mut self, i: usize, leave: bool) {
        self.places = (self.places & !(1 << i)) | (u8::from(leave) << i);
    }

    pub fn set_kind(&mut self, i: usize, leave: bool) {
        self.kinds = (self.kinds & !(1 << i)) | (u16::from(leave) << i);
    }

    /// How many places and kinds are left out.
    pub fn count(&self) -> u32 {
        self.places.count_ones() + self.kinds.count_ones()
    }

    pub fn keeps(&self, l: &LinkReportRow) -> bool {
        self.keeps_link(&l.kind, l.position.as_deref())
    }

    pub fn keeps_link(&self, kind: &str, position: Option<&str>) -> bool {
        let place = position.and_then(|p| Self::PLACES.iter().position(|x| *x == p));
        let kind = match kind {
            "meta_refresh" | "http_refresh" | "js_redirect" => "refresh",
            k => k,
        };
        let kind = Self::KINDS.iter().position(|x| *x == kind);
        place.is_none_or(|i| !self.leaves_place(i)) && kind.is_none_or(|i| !self.leaves_kind(i))
    }
}

#[derive(Debug, Clone)]
pub struct LinkReportRow {
    pub source: String,
    pub target: String,
    pub kind: String,
    pub anchor: Option<String>,
    pub alt: Option<String>,
    pub label: Option<String>,
    pub rel: Option<String>,
    pub target_attr: Option<String>,
    pub follow: bool,
    pub position: Option<String>,
    pub raw_href: String,
    pub target_internal: bool,
    pub target_outcome: Option<String>,
    pub target_status: Option<u16>,
    /// The size of the target's answer in bytes, when it was fetched.
    pub target_size: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct AuditInfo {
    pub ran_at: String,
    pub checks_json: String,
}

impl Store {
    pub fn audit_urls(&self) -> Result<Vec<AuditUrl>> {
        let mut stmt = self.conn.prepare(
            "SELECT u.id, u.url, u.is_internal, u.depth, u.found_via, r.outcome, r.outcome_detail, r.status, r.reason,
                    r.content_type, r.sniffed_type, r.size, r.redirect_kind, r.content_hash,
                    EXISTS (SELECT 1 FROM page_facts f WHERE f.url_id = u.id), r.not_found
             FROM urls u LEFT JOIN responses r ON r.url_id = u.id ORDER BY u.id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(AuditUrl {
                id: r.get(0)?,
                url: r.get(1)?,
                is_internal: r.get(2)?,
                depth: r.get(3)?,
                found_via: r.get(4)?,
                outcome: r.get(5)?,
                outcome_detail: r.get(6)?,
                status: r.get(7)?,
                reason: r.get(8)?,
                content_type: r.get(9)?,
                sniffed_type: r.get(10)?,
                size: r.get::<_, Option<i64>>(11)?.map(|v| v as u64),
                redirect_kind: r.get(12)?,
                content_hash: r.get(13)?,
                has_facts: r.get(14)?,
                not_found: r.get(15)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Pages stored by a version that didn't collect facts for the checks yet.
    pub fn pages_without_facts(&self) -> Result<u64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM pages p WHERE NOT EXISTS (SELECT 1 FROM page_facts f WHERE f.url_id = p.url_id)",
            [],
            |r| r.get::<_, i64>(0),
        )? as u64)
    }

    /// Whether the pages were read for language versions, sharing tags and structured data:
    /// `None` without pages, `Some(false)` for crawls made before these were read.
    pub fn read_social(&self) -> Result<Option<bool>> {
        let read = self
            .conn
            .query_row(
                "SELECT iif(json_valid(facts_json), coalesce(facts_json ->> '$.read_social', 0), 0)
                 FROM page_facts ORDER BY rowid DESC LIMIT 1",
                [],
                |r| r.get::<_, i64>(0),
            )
            .optional()?;
        Ok(read.map(|v| v != 0))
    }

    pub fn page_facts_json(&self, url_id: i64) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT facts_json FROM page_facts WHERE url_id = ?1")?;
        Ok(stmt.query_row([url_id], |r| r.get(0)).optional()?)
    }

    pub fn headers_by_id(&self, url_id: i64) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT name, value FROM headers WHERE url_id = ?1 ORDER BY ord")?;
        let rows = stmt.query_map([url_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn links_from(&self, url_id: i64) -> Result<Vec<AuditLink>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT source_id, target_id, kind, anchor, alt, rel, target_attr, raw_href, label FROM links
             WHERE source_id = ?1 ORDER BY rowid",
        )?;
        let rows = stmt.query_map([url_id], audit_link)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Redirect edges as `(from, to)`, in discovery order.
    pub fn redirect_edges(&self) -> Result<Vec<(i64, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT source_id, target_id FROM links WHERE kind IN ('redirect', 'http_refresh', 'meta_refresh', 'js_redirect') ORDER BY rowid",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Per target URL: hyperlinks from other pages, and links of any kind except redirects.
    pub fn inbound_counts(&self) -> Result<HashMap<i64, (u64, u64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT target_id, SUM(kind = 'hyperlink'),
                    SUM(kind NOT IN ('redirect', 'http_refresh', 'meta_refresh', 'js_redirect'))
             FROM links WHERE source_id <> target_id GROUP BY target_id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                (r.get::<_, i64>(1)? as u64, r.get::<_, i64>(2)? as u64),
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Images used on pages: target id and the number of pages using it.
    pub fn image_usage(&self) -> Result<HashMap<i64, u64>> {
        let mut stmt = self.conn.prepare(
            "SELECT target_id, COUNT(DISTINCT source_id) FROM links WHERE kind = 'image' GROUP BY target_id",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// When the checks last ran on this crawl, if they have.
    pub fn audit_info(&self) -> Result<Option<AuditInfo>> {
        Ok(self
            .conn
            .query_row(
                "SELECT ran_at, checks_json FROM audit WHERE id = 1",
                [],
                |r| {
                    Ok(AuditInfo {
                        ran_at: r.get(0)?,
                        checks_json: r.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    /// Every check of the latest analysis with its counts, in catalogue order.
    pub fn check_summary(&self) -> Result<Vec<CheckRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.check_id, c.kind, c.priority, c.enabled, COUNT(DISTINCT f.url_id), COUNT(f.url_id),
                    COUNT(DISTINCT CASE WHEN u.is_internal = 1 THEN f.url_id END)
             FROM checks c LEFT JOIN findings f ON f.check_id = c.check_id
             LEFT JOIN urls u ON u.id = f.url_id
             GROUP BY c.ord ORDER BY c.ord",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(CheckRow {
                check_id: r.get(0)?,
                kind: r.get(1)?,
                priority: r.get(2)?,
                enabled: r.get(3)?,
                urls: r.get::<_, i64>(4)? as u64,
                findings: r.get::<_, i64>(5)? as u64,
                internal_urls: r.get::<_, i64>(6)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What a health score is counted from: how many of the website's own addresses were
    /// crawled, and which checks found something at each of them. Opportunities are left out,
    /// for they are ideas rather than faults, and so are checks that are turned off.
    pub fn health_marks(&self) -> Result<(u64, Vec<(i64, String)>)> {
        let addresses: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM urls u WHERE u.is_internal = 1
               AND (EXISTS (SELECT 1 FROM responses r WHERE r.url_id = u.id)
                 OR EXISTS (SELECT 1 FROM findings f WHERE f.url_id = u.id))",
            [],
            |r| r.get(0),
        )?;
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT f.url_id, f.check_id
             FROM findings f JOIN checks c ON c.check_id = f.check_id JOIN urls u ON u.id = f.url_id
             WHERE u.is_internal = 1 AND c.enabled = 1 AND c.kind <> 'opportunity'
             ORDER BY f.url_id",
        )?;
        let marks = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok((addresses as u64, marks))
    }

    /// Visit every finding (optionally of one check), most important checks first.
    pub fn for_each_finding(
        &self,
        check_id: Option<&str>,
        mut f: impl FnMut(FindingRow) -> Result<()>,
    ) -> Result<()> {
        let mut stmt = self.conn.prepare(
            "SELECT f.check_id, c.kind, c.priority, u.url, f.detail
             FROM findings f JOIN checks c ON c.check_id = f.check_id JOIN urls u ON u.id = f.url_id
             WHERE ?1 IS NULL OR f.check_id = ?1
             ORDER BY CASE c.priority WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END,
                      CASE c.kind WHEN 'issue' THEN 0 WHEN 'warning' THEN 1 ELSE 2 END,
                      c.ord, f.url_id, f.rowid",
        )?;
        let rows = stmt.query_map([check_id], |r| {
            Ok(FindingRow {
                check_id: r.get(0)?,
                kind: r.get(1)?,
                priority: r.get(2)?,
                url: r.get(3)?,
                detail: r.get(4)?,
            })
        })?;
        for row in rows {
            f(row?)?;
        }
        Ok(())
    }

    /// Redirect chains, longest first.
    pub fn redirect_chains(&self) -> Result<Vec<ChainRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT s.url, c.hops, c.is_loop, e.url, r.status, c.path
             FROM redirect_chains c JOIN urls s ON s.id = c.start_id JOIN urls e ON e.id = c.final_id
             LEFT JOIN responses r ON r.url_id = c.final_id
             ORDER BY c.is_loop DESC, c.hops DESC, c.start_id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ChainRow {
                start: r.get(0)?,
                hops: r.get(1)?,
                is_loop: r.get(2)?,
                final_url: r.get(3)?,
                final_status: r.get(4)?,
                path: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Visit every stored link, or only those whose target failed (no response, 4xx or 5xx).
    pub fn for_each_link(
        &self,
        broken_only: bool,
        mut f: impl FnMut(LinkReportRow) -> Result<()>,
    ) -> Result<()> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {LINK_REPORT_COLUMNS}
             WHERE ?1 = 0 OR {BROKEN_LINK}
             ORDER BY l.rowid",
        ))?;
        let rows = stmt.query_map([broken_only], link_report_row)?;
        for row in rows {
            f(row?)?;
        }
        Ok(())
    }
}

/// True for links whose target failed: no response, 4xx or 5xx.
pub(crate) const BROKEN_LINK: &str =
    "(r.status >= 400 OR r.outcome NOT IN ('ok', 'blocked_robots'))";

/// Columns and tables behind [`LinkReportRow`]: links are `l`, their targets' responses `r`.
pub(crate) const LINK_REPORT_COLUMNS: &str =
    "s.url, t.url, l.kind, l.anchor, l.alt, l.rel, l.target_attr, l.follow, l.position, l.raw_href,
            t.is_internal, r.outcome, r.status, l.label, r.size
     FROM links l JOIN urls s ON s.id = l.source_id JOIN urls t ON t.id = l.target_id
     LEFT JOIN responses r ON r.url_id = l.target_id";

pub(crate) fn link_report_row(r: &rusqlite::Row) -> rusqlite::Result<LinkReportRow> {
    Ok(LinkReportRow {
        source: r.get(0)?,
        target: r.get(1)?,
        kind: r.get(2)?,
        anchor: r.get(3)?,
        alt: r.get(4)?,
        rel: r.get(5)?,
        target_attr: r.get(6)?,
        follow: r.get(7)?,
        position: r.get(8)?,
        raw_href: r.get(9)?,
        target_internal: r.get(10)?,
        target_outcome: r.get(11)?,
        target_status: r.get(12)?,
        label: r.get(13)?,
        target_size: r.get::<_, Option<i64>>(14)?.map(|v| v as u64),
    })
}

fn audit_link(r: &rusqlite::Row) -> rusqlite::Result<AuditLink> {
    Ok(AuditLink {
        source_id: r.get(0)?,
        target_id: r.get(1)?,
        kind: r.get(2)?,
        anchor: r.get(3)?,
        alt: r.get(4)?,
        rel: r.get(5)?,
        target_attr: r.get(6)?,
        raw_href: r.get(7)?,
        label: r.get(8)?,
    })
}

/// Writes one complete analysis. The previous one is replaced only when [`AuditWriter::commit`]
/// succeeds; dropping the writer earlier leaves it untouched.
pub struct AuditWriter {
    conn: Connection,
}

impl AuditWriter {
    pub fn begin(path: &Path) -> Result<AuditWriter> {
        let conn = Store::open(path)?.conn;
        conn.execute_batch(
            "BEGIN IMMEDIATE;
             DELETE FROM audit; DELETE FROM checks; DELETE FROM findings;
             DELETE FROM indexability; DELETE FROM redirect_chains;",
        )
        .context("starting the analysis")?;
        Ok(AuditWriter { conn })
    }

    pub fn check(
        &self,
        ord: usize,
        id: &str,
        kind: &str,
        priority: &str,
        enabled: bool,
    ) -> Result<()> {
        self.conn
            .prepare_cached("INSERT INTO checks (ord, check_id, kind, priority, enabled) VALUES (?1, ?2, ?3, ?4, ?5)")?
            .execute(params![ord as i64, id, kind, priority, enabled])?;
        Ok(())
    }

    pub fn finding(&self, check_id: &str, url_id: i64, detail: Option<&str>) -> Result<()> {
        self.conn
            .prepare_cached("INSERT INTO findings (check_id, url_id, detail) VALUES (?1, ?2, ?3)")?
            .execute(params![check_id, url_id, detail])?;
        Ok(())
    }

    /// The first H3 and H4 of a page, for crawls made before they were stored.
    pub fn headings(&self, url_id: i64, h3: Option<&str>, h4: Option<&str>) -> Result<()> {
        self.conn
            .prepare_cached(
                "UPDATE pages SET h3 = COALESCE(h3, ?2), h4 = COALESCE(h4, ?3) WHERE url_id = ?1",
            )?
            .execute(params![url_id, h3, h4])?;
        Ok(())
    }

    /// `reason` is empty for indexable URLs.
    pub fn indexability(&self, url_id: i64, reason: Option<&str>) -> Result<()> {
        self.conn
            .prepare_cached(
                "INSERT INTO indexability (url_id, indexable, reason) VALUES (?1, ?2, ?3)",
            )?
            .execute(params![url_id, reason.is_none(), reason])?;
        Ok(())
    }

    pub fn chain(
        &self,
        start_id: i64,
        hops: u32,
        is_loop: bool,
        final_id: i64,
        path: &str,
    ) -> Result<()> {
        self.conn
            .prepare_cached(
                "INSERT INTO redirect_chains (start_id, hops, is_loop, final_id, path) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?
            .execute(params![start_id, hops, is_loop, final_id, path])?;
        Ok(())
    }

    pub fn commit(self, checks_json: &str, app_version: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO audit (id, ran_at, checks_json, app_version) VALUES (1, ?1, ?2, ?3)",
            params![now_rfc3339(), checks_json, app_version],
        )?;
        self.conn
            .execute_batch("COMMIT")
            .context("saving the analysis")
    }
}
