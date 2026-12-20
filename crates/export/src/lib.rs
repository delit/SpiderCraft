//! Reports as tables, written to CSV or Excel through [`Book`].

mod book;
pub mod sitemap;

pub use book::{Book, Cell, InUse, Keys, Names, Style, neutralise, replace_file};

use anyhow::{Result, bail};
use book::code;
use spidercraft_rules::{Lang, text};
use spidercraft_store::{Leave, LinkReportRow, LinkSide, Store};
use std::collections::HashMap;

fn length(v: &Option<String>) -> Cell {
    v.as_ref().map(|s| s.chars().count() as u64).into()
}

fn need_audit(store: &Store) -> Result<()> {
    if store.audit_info()?.is_none() {
        bail!("the checks haven't been run on this crawl yet; run the analyse command first");
    }
    Ok(())
}

pub const URLS_HEADER: [&str; 35] = [
    "address",
    "internal",
    "depth",
    "outcome",
    "status_code",
    "status",
    "content_type",
    "size_bytes",
    "response_ms",
    "redirect_to",
    "title",
    "inlinks",
    "outlinks",
    "attempts",
    "detail",
    "indexable",
    "indexability_reason",
    "title_length",
    "title_px",
    "description",
    "description_length",
    "description_px",
    "h1",
    "h1_length",
    "h2",
    "canonical",
    "meta_robots",
    "x_robots_tag",
    "word_count",
    "unique_inlinks",
    "unique_outlinks",
    "external_outlinks",
    "last_modified",
    "searches",
    "times_found",
];

/// Every URL with a stored result. Returns the number of rows written, like all reports here.
pub fn write_urls(store: &Store, mut book: Book) -> Result<u64> {
    book.columns(&URLS_HEADER)?;
    let (names, _) = store.search_counts()?;
    for r in store.url_report()? {
        let (searches, hits) = if names.is_empty() {
            (Cell::Empty, Cell::Empty)
        } else {
            let found = store.reported_by(&r.url)?;
            let listed: Vec<_> = found.iter().map(|f| f.name.as_str()).collect();
            let hits: u64 = found.iter().map(|f| f.hits).sum();
            (listed.join(", ").into(), hits.into())
        };
        book.row(vec![
            r.url.into(),
            r.is_internal.into(),
            r.depth.into(),
            code(r.outcome),
            r.status.into(),
            r.reason.into(),
            r.content_type.into(),
            r.size.into(),
            r.response_ms.into(),
            r.redirect_to.into(),
            r.title.clone().into(),
            r.inlinks.into(),
            r.outlinks.into(),
            r.attempts.into(),
            r.outcome_detail.into(),
            r.indexable.into(),
            r.index_reason.map_or(Cell::Empty, code),
            length(&r.title),
            r.title_px.into(),
            r.description.clone().into(),
            length(&r.description),
            r.description_px.into(),
            r.h1.clone().into(),
            length(&r.h1),
            r.h2.into(),
            r.canonical.into(),
            r.meta_robots.into(),
            r.x_robots.into(),
            r.word_count.into(),
            r.unique_inlinks.into(),
            r.unique_outlinks.into(),
            r.external_outlinks.into(),
            r.last_modified.into(),
            searches,
            hits,
        ])?;
    }
    book.finish()
}

/// A table about a whole crawl.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    /// Every URL with its response and page data.
    Urls,
    /// One row per finding, most important first.
    Issues,
    /// One row per check, with counts and explanations.
    Summary,
    BrokenLinks,
    RedirectChains,
    Links,
    /// Every match of the crawl's searches.
    Words,
    /// One row per page and one column per search.
    WordCounts,
}

impl Report {
    pub const ALL: [Report; 8] = [
        Report::Urls,
        Report::Issues,
        Report::Summary,
        Report::BrokenLinks,
        Report::RedirectChains,
        Report::Links,
        Report::Words,
        Report::WordCounts,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Report::Urls => "urls",
            Report::Issues => "issues",
            Report::Summary => "summary",
            Report::BrokenLinks => "broken-links",
            Report::RedirectChains => "redirect-chains",
            Report::Links => "links",
            Report::Words => "words",
            Report::WordCounts => "word-counts",
        }
    }

    /// `check` limits the findings to one check; other reports have no use for it.
    pub fn write(self, store: &Store, book: Book, lang: Lang, check: Option<&str>) -> Result<u64> {
        match self {
            Report::Urls => write_urls(store, book),
            Report::Issues => {
                let which = check.map_or(Findings::All, Findings::Check);
                write_findings(store, book, lang, which)
            }
            Report::Summary => write_summary(store, book, lang),
            Report::BrokenLinks => write_links(store, book, Links::Broken),
            Report::RedirectChains => write_redirect_chains(store, book),
            Report::Links => write_links(store, book, Links::All),
            Report::Words => write_matches(store, book, None),
            Report::WordCounts => write_match_counts(store, book),
        }
    }
}

/// Which findings to write.
#[derive(Debug, Clone, Copy)]
pub enum Findings<'a> {
    All,
    Check(&'a str),
    /// On these URLs.
    On(&'a [i64]),
}

/// One row per finding; most important first, or URL by URL.
pub fn write_findings(store: &Store, mut book: Book, lang: Lang, which: Findings) -> Result<u64> {
    need_audit(store)?;
    book.columns(&[
        "check",
        "name",
        "type",
        "priority",
        "address",
        "detail",
        "how_to_fix",
    ])?;
    let mut row = |check: String, kind: &str, priority: &str, url: String, detail| {
        let explained = text(&check, lang);
        book.row(vec![
            check.into(),
            explained.map(|e| e.name.clone()).into(),
            code(kind),
            code(priority),
            url.into(),
            Cell::from(detail as Option<String>),
            explained.map(|e| e.fix.clone()).into(),
        ])
    };
    let only = match which {
        Findings::All => None,
        Findings::Check(id) => Some(id),
        Findings::On(ids) => {
            let checks: HashMap<_, _> = store
                .check_summary()?
                .into_iter()
                .map(|c| (c.check_id.clone(), c))
                .collect();
            for id in ids {
                let url = store.address(*id)?;
                for (check, detail) in store.findings_of(*id)? {
                    let (kind, priority) = checks
                        .get(&check)
                        .map_or(("", ""), |c| (c.kind.as_str(), c.priority.as_str()));
                    row(check, kind, priority, url.clone(), detail)?;
                }
            }
            return book.finish();
        }
    };
    store.for_each_finding(only, |f| {
        row(f.check_id, &f.kind, &f.priority, f.url, f.detail)
    })?;
    book.finish()
}

/// One row per check, with counts and the full explanation.
pub fn write_summary(store: &Store, mut book: Book, lang: Lang) -> Result<u64> {
    need_audit(store)?;
    book.columns(&[
        "check",
        "name",
        "type",
        "priority",
        "enabled",
        "urls",
        "findings",
        "what_it_is",
        "why_it_matters",
        "how_to_fix",
    ])?;
    for c in store.check_summary()? {
        let explained = text(&c.check_id, lang);
        book.row(vec![
            c.check_id.into(),
            explained.map(|e| e.name.clone()).into(),
            code(c.kind),
            code(c.priority),
            c.enabled.into(),
            c.urls.into(),
            c.findings.into(),
            explained.map(|e| e.what.clone()).into(),
            explained.map(|e| e.why.clone()).into(),
            explained.map(|e| e.fix.clone()).into(),
        ])?;
    }
    book.finish()
}

/// How an address was written in the page.
fn path_type(raw: &str) -> &'static str {
    let r = raw.trim();
    let scheme = r.split_once(':').is_some_and(|(s, _)| {
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    });
    if r.starts_with("//") {
        "protocol_relative"
    } else if scheme {
        "absolute"
    } else if r.starts_with('/') {
        "root_relative"
    } else {
        "relative"
    }
}

/// Which links to write.
#[derive(Debug, Clone, Copy)]
pub enum Links<'a> {
    All,
    /// Those that lead to a failed address.
    Broken,
    /// Those to or from these URLs.
    Of {
        ids: &'a [i64],
        side: LinkSide,
        broken_only: bool,
        /// Links left out by where they sit on the page.
        leave: Leave,
    },
}

/// One row per link.
pub fn write_links(store: &Store, mut book: Book, which: Links) -> Result<u64> {
    book.columns(&[
        "source",
        "target",
        "target_status",
        "target_outcome",
        "type",
        "link_text",
        "image_alt",
        "rel",
        "target_attribute",
        "follow",
        "position",
        "path_type",
        "target_internal",
        "label",
        "as_written",
    ])?;
    let mut row = |l: LinkReportRow| {
        book.row(vec![
            l.source.into(),
            l.target.into(),
            l.target_status.into(),
            l.target_outcome.map_or(Cell::Empty, code),
            code(l.kind),
            l.anchor.into(),
            l.alt.into(),
            l.rel.into(),
            l.target_attr.into(),
            l.follow.into(),
            l.position.map_or(Cell::Empty, code),
            code(path_type(&l.raw_href)),
            l.target_internal.into(),
            l.label.into(),
            l.raw_href.into(),
        ])
    };
    match which {
        Links::All => store.for_each_link(false, row)?,
        Links::Broken => store.for_each_link(true, row)?,
        Links::Of {
            ids,
            side,
            broken_only,
            leave,
        } => store.for_each_link_of(ids, side, broken_only, |l| {
            if leave.keeps(&l) { row(l) } else { Ok(()) }
        })?,
    }
    book.finish()
}

/// Every redirect from the address where it is entered to where it ends.
pub fn write_redirect_chains(store: &Store, mut book: Book) -> Result<u64> {
    need_audit(store)?;
    book.columns(&[
        "start",
        "redirects",
        "loop",
        "final_address",
        "final_status",
        "path",
    ])?;
    for c in store.redirect_chains()? {
        book.row(vec![
            c.start.into(),
            c.hops.into(),
            c.is_loop.into(),
            c.final_url.into(),
            c.final_status.into(),
            c.path.into(),
        ])?;
    }
    book.finish()
}

/// The response headers of these URLs.
pub fn write_headers(store: &Store, mut book: Book, ids: &[i64]) -> Result<u64> {
    book.columns(&["address", "header", "value"])?;
    for id in ids {
        let url = store.address(*id)?;
        for (name, value) in store.headers_by_id(*id)? {
            book.row(vec![url.clone().into(), name.into(), value.into()])?;
        }
    }
    book.finish()
}

fn need_searches(store: &Store) -> Result<Vec<spidercraft_store::SearchCounts>> {
    let (searches, _) = store.search_counts()?;
    if searches.is_empty() {
        bail!("no words or phrases were searched for in this crawl");
    }
    Ok(searches)
}

/// Every stored match with the text around it, page by page, and the pages that lack what they
/// should have. `ids` limits it to some pages.
pub fn write_matches(store: &Store, mut book: Book, ids: Option<&[i64]>) -> Result<u64> {
    let searches = need_searches(store)?;
    book.columns(&[
        "search",
        "address",
        "result",
        "times_found",
        "match",
        "text_around",
    ])?;
    let mut pages = store.searched_pages()?;
    if let Some(ids) = ids {
        let mut by_id: HashMap<_, _> = pages.into_iter().map(|p| (p.0, p)).collect();
        pages = ids.iter().filter_map(|id| by_id.remove(id)).collect();
    }
    for (id, url, whole) in pages {
        let found = store.found_on(id)?;
        for (i, s) in searches.iter().enumerate() {
            let name = || Cell::from(s.search.name.as_str());
            match found.iter().find(|f| f.search as usize == i) {
                Some(f) => {
                    for m in &f.kept {
                        book.row(vec![
                            name(),
                            url.as_str().into(),
                            code("found"),
                            f.hits.into(),
                            m.text.as_str().into(),
                            format!("{}{}{}", m.before, m.text, m.after).into(),
                        ])?;
                    }
                }
                None if s.search.missing && whole => book.row(vec![
                    name(),
                    url.as_str().into(),
                    code("missing"),
                    0u64.into(),
                    Cell::Empty,
                    Cell::Empty,
                ])?,
                None => {}
            }
        }
    }
    book.finish()
}

/// One row per page and one column per search, with how many times it was found. The cell is
/// empty when nothing was found but the page could not be read to its end.
pub fn write_match_counts(store: &Store, mut book: Book) -> Result<u64> {
    let searches = need_searches(store)?;
    let mut header = vec![book.column_name("address")];
    header.extend(searches.iter().map(|s| s.search.name.clone()));
    book.header(header)?;
    for (id, url, whole) in store.searched_pages()? {
        let found = store.found_on(id)?;
        let mut row = vec![url.into()];
        row.extend((0..searches.len()).map(
            |i| match found.iter().find(|f| f.search as usize == i) {
                Some(f) => f.hits.into(),
                None if whole => 0u64.into(),
                None => Cell::Empty,
            },
        ));
        book.row(row)?;
    }
    book.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_path_types() {
        assert_eq!(path_type(" https://a.test/"), "absolute");
        assert_eq!(path_type("//a.test/x"), "protocol_relative");
        assert_eq!(path_type("/x:y"), "root_relative");
        assert_eq!(path_type("../x"), "relative");
        assert_eq!(path_type("?q=a:b"), "relative");
    }
}
