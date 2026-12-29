//! SQLite storage for one crawl: schema, migrations, batched writes and read queries.
//!
//! Each crawl lives in its own database file. Writes arrive as [`WriteOp`] batches and are
//! applied in a single transaction, so a crash loses at most the last unflushed batch and never
//! leaves a page half-written. The crawl frontier (queued URLs) is stored here too, which is
//! what makes resuming after a crash possible.

mod audit;
mod search;
mod site;
mod sitemap;
mod view;

pub use audit::{
    AuditInfo, AuditLink, AuditUrl, AuditWriter, ChainRow, CheckRow, FindingRow, Leave,
    LinkReportRow,
};
pub use search::{MatchRow, OnPage, PageHits, SearchCounts, SearchRow};
pub use site::{BotProbe, SiteFile};
pub use sitemap::SitemapFile;
pub use view::{
    Base, Class, CodeCount, Content, Filter, Found, Highlights, LinkSide, MapEdge, MapNode,
    Overview, Ranked, Search, Side, SiteMap, Tally, UrlCol, UrlQuery, UrlRow,
};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Schema migrations, applied in order. `PRAGMA user_version` records how many have run.
const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE crawl (
    id            INTEGER PRIMARY KEY CHECK (id = 1),
    uuid          TEXT NOT NULL,
    mode          TEXT NOT NULL,
    start         TEXT NOT NULL,
    started_at    TEXT NOT NULL,
    finished_at   TEXT,
    state         TEXT NOT NULL,
    stop_reason   TEXT,
    config_json   TEXT NOT NULL,
    app_version   TEXT NOT NULL
);
CREATE TABLE urls (
    id          INTEGER PRIMARY KEY,
    url         TEXT NOT NULL UNIQUE,
    is_internal INTEGER NOT NULL,
    crawlable   INTEGER NOT NULL,
    depth       INTEGER NOT NULL,
    found_via   TEXT NOT NULL,
    found_from  INTEGER
);
CREATE TABLE frontier (
    url_id        INTEGER PRIMARY KEY,
    depth         INTEGER NOT NULL,
    state         TEXT NOT NULL,
    attempts      INTEGER NOT NULL DEFAULT 0,
    redirect_hops INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX frontier_state ON frontier(state);
CREATE TABLE responses (
    url_id         INTEGER PRIMARY KEY,
    outcome        TEXT NOT NULL,
    outcome_detail TEXT,
    status         INTEGER,
    reason         TEXT,
    content_type   TEXT,
    size           INTEGER,
    transferred    INTEGER,
    truncated      INTEGER NOT NULL DEFAULT 0,
    response_ms    INTEGER,
    http_version   TEXT,
    last_modified  TEXT,
    redirect_to    TEXT,
    redirect_kind  TEXT,
    content_hash   TEXT,
    attempts       INTEGER NOT NULL DEFAULT 1,
    fetched_at     TEXT NOT NULL
);
CREATE INDEX responses_status ON responses(status);
CREATE INDEX responses_hash ON responses(content_hash);
CREATE TABLE headers (
    url_id INTEGER NOT NULL,
    ord    INTEGER NOT NULL,
    name   TEXT NOT NULL,
    value  TEXT NOT NULL
);
CREATE INDEX headers_url ON headers(url_id);
CREATE TABLE pages (
    url_id        INTEGER PRIMARY KEY,
    title         TEXT,
    title_count   INTEGER NOT NULL,
    meta_robots   TEXT,
    x_robots      TEXT,
    canonical     TEXT,
    nofollow_page INTEGER NOT NULL,
    charset       TEXT
);
CREATE TABLE links (
    source_id   INTEGER NOT NULL,
    target_id   INTEGER NOT NULL,
    kind        TEXT NOT NULL,
    anchor      TEXT,
    alt         TEXT,
    rel         TEXT,
    target_attr TEXT,
    follow      INTEGER NOT NULL,
    raw_href    TEXT NOT NULL
);
CREATE INDEX links_source ON links(source_id);
CREATE INDEX links_target ON links(target_id);
"#,
    r#"
ALTER TABLE responses ADD COLUMN sniffed_type TEXT;
ALTER TABLE links ADD COLUMN position TEXT;
ALTER TABLE pages ADD COLUMN title_px INTEGER;
ALTER TABLE pages ADD COLUMN description TEXT;
ALTER TABLE pages ADD COLUMN description_px INTEGER;
ALTER TABLE pages ADD COLUMN h1 TEXT;
ALTER TABLE pages ADD COLUMN h2 TEXT;
ALTER TABLE pages ADD COLUMN word_count INTEGER;
CREATE TABLE page_facts (
    url_id     INTEGER PRIMARY KEY,
    facts_json TEXT NOT NULL
);
CREATE TABLE audit (
    id          INTEGER PRIMARY KEY CHECK (id = 1),
    ran_at      TEXT NOT NULL,
    checks_json TEXT NOT NULL,
    app_version TEXT NOT NULL
);
CREATE TABLE checks (
    ord      INTEGER PRIMARY KEY,
    check_id TEXT NOT NULL UNIQUE,
    kind     TEXT NOT NULL,
    priority TEXT NOT NULL,
    enabled  INTEGER NOT NULL
);
CREATE TABLE findings (
    check_id TEXT NOT NULL,
    url_id   INTEGER NOT NULL,
    detail   TEXT
);
CREATE INDEX findings_check ON findings(check_id, url_id);
CREATE INDEX findings_url ON findings(url_id);
CREATE TABLE indexability (
    url_id    INTEGER PRIMARY KEY,
    indexable INTEGER NOT NULL,
    reason    TEXT
);
CREATE TABLE redirect_chains (
    start_id INTEGER PRIMARY KEY,
    hops     INTEGER NOT NULL,
    is_loop  INTEGER NOT NULL,
    final_id INTEGER NOT NULL,
    path     TEXT NOT NULL
);
"#,
    "ALTER TABLE links ADD COLUMN label TEXT;",
    // The wider index answers "how many links lead here" without reading the links themselves.
    r#"
DROP INDEX links_target;
CREATE INDEX links_target ON links(target_id, kind, source_id);
CREATE TABLE page_source (
    url_id INTEGER PRIMARY KEY,
    html   BLOB NOT NULL
);
"#,
    r#"
ALTER TABLE pages ADD COLUMN searched INTEGER NOT NULL DEFAULT 0;
CREATE TABLE searches (
    ord       INTEGER PRIMARY KEY,
    name      TEXT NOT NULL,
    missing   INTEGER NOT NULL,
    rule_json TEXT NOT NULL
);
CREATE TABLE search_hits (
    search INTEGER NOT NULL,
    url_id INTEGER NOT NULL,
    hits   INTEGER NOT NULL,
    PRIMARY KEY (search, url_id)
) WITHOUT ROWID;
CREATE INDEX search_hits_url ON search_hits(url_id);
CREATE TABLE search_matches (
    url_id INTEGER NOT NULL,
    search INTEGER NOT NULL,
    ord    INTEGER NOT NULL,
    before TEXT NOT NULL,
    text   TEXT NOT NULL,
    after  TEXT NOT NULL,
    PRIMARY KEY (url_id, search, ord)
) WITHOUT ROWID;
"#,
    r#"
ALTER TABLE pages ADD COLUMN h3 TEXT;
ALTER TABLE pages ADD COLUMN h4 TEXT;
"#,
    // The website's sitemaps. A crawl without rows here didn't look for any.
    r#"
CREATE TABLE sitemaps (
    url    TEXT NOT NULL,
    url_id INTEGER,
    status INTEGER,
    listed INTEGER NOT NULL,
    note   TEXT
);
CREATE TABLE sitemap_urls (
    url     TEXT PRIMARY KEY,
    sitemap TEXT NOT NULL
);
"#,
    // What the crawl read for AI services. A crawl without rows here didn't look.
    r#"
CREATE TABLE site_files (
    url          TEXT PRIMARY KEY,
    kind         TEXT NOT NULL,
    status       INTEGER,
    body         TEXT,
    content_type TEXT,
    note         TEXT
);
CREATE TABLE bot_probes (
    bot       TEXT NOT NULL,
    url       TEXT NOT NULL,
    status    INTEGER,
    bytes     INTEGER,
    challenge INTEGER NOT NULL DEFAULT 0,
    note      TEXT
);
"#,
    // Why a page that answered OK is a "not found" page all the same, for pages that aren't read.
    "ALTER TABLE responses ADD COLUMN not_found TEXT;",
];

/// Lifecycle state of a crawl, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrawlState {
    Running,
    Paused,
    /// Stopped by the user or interrupted; can be resumed.
    Stopped,
    Finished,
}

impl CrawlState {
    pub fn as_str(self) -> &'static str {
        match self {
            CrawlState::Running => "running",
            CrawlState::Paused => "paused",
            CrawlState::Stopped => "stopped",
            CrawlState::Finished => "finished",
        }
    }
    pub fn parse(s: &str) -> Result<Self> {
        Ok(match s {
            "running" => CrawlState::Running,
            "paused" => CrawlState::Paused,
            "stopped" => CrawlState::Stopped,
            "finished" => CrawlState::Finished,
            other => bail!("unknown crawl state '{other}'"),
        })
    }
}

#[derive(Debug, Clone)]
pub struct CrawlInfo {
    pub uuid: String,
    pub mode: String,
    pub start: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub state: CrawlState,
    pub stop_reason: Option<String>,
    pub config_json: String,
    pub app_version: String,
}

#[derive(Debug, Clone, Default)]
pub struct ResponseRow {
    pub url_id: i64,
    /// `ok` (an HTTP response arrived) or a no-response kind such as `blocked_robots`,
    /// `dns`, `timeout`, `refused`, `connect`, `tls`, `error`.
    pub outcome: String,
    pub outcome_detail: Option<String>,
    pub status: Option<u16>,
    pub reason: Option<String>,
    pub content_type: Option<String>,
    pub size: Option<u64>,
    pub transferred: Option<u64>,
    pub truncated: bool,
    pub response_ms: Option<u64>,
    pub http_version: Option<String>,
    pub last_modified: Option<String>,
    pub redirect_to: Option<String>,
    pub redirect_kind: Option<String>,
    pub content_hash: Option<String>,
    pub attempts: u32,
    /// File type recognised from the first bytes, when it could be.
    pub sniffed_type: Option<String>,
    /// For addresses that are only checked: what shows that the page doesn't exist, although the
    /// server answered OK.
    pub not_found: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PageRow {
    pub url_id: i64,
    pub title: Option<String>,
    pub title_count: u32,
    pub meta_robots: Option<String>,
    pub x_robots: Option<String>,
    pub canonical: Option<String>,
    pub nofollow_page: bool,
    pub charset: Option<String>,
    /// Estimated width in pixels.
    pub title_px: Option<u32>,
    pub description: Option<String>,
    pub description_px: Option<u32>,
    pub h1: Option<String>,
    pub h2: Option<String>,
    pub h3: Option<String>,
    pub h4: Option<String>,
    pub word_count: u32,
    /// Everything the checks need, as JSON.
    pub facts_json: String,
    /// The searches have looked through the whole page.
    pub searched: bool,
}

#[derive(Debug, Clone, Default)]
pub struct LinkRow {
    pub source_id: i64,
    pub target_id: i64,
    pub kind: String,
    pub anchor: Option<String>,
    pub alt: Option<String>,
    pub rel: Option<String>,
    pub target_attr: Option<String>,
    pub follow: bool,
    pub raw_href: String,
    /// Nearest page landmark (head, nav, content, …).
    pub position: Option<String>,
    /// Name from `aria-label`, `aria-labelledby` or `title`, for links without text and alt.
    pub label: Option<String>,
}

/// One write, applied by [`Store::apply`] inside a transaction with the rest of its batch.
#[derive(Debug, Clone)]
pub enum WriteOp {
    NewUrl {
        id: i64,
        url: String,
        is_internal: bool,
        crawlable: bool,
        depth: u32,
        found_via: String,
        found_from: Option<i64>,
        /// Also add a `queued` frontier row.
        enqueue: bool,
    },
    /// Final response for a URL; marks its frontier row `done`.
    Response(ResponseRow),
    Headers {
        url_id: i64,
        headers: Vec<(String, String)>,
    },
    Page(PageRow),
    Link(LinkRow),
    /// The page's HTML as text; stored compressed.
    Source {
        url_id: i64,
        html: String,
    },
    /// What the searches found on a page. Comes after its [`WriteOp::Page`].
    Found {
        url_id: i64,
        hits: Vec<PageHits>,
    },
    /// Queue an already-known URL (first seen via a link that wasn't followed).
    Enqueue {
        url_id: i64,
        depth: u32,
        redirect_hops: u32,
    },
    /// Update a frontier row (e.g. a retry was scheduled).
    Frontier {
        url_id: i64,
        state: String,
        attempts: u32,
        redirect_hops: u32,
    },
    /// A sitemap file the crawl tried to read, and the addresses it listed.
    Sitemap {
        file: SitemapFile,
        listed: Vec<String>,
    },
    /// robots.txt or llms.txt as read for AI services.
    SiteFile(SiteFile),
    /// How the start page answered as a browser or an AI crawler.
    BotProbe(BotProbe),
}

/// A queued item loaded back from disk when resuming.
#[derive(Debug, Clone)]
pub struct FrontierItem {
    pub url_id: i64,
    pub url: String,
    pub depth: u32,
    pub attempts: u32,
    pub redirect_hops: u32,
    pub is_internal: bool,
    pub crawlable: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ResumeState {
    /// Every known URL with its id (the "seen" set).
    pub known: Vec<(i64, String)>,
    /// Ids of every URL that has a frontier row (queued or done).
    pub enqueued: Vec<i64>,
    pub queued: Vec<FrontierItem>,
    pub done: u64,
    /// Where the start URL redirects to, hop by hop.
    pub start_redirects: Vec<String>,
}

/// A row of the "all URLs" view used by exports and the CLI summary.
#[derive(Debug, Clone)]
pub struct UrlReportRow {
    pub url: String,
    pub is_internal: bool,
    pub depth: u32,
    pub outcome: String,
    pub outcome_detail: Option<String>,
    pub status: Option<u16>,
    pub reason: Option<String>,
    pub content_type: Option<String>,
    pub size: Option<u64>,
    pub response_ms: Option<u64>,
    pub redirect_to: Option<String>,
    pub title: Option<String>,
    pub inlinks: u64,
    pub outlinks: u64,
    /// Requests made for this URL (1 + retries).
    pub attempts: u32,
    /// `None` when the checks haven't run or the question doesn't apply (external URLs).
    pub indexable: Option<bool>,
    pub index_reason: Option<String>,
    pub title_px: Option<u32>,
    pub description: Option<String>,
    pub description_px: Option<u32>,
    pub h1: Option<String>,
    pub h2: Option<String>,
    pub h3: Option<String>,
    pub h4: Option<String>,
    pub canonical: Option<String>,
    pub meta_robots: Option<String>,
    pub x_robots: Option<String>,
    pub word_count: Option<u32>,
    pub unique_inlinks: u64,
    pub unique_outlinks: u64,
    pub external_outlinks: u64,
    pub last_modified: Option<String>,
    /// The different alt texts that pages give this address when they show it as an image.
    pub image_alt: Option<String>,
    /// The page's Open Graph tags, when the crawl read them.
    pub og_title: Option<String>,
    pub og_description: Option<String>,
    pub og_image: Option<String>,
    /// The kinds of thing the page's structured data describes, such as `Article`, comma-separated.
    pub structured_types: Option<String>,
    /// `json-ld`, `microdata` or `rdfa`, comma-separated.
    pub structured_formats: Option<String>,
    pub structured_problems: Option<String>,
    /// The language codes of the page's language versions, comma-separated.
    pub hreflangs: Option<String>,
}

/// One sharing tag of page `u`, read from its stored facts.
macro_rules! share_tag {
    ($key:literal) => {
        concat!(
            "(SELECT t.value ->> '$.value' FROM page_facts f, json_each(iif(json_valid(f.facts_json), f.facts_json, '{}'), '$.share_tags') t \
             WHERE f.url_id = u.id AND t.value ->> '$.key' = '",
            $key,
            "' LIMIT 1)"
        )
    };
}
pub(crate) const OG_TITLE: &str = share_tag!("og:title");
pub(crate) const OG_DESCRIPTION: &str = share_tag!("og:description");
pub(crate) const OG_IMAGE: &str = share_tag!("og:image");
/// The different types the structured data of page `u` describes.
pub(crate) const STRUCTURED_TYPES: &str = "(SELECT group_concat(x, ', ') FROM (SELECT DISTINCT ty.value AS x \
     FROM page_facts f, json_each(iif(json_valid(f.facts_json), f.facts_json, '{}'), '$.structured') s, json_each(s.value, '$.types') ty \
     WHERE f.url_id = u.id ORDER BY 1))";
pub(crate) const STRUCTURED_FORMATS: &str = "(SELECT group_concat(x, ', ') FROM (SELECT DISTINCT s.value ->> '$.format' AS x \
     FROM page_facts f, json_each(iif(json_valid(f.facts_json), f.facts_json, '{}'), '$.structured') s WHERE f.url_id = u.id ORDER BY 1))";
pub(crate) const STRUCTURED_PROBLEMS: &str = "(SELECT group_concat(x, ' | ') FROM (SELECT DISTINCT s.value ->> '$.problem' AS x \
     FROM page_facts f, json_each(iif(json_valid(f.facts_json), f.facts_json, '{}'), '$.structured') s \
     WHERE f.url_id = u.id AND s.value ->> '$.problem' IS NOT NULL ORDER BY 1))";
/// The language codes of the language versions page `u` names.
pub(crate) const HREFLANGS: &str = "(SELECT group_concat(x, ', ') FROM (SELECT DISTINCT h.value ->> '$.lang' AS x \
     FROM page_facts f, json_each(iif(json_valid(f.facts_json), f.facts_json, '{}'), '$.hreflangs') h WHERE f.url_id = u.id ORDER BY 1))";

/// The different alt texts that pages give URL `u` when they show it as an image.
pub(crate) const IMAGE_ALT: &str = "(SELECT group_concat(a, ' | ') FROM (SELECT DISTINCT l.alt AS a FROM links l \
     WHERE l.target_id = u.id AND l.kind = 'image' AND l.alt IS NOT NULL AND trim(l.alt) <> '' ORDER BY l.alt))";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    pub known: u64,
    pub fetched: u64,
    pub queued: u64,
    pub internal: u64,
    pub external: u64,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Create a new crawl database. Fails if the file already exists.
    pub fn create(path: &Path, info: &CrawlInfo) -> Result<Store> {
        if path.exists() {
            bail!("crawl database already exists: {}", path.display());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("creating folder {}", dir.display()))?;
        }
        let mut store = Store::open_raw(path)?;
        store.migrate()?;
        store.conn.execute(
            "INSERT INTO crawl (id, uuid, mode, start, started_at, finished_at, state, stop_reason, config_json, app_version)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                info.uuid,
                info.mode,
                info.start,
                info.started_at,
                info.finished_at,
                info.state.as_str(),
                info.stop_reason,
                info.config_json,
                info.app_version
            ],
        )?;
        Ok(store)
    }

    /// Open an existing crawl database (applying any newer migrations).
    pub fn open(path: &Path) -> Result<Store> {
        if !path.exists() {
            bail!("crawl database not found: {}", path.display());
        }
        let mut store = Store::open_raw(path)?;
        store.migrate()?;
        Ok(store)
    }

    fn open_raw(path: &Path) -> Result<Store> {
        let conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "OFF")?;
        // The checks hold the write lock while they save, which can take seconds on a large crawl.
        conn.busy_timeout(std::time::Duration::from_secs(60))?;
        Ok(Store { conn })
    }

    fn migrate(&mut self) -> Result<()> {
        let current: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        let current = usize::try_from(current).unwrap_or(0);
        if current > MIGRATIONS.len() {
            bail!(
                "this crawl was written by a newer SpiderCraft (schema {current}, this build knows {})",
                MIGRATIONS.len()
            );
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    pub fn crawl_info(&self) -> Result<CrawlInfo> {
        let row = self.conn.query_row(
            "SELECT uuid, mode, start, started_at, finished_at, state, stop_reason, config_json, app_version FROM crawl WHERE id = 1",
            [],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                ))
            },
        )?;
        Ok(CrawlInfo {
            uuid: row.0,
            mode: row.1,
            start: row.2,
            started_at: row.3,
            finished_at: row.4,
            state: CrawlState::parse(&row.5)?,
            stop_reason: row.6,
            config_json: row.7,
            app_version: row.8,
        })
    }

    pub fn set_state(&self, state: CrawlState, stop_reason: Option<&str>) -> Result<()> {
        let finished = matches!(state, CrawlState::Finished).then(now_rfc3339);
        self.conn.execute(
            "UPDATE crawl SET state = ?1, stop_reason = ?2, finished_at = COALESCE(?3, finished_at) WHERE id = 1",
            params![state.as_str(), stop_reason, finished],
        )?;
        Ok(())
    }

    /// Apply a batch of writes atomically.
    pub fn apply(&mut self, ops: &[WriteOp]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let mut new_url = tx.prepare_cached(
                "INSERT OR IGNORE INTO urls (id, url, is_internal, crawlable, depth, found_via, found_from) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            let mut enqueue = tx.prepare_cached(
                "INSERT OR IGNORE INTO frontier (url_id, depth, state) VALUES (?1, ?2, 'queued')",
            )?;
            let mut response = tx.prepare_cached(
                "INSERT OR REPLACE INTO responses (url_id, outcome, outcome_detail, status, reason, content_type, size, transferred, truncated,
                     response_ms, http_version, last_modified, redirect_to, redirect_kind, content_hash, attempts, fetched_at, sniffed_type, not_found)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            )?;
            let mut done = tx.prepare_cached(
                "UPDATE frontier SET state = 'done', attempts = ?2 WHERE url_id = ?1",
            )?;
            let mut clear_headers = tx.prepare_cached("DELETE FROM headers WHERE url_id = ?1")?;
            let mut header = tx.prepare_cached(
                "INSERT INTO headers (url_id, ord, name, value) VALUES (?1, ?2, ?3, ?4)",
            )?;
            let mut page = tx.prepare_cached(
                "INSERT OR REPLACE INTO pages (url_id, title, title_count, meta_robots, x_robots, canonical, nofollow_page, charset,
                     title_px, description, description_px, h1, h2, word_count, searched, h3, h4)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            )?;
            let mut found = search::FoundWriter::new(&tx)?;
            let mut facts = tx.prepare_cached(
                "INSERT OR REPLACE INTO page_facts (url_id, facts_json) VALUES (?1, ?2)",
            )?;
            let mut link = tx.prepare_cached(
                "INSERT INTO links (source_id, target_id, kind, anchor, alt, rel, target_attr, follow, raw_href, position, label)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )?;
            let mut frontier = tx.prepare_cached(
                "UPDATE frontier SET state = ?2, attempts = ?3, redirect_hops = ?4 WHERE url_id = ?1",
            )?;
            let mut requeue = tx.prepare_cached(
                "INSERT OR IGNORE INTO frontier (url_id, depth, state, redirect_hops) VALUES (?1, ?2, 'queued', ?3)",
            )?;
            let mut source = tx.prepare_cached(
                "INSERT OR REPLACE INTO page_source (url_id, html) VALUES (?1, ?2)",
            )?;
            let fetched_at = now_rfc3339();
            for op in ops {
                match op {
                    WriteOp::NewUrl {
                        id,
                        url,
                        is_internal,
                        crawlable,
                        depth,
                        found_via,
                        found_from,
                        enqueue: q,
                    } => {
                        new_url.execute(params![
                            id,
                            url,
                            is_internal,
                            crawlable,
                            depth,
                            found_via,
                            found_from
                        ])?;
                        if *q {
                            enqueue.execute(params![id, depth])?;
                        }
                    }
                    WriteOp::Response(r) => {
                        response.execute(params![
                            r.url_id,
                            r.outcome,
                            r.outcome_detail,
                            r.status,
                            r.reason,
                            r.content_type,
                            r.size.map(|v| v as i64),
                            r.transferred.map(|v| v as i64),
                            r.truncated,
                            r.response_ms.map(|v| v as i64),
                            r.http_version,
                            r.last_modified,
                            r.redirect_to,
                            r.redirect_kind,
                            r.content_hash,
                            r.attempts,
                            fetched_at,
                            r.sniffed_type,
                            r.not_found
                        ])?;
                        done.execute(params![r.url_id, r.attempts])?;
                    }
                    WriteOp::Headers { url_id, headers } => {
                        clear_headers.execute(params![url_id])?;
                        for (i, (n, v)) in headers.iter().enumerate() {
                            header.execute(params![url_id, i as i64, n, v])?;
                        }
                    }
                    WriteOp::Page(p) => {
                        page.execute(params![
                            p.url_id,
                            p.title,
                            p.title_count,
                            p.meta_robots,
                            p.x_robots,
                            p.canonical,
                            p.nofollow_page,
                            p.charset,
                            p.title_px,
                            p.description,
                            p.description_px,
                            p.h1,
                            p.h2,
                            p.word_count,
                            p.searched,
                            p.h3,
                            p.h4
                        ])?;
                        facts.execute(params![p.url_id, p.facts_json])?;
                        found.clear(p.url_id)?;
                    }
                    WriteOp::Found { url_id, hits } => found.write(*url_id, hits)?,
                    WriteOp::Link(l) => {
                        link.execute(params![
                            l.source_id,
                            l.target_id,
                            l.kind,
                            l.anchor,
                            l.alt,
                            l.rel,
                            l.target_attr,
                            l.follow,
                            l.raw_href,
                            l.position,
                            l.label
                        ])?;
                    }
                    WriteOp::Source { url_id, html } => {
                        source.execute(params![url_id, view::pack(html)?])?;
                    }
                    WriteOp::Enqueue {
                        url_id,
                        depth,
                        redirect_hops,
                    } => {
                        requeue.execute(params![url_id, depth, redirect_hops])?;
                    }
                    WriteOp::Frontier {
                        url_id,
                        state,
                        attempts,
                        redirect_hops,
                    } => {
                        frontier.execute(params![url_id, state, attempts, redirect_hops])?;
                    }
                    WriteOp::Sitemap { file, listed } => sitemap::write(&tx, file, listed)?,
                    WriteOp::SiteFile(f) => site::write_file(&tx, f)?,
                    WriteOp::BotProbe(p) => site::write_probe(&tx, p)?,
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Everything needed to continue a stopped or crashed crawl. Rows that were `in_flight`
    /// when the process died are returned as queued again.
    pub fn load_resume(&self) -> Result<ResumeState> {
        let mut known = Vec::new();
        let mut stmt = self.conn.prepare("SELECT id, url FROM urls ORDER BY id")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            known.push(row?);
        }
        let mut queued = Vec::new();
        let mut stmt = self.conn.prepare(
            "SELECT f.url_id, u.url, f.depth, f.attempts, f.redirect_hops, u.is_internal, u.crawlable
             FROM frontier f JOIN urls u ON u.id = f.url_id
             WHERE f.state <> 'done' ORDER BY f.depth, f.url_id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(FrontierItem {
                url_id: r.get(0)?,
                url: r.get(1)?,
                depth: r.get(2)?,
                attempts: r.get(3)?,
                redirect_hops: r.get(4)?,
                is_internal: r.get(5)?,
                crawlable: r.get(6)?,
            })
        })?;
        for row in rows {
            queued.push(row?);
        }
        let mut enqueued = Vec::new();
        let mut stmt = self.conn.prepare("SELECT url_id FROM frontier")?;
        for row in stmt.query_map([], |r| r.get::<_, i64>(0))? {
            enqueued.push(row?);
        }
        let done: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM frontier WHERE state = 'done'",
            [],
            |r| r.get(0),
        )?;
        // CROSS JOIN keeps the order of the chain; UNION ends it if the redirects go in a circle.
        let mut stmt = self.conn.prepare(
            "WITH RECURSIVE chain(id) AS (
                 SELECT id FROM urls WHERE found_via = 'start'
                 UNION
                 SELECT l.target_id FROM chain c JOIN links l ON l.source_id = c.id
                 WHERE l.kind IN ('redirect', 'http_refresh', 'meta_refresh', 'js_redirect')
             )
             SELECT u.url FROM chain c CROSS JOIN urls u ON u.id = c.id WHERE u.found_via <> 'start'",
        )?;
        let start_redirects = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ResumeState {
            known,
            enqueued,
            queued,
            done: done as u64,
            start_redirects,
        })
    }

    pub fn counts(&self) -> Result<Counts> {
        let q = |sql: &str| -> Result<u64> {
            Ok(self.conn.query_row(sql, [], |r| r.get::<_, i64>(0))? as u64)
        };
        Ok(Counts {
            known: q("SELECT COUNT(*) FROM urls")?,
            fetched: q("SELECT COUNT(*) FROM responses")?,
            queued: q("SELECT COUNT(*) FROM frontier WHERE state <> 'done'")?,
            internal: q(
                "SELECT COUNT(*) FROM responses r JOIN urls u ON u.id = r.url_id WHERE u.is_internal = 1",
            )?,
            external: q(
                "SELECT COUNT(*) FROM responses r JOIN urls u ON u.id = r.url_id WHERE u.is_internal = 0",
            )?,
        })
    }

    /// All URLs that have a stored outcome (fetched, failed or blocked), ordered by discovery.
    pub fn url_report(&self) -> Result<Vec<UrlReportRow>> {
        let mut stmt = self.conn.prepare(&url_report_sql("ORDER BY u.id"))?;
        let rows = stmt.query_map([], url_report_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// The same rows as [`Store::url_report`], each with the number of its URL.
    pub fn url_report_ids(&self) -> Result<Vec<(i64, UrlReportRow)>> {
        let mut stmt = self.conn.prepare(&url_report_sql("ORDER BY u.id"))?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(32)?, url_report_row(r)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// URLs that are known (linked) but were never requested, e.g. behind nofollow links,
    /// beyond a limit, or with crawling switched off for their link type.
    pub fn unrequested_urls(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT u.url FROM urls u WHERE NOT EXISTS (SELECT 1 FROM responses r WHERE r.url_id = u.id)
             AND NOT EXISTS (SELECT 1 FROM frontier f WHERE f.url_id = u.id) ORDER BY u.id",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// URLs the crawl was started from (the start URL, or every listed URL).
    pub fn start_urls(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT url FROM urls WHERE found_via IN ('start', 'list') ORDER BY id")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Response headers stored for one URL.
    pub fn headers_for(&self, url: &str) -> Result<Vec<(String, String)>> {
        let id: Option<i64> = self
            .conn
            .query_row("SELECT id FROM urls WHERE url = ?1", [url], |r| r.get(0))
            .optional()?;
        let Some(id) = id else { return Ok(Vec::new()) };
        let mut stmt = self
            .conn
            .prepare("SELECT name, value FROM headers WHERE url_id = ?1 ORDER BY ord")?;
        let rows = stmt.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}

/// The query behind [`UrlReportRow`]; `tail` is a `WHERE` or `ORDER BY`.
fn url_report_sql(tail: &str) -> String {
    format!(
        // An address only has alt texts when it is shown as an image, so this is cheap for pages.
        "SELECT u.url, u.is_internal, u.depth, r.outcome, r.outcome_detail, r.status, r.reason, r.content_type,
                r.size, r.response_ms, r.redirect_to, p.title,
                (SELECT COUNT(*) FROM links l WHERE l.target_id = u.id AND l.kind = 'hyperlink'),
                (SELECT COUNT(*) FROM links l WHERE l.source_id = u.id AND l.kind = 'hyperlink'),
                r.attempts, i.indexable, i.reason, p.title_px, p.description, p.description_px, p.h1, p.h2,
                p.canonical, p.meta_robots, p.x_robots, p.word_count,
                (SELECT COUNT(DISTINCT l.source_id) FROM links l WHERE l.target_id = u.id AND l.kind = 'hyperlink'),
                (SELECT COUNT(DISTINCT l.target_id) FROM links l WHERE l.source_id = u.id AND l.kind = 'hyperlink'),
                (SELECT COUNT(*) FROM links l JOIN urls t ON t.id = l.target_id
                 WHERE l.source_id = u.id AND l.kind = 'hyperlink' AND t.is_internal = 0),
                r.last_modified, p.h3, p.h4, u.id, {IMAGE_ALT},
                {OG_TITLE}, {OG_DESCRIPTION}, {OG_IMAGE}, {STRUCTURED_TYPES}, {STRUCTURED_FORMATS},
                {STRUCTURED_PROBLEMS}, {HREFLANGS}
         FROM urls u JOIN responses r ON r.url_id = u.id
         LEFT JOIN pages p ON p.url_id = u.id
         LEFT JOIN indexability i ON i.url_id = u.id
         {tail}"
    )
}

fn url_report_row(r: &rusqlite::Row) -> rusqlite::Result<UrlReportRow> {
    Ok(UrlReportRow {
        url: r.get(0)?,
        is_internal: r.get(1)?,
        depth: r.get(2)?,
        outcome: r.get(3)?,
        outcome_detail: r.get(4)?,
        status: r.get(5)?,
        reason: r.get(6)?,
        content_type: r.get(7)?,
        size: r.get::<_, Option<i64>>(8)?.map(|v| v as u64),
        response_ms: r.get::<_, Option<i64>>(9)?.map(|v| v as u64),
        redirect_to: r.get(10)?,
        title: r.get(11)?,
        inlinks: r.get::<_, i64>(12)? as u64,
        outlinks: r.get::<_, i64>(13)? as u64,
        attempts: r.get(14)?,
        indexable: r.get(15)?,
        index_reason: r.get(16)?,
        title_px: r.get(17)?,
        description: r.get(18)?,
        description_px: r.get(19)?,
        h1: r.get(20)?,
        h2: r.get(21)?,
        canonical: r.get(22)?,
        meta_robots: r.get(23)?,
        x_robots: r.get(24)?,
        word_count: r.get(25)?,
        unique_inlinks: r.get::<_, i64>(26)? as u64,
        unique_outlinks: r.get::<_, i64>(27)? as u64,
        external_outlinks: r.get::<_, i64>(28)? as u64,
        last_modified: r.get(29)?,
        h3: r.get(30)?,
        h4: r.get(31)?,
        image_alt: r.get(33)?,
        og_title: r.get(34)?,
        og_description: r.get(35)?,
        og_image: r.get(36)?,
        structured_types: r.get(37)?,
        structured_formats: r.get(38)?,
        structured_problems: r.get(39)?,
        hreflangs: r.get(40)?,
    })
}

/// Current UTC time as RFC 3339 (second precision), without extra dependencies.
pub fn now_rfc3339() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_utc(secs)
}

/// Format seconds since the Unix epoch as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn format_unix_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        (rem % 3_600) / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> CrawlInfo {
        CrawlInfo {
            uuid: "test".into(),
            mode: "spider".into(),
            start: "http://example.test/".into(),
            started_at: now_rfc3339(),
            finished_at: None,
            state: CrawlState::Running,
            stop_reason: None,
            config_json: "{}".into(),
            app_version: "0".into(),
        }
    }

    fn temp_db(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!(
            "spidercraft-store-test-{name}-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn formats_dates() {
        assert_eq!(format_unix_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_unix_utc(1_798_000_000), "2026-12-23T04:26:40Z");
    }

    #[test]
    fn write_and_resume() -> Result<()> {
        let path = temp_db("resume");
        let mut s = Store::create(&path, &info())?;
        assert_eq!(s.schema_version()?, MIGRATIONS.len() as i64);
        s.apply(&[
            WriteOp::NewUrl {
                id: 1,
                url: "http://example.test/".into(),
                is_internal: true,
                crawlable: true,
                depth: 0,
                found_via: "start".into(),
                found_from: None,
                enqueue: true,
            },
            WriteOp::NewUrl {
                id: 2,
                url: "http://example.test/a".into(),
                is_internal: true,
                crawlable: true,
                depth: 1,
                found_via: "hyperlink".into(),
                found_from: Some(1),
                enqueue: true,
            },
            WriteOp::Frontier {
                url_id: 2,
                state: "in_flight".into(),
                attempts: 1,
                redirect_hops: 0,
            },
            WriteOp::Response(ResponseRow {
                url_id: 1,
                outcome: "ok".into(),
                status: Some(200),
                attempts: 1,
                ..Default::default()
            }),
            WriteOp::Link(LinkRow {
                source_id: 1,
                target_id: 2,
                kind: "hyperlink".into(),
                follow: true,
                raw_href: "/a".into(),
                ..Default::default()
            }),
        ])?;
        drop(s);

        // Reopen as if after a crash: the in-flight URL must come back as queued.
        let s = Store::open(&path)?;
        let r = s.load_resume()?;
        assert_eq!(r.known.len(), 2);
        assert_eq!(r.done, 1);
        assert_eq!(r.queued.len(), 1);
        assert_eq!(r.queued[0].url, "http://example.test/a");
        assert_eq!(r.queued[0].attempts, 1);
        let report = s.url_report()?;
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].outlinks, 1);
        assert_eq!(
            s.counts()?,
            Counts {
                known: 2,
                fetched: 1,
                queued: 1,
                internal: 1,
                external: 0
            }
        );
        s.set_state(CrawlState::Finished, None)?;
        assert!(s.crawl_info()?.finished_at.is_some());
        drop(s);
        let _ = std::fs::remove_file(&path);
        Ok(())
    }
}
