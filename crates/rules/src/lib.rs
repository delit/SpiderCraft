//! SEO checks: the catalogue, their settings and the analysis that runs them.
//!
//! [`analyse`] reads a stored crawl, runs every enabled check and saves the findings. It never
//! fetches anything, so it can be run again with other settings at any time.

pub mod ai;
mod catalogue;
mod config;
mod page;
mod phrases;
mod social;

pub use catalogue::{CHECKS, CheckDef, CheckText, Kind, Lang, Priority, Wcag, find, text, wcag};
pub use config::{CheckConfig, Override, STANDARD, Thresholds};
pub use phrases::{Phrases, phrases, together};

use anyhow::{Context, Result, bail};
use page::PageCtx;
use spidercraft_parse::PageFacts;
use spidercraft_store::{AuditUrl, AuditWriter, CrawlState, Store};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use url::Url;

const MAX_DETAIL_CHARS: usize = 500;
const MAX_CHAIN: usize = 50;

type Finding = (&'static str, i64, Option<String>);

/// Collects findings of the enabled checks.
pub(crate) struct Sink {
    disabled: HashSet<&'static str>,
    found: Vec<Finding>,
}

impl Sink {
    pub(crate) fn new(cfg: &CheckConfig) -> Sink {
        Sink {
            disabled: CHECKS
                .iter()
                .map(|c| c.id)
                .filter(|id| !cfg.is_enabled(id))
                .collect(),
            found: Vec::new(),
        }
    }

    fn push(&mut self, check: &'static str, url_id: i64, detail: Option<String>) {
        debug_assert!(find(check).is_some(), "{check} is not in the catalogue");
        if !self.disabled.contains(check) {
            self.found.push((check, url_id, detail));
        }
    }

    pub(crate) fn flag(&mut self, check: &'static str, url_id: i64) {
        self.push(check, url_id, None);
    }

    pub(crate) fn add(&mut self, check: &'static str, url_id: i64, detail: String) {
        let detail = match detail.char_indices().nth(MAX_DETAIL_CHARS) {
            Some((i, _)) => format!("{}…", &detail[..i]),
            None => detail,
        };
        self.push(check, url_id, Some(detail));
    }

    pub(crate) fn take(&mut self) -> Vec<Finding> {
        std::mem::take(&mut self.found)
    }
}

#[derive(Debug, Clone)]
pub struct CheckResult {
    pub id: &'static str,
    pub kind: Kind,
    pub priority: Priority,
    /// Distinct URLs with this finding.
    pub urls: u64,
    pub findings: u64,
}

#[derive(Debug, Clone, Default)]
pub struct AuditSummary {
    /// Checks that found something, most important first.
    pub found: Vec<CheckResult>,
    /// Checks that could not give a trustworthy answer for this crawl, and why.
    pub not_run: Vec<(&'static str, String)>,
}

/// An internal URL that answered 2xx.
pub(crate) fn internal_ok(u: &AuditUrl) -> bool {
    u.is_internal
        && u.outcome.as_deref() == Some("ok")
        && u.status.is_some_and(|s| (200..300).contains(&s))
}

fn status_text(u: &AuditUrl) -> String {
    match (u.status, &u.reason) {
        (Some(s), Some(r)) => format!("{s} {r}"),
        (Some(s), None) => s.to_string(),
        (None, _) => {
            let kind = u.outcome.as_deref().unwrap_or("not requested");
            match &u.outcome_detail {
                Some(d) => format!("{kind}: {d}"),
                None => kind.to_string(),
            }
        }
    }
}

fn without_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

/// Why search engines would leave this URL out, or `None` if it can be indexed.
fn index_reason(
    u: &AuditUrl,
    facts: &PageFacts,
    headers: &[(String, String)],
    agent: &str,
) -> Option<&'static str> {
    match u.outcome.as_deref() {
        Some("ok") => {}
        Some("blocked_robots") => return Some("blocked_robots"),
        _ => return Some("no_response"),
    }
    match u.status.unwrap_or(0) {
        300..=399 => return Some("redirect"),
        400..=499 => return Some("client_error"),
        500..=599 => return Some("server_error"),
        _ => {}
    }
    if u.redirect_kind.is_some() {
        return Some("redirect");
    }
    if page::is_noindex(facts, headers, agent) {
        return Some("noindex");
    }
    let canonical = facts.canonicals.first().and_then(|c| c.url.as_deref());
    if canonical.is_some_and(|c| without_fragment(c) != without_fragment(&u.url)) {
        return Some("canonicalised");
    }
    None
}

/// Checks on the response alone, for every requested URL.
fn response(u: &AuditUrl, s: &mut Sink) {
    let blocked = u.outcome.as_deref() == Some("blocked_robots");
    let failed = u.outcome.as_deref() != Some("ok") && !blocked;
    let status = u.status.unwrap_or(0);
    if !u.is_internal {
        if failed || status >= 400 {
            s.add("response.external_error", u.id, status_text(u));
        } else if let Some(why) = &u.not_found {
            s.add("response.external_not_found", u.id, why.clone());
        }
        return;
    }
    if blocked {
        let rule = u.outcome_detail.clone().unwrap_or_default();
        s.add("response.blocked_robots", u.id, rule);
    } else if failed {
        s.add("response.no_response", u.id, status_text(u));
    }
    match status {
        300..=399 => s.add("response.redirect_3xx", u.id, status_text(u)),
        400..=499 => s.add("response.client_error", u.id, status_text(u)),
        500..=599 => s.add("response.server_error", u.id, status_text(u)),
        _ => {}
    }
    if let Some(kind @ ("meta_refresh" | "http_refresh")) = u.redirect_kind.as_deref() {
        s.add("response.refresh_redirect", u.id, kind.to_string());
    }
    if u.redirect_kind.as_deref() == Some("js_redirect") {
        s.flag("javascript.redirect", u.id);
    }
    // Inside the website but outside what is crawled: checked, not read.
    if let Some(why) = &u.not_found {
        s.add("content.soft_404", u.id, why.clone());
    }
}

/// Pages that share a value (title, H1, …), grouped by that value.
#[derive(Default)]
struct Duplicates(HashMap<&'static str, HashMap<String, Vec<i64>>>);

impl Duplicates {
    fn note(&mut self, check: &'static str, value: Option<&str>, id: i64) {
        if let Some(v) = value.filter(|v| !v.is_empty()) {
            self.0
                .entry(check)
                .or_default()
                .entry(v.to_string())
                .or_default()
                .push(id);
        }
    }

    fn report(self, url_of: impl Fn(i64) -> String, s: &mut Sink) {
        for (check, groups) in self.0 {
            for ids in groups.into_values().filter(|ids| ids.len() > 1) {
                for &id in &ids {
                    let other = ids.iter().find(|o| **o != id).expect("two or more");
                    let more = match ids.len() - 2 {
                        0 => String::new(),
                        n => format!(" (+{n})"),
                    };
                    s.add(check, id, format!("{}{more}", url_of(*other)));
                }
            }
        }
    }
}

/// Compare the website's sitemaps with what the crawl found.
#[allow(clippy::too_many_arguments)]
fn sitemaps(
    store: &Store,
    info: &spidercraft_store::CrawlInfo,
    urls: &[AuditUrl],
    by_url: &HashMap<&str, &AuditUrl>,
    reasons: &HashMap<i64, &'static str>,
    inbound: &HashMap<i64, (u64, u64)>,
    incomplete: Option<&str>,
    sink: &mut Sink,
    not_run: &mut Vec<(&'static str, String)>,
) -> Result<()> {
    if info.mode == "list" {
        return Ok(());
    }
    let files = store.sitemap_files()?;
    if files.is_empty() {
        for id in ["sitemap.none", "sitemap.unlinked", "sitemap.non_indexable"] {
            not_run.push((
                id,
                "the crawl was made before SpiderCraft read sitemaps".into(),
            ));
        }
        return Ok(());
    }
    if !files.iter().any(|f| f.was_read()) {
        if let Some(start) = urls.iter().find(|u| u.found_via == "start") {
            let why: Vec<String> = files
                .iter()
                .map(|f| format!("{}: {}", f.url, f.note.as_deref().unwrap_or("not read")))
                .collect();
            sink.add("sitemap.none", start.id, why.join("; "));
        }
        return Ok(());
    }
    if let Some(why) = incomplete {
        not_run.push(("sitemap.unlinked", why.to_string()));
    }
    let file_ids: HashMap<&str, i64> = files
        .iter()
        .filter_map(|f| Some((f.url.as_str(), f.url_id?)))
        .collect();
    for (listed, sitemap) in store.sitemap_urls()? {
        let crawled = by_url.get(listed.as_str()).filter(|u| u.outcome.is_some());
        if let Some(u) = crawled
            && let Some(r) = reasons.get(&u.id)
        {
            sink.add(
                "sitemap.non_indexable",
                u.id,
                format!("{r}, listed in {sitemap}"),
            );
            continue;
        }
        let linked = crawled.is_some_and(|u| {
            matches!(u.found_via.as_str(), "start" | "list")
                || inbound.get(&u.id).is_some_and(|(links, _)| *links > 0)
        });
        if !linked
            && incomplete.is_none()
            && let Some(file) = file_ids.get(sitemap.as_str())
        {
            sink.add("sitemap.unlinked", *file, listed);
        }
    }
    Ok(())
}

/// Run all checks on a stored crawl and save the result, replacing any earlier analysis.
/// `agent` is the robots token the crawl used.
pub fn analyse(db: &Path, cfg: &CheckConfig, agent: &str) -> Result<AuditSummary> {
    cfg.validate()?;
    let store = Store::open(db)?;
    if store.pages_without_facts()? > 0 {
        bail!("this crawl was made before SpiderCraft had checks; crawl the site again");
    }
    let info = store.crawl_info()?;
    let urls = store.audit_urls()?;
    let by_id: HashMap<i64, &AuditUrl> = urls.iter().map(|u| (u.id, u)).collect();
    let by_url: HashMap<&str, &AuditUrl> = urls.iter().map(|u| (u.url.as_str(), u)).collect();
    let url_of = |id: i64| by_id.get(&id).map(|u| u.url.clone()).unwrap_or_default();

    let w = AuditWriter::begin(db)?;
    for (i, c) in CHECKS.iter().enumerate() {
        let (kind, priority) = cfg.effective(c);
        w.check(
            i,
            c.id,
            kind.as_str(),
            priority.as_str(),
            cfg.is_enabled(c.id),
        )?;
    }

    let mut sink = Sink::new(cfg);
    let mut tally: HashMap<&'static str, (HashSet<i64>, u64)> = HashMap::new();
    let mut save = |sink: &mut Sink| -> Result<()> {
        for (check, id, detail) in sink.take() {
            w.finding(check, id, detail.as_deref())?;
            let t = tally.entry(check).or_default();
            t.0.insert(id);
            t.1 += 1;
        }
        Ok(())
    };

    let mut duplicates = Duplicates::default();
    let mut reasons: HashMap<i64, &'static str> = HashMap::new();
    // (page, canonical target) pairs, judged once every page's indexability is known.
    let mut canonical_targets: Vec<(i64, i64)> = Vec::new();
    let mut alternates = social::Alternates::default();
    let ai_report = ai::report(&store)?;
    let ai_rules = ai_report.robots.as_ref().map(ai::RobotsRules::of);
    // Whether any page was read for AI services, and whether one says who is behind the site.
    let (mut read_ai, mut entity) = (false, false);

    for u in urls.iter().filter(|u| u.outcome.is_some()) {
        response(u, &mut sink);
        page::content_type(u, &mut sink);
        if u.is_internal {
            let facts: PageFacts = match store.page_facts_json(u.id)? {
                Some(json) => serde_json::from_str(&json)
                    .with_context(|| format!("stored page facts of {}", u.url))?,
                None => PageFacts::default(),
            };
            let headers = store.headers_by_id(u.id)?;
            let reason = index_reason(u, &facts, &headers, agent);
            w.indexability(u.id, reason)?;
            if let Some(r) = reason {
                reasons.insert(u.id, r);
            }
            if u.has_facts {
                w.headings(u.id, facts.first_heading(3), facts.first_heading(4))?;
                let rows = store.links_from(u.id)?;
                let links: Vec<_> = rows
                    .iter()
                    .filter_map(|l| Some((l, *by_id.get(&l.target_id)?)))
                    .collect();
                let url = Url::parse(&u.url).with_context(|| format!("stored URL {}", u.url))?;
                let ctx = PageCtx {
                    page: u,
                    url: &url,
                    facts: &facts,
                    headers: &headers,
                    links: &links,
                    indexable: reason.is_none(),
                };
                page::run(&ctx, cfg, &mut sink);
                if ctx.indexable || !cfg.only_indexable {
                    ai::page(&ctx, ai_rules.as_ref(), &mut sink);
                }
                read_ai |= facts.read_ai;
                entity |= facts
                    .structured
                    .iter()
                    .any(|d| d.entity || d.types.iter().any(|t| ai::is_entity(t)));
                alternates.note(&ctx);
                if reason.is_none() || !cfg.only_indexable {
                    let first = |p: &[spidercraft_parse::Placed]| p.first().map(|t| t.text.clone());
                    duplicates.note("title.duplicate", first(&facts.titles).as_deref(), u.id);
                    duplicates.note(
                        "description.duplicate",
                        first(&facts.descriptions).as_deref(),
                        u.id,
                    );
                    duplicates.note("h1.duplicate", facts.first_heading(1), u.id);
                    duplicates.note("h2.duplicate", facts.first_heading(2), u.id);
                    duplicates.note("h3.duplicate", facts.first_heading(3), u.id);
                    duplicates.note("h4.duplicate", facts.first_heading(4), u.id);
                    duplicates.note("content.exact_duplicate", u.content_hash.as_deref(), u.id);
                }
                if let Some(target) = facts
                    .canonicals
                    .first()
                    .and_then(|c| c.url.as_deref())
                    .and_then(|c| by_url.get(without_fragment(c)))
                {
                    canonical_targets.push((u.id, target.id));
                }
            }
        }
        save(&mut sink)?;
    }
    duplicates.report(url_of, &mut sink);
    // A language version must be a page that answers and can be indexed.
    let why_not = |url: &str| -> Option<String> {
        let u = by_url.get(url)?;
        u.outcome.as_ref()?;
        if let Some(r) = reasons.get(&u.id) {
            return Some(r.to_string());
        }
        let failed = u.outcome.as_deref() != Some("ok") || u.status.unwrap_or(0) >= 300;
        failed.then(|| status_text(u))
    };
    alternates.report(why_not, &mut sink);
    let start = urls.iter().find(|u| u.found_via == "start");
    if let Some(start) = start {
        if ai_report.read {
            ai::site(&ai_report, start, &mut sink);
        }
        if read_ai && !entity {
            sink.flag("structured.no_organization", start.id);
        }
    }
    save(&mut sink)?;

    for (target, pages) in store.image_usage()? {
        let Some(u) = by_id.get(&target) else {
            continue;
        };
        let is_image = u
            .content_type
            .as_deref()
            .is_some_and(|c| c.trim().to_ascii_lowercase().starts_with("image/"));
        let size = u.size.unwrap_or(0);
        if is_image && size > cfg.thresholds.max_image_bytes {
            sink.add(
                "image.too_large",
                u.id,
                format!("{} kB, used on {pages} page(s)", size / 1000),
            );
        }
    }

    let inbound = store.inbound_counts()?;
    let mut not_run = Vec::new();
    if !ai_report.read {
        let why = if info.mode == "list" {
            "a list crawl doesn't read the website's robots.txt and llms.txt"
        } else {
            "the crawl was made before SpiderCraft read files for AI services"
        };
        for id in [
            "ai.search_bot_blocked",
            "ai.user_bot_blocked",
            "ai.training_bot_blocked",
            "ai.firewall_blocked",
            "ai.llms_txt_missing",
            "ai.llms_txt_invalid",
        ] {
            not_run.push((id, why.to_string()));
        }
    } else if ai_report.browser.is_none() {
        not_run.push((
            "ai.firewall_blocked",
            "trying the start page as AI crawlers was turned off".to_string(),
        ));
    }
    let is_root = |u: &AuditUrl| matches!(u.found_via.as_str(), "start" | "list");
    // "Nothing links here" is only true once the whole site has been read.
    let incomplete = if info.mode == "list" {
        Some("a list crawl doesn't see all links of the site")
    } else if info.state != CrawlState::Finished {
        Some("the crawl isn't finished")
    } else if info.stop_reason.is_some() {
        Some("the crawl stopped at its URL limit")
    } else {
        None
    };
    if let Some(why) = incomplete {
        not_run.push(("canonical.unlinked", why.to_string()));
    }
    let mut unlinked = HashSet::new();
    for (page, target) in canonical_targets {
        let t = by_id[&target];
        // The target's own canonical pointing elsewhere is a chain, not a dead end.
        let failed_external = !t.is_internal
            && t.outcome.is_some()
            && (t.outcome.as_deref() != Some("ok") || t.status.unwrap_or(0) >= 300);
        let reason = reasons.get(&target).filter(|r| **r != "canonicalised");
        if page != target && (reason.is_some() || failed_external) {
            let why = reason.map_or_else(|| status_text(t), |r| r.to_string());
            sink.add(
                "canonical.non_indexable_target",
                page,
                format!("{} ({why})", t.url),
            );
        }
        if incomplete.is_none()
            && t.is_internal
            && !is_root(t)
            && inbound.get(&target).is_none_or(|(links, _)| *links == 0)
            && unlinked.insert(target)
        {
            sink.add("canonical.unlinked", target, url_of(page));
        }
    }

    sitemaps(
        &store,
        &info,
        &urls,
        &by_url,
        &reasons,
        &inbound,
        incomplete,
        &mut sink,
        &mut not_run,
    )?;

    // Follow each redirect from where a link (or the crawl itself) enters it.
    let next: HashMap<i64, i64> = store.redirect_edges()?.into_iter().collect();
    let mut starts: Vec<i64> = next.keys().copied().collect();
    starts.sort_unstable();
    for start in starts {
        let Some(u) = by_id.get(&start) else { continue };
        let entered = is_root(u) || inbound.get(&start).is_some_and(|(_, any)| *any > 0);
        if !entered {
            continue;
        }
        let mut chain = vec![start];
        let mut is_loop = false;
        while let Some(&to) = next.get(chain.last().expect("not empty")) {
            is_loop = chain.contains(&to);
            chain.push(to);
            if is_loop || chain.len() > MAX_CHAIN {
                break;
            }
        }
        let path = chain
            .iter()
            .map(|id| url_of(*id))
            .collect::<Vec<_>>()
            .join(" → ");
        let hops = chain.len() as u32 - 1;
        w.chain(
            start,
            hops,
            is_loop,
            *chain.last().expect("not empty"),
            &path,
        )?;
        // The address that is linked is the one to fix, not the "not found" page it leads to.
        let end = by_id.get(chain.last().expect("not empty"));
        if let Some(why) = end.and_then(|e| e.not_found.as_ref())
            && !u.is_internal
        {
            sink.add("response.external_not_found", start, why.clone());
        }
        if u.is_internal {
            if is_loop {
                sink.add("response.redirect_loop", start, path);
            } else if hops > 1 {
                sink.add("response.redirect_chain", start, path);
            }
        }
    }
    save(&mut sink)?;

    let mut found: Vec<CheckResult> = CHECKS
        .iter()
        .filter_map(|c| {
            let (urls, findings) = tally.get(c.id)?;
            let (kind, priority) = cfg.effective(c);
            Some(CheckResult {
                id: c.id,
                kind,
                priority,
                urls: urls.len() as u64,
                findings: *findings,
            })
        })
        .collect();
    found.sort_by_key(|r| (r.priority as u8, r.kind as u8));
    w.commit(
        &serde_json::to_string_pretty(cfg)?,
        env!("CARGO_PKG_VERSION"),
    )?;
    Ok(AuditSummary { found, not_run })
}
