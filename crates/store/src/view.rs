//! Reads for a user interface: which URLs a view shows and in what order, the rows on screen,
//! totals, and everything about one URL.
//!
//! A view is read in two steps. [`Store::view_ids`] gives the ids of all matching URLs, sorted;
//! that list is small even for a large crawl. [`Store::url_rows`] then reads only the rows that
//! are visible.

use crate::audit::{BROKEN_LINK, LINK_REPORT_COLUMNS, link_report_row};
use crate::search::{REPORTED_BY_ANY, REPORTED_NAMES, REPORTING_PAGE, SearchCounts};
use crate::{
    CrawlInfo, HREFLANGS, IMAGE_ALT, LinkReportRow, OG_DESCRIPTION, OG_IMAGE, OG_TITLE,
    STRUCTURED_FORMATS, STRUCTURED_PROBLEMS, STRUCTURED_TYPES, Store, UrlReportRow, url_report_row,
    url_report_sql,
};
use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, ToSql, params};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

/// A column of the URL table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UrlCol {
    Address,
    Status,
    StatusText,
    Outcome,
    OutcomeDetail,
    ContentType,
    Indexable,
    IndexReason,
    Title,
    TitleLength,
    TitlePx,
    Description,
    DescriptionLength,
    DescriptionPx,
    H1,
    H1Length,
    H2,
    H2Length,
    H3,
    H3Length,
    H4,
    H4Length,
    WordCount,
    Canonical,
    MetaRobots,
    XRobots,
    Inlinks,
    UniqueInlinks,
    Outlinks,
    UniqueOutlinks,
    ExternalOutlinks,
    Depth,
    Size,
    ResponseMs,
    RedirectTo,
    LastModified,
    Attempts,
    /// The searches that report the page.
    Searches,
    /// How many times the searches matched.
    Hits,
    /// The alt texts pages give an image.
    ImageAlt,
    OgTitle,
    OgDescription,
    OgImage,
    StructuredTypes,
    StructuredFormats,
    StructuredProblems,
    /// The language codes of a page's language versions.
    Hreflangs,
}

impl UrlCol {
    pub const ALL: [UrlCol; 47] = [
        UrlCol::Address,
        UrlCol::Status,
        UrlCol::StatusText,
        UrlCol::Outcome,
        UrlCol::OutcomeDetail,
        UrlCol::ContentType,
        UrlCol::Indexable,
        UrlCol::IndexReason,
        UrlCol::Title,
        UrlCol::TitleLength,
        UrlCol::TitlePx,
        UrlCol::Description,
        UrlCol::DescriptionLength,
        UrlCol::DescriptionPx,
        UrlCol::H1,
        UrlCol::H1Length,
        UrlCol::H2,
        UrlCol::H2Length,
        UrlCol::H3,
        UrlCol::H3Length,
        UrlCol::H4,
        UrlCol::H4Length,
        UrlCol::WordCount,
        UrlCol::ImageAlt,
        UrlCol::Canonical,
        UrlCol::MetaRobots,
        UrlCol::XRobots,
        UrlCol::Inlinks,
        UrlCol::UniqueInlinks,
        UrlCol::Outlinks,
        UrlCol::UniqueOutlinks,
        UrlCol::ExternalOutlinks,
        UrlCol::Depth,
        UrlCol::Size,
        UrlCol::ResponseMs,
        UrlCol::RedirectTo,
        UrlCol::LastModified,
        UrlCol::Attempts,
        UrlCol::Searches,
        UrlCol::Hits,
        UrlCol::OgTitle,
        UrlCol::OgDescription,
        UrlCol::OgImage,
        UrlCol::StructuredTypes,
        UrlCol::StructuredFormats,
        UrlCol::StructuredProblems,
        UrlCol::Hreflangs,
    ];

    /// Stable name for settings files.
    pub fn key(self) -> &'static str {
        match self {
            UrlCol::Address => "address",
            UrlCol::Status => "status_code",
            UrlCol::StatusText => "status",
            UrlCol::Outcome => "outcome",
            UrlCol::OutcomeDetail => "detail",
            UrlCol::ContentType => "content_type",
            UrlCol::Indexable => "indexable",
            UrlCol::IndexReason => "indexability_reason",
            UrlCol::Title => "title",
            UrlCol::TitleLength => "title_length",
            UrlCol::TitlePx => "title_px",
            UrlCol::Description => "description",
            UrlCol::DescriptionLength => "description_length",
            UrlCol::DescriptionPx => "description_px",
            UrlCol::H1 => "h1",
            UrlCol::H1Length => "h1_length",
            UrlCol::H2 => "h2",
            UrlCol::H2Length => "h2_length",
            UrlCol::H3 => "h3",
            UrlCol::H3Length => "h3_length",
            UrlCol::H4 => "h4",
            UrlCol::H4Length => "h4_length",
            UrlCol::WordCount => "word_count",
            UrlCol::Canonical => "canonical",
            UrlCol::MetaRobots => "meta_robots",
            UrlCol::XRobots => "x_robots_tag",
            UrlCol::Inlinks => "inlinks",
            UrlCol::UniqueInlinks => "unique_inlinks",
            UrlCol::Outlinks => "outlinks",
            UrlCol::UniqueOutlinks => "unique_outlinks",
            UrlCol::ExternalOutlinks => "external_outlinks",
            UrlCol::Depth => "depth",
            UrlCol::Size => "size_bytes",
            UrlCol::ResponseMs => "response_ms",
            UrlCol::RedirectTo => "redirect_to",
            UrlCol::LastModified => "last_modified",
            UrlCol::Attempts => "attempts",
            UrlCol::Searches => "searches",
            UrlCol::Hits => "times_found",
            UrlCol::ImageAlt => "image_alt",
            UrlCol::OgTitle => "og_title",
            UrlCol::OgDescription => "og_description",
            UrlCol::OgImage => "og_image",
            UrlCol::StructuredTypes => "structured_types",
            UrlCol::StructuredFormats => "structured_formats",
            UrlCol::StructuredProblems => "structured_problems",
            UrlCol::Hreflangs => "hreflang",
        }
    }

    pub fn from_key(key: &str) -> Option<UrlCol> {
        UrlCol::ALL.into_iter().find(|c| c.key() == key)
    }

    /// Numbers are shown right-aligned and make no sense to search in.
    pub fn is_number(self) -> bool {
        !matches!(self.sql(), Sql::Text(_))
    }

    fn sql(self) -> Sql {
        match self {
            UrlCol::Address => Sql::Text("u.url"),
            UrlCol::Status => Sql::Number("r.status"),
            UrlCol::StatusText => Sql::Text("r.reason"),
            UrlCol::Outcome => Sql::Text("r.outcome"),
            UrlCol::OutcomeDetail => Sql::Text("r.outcome_detail"),
            UrlCol::ContentType => Sql::Text("r.content_type"),
            UrlCol::Indexable => Sql::Number("i.indexable"),
            UrlCol::IndexReason => Sql::Text("i.reason"),
            UrlCol::Title => Sql::Text("p.title"),
            UrlCol::TitleLength => Sql::Number("length(p.title)"),
            UrlCol::TitlePx => Sql::Number("p.title_px"),
            UrlCol::Description => Sql::Text("p.description"),
            UrlCol::DescriptionLength => Sql::Number("length(p.description)"),
            UrlCol::DescriptionPx => Sql::Number("p.description_px"),
            UrlCol::H1 => Sql::Text("p.h1"),
            UrlCol::H1Length => Sql::Number("length(p.h1)"),
            UrlCol::H2 => Sql::Text("p.h2"),
            UrlCol::H2Length => Sql::Number("length(p.h2)"),
            UrlCol::H3 => Sql::Text("p.h3"),
            UrlCol::H3Length => Sql::Number("length(p.h3)"),
            UrlCol::H4 => Sql::Text("p.h4"),
            UrlCol::H4Length => Sql::Number("length(p.h4)"),
            UrlCol::WordCount => Sql::Number("p.word_count"),
            UrlCol::Canonical => Sql::Text("p.canonical"),
            UrlCol::MetaRobots => Sql::Text("p.meta_robots"),
            UrlCol::XRobots => Sql::Text("p.x_robots"),
            UrlCol::Inlinks => Sql::In("COUNT(*)"),
            UrlCol::UniqueInlinks => Sql::In("COUNT(DISTINCT source_id)"),
            UrlCol::Outlinks => Sql::Out("COUNT(*)"),
            UrlCol::UniqueOutlinks => Sql::Out("COUNT(DISTINCT target_id)"),
            UrlCol::ExternalOutlinks => Sql::OutExternal,
            UrlCol::Depth => Sql::Number("u.depth"),
            UrlCol::Size => Sql::Number("r.size"),
            UrlCol::ResponseMs => Sql::Number("r.response_ms"),
            UrlCol::RedirectTo => Sql::Text("r.redirect_to"),
            UrlCol::LastModified => Sql::Text("r.last_modified"),
            UrlCol::Attempts => Sql::Number("r.attempts"),
            UrlCol::Searches => Sql::Text(REPORTED_NAMES),
            UrlCol::Hits => Sql::Hits,
            UrlCol::ImageAlt => Sql::Text(IMAGE_ALT),
            UrlCol::OgTitle => Sql::Text(OG_TITLE),
            UrlCol::OgDescription => Sql::Text(OG_DESCRIPTION),
            UrlCol::OgImage => Sql::Text(OG_IMAGE),
            UrlCol::StructuredTypes => Sql::Text(STRUCTURED_TYPES),
            UrlCol::StructuredFormats => Sql::Text(STRUCTURED_FORMATS),
            UrlCol::StructuredProblems => Sql::Text(STRUCTURED_PROBLEMS),
            UrlCol::Hreflangs => Sql::Text(HREFLANGS),
        }
    }
}

/// Where a column's value comes from when sorting.
enum Sql {
    Text(&'static str),
    Number(&'static str),
    /// Counted over the links to, or from, each URL.
    In(&'static str),
    Out(&'static str),
    OutExternal,
    /// Matches of the search the view is filtered on, or of all searches.
    Hits,
}

/// How a request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    Ok,
    Redirect,
    ClientError,
    ServerError,
    NoResponse,
    Blocked,
}

impl Class {
    /// The kind of answer a response code is.
    pub fn of_code(code: u16) -> Class {
        match code {
            500.. => Class::ServerError,
            400.. => Class::ClientError,
            300.. => Class::Redirect,
            _ => Class::Ok,
        }
    }

    pub const ALL: [Class; 6] = [
        Class::Ok,
        Class::Redirect,
        Class::ClientError,
        Class::ServerError,
        Class::NoResponse,
        Class::Blocked,
    ];
    const SQL: &'static str = "CASE WHEN r.outcome = 'blocked_robots' THEN 5 WHEN r.outcome <> 'ok' THEN 4 \
         WHEN r.status >= 500 THEN 3 WHEN r.status >= 400 THEN 2 WHEN r.status >= 300 THEN 1 ELSE 0 END";
}

/// What a URL turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Content {
    /// An HTML page that was read for links and facts.
    Page,
    /// HTML that was not read, such as an external page or the body of an error.
    OtherHtml,
    Image,
    Css,
    Script,
    Pdf,
    Other,
    Unknown,
}

impl Content {
    pub const ALL: [Content; 8] = [
        Content::Page,
        Content::OtherHtml,
        Content::Image,
        Content::Css,
        Content::Script,
        Content::Pdf,
        Content::Other,
        Content::Unknown,
    ];
    const SQL: &'static str = "CASE WHEN p.url_id IS NOT NULL THEN 0 \
         WHEN r.content_type LIKE 'text/html%' OR r.content_type LIKE 'application/xhtml%' THEN 1 \
         WHEN r.content_type LIKE 'image/%' THEN 2 WHEN r.content_type LIKE 'text/css%' THEN 3 \
         WHEN r.content_type LIKE '%javascript%' THEN 4 WHEN r.content_type LIKE 'application/pdf%' THEN 5 \
         WHEN r.content_type IS NULL OR r.content_type = '' THEN 7 ELSE 6 END";
}

/// An address on the crawled website that was requested, for pictures of the site and sitemaps.
#[derive(Debug, Clone)]
pub struct MapNode {
    pub id: i64,
    pub url: String,
    /// The page's title, when it was read.
    pub title: Option<String>,
    pub depth: Option<u32>,
    pub class: Class,
    pub content: Content,
    /// `None` when the checks haven't run.
    pub indexable: Option<bool>,
    pub canonical: Option<String>,
    /// The Last-Modified header, as sent.
    pub last_modified: Option<String>,
}

/// The website's own addresses and the links between them.
#[derive(Debug, Clone, Default)]
pub struct SiteMap {
    pub nodes: Vec<MapNode>,
    /// Each link from one of the website's own addresses to another, once for each kind and place.
    pub edges: Vec<MapEdge>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapEdge {
    pub source: i64,
    pub target: i64,
    pub kind: String,
    pub position: Option<String>,
}

impl SiteMap {
    /// The pages that belong in a sitemap: they answered 200, were read as HTML, can be indexed
    /// (or the checks haven't said), and don't point to another address as the right one.
    pub fn sitemap_pages(&self) -> impl Iterator<Item = &MapNode> {
        self.nodes.iter().filter(|n| {
            n.class == Class::Ok
                && n.content == Content::Page
                && n.indexable != Some(false)
                && n.canonical
                    .as_deref()
                    .is_none_or(|c| c.trim_end_matches('/') == n.url.trim_end_matches('/'))
        })
    }
}

/// The crawled website itself, the other websites it links to, or both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Side {
    #[default]
    Both,
    Internal,
    External,
}

impl Side {
    pub fn has(self, internal: bool) -> bool {
        match self {
            Side::Both => true,
            Side::Internal => internal,
            Side::External => !internal,
        }
    }

    /// The number for this side, from that of all addresses and that of the website's own.
    pub fn pick(self, all: u64, internal: u64) -> u64 {
        match self {
            Side::Both => all,
            Side::Internal => internal,
            Side::External => all.saturating_sub(internal),
        }
    }

    /// Added to a condition on `urls u`.
    fn sql(self) -> &'static str {
        match self {
            Side::Both => "",
            Side::Internal => " AND u.is_internal = 1",
            Side::External => " AND u.is_internal = 0",
        }
    }
}

/// The URLs a view is about, before any filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Base {
    All,
    Internal,
    External,
    /// Pages that were read.
    Pages,
    Images,
    /// Pages that at least one search reports.
    Found,
    /// Addresses the website's sitemaps list, and the sitemaps themselves.
    Sitemap,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Filter {
    None,
    Class(Class),
    /// URLs that answered with this response code.
    Code(u16),
    /// URLs in a segment. The store doesn't know segments: it lists the base, and the caller
    /// keeps those in the segment.
    Segment(u32),
    Content(Content),
    Indexable(bool),
    /// URLs with this finding. The base is ignored: a check decides itself what it looks at.
    Check(String),
    /// Pages that this search reports, whatever the base.
    Search(u32),
    /// URLs with any of these findings, such as all checks of a level; `key` names the group.
    Checks {
        key: String,
        ids: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlQuery {
    pub base: Base,
    pub filter: Filter,
    /// Only addresses on this side, whatever the base and filter.
    pub side: Side,
    /// Only pages whose first heading of this level (1–4) has text, when there is no filter.
    pub headed: Option<u8>,
    pub sort: UrlCol,
    pub descending: bool,
}

/// One row of the URL table.
#[derive(Debug, Clone)]
pub struct UrlRow {
    pub id: i64,
    pub row: UrlReportRow,
    /// First detail of the finding the view is filtered on, or the first match of the search, and
    /// how many there are.
    pub finding: Option<(Option<String>, u64)>,
    /// The searches that report the page.
    pub found: Vec<Found>,
    /// Matches of the search the view is filtered on, or of all searches that report the page.
    pub hits: u64,
}

/// A search that reports a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Which of the crawl's searches it is.
    pub search: usize,
    pub name: String,
    pub missing: bool,
    pub hits: u64,
}

/// URLs that answered with one response code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeCount {
    pub internal: bool,
    pub code: u16,
    /// The words that came with the code, as the website sent them.
    pub reason: Option<String>,
    pub urls: u64,
}

/// One group of requested URLs; all totals are sums over these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    pub internal: bool,
    pub depth: u32,
    pub class: Class,
    pub content: Content,
    pub urls: u64,
    pub total_ms: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Overview {
    pub tallies: Vec<Tally>,
    /// URLs per response code, for those that answered.
    pub codes: Vec<CodeCount>,
    /// Known URLs, requested or not.
    pub known: u64,
    /// Pages that search engines can and can't index, according to the latest checks.
    pub indexable: u64,
    pub not_indexable: u64,
    pub searches: Vec<SearchCounts>,
    /// Pages that at least one search reports.
    pub found: u64,
    /// Pages with a first H1, H2, H3 and H4 that has text.
    pub headed: [u64; 4],
    /// Crawled addresses that a sitemap lists, and the sitemaps.
    pub in_sitemap: u64,
    /// Those of them on the crawled website.
    pub in_sitemap_internal: u64,
}

/// An address with a number that ranks it: milliseconds, or pages that link to it.
#[derive(Debug, Clone, PartialEq)]
pub struct Ranked {
    pub url_id: i64,
    pub url: String,
    pub n: u64,
    pub class: Class,
    pub status: Option<u16>,
}

/// See [`Store::highlights`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Highlights {
    pub slowest: Vec<Ranked>,
    pub broken: Vec<Ranked>,
}

impl Overview {
    pub fn count(&self, keep: impl Fn(&Tally) -> bool) -> u64 {
        self.tallies
            .iter()
            .filter(|t| keep(t))
            .map(|t| t.urls)
            .sum()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkSide {
    /// Links that lead to the URL.
    To,
    /// Links on the page.
    From,
    /// Images on the page.
    Images,
}

impl LinkSide {
    fn sql(self) -> &'static str {
        match self {
            LinkSide::To => "l.target_id = ?1",
            LinkSide::From => "l.source_id = ?1 AND l.kind <> 'image'",
            LinkSide::Images => "l.source_id = ?1 AND l.kind = 'image'",
        }
    }
}

/// Columns to search in, and the test a text must pass.
pub type Search<'a> = (&'a [UrlCol], &'a dyn Fn(&str) -> bool);

fn headed_sql(level: u8) -> &'static str {
    match level {
        1 => " AND p.h1 <> ''",
        2 => " AND p.h2 <> ''",
        3 => " AND p.h3 <> ''",
        _ => " AND p.h4 <> ''",
    }
}

const IN_SITEMAP: &str =
    "(u.url IN (SELECT url FROM sitemap_urls) OR u.id IN (SELECT url_id FROM sitemaps))";

fn base_sql(base: Base) -> &'static str {
    match base {
        Base::All => "1",
        Base::Internal => "u.is_internal = 1",
        Base::External => "u.is_internal = 0",
        Base::Pages => "p.url_id IS NOT NULL",
        Base::Images => "r.content_type LIKE 'image/%'",
        Base::Found => REPORTED_BY_ANY,
        Base::Sitemap => IN_SITEMAP,
    }
}

impl Store {
    /// Read a crawl's description without changing the file, even if it is from an older version.
    pub fn peek(path: &Path) -> Result<(CrawlInfo, u64, u64)> {
        if !path.is_file() {
            bail!("crawl database not found: {}", path.display());
        }
        let store = Store::open_raw(path)?;
        let count = |sql: &str| -> Result<u64> {
            Ok(store.conn.query_row(sql, [], |r| r.get::<_, i64>(0))? as u64)
        };
        Ok((
            store.crawl_info()?,
            count("SELECT COUNT(*) FROM responses")?,
            count("SELECT COUNT(*) FROM frontier WHERE state <> 'done'")?,
        ))
    }

    /// How many URLs have any of these findings: all of them, and those on the website.
    pub fn urls_with_any(&self, ids: &[&str]) -> Result<(u64, u64)> {
        if ids.is_empty() {
            return Ok((0, 0));
        }
        let marks: Vec<String> = (1..=ids.len()).map(|i| format!("?{i}")).collect();
        let sql = format!(
            "SELECT COUNT(*), COALESCE(SUM(u.is_internal), 0) FROM urls u
             WHERE u.id IN (SELECT url_id FROM findings WHERE check_id IN ({}))",
            marks.join(", ")
        );
        Ok(self
            .conn
            .query_row(&sql, rusqlite::params_from_iter(ids.iter()), |r| {
                Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64))
            })?)
    }

    /// Ids of the URLs in a view, in order. With `search`, only those where one of the columns
    /// has a text that matches.
    pub fn view_ids(&self, q: &UrlQuery, search: Option<Search>) -> Result<Vec<i64>> {
        let mut args: Vec<Box<dyn ToSql>> = Vec::new();
        let mut condition = base_sql(q.base).to_string();
        match &q.filter {
            Filter::None | Filter::Segment(_) => {}
            Filter::Class(c) => condition += &format!(" AND {} = {}", Class::SQL, *c as u8),
            Filter::Code(code) => {
                condition += &format!(" AND r.outcome = 'ok' AND r.status = {code}")
            }
            Filter::Content(c) => condition += &format!(" AND {} = {}", Content::SQL, *c as u8),
            Filter::Indexable(yes) => {
                condition += &format!(" AND i.indexable = {}", u8::from(*yes))
            }
            Filter::Check(id) => {
                condition = "u.id IN (SELECT url_id FROM findings WHERE check_id = ?1)".into();
                args.push(Box::new(id.clone()));
            }
            Filter::Checks { ids, .. } => {
                let marks: Vec<String> = (1..=ids.len()).map(|i| format!("?{i}")).collect();
                condition = format!(
                    "u.id IN (SELECT url_id FROM findings WHERE check_id IN ({}))",
                    if marks.is_empty() {
                        "NULL".into()
                    } else {
                        marks.join(", ")
                    }
                );
                for id in ids {
                    args.push(Box::new(id.clone()));
                }
            }
            Filter::Search(n) => {
                condition = "p.url_id IS NOT NULL AND \
                    CASE (SELECT missing FROM searches WHERE ord = ?1) \
                    WHEN 0 THEN EXISTS (SELECT 1 FROM search_hits WHERE search = ?1 AND url_id = u.id) \
                    WHEN 1 THEN p.searched = 1 AND NOT EXISTS \
                        (SELECT 1 FROM search_hits WHERE search = ?1 AND url_id = u.id) \
                    ELSE 0 END"
                    .into();
                args.push(Box::new(*n));
            }
        }
        if let (Filter::None, Some(level)) = (&q.filter, q.headed) {
            condition += headed_sql(level);
        }
        if q.side != Side::Both {
            condition = format!("({condition}){}", q.side.sql());
        }
        let mut join = String::new();
        let order = match q.sort.sql() {
            Sql::Text(e) => format!("{e} COLLATE NOCASE"),
            Sql::Number(e) => e.to_string(),
            Sql::In(count) => {
                join = format!(
                    "LEFT JOIN (SELECT target_id AS id, {count} AS n FROM links WHERE kind = 'hyperlink' GROUP BY target_id) l ON l.id = u.id"
                );
                "COALESCE(l.n, 0)".into()
            }
            Sql::Out(count) => {
                join = format!(
                    "LEFT JOIN (SELECT source_id AS id, {count} AS n FROM links WHERE kind = 'hyperlink' GROUP BY source_id) l ON l.id = u.id"
                );
                "COALESCE(l.n, 0)".into()
            }
            Sql::Hits => {
                let only = match &q.filter {
                    Filter::Search(_) => "search = ?1",
                    _ => "search IN (SELECT ord FROM searches WHERE missing = 0)",
                };
                join = format!(
                    "LEFT JOIN (SELECT url_id AS id, SUM(hits) AS n FROM search_hits WHERE {only} GROUP BY url_id) l ON l.id = u.id"
                );
                "COALESCE(l.n, 0)".into()
            }
            Sql::OutExternal => {
                join = "LEFT JOIN (SELECT source_id AS id, COUNT(*) AS n FROM links JOIN urls t ON t.id = target_id \
                        WHERE kind = 'hyperlink' AND t.is_internal = 0 GROUP BY source_id) l ON l.id = u.id"
                    .into();
                "COALESCE(l.n, 0)".into()
            }
        };
        let texts: Vec<&str> = search
            .iter()
            .flat_map(|(cols, _)| cols.iter())
            .filter_map(|c| match c.sql() {
                Sql::Text(e) => Some(e),
                _ => None,
            })
            .collect();
        let mut select = "u.id".to_string();
        for e in &texts {
            select += ", ";
            select += e;
        }
        let direction = if q.descending { "DESC" } else { "ASC" };
        // Empty cells go last in both directions.
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {select} FROM urls u JOIN responses r ON r.url_id = u.id
             LEFT JOIN pages p ON p.url_id = u.id LEFT JOIN indexability i ON i.url_id = u.id {join}
             WHERE {condition} ORDER BY ({order}) IS NULL, {order} {direction}, u.id"
        ))?;
        let mut rows = stmt.query(rusqlite::params_from_iter(args.iter()))?;
        let mut ids = Vec::new();
        while let Some(row) = rows.next()? {
            let keep = match &search {
                None => true,
                Some((_, matches)) => {
                    let mut hit = false;
                    for i in 0..texts.len() {
                        if let Some(text) = row.get_ref(i + 1)?.as_str_or_null()? {
                            hit = hit || matches(text);
                        }
                    }
                    hit
                }
            };
            if keep {
                ids.push(row.get(0)?);
            }
        }
        Ok(ids)
    }

    /// The table rows of these URLs, in the same order. Unknown ids are left out.
    /// `about` is the filter of the view: rows come with what its check or search found.
    pub fn url_rows(&self, ids: &[i64], about: &Filter) -> Result<Vec<UrlRow>> {
        let mut stmt = self
            .conn
            .prepare_cached(&url_report_sql("WHERE u.id = ?1"))?;
        let mut finding = self.conn.prepare_cached(
            "SELECT detail, (SELECT COUNT(*) FROM findings WHERE check_id = ?1 AND url_id = ?2)
             FROM findings WHERE check_id = ?1 AND url_id = ?2 ORDER BY rowid LIMIT 1",
        )?;
        let mut matched = self.conn.prepare_cached(
            "SELECT m.before || m.text || m.after, h.hits
             FROM search_hits h LEFT JOIN search_matches m ON m.url_id = h.url_id AND m.search = h.search AND m.ord = 0
             WHERE h.search = ?1 AND h.url_id = ?2",
        )?;
        let mut out = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(row) = stmt.query_row([id], url_report_row).optional()? else {
                continue;
            };
            let finding = match about {
                Filter::Check(c) => finding
                    .query_row(params![c, id], |r| {
                        Ok((r.get(0)?, r.get::<_, i64>(1)? as u64))
                    })
                    .optional()?,
                Filter::Search(n) => matched
                    .query_row(params![n, id], |r| {
                        Ok((r.get(0)?, r.get::<_, i64>(1)? as u64))
                    })
                    .optional()?,
                _ => None,
            };
            let found = self.reporting(id)?;
            let hits = match about {
                Filter::Search(_) => finding.as_ref().map_or(0, |f: &(_, u64)| f.1),
                _ => found.iter().map(|f| f.hits).sum(),
            };
            out.push(UrlRow {
                id,
                row,
                finding,
                found,
                hits,
            });
        }
        Ok(out)
    }

    pub fn overview(&self) -> Result<Overview> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT u.is_internal, u.depth, {}, {}, COUNT(*), COALESCE(SUM(r.response_ms), 0)
             FROM urls u JOIN responses r ON r.url_id = u.id LEFT JOIN pages p ON p.url_id = u.id
             GROUP BY 1, 2, 3, 4 ORDER BY 1, 2, 3, 4",
            Class::SQL,
            Content::SQL
        ))?;
        let tallies = stmt
            .query_map([], |r| {
                Ok(Tally {
                    internal: r.get(0)?,
                    depth: r.get(1)?,
                    class: Class::ALL[r.get::<_, u8>(2)? as usize],
                    content: Content::ALL[r.get::<_, u8>(3)? as usize],
                    urls: r.get::<_, i64>(4)? as u64,
                    total_ms: r.get::<_, i64>(5)? as u64,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let codes = self
            .conn
            .prepare(
                "SELECT u.is_internal, r.status, MAX(r.reason), COUNT(*)
                 FROM urls u JOIN responses r ON r.url_id = u.id
                 WHERE r.outcome = 'ok' AND r.status IS NOT NULL
                 GROUP BY 1, 2 ORDER BY 2, 1",
            )?
            .query_map([], |r| {
                Ok(CodeCount {
                    internal: r.get(0)?,
                    code: r.get(1)?,
                    reason: r.get(2)?,
                    urls: r.get::<_, i64>(3)? as u64,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let (indexable, not_indexable) = self.conn.query_row(
            "SELECT COALESCE(SUM(i.indexable = 1), 0), COALESCE(SUM(i.indexable = 0), 0)
             FROM indexability i JOIN pages p ON p.url_id = i.url_id",
            [],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)),
        )?;
        let known: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM urls", [], |r| r.get(0))?;
        let (searches, found) = self.search_counts()?;
        let mut headed = [0u64; 4];
        self.conn.query_row(
            "SELECT COALESCE(SUM(h1 <> ''), 0), COALESCE(SUM(h2 <> ''), 0),
                    COALESCE(SUM(h3 <> ''), 0), COALESCE(SUM(h4 <> ''), 0) FROM pages",
            [],
            |r| {
                for (i, n) in headed.iter_mut().enumerate() {
                    *n = r.get::<_, i64>(i)? as u64;
                }
                Ok(())
            },
        )?;
        let (in_sitemap, in_sitemap_internal) = self.conn.query_row(
            &format!(
                "SELECT COUNT(*), COALESCE(SUM(u.is_internal = 1), 0)
                 FROM urls u JOIN responses r ON r.url_id = u.id WHERE {IN_SITEMAP}"
            ),
            [],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)),
        )?;
        Ok(Overview {
            in_sitemap,
            in_sitemap_internal,
            searches,
            found,
            headed,
            tallies,
            codes,
            known: known as u64,
            indexable,
            not_indexable,
        })
    }

    /// The addresses the summary points out: the slowest pages of the website, and the broken
    /// addresses that most pages link to, `limit` of each, on one side or both.
    pub fn highlights(&self, limit: usize, side: Side) -> Result<Highlights> {
        let only = side.sql();
        let slowest = self
            .conn
            .prepare(&format!(
                "SELECT u.id, u.url, r.response_ms, {} FROM urls u
                 JOIN responses r ON r.url_id = u.id JOIN pages p ON p.url_id = u.id
                 WHERE r.outcome = 'ok' AND r.response_ms IS NOT NULL {only}
                 ORDER BY r.response_ms DESC, u.id LIMIT ?1",
                Class::SQL
            ))?
            .query_map([limit as i64], |r| {
                Ok(Ranked {
                    url_id: r.get(0)?,
                    url: r.get(1)?,
                    n: r.get::<_, i64>(2)? as u64,
                    class: Class::ALL[r.get::<_, u8>(3)? as usize],
                    status: None,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let broken = self
            .conn
            .prepare(&format!(
                "SELECT u.id, u.url, COUNT(DISTINCT l.source_id), {}, r.status FROM urls u
                 JOIN responses r ON r.url_id = u.id JOIN links l ON l.target_id = u.id
                 WHERE ({0}) IN (2, 3, 4) AND l.source_id <> u.id
                   AND l.kind NOT IN ('redirect', 'http_refresh', 'meta_refresh', 'js_redirect') {only}
                 GROUP BY u.id ORDER BY 3 DESC, u.id LIMIT ?1",
                Class::SQL
            ))?
            .query_map([limit as i64], |r| {
                Ok(Ranked {
                    url_id: r.get(0)?,
                    url: r.get(1)?,
                    n: r.get::<_, i64>(2)? as u64,
                    class: Class::ALL[r.get::<_, u8>(3)? as usize],
                    status: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Highlights { slowest, broken })
    }

    /// The first `limit` links to or from a URL, and how many there are in all.
    pub fn links_of(
        &self,
        url_id: i64,
        side: LinkSide,
        limit: usize,
    ) -> Result<(Vec<LinkReportRow>, u64)> {
        let condition = side.sql();
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {LINK_REPORT_COLUMNS} WHERE {condition} ORDER BY l.rowid LIMIT ?2"
        ))?;
        let rows = stmt
            .query_map(params![url_id, limit as i64], link_report_row)?
            .collect::<rusqlite::Result<_>>()?;
        let total: i64 = self.conn.query_row(
            &format!("SELECT COUNT(*) FROM links l WHERE {condition}"),
            [url_id],
            |r| r.get(0),
        )?;
        Ok((rows, total as u64))
    }

    /// How many links to or from a URL there are of each kind and place on the page.
    pub fn link_kinds_of(
        &self,
        url_id: i64,
        side: LinkSide,
    ) -> Result<Vec<(String, Option<String>, u64)>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT l.kind, l.position, COUNT(*) FROM links l WHERE {} GROUP BY 1, 2",
            side.sql()
        ))?;
        let rows = stmt.query_map([url_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u64))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Visit every link to or from each of these URLs, in their order; optionally only links whose
    /// target failed.
    pub fn for_each_link_of(
        &self,
        ids: &[i64],
        side: LinkSide,
        broken_only: bool,
        mut f: impl FnMut(LinkReportRow) -> Result<()>,
    ) -> Result<()> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {LINK_REPORT_COLUMNS} WHERE {} AND (?2 = 0 OR {BROKEN_LINK}) ORDER BY l.rowid",
            side.sql()
        ))?;
        for id in ids {
            for row in stmt.query_map(params![id, broken_only], link_report_row)? {
                f(row?)?;
            }
        }
        Ok(())
    }

    /// Every finding for one URL as `(check id, detail)`.
    pub fn findings_of(&self, url_id: i64) -> Result<Vec<(String, Option<String>)>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT f.check_id, f.detail FROM findings f JOIN checks c ON c.check_id = f.check_id
             WHERE f.url_id = ?1
             ORDER BY CASE c.priority WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END, c.ord, f.rowid",
        )?;
        let rows = stmt.query_map([url_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn url_id(&self, url: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row("SELECT id FROM urls WHERE url = ?1", [url], |r| r.get(0))
            .optional()?)
    }

    pub fn address(&self, url_id: i64) -> Result<String> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT url FROM urls WHERE id = ?1")?;
        Ok(stmt.query_row([url_id], |r| r.get(0))?)
    }

    /// The searches that report a page.
    pub fn reported_by(&self, url: &str) -> Result<Vec<Found>> {
        match self.url_id(url)? {
            Some(id) => self.reporting(id),
            None => Ok(Vec::new()),
        }
    }

    fn reporting(&self, url_id: i64) -> Result<Vec<Found>> {
        let mut stmt = self.conn.prepare_cached(REPORTING_PAGE)?;
        let rows = stmt.query_map([url_id], |r| {
            Ok(Found {
                name: r.get(0)?,
                missing: r.get(1)?,
                hits: r.get::<_, i64>(2)? as u64,
                search: r.get::<_, i64>(3)? as usize,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The page's HTML, if the crawl was set to save it.
    pub fn source_of(&self, url_id: i64) -> Result<Option<String>> {
        let packed: Option<Vec<u8>> = self
            .conn
            .query_row(
                "SELECT html FROM page_source WHERE url_id = ?1",
                [url_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(packed) = packed else {
            return Ok(None);
        };
        Ok(Some(unpack(&packed)?))
    }

    /// The crawled website's own addresses that were requested, and the links between them.
    pub fn site_map(&self) -> Result<SiteMap> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT u.id, u.url, u.depth, {}, {}, i.indexable, p.canonical, r.last_modified, p.title
             FROM urls u JOIN responses r ON r.url_id = u.id
             LEFT JOIN pages p ON p.url_id = u.id
             LEFT JOIN indexability i ON i.url_id = u.id
             WHERE u.is_internal = 1 ORDER BY u.id",
            Class::SQL,
            Content::SQL
        ))?;
        let nodes = stmt
            .query_map([], |r| {
                Ok(MapNode {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    depth: r.get(2)?,
                    class: Class::ALL[r.get::<_, u8>(3)? as usize],
                    content: Content::ALL[r.get::<_, u8>(4)? as usize],
                    indexable: r.get(5)?,
                    canonical: r.get(6)?,
                    last_modified: r.get(7)?,
                    title: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT l.source_id, l.target_id, l.kind, l.position FROM links l
             JOIN urls t ON t.id = l.target_id JOIN responses r ON r.url_id = l.target_id
             WHERE t.is_internal = 1 AND l.source_id <> l.target_id",
        )?;
        let edges = stmt
            .query_map([], |r| {
                Ok(MapEdge {
                    source: r.get(0)?,
                    target: r.get(1)?,
                    kind: r.get(2)?,
                    position: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(SiteMap { nodes, edges })
    }

    /// Every requested URL with its id and whether it is internal.
    pub fn requested_urls(&self) -> Result<Vec<(i64, String, bool)>> {
        let mut stmt = self.conn.prepare(
            "SELECT u.id, u.url, u.is_internal FROM urls u JOIN responses r ON r.url_id = u.id",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Number of findings per check. Checks without findings are left out.
    pub fn finding_counts(&self) -> Result<BTreeMap<String, u64>> {
        Ok(self
            .check_summary()?
            .into_iter()
            .filter(|c| c.urls > 0)
            .map(|c| (c.check_id, c.urls))
            .collect())
    }
}

pub(crate) fn unpack(packed: &[u8]) -> Result<String> {
    let mut html = String::new();
    flate2::read::DeflateDecoder::new(packed).read_to_string(&mut html)?;
    Ok(html)
}

pub(crate) fn pack(html: &str) -> Result<Vec<u8>> {
    let mut w = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    w.write_all(html.as_bytes())?;
    Ok(w.finish()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CrawlState, LinkRow, MatchRow, PageHits, PageRow, ResponseRow, SearchRow, WriteOp,
        now_rfc3339,
    };

    fn new_url(id: i64, url: &str, internal: bool, depth: u32) -> WriteOp {
        WriteOp::NewUrl {
            id,
            url: url.into(),
            is_internal: internal,
            crawlable: internal,
            depth,
            found_via: if id == 1 { "start" } else { "hyperlink" }.into(),
            found_from: None,
            enqueue: true,
        }
    }

    fn response(url_id: i64, outcome: &str, status: Option<u16>, kind: &str) -> WriteOp {
        WriteOp::Response(ResponseRow {
            url_id,
            outcome: outcome.into(),
            status,
            content_type: Some(kind.into()),
            response_ms: Some(10),
            attempts: 1,
            ..Default::default()
        })
    }

    fn link(source_id: i64, target_id: i64, kind: &str) -> WriteOp {
        WriteOp::Link(LinkRow {
            source_id,
            target_id,
            kind: kind.into(),
            follow: true,
            ..Default::default()
        })
    }

    fn sample(name: &str) -> (Store, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!(
            "spidercraft-view-{name}-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let info = CrawlInfo {
            uuid: "v".into(),
            mode: "spider".into(),
            start: "http://a.test/".into(),
            started_at: now_rfc3339(),
            finished_at: None,
            state: CrawlState::Finished,
            stop_reason: None,
            config_json: "{}".into(),
            app_version: "0".into(),
        };
        let mut s = Store::create(&path, &info).unwrap();
        let page = |url_id, title: Option<&str>| {
            WriteOp::Page(PageRow {
                url_id,
                title: title.map(str::to_string),
                ..Default::default()
            })
        };
        s.apply(&[
            new_url(1, "http://a.test/", true, 0),
            new_url(2, "http://a.test/b", true, 1),
            new_url(3, "http://a.test/i.png", true, 1),
            new_url(4, "http://other.test/", false, 1),
            new_url(5, "http://a.test/never-requested", true, 2),
            response(1, "ok", Some(200), "text/html"),
            response(2, "ok", Some(200), "text/html"),
            response(3, "ok", Some(200), "image/png"),
            response(4, "timeout", None, ""),
            page(1, Some("Zebra")),
            page(2, Some("äpple")),
            link(1, 2, "hyperlink"),
            link(1, 2, "hyperlink"),
            link(2, 1, "hyperlink"),
            link(1, 4, "hyperlink"),
            link(1, 3, "image"),
            WriteOp::Source {
                url_id: 1,
                html: "<p>Räksmörgås</p>".into(),
            },
        ])
        .unwrap();
        (s, path)
    }

    fn q(base: Base, filter: Filter, sort: UrlCol, descending: bool) -> UrlQuery {
        UrlQuery {
            base,
            filter,
            side: Side::Both,
            headed: None,
            sort,
            descending,
        }
    }

    #[test]
    fn older_crawls_get_their_h3_and_h4_without_losing_stored_ones() {
        let (s, path) = sample("headings");
        let w = crate::AuditWriter::begin(&path).unwrap();
        w.headings(1, Some("First"), None).unwrap();
        w.headings(1, Some("Second"), Some("Deep")).unwrap();
        w.commit("[]", "0").unwrap();
        let got: (Option<String>, Option<String>) = s
            .conn
            .query_row("SELECT h3, h4 FROM pages WHERE url_id = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(got, (Some("First".into()), Some("Deep".into())));
        drop(s);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn views_filter_sort_and_search() {
        let (s, path) = sample("ids");
        let ids = |query: &UrlQuery| s.view_ids(query, None).unwrap();
        assert_eq!(
            ids(&q(Base::All, Filter::None, UrlCol::Address, false)),
            [1, 2, 3, 4]
        );
        assert_eq!(
            ids(&q(Base::External, Filter::None, UrlCol::Address, false)),
            [4]
        );
        assert_eq!(
            ids(&q(
                Base::All,
                Filter::Content(Content::Image),
                UrlCol::Address,
                false
            )),
            [3]
        );
        assert_eq!(
            ids(&q(
                Base::All,
                Filter::Class(Class::NoResponse),
                UrlCol::Address,
                false
            )),
            [4]
        );
        // Most links first; rows without a title last in both directions.
        assert_eq!(
            ids(&q(Base::Internal, Filter::None, UrlCol::Inlinks, true))[0],
            2
        );
        for descending in [false, true] {
            let sorted = ids(&q(Base::Internal, Filter::None, UrlCol::Title, descending));
            assert_eq!(sorted[2], 3);
        }
        let all = q(Base::All, Filter::None, UrlCol::Address, false);
        let found = s
            .view_ids(
                &all,
                Some((&[UrlCol::Title, UrlCol::Address], &|t: &str| {
                    t.to_lowercase().contains("äpp")
                })),
            )
            .unwrap();
        assert_eq!(found, [2]);
        // Every column can be sorted on.
        for c in UrlCol::ALL {
            assert_eq!(ids(&q(Base::All, Filter::None, c, true)).len(), 4, "{c:?}");
            assert_eq!(UrlCol::from_key(c.key()), Some(c));
        }
        drop(s);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn searches_filter_count_and_can_be_replaced() {
        let (mut s, path) = sample("search");
        let search = |name: &str, missing| SearchRow {
            name: name.into(),
            missing,
            rule_json: "{}".into(),
        };
        let page = |url_id, searched| {
            WriteOp::Page(PageRow {
                url_id,
                searched,
                ..Default::default()
            })
        };
        let found = |url_id, search, hits| WriteOp::Found {
            url_id,
            hits: vec![PageHits {
                search,
                hits,
                kept: vec![MatchRow {
                    before: "a ".into(),
                    text: "word".into(),
                    after: " b".into(),
                }],
            }],
        };
        s.set_searches(&[search("word", false), search("tag", true)])
            .unwrap();
        // Page 5 was only read in part, so nobody can say that it lacks the tag.
        s.apply(&[
            response(5, "ok", Some(200), "text/html"),
            page(1, true),
            page(2, true),
            page(5, false),
            found(1, 0, 2),
            found(2, 1, 1),
            found(5, 0, 7),
        ])
        .unwrap();
        let ids = |s: &Store, base, filter| {
            s.view_ids(&q(base, filter, UrlCol::Hits, true), None)
                .unwrap()
        };
        assert_eq!(ids(&s, Base::All, Filter::Search(0)), [5, 1]);
        assert_eq!(ids(&s, Base::All, Filter::Search(1)), [1]);
        assert_eq!(ids(&s, Base::All, Filter::Search(9)), [0i64; 0]);
        assert_eq!(ids(&s, Base::Found, Filter::None), [5, 1]);
        let o = s.overview().unwrap();
        assert_eq!(o.found, 2);
        let totals: Vec<_> = o.searches.iter().map(|c| (c.pages, c.hits)).collect();
        assert_eq!(totals, [(2, 9), (1, 1)]);

        let row = &s.url_rows(&[1], &Filter::Search(0)).unwrap()[0];
        assert_eq!(row.finding, Some((Some("a word b".into()), 2)));
        assert_eq!(row.hits, 2);
        let (on_page, whole) = s.searches_on(1).unwrap();
        assert!(whole && on_page.len() == 2);
        assert_eq!(on_page[0].1.as_ref().unwrap().hits, 2);
        assert_eq!(on_page[1].1, None);
        assert!(!s.searches_on(5).unwrap().1);
        assert!(s.searches_on(3).unwrap().0.is_empty(), "not a page");
        let names: Vec<_> = row.found.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["word", "tag"]);
        assert_eq!(s.found_on(2).unwrap()[0].kept[0].text, "word");

        // Only page 1 has a saved source; the others lose their results.
        assert_eq!(s.saved_pages().unwrap(), (3, 1));
        let done = s
            .search_saved(&[search("new", false)], "{\"x\":1}", |html| {
                assert!(html.contains("Räksmörgås"));
                Some((true, Vec::new()))
            })
            .unwrap();
        assert_eq!(done, 1);
        assert_eq!(ids(&s, Base::Found, Filter::None), [0i64; 0]);
        assert_eq!(s.crawl_info().unwrap().config_json, "{\"x\":1}");
        drop(s);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rows_totals_links_and_source() {
        let (s, path) = sample("rows");
        let rows = s.url_rows(&[3, 1, 99], &Filter::None).unwrap();
        assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [3, 1]);
        assert_eq!(rows[1].row.title.as_deref(), Some("Zebra"));
        assert_eq!((rows[1].row.inlinks, rows[1].row.outlinks), (1, 3));

        let o = s.overview().unwrap();
        assert_eq!((o.known, o.count(|_| true)), (5, 4));
        assert_eq!(o.count(|t| t.content == Content::Page && t.depth == 1), 1);
        assert_eq!(o.count(|t| t.class == Class::NoResponse && !t.internal), 1);

        let (to, total) = s.links_of(2, LinkSide::To, 1).unwrap();
        assert_eq!((to.len(), total), (1, 2));
        assert_eq!(s.links_of(1, LinkSide::From, 9).unwrap().1, 3);
        assert_eq!(s.links_of(1, LinkSide::Images, 9).unwrap().1, 1);
        let links = |ids: &[i64], side, broken| {
            let mut n = 0;
            s.for_each_link_of(ids, side, broken, |_| {
                n += 1;
                Ok(())
            })
            .unwrap();
            n
        };
        assert_eq!(links(&[2, 1], LinkSide::To, false), 3);
        assert_eq!(
            links(&[1], LinkSide::From, true),
            1,
            "the one that timed out"
        );

        assert_eq!(
            s.source_of(1).unwrap().as_deref(),
            Some("<p>Räksmörgås</p>")
        );
        assert_eq!(s.source_of(2).unwrap(), None);
        assert_eq!(Store::peek(&path).unwrap().1, 4);
        drop(s);
        let _ = std::fs::remove_file(&path);
    }
}
