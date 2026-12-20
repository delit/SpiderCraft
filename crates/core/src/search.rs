//! Searching for words and phrases: from settings to stored results, and searching again in pages
//! whose source was saved.

use crate::CrawlConfig;
use crate::engine::MAX_SOURCE_BYTES;
use crate::files::CrawlLock;
use anyhow::{Result, bail};
use spidercraft_parse::{self as parse, SearchHits};
pub use spidercraft_parse::{MAX_KEPT, MAX_SEARCHES, SearchPlace, SearchRule};
use spidercraft_store::{MatchRow, PageHits, SearchRow, Store};
use std::path::Path;

/// The searches as they are stored with a crawl.
pub(crate) fn rows(rules: &[SearchRule]) -> Vec<SearchRow> {
    rules
        .iter()
        .map(|r| SearchRow {
            name: r.shown_name(),
            missing: r.missing,
            rule_json: serde_json::to_string(r).expect("a search serialises"),
        })
        .collect()
}

pub(crate) fn found(hits: Vec<SearchHits>) -> Vec<PageHits> {
    hits.into_iter()
        .map(|h| PageHits {
            search: h.search,
            hits: h.count,
            kept: h
                .kept
                .into_iter()
                .map(|m| MatchRow {
                    before: m.before,
                    text: m.text,
                    after: m.after,
                })
                .collect(),
        })
        .collect()
}

/// Replace a crawl's searches and look through its saved pages again, without any requests.
/// Returns the number of pages searched.
pub fn search_again(db_path: &Path, rules: &[SearchRule]) -> Result<u64> {
    let _lock = CrawlLock::take(db_path)?;
    let mut store = Store::open(db_path)?;
    let mut cfg = CrawlConfig::from_json(&store.crawl_info()?.config_json)?;
    cfg.searches = rules.to_vec();
    let opts = cfg.extract_options()?;
    let (pages, saved) = store.saved_pages()?;
    if saved < pages {
        bail!(
            "the source of {} of {pages} pages was not saved, so the site has to be crawled again",
            pages - saved
        );
    }
    store.search_saved(&rows(rules), &cfg.to_json_pretty(), |html| {
        // A longer page was cut off when it was saved.
        let whole = html.len() + 4 < MAX_SOURCE_BYTES;
        parse::search_html(html, &opts).map(|hits| (whole, found(hits)))
    })
}
