//! Checks that need only one page: its facts, headers and links.

use crate::config::CheckConfig;
use crate::{Sink, internal_ok};
use percent_encoding::percent_decode_str;
use spidercraft_parse::{
    DESCRIPTION_FONT_PX, PageFacts, Placed, TITLE_FONT_PX, parse_x_robots, text_width_px,
};
use spidercraft_store::{AuditLink, AuditUrl};
use std::collections::HashSet;
use url::{Host, Url};

pub struct PageCtx<'a> {
    pub page: &'a AuditUrl,
    pub url: &'a Url,
    pub facts: &'a PageFacts,
    pub headers: &'a [(String, String)],
    /// The page's links, each with the URL it points to.
    pub links: &'a [(&'a AuditLink, &'a AuditUrl)],
    pub indexable: bool,
}

impl PageCtx<'_> {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim())
    }

    fn hyperlinks(&self) -> impl Iterator<Item = (&AuditLink, &AuditUrl)> {
        self.links
            .iter()
            .filter(|(l, _)| l.kind == "hyperlink")
            .map(|(l, t)| (*l, *t))
    }
}

pub fn run(c: &PageCtx, cfg: &CheckConfig, s: &mut Sink) {
    if c.indexable || !cfg.only_indexable {
        titles(c, cfg, s);
        descriptions(c, cfg, s);
        headings(c, cfg, s);
        content(c, cfg, s);
        crate::social::sharing(c, s);
        if c.page.depth > cfg.thresholds.max_depth {
            s.add(
                "link.deep_page",
                c.page.id,
                format!("depth {}", c.page.depth),
            );
        }
    }
    address(c, cfg, s);
    images(c, cfg, s);
    canonicals(c, s);
    directives(c, s);
    links(c, cfg, s);
    security(c, s);
    validation(c, cfg, s);
    access(c, s);
    javascript(c, s);
    crate::social::hreflang(c, s);
}

/// Fewer words than this may well be a menu or a cookie notice.
const JS_WORDS: u32 = 30;

/// What JavaScript added or changed, on pages a browser was asked to run.
fn javascript(c: &PageCtx, s: &mut Sink) {
    let Some(r) = &c.facts.rendered else { return };
    let id = c.page.id;
    if let Some(why) = &r.problem {
        s.add("javascript.failed", id, why.clone());
        return;
    }
    let added = c.facts.word_count.saturating_sub(r.sent_words);
    if added >= JS_WORDS && added > r.sent_words {
        let detail = format!("{} → {} words", r.sent_words, c.facts.word_count);
        s.add("javascript.content", id, detail);
    }
    if let Some(first) = &r.new_link {
        s.add("javascript.links", id, format!("{}: {first}", r.new_links));
    }
    for t in &r.tags {
        s.add("javascript.tags_changed", id, t.clone());
    }
    for d in &r.directives {
        s.add("javascript.directives_changed", id, d.clone());
    }
}

/// Accessibility problems were found when the page was read; each belongs to a check.
fn access(c: &PageCtx, s: &mut Sink) {
    for a in &c.facts.access {
        if let Some(def) = crate::find(&a.check) {
            s.add(def.id, c.page.id, a.detail.clone());
        }
    }
}

fn chars(s: &str) -> u32 {
    s.chars().count() as u32
}

fn joined(values: &[Placed]) -> String {
    values
        .iter()
        .map(|p| p.text.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

fn titles(c: &PageCtx, cfg: &CheckConfig, s: &mut Sink) {
    let (t, id) = (&cfg.thresholds, c.page.id);
    let all = &c.facts.titles;
    match all.iter().find(|p| !p.text.is_empty()) {
        None => s.flag("title.missing", id),
        Some(first) => {
            let (n, px) = (
                chars(&first.text),
                text_width_px(&first.text, TITLE_FONT_PX),
            );
            let size = || format!("{n} characters, about {px} px: {}", first.text);
            if n > t.title_max_chars || px > t.title_max_px {
                s.add("title.too_long", id, size());
            } else if n < t.title_min_chars || px < t.title_min_px {
                s.add("title.too_short", id, size());
            }
            if c.facts
                .first_heading(1)
                .is_some_and(|h| h.to_lowercase() == first.text.to_lowercase())
            {
                s.add("title.same_as_h1", id, first.text.clone());
            }
        }
    }
    if all.len() > 1 {
        s.add("title.multiple", id, joined(all));
    }
    if let Some(out) = all.iter().find(|p| !p.in_head) {
        s.add("title.outside_head", id, out.text.clone());
    }
}

fn descriptions(c: &PageCtx, cfg: &CheckConfig, s: &mut Sink) {
    let (t, id) = (&cfg.thresholds, c.page.id);
    let all = &c.facts.descriptions;
    match all.iter().find(|p| !p.text.is_empty()) {
        None => s.flag("description.missing", id),
        Some(first) => {
            let n = chars(&first.text);
            let px = text_width_px(&first.text, DESCRIPTION_FONT_PX);
            let size = || format!("{n} characters, about {px} px: {}", first.text);
            if n > t.description_max_chars || px > t.description_max_px {
                s.add("description.too_long", id, size());
            } else if n < t.description_min_chars || px < t.description_min_px {
                s.add("description.too_short", id, size());
            }
        }
    }
    if all.len() > 1 {
        s.add("description.multiple", id, joined(all));
    }
    if let Some(out) = all.iter().find(|p| !p.in_head) {
        s.add("description.outside_head", id, out.text.clone());
    }
}

fn headings(c: &PageCtx, cfg: &CheckConfig, s: &mut Sink) {
    let id = c.page.id;
    let max = cfg.thresholds.heading_max_chars;
    let all = &c.facts.headings;
    for (level, missing, multiple, too_long) in [
        (1, "h1.missing", "h1.multiple", "h1.too_long"),
        (2, "h2.missing", "h2.multiple", "h2.too_long"),
    ] {
        let texts: Vec<&str> = all
            .iter()
            .filter(|h| h.level == level && !h.text.is_empty())
            .map(|h| h.text.as_str())
            .collect();
        if texts.is_empty() {
            s.flag(missing, id);
        }
        if texts.len() > 1 {
            let shown = texts[..texts.len().min(5)].join(" | ");
            s.add(multiple, id, format!("{}: {shown}", texts.len()));
        }
        if let Some(long) = texts.iter().find(|t| chars(t) > max) {
            s.add(too_long, id, format!("{} characters: {long}", chars(long)));
        }
    }
    // Lower levels: only whether there are any, and whether one is too long.
    for (level, missing, too_long) in [
        (3, "h3.missing", "h3.too_long"),
        (4, "h4.missing", "h4.too_long"),
    ] {
        let mut texts = all
            .iter()
            .filter(|h| h.level == level && !h.text.is_empty())
            .map(|h| h.text.as_str())
            .peekable();
        if texts.peek().is_none() {
            s.flag(missing, id);
        }
        if let Some(long) = texts.find(|t| chars(t) > max) {
            s.add(too_long, id, format!("{} characters: {long}", chars(long)));
        }
    }
    if let Some(h) = all.iter().find(|h| h.level == 1 && !h.text.is_empty())
        && h.alt_only
    {
        s.add("h1.alt_text_only", id, h.text.clone());
    }
    if let Some(first) = all.first()
        && first.level != 1
    {
        s.add(
            "h1.non_sequential",
            id,
            format!("first heading is H{}", first.level),
        );
    }
    // From the first H1 on, an H3–H6 before any H2 skips a level.
    if let Some(next) = all
        .iter()
        .skip_while(|h| h.level != 1)
        .find(|h| h.level != 1)
        && next.level > 2
    {
        s.add("h2.non_sequential", id, format!("H1 → H{}", next.level));
    }
    // The same one level down: from the first H2 an H4 or lower before any H3, and so on.
    for (level, id_of) in [(2, "h3.non_sequential"), (3, "h4.non_sequential")] {
        if let Some(next) = all
            .iter()
            .skip_while(|h| h.level != level)
            .find(|h| h.level != level)
            && next.level > level + 1
        {
            s.add(id_of, id, format!("H{level} → H{}", next.level));
        }
    }
}

use spidercraft_parse::fold as plain;

fn content(c: &PageCtx, cfg: &CheckConfig, s: &mut Sink) {
    let (t, id, f) = (&cfg.thresholds, c.page.id, c.facts);
    if f.word_count < t.min_words {
        s.add("content.low_word_count", id, f.word_count.to_string());
    }
    if let Some(p) = &f.placeholder {
        s.add("content.lorem_ipsum", id, p.clone());
    }
    let mut places: Vec<String> = f.titles.iter().take(1).map(|t| plain(&t.text)).collect();
    places.extend(f.first_heading(1).map(plain));
    if f.word_count <= t.soft_404_max_words {
        places.extend(f.short_text.as_deref().map(plain));
    }
    let hit = cfg
        .soft_404_phrases
        .iter()
        .find(|p| places.iter().any(|t| t.contains(&plain(p))));
    if let Some(p) = hit {
        s.add("content.soft_404", id, p.clone());
    }
}

/// Does a query parameter name match a pattern such as `utm_*`?
fn parameter_matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name
            .get(..prefix.len())
            .is_some_and(|n| n.eq_ignore_ascii_case(prefix)),
        None => name.eq_ignore_ascii_case(pattern),
    }
}

fn address(c: &PageCtx, cfg: &CheckConfig, s: &mut Sink) {
    let id = c.page.id;
    let length = chars(&c.page.url);
    if length > cfg.thresholds.url_max_chars {
        s.add("url.too_long", id, format!("{length} characters"));
    }
    let path = percent_decode_str(c.url.path()).decode_utf8_lossy();
    let query = percent_decode_str(c.url.query().unwrap_or("")).decode_utf8_lossy();
    if !path.is_ascii() || !query.is_ascii() {
        s.add("url.non_ascii", id, format!("{path}"));
    }
    if path.contains('_') {
        s.flag("url.underscores", id);
    }
    if path.chars().any(char::is_uppercase) {
        s.flag("url.uppercase", id);
    }
    if path.contains(' ') || query.contains(' ') {
        s.flag("url.space", id);
    }
    if c.url.path().contains("//") {
        s.flag("url.multiple_slashes", id);
    }
    let mut seen = HashSet::new();
    let repeated = path
        .split('/')
        // Numbers repeat naturally in dates (/2026/05/05/).
        .filter(|p| !p.is_empty() && !p.chars().all(|c| c.is_ascii_digit()))
        .find(|p| !seen.insert(p.to_lowercase()));
    if let Some(p) = repeated {
        s.add("url.repeated_segment", id, p.to_string());
    }
    if let Some(q) = c.url.query().filter(|q| !q.is_empty()) {
        s.add("url.parameters", id, q.to_string());
    }
    let tracking: Vec<String> = c
        .url
        .query_pairs()
        .map(|(k, _)| k.into_owned())
        .filter(|k| {
            cfg.tracking_parameters
                .iter()
                .any(|p| parameter_matches(p, k))
        })
        .collect();
    if !tracking.is_empty() {
        s.add("url.tracking_parameters", id, tracking.join(", "));
    }
}

fn images(c: &PageCtx, cfg: &CheckConfig, s: &mut Sink) {
    let id = c.page.id;
    let mut seen = HashSet::new();
    for img in &c.facts.images {
        // The same image with the same fault counts once per page.
        let mut add = |check: &'static str, detail: String| {
            if seen.insert((check, img.src.as_str())) {
                s.add(check, id, detail);
            }
        };
        match img.alt.as_deref() {
            None => add("image.alt_missing", img.src.clone()),
            Some("") => add("image.alt_empty", img.src.clone()),
            Some(alt) if chars(alt) > cfg.thresholds.alt_max_chars => add(
                "image.alt_too_long",
                format!("{} characters: {}", chars(alt), img.src),
            ),
            _ => {}
        }
        if !img.has_width || !img.has_height {
            add("image.missing_dimensions", img.src.clone());
        }
    }
}

fn canonicals(c: &PageCtx, s: &mut Sink) {
    let (id, all) = (c.page.id, &c.facts.canonicals);
    if all.is_empty() {
        s.flag("canonical.missing", id);
        return;
    }
    let raws = || {
        all.iter()
            .map(|x| x.raw.as_str())
            .collect::<Vec<_>>()
            .join(" | ")
    };
    if all.len() > 1 {
        s.add("canonical.multiple", id, raws());
        let targets: HashSet<_> = all.iter().map(|x| &x.url).collect();
        if targets.len() > 1 {
            s.add("canonical.conflicting", id, raws());
        }
    }
    if let Some(x) = all.iter().find(|x| Url::parse(&x.raw).is_err()) {
        s.add("canonical.relative", id, x.raw.clone());
    }
    if let Some(x) = all.iter().find(|x| x.raw.contains('#')) {
        s.add("canonical.fragment", id, x.raw.clone());
    }
    if let Some(x) = all.iter().find(|x| !x.http && !x.in_head) {
        s.add("canonical.outside_head", id, x.raw.clone());
    }
}

/// Every robots instruction on the page: (where it comes from, crawler, directives).
fn robots_sources(
    facts: &PageFacts,
    headers: &[(String, String)],
) -> Vec<(&'static str, String, String)> {
    let meta = facts
        .robots
        .iter()
        .map(|r| ("meta", r.name.clone(), r.content.clone()));
    let http = headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("x-robots-tag"))
        .map(|(_, v)| {
            let (agent, directives) = parse_x_robots(v);
            (
                "X-Robots-Tag",
                agent.unwrap_or_else(|| "robots".into()),
                directives,
            )
        });
    meta.chain(http).collect()
}

fn tokens(directives: &str) -> impl Iterator<Item = String> + '_ {
    directives.split(',').map(|d| d.trim().to_ascii_lowercase())
}

/// Is the page kept out of search results, for crawlers in general or for `agent`?
pub fn is_noindex(facts: &PageFacts, headers: &[(String, String)], agent: &str) -> bool {
    robots_sources(facts, headers)
        .iter()
        .filter(|(_, name, _)| name == "robots" || name.eq_ignore_ascii_case(agent))
        .any(|(_, _, d)| tokens(d).any(|t| t == "noindex" || t == "none"))
}

fn directives(c: &PageCtx, s: &mut Sink) {
    const OTHER: [&str; 11] = [
        "noarchive",
        "nocache",
        "nosnippet",
        "max-snippet",
        "max-image-preview",
        "max-video-preview",
        "noimageindex",
        "notranslate",
        "unavailable_after",
        "noodp",
        "indexifembedded",
    ];
    let id = c.page.id;
    for (place, agent, directives) in robots_sources(c.facts, c.headers) {
        let source = || format!("{place} {agent}: {directives}");
        let mut other = false;
        for t in tokens(&directives) {
            match t.as_str() {
                "noindex" => s.add("directive.noindex", id, source()),
                "nofollow" => s.add("directive.nofollow", id, source()),
                "none" => s.add("directive.none", id, source()),
                t => {
                    let name = t.split(':').next().unwrap_or(t).trim();
                    other |= OTHER.contains(&name);
                }
            }
        }
        if other {
            s.add("directive.other", id, source());
        }
    }
    if let Some(r) = c.facts.robots.iter().find(|r| !r.in_head) {
        s.add(
            "directive.outside_head",
            id,
            format!("{}: {}", r.name, r.content),
        );
    }
}

fn is_loopback(url: &str) -> bool {
    let Ok(u) = Url::parse(url) else { return false };
    match u.host() {
        Some(Host::Domain(d)) => d == "localhost" || d.ends_with(".localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn anchor_key(text: &str) -> String {
    plain(text)
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_string()
}

fn rel_has(link: &AuditLink, token: &str) -> bool {
    link.rel.as_deref().is_some_and(|r| {
        r.split_ascii_whitespace()
            .any(|t| t.eq_ignore_ascii_case(token))
    })
}

fn links(c: &PageCtx, cfg: &CheckConfig, s: &mut Sink) {
    let id = c.page.id;
    let vague: HashSet<String> = cfg
        .non_descriptive_anchors
        .iter()
        .map(|a| anchor_key(a))
        .collect();
    let (mut internal, mut external, mut to_other_pages) = (0u32, 0u32, 0u32);
    let mut seen = HashSet::new();
    for (l, target) in c.hyperlinks() {
        let mut add = |check: &'static str, detail: String| {
            if seen.insert((check, detail.clone())) {
                s.add(check, id, detail);
            }
        };
        if !target.is_internal {
            external += 1;
            if l.target_attr
                .as_deref()
                .is_some_and(|t| t.trim().eq_ignore_ascii_case("_blank"))
                && !rel_has(l, "noopener")
                && !rel_has(l, "noreferrer")
            {
                add("security.unsafe_blank_target", target.url.clone());
            }
            continue;
        }
        internal += 1;
        to_other_pages += u32::from(target.id != id);
        let text = l.anchor.as_deref().unwrap_or("");
        let alt = l.alt.as_deref().unwrap_or("");
        let hidden = l.label.as_deref().unwrap_or("");
        let label = [text, alt, hidden].into_iter().find(|t| !t.is_empty());
        if label.is_none() {
            add("link.empty_anchor", target.url.clone());
        }
        if let Some(label) = label
            && vague.contains(&anchor_key(label))
        {
            add(
                "link.non_descriptive_anchor",
                format!("{label} → {}", target.url),
            );
        }
        if rel_has(l, "nofollow") {
            add("link.internal_nofollow", target.url.clone());
        }
    }
    for (_, target) in c.links {
        // A site tested on this computer may of course link to itself.
        if !target.is_internal
            && is_loopback(&target.url)
            && seen.insert(("link.localhost", target.url.clone()))
        {
            s.add("link.localhost", id, target.url.clone());
        }
    }
    if to_other_pages == 0 {
        s.flag("link.no_internal_outlinks", id);
    }
    if internal > cfg.thresholds.max_internal_links {
        s.add("link.many_internal_outlinks", id, internal.to_string());
    }
    if external > cfg.thresholds.max_external_links {
        s.add("link.many_external_outlinks", id, external.to_string());
    }
}

fn security(c: &PageCtx, s: &mut Sink) {
    let id = c.page.id;
    let https = c.url.scheme() == "https";
    if https {
        let mut seen = HashSet::new();
        for (l, target) in c.links {
            if matches!(l.kind.as_str(), "image" | "css" | "script" | "iframe")
                && target.url.starts_with("http://")
                && seen.insert(&target.url)
            {
                s.add("security.mixed_content", id, target.url.clone());
            }
        }
        if c.header("strict-transport-security").is_none() {
            s.flag("security.missing_hsts", id);
        }
    } else {
        s.flag("security.http_url", id);
    }
    let insecure = c
        .facts
        .forms
        .iter()
        .find(|f| !https || f.url.as_deref().is_some_and(|u| u.starts_with("http://")));
    if let Some(form) = insecure {
        s.add(
            "security.insecure_form",
            id,
            form.url.clone().unwrap_or_default(),
        );
    }
    let mut seen = HashSet::new();
    for (l, _) in c.links {
        if l.raw_href.trim_start().starts_with("//") && seen.insert(&l.raw_href) {
            s.add("security.protocol_relative", id, l.raw_href.clone());
        }
    }

    let csp = c.header("content-security-policy");
    if csp.is_none() && !c.facts.meta_csp {
        s.flag("security.missing_csp", id);
    }
    if !c
        .header("x-content-type-options")
        .is_some_and(|v| v.eq_ignore_ascii_case("nosniff"))
    {
        s.flag("security.missing_nosniff", id);
    }
    let framing = c
        .header("x-frame-options")
        .is_some_and(|v| v.eq_ignore_ascii_case("deny") || v.eq_ignore_ascii_case("sameorigin"));
    let ancestors = csp.is_some_and(|v| v.to_ascii_lowercase().contains("frame-ancestors"));
    if !framing && !ancestors {
        s.flag("security.missing_frame_options", id);
    }
    const SAFE: [&str; 4] = [
        "no-referrer",
        "same-origin",
        "strict-origin",
        "strict-origin-when-cross-origin",
    ];
    let policy = c
        .header("referrer-policy")
        .or(c.facts.meta_referrer.as_deref());
    // A list is allowed for older browsers; the last value wins.
    let last = policy.map(|p| {
        p.rsplit(',')
            .next()
            .unwrap_or(p)
            .trim()
            .to_ascii_lowercase()
    });
    if !last.as_deref().is_some_and(|p| SAFE.contains(&p)) {
        match last {
            Some(p) => s.add("security.weak_referrer_policy", id, p),
            None => s.flag("security.weak_referrer_policy", id),
        }
    }
}

fn validation(c: &PageCtx, cfg: &CheckConfig, s: &mut Sink) {
    let (id, st) = (c.page.id, &c.facts.structure);
    if let Some(what) = &st.invalid_in_head {
        let line = st.invalid_in_head_line.unwrap_or(0);
        s.add(
            "validation.invalid_head_element",
            id,
            format!("{what} on line {line}"),
        );
    }
    for (n, missing, multiple) in [
        (
            st.head_tags,
            "validation.missing_head",
            "validation.multiple_head",
        ),
        (
            st.body_tags,
            "validation.missing_body",
            "validation.multiple_body",
        ),
    ] {
        match n {
            0 => s.flag(missing, id),
            1 => {}
            n => s.add(multiple, id, n.to_string()),
        }
    }
    if let Some(p) = &st.order_problem {
        s.add("validation.element_order", id, p.clone());
    }
    if let Some(size) = c.page.size
        && size > cfg.thresholds.max_document_bytes
    {
        s.add(
            "validation.document_too_large",
            id,
            format!("{} kB", size / 1000),
        );
    }
}

/// Files whose Content-Type is missing, malformed or contradicted by their first bytes.
/// Runs on every internal file, not only pages.
pub fn content_type(u: &AuditUrl, s: &mut Sink) {
    if !internal_ok(u) || u.size.unwrap_or(0) == 0 {
        return;
    }
    const CHECK: &str = "security.bad_content_type";
    let Some(header) = u.content_type.as_deref().filter(|c| !c.trim().is_empty()) else {
        s.add(CHECK, u.id, "no Content-Type header".into());
        return;
    };
    let mime = header
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let well_formed = mime.split_once('/').is_some_and(|(a, b)| {
        let ok = |p: &str| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "!#$&-^_.+".contains(c))
        };
        ok(a) && ok(b)
    });
    if !well_formed {
        s.add(CHECK, u.id, format!("invalid type: {header}"));
        return;
    }
    let agrees = match u.sniffed_type.as_deref() {
        Some("text/html") => matches!(mime.as_str(), "text/html" | "application/xhtml+xml"),
        // Downloads are often sent as generic binary data on purpose.
        Some("application/pdf") => {
            matches!(
                mime.as_str(),
                "application/pdf" | "application/octet-stream"
            )
        }
        Some(t) if t.starts_with("image/") => mime == t,
        // Many formats are ZIP files inside, and unknown content proves nothing.
        _ => true,
    };
    if !agrees {
        s.add(
            CHECK,
            u.id,
            format!(
                "sent as {mime}, looks like {}",
                u.sniffed_type.as_deref().unwrap_or("")
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spidercraft_parse::{ExtractOptions, parse_html};
    use std::collections::BTreeMap;

    /// Run the page checks on one document, resolving its links the way a crawl would.
    fn check(
        url: &str,
        html: &str,
        headers: &[(&str, &str)],
    ) -> BTreeMap<&'static str, Vec<String>> {
        let u = Url::parse(url).unwrap();
        let parsed = parse_html(html, &u, &ExtractOptions::default());
        let page = AuditUrl {
            id: 1,
            url: url.into(),
            is_internal: true,
            ..Default::default()
        };
        let mut targets = Vec::new();
        for (i, l) in parsed.links.iter().enumerate() {
            let Some(t) = &l.url else { continue };
            targets.push((
                AuditLink {
                    source_id: 1,
                    target_id: i as i64 + 2,
                    kind: l.kind.as_str().into(),
                    anchor: l.anchor.clone(),
                    alt: l.alt.clone(),
                    rel: l.rel.clone(),
                    target_attr: l.target.clone(),
                    raw_href: l.raw.clone(),
                    label: l.label.clone(),
                },
                AuditUrl {
                    id: i as i64 + 2,
                    url: t.to_string(),
                    is_internal: t.host_str() == u.host_str(),
                    ..Default::default()
                },
            ));
        }
        let links: Vec<_> = targets.iter().map(|(l, t)| (l, t)).collect();
        let headers: Vec<_> = headers
            .iter()
            .map(|(n, v)| (n.to_string(), v.to_string()))
            .collect();
        let cfg = CheckConfig::default();
        let mut s = Sink::new(&cfg);
        let ctx = PageCtx {
            page: &page,
            url: &u,
            facts: &parsed.facts,
            headers: &headers,
            links: &links,
            indexable: true,
        };
        run(&ctx, &cfg, &mut s);
        let mut out: BTreeMap<_, Vec<String>> = BTreeMap::new();
        for (id, _, d) in s.take() {
            out.entry(id).or_default().push(d.unwrap_or_default());
        }
        out
    }

    const SAFE_HEADERS: [(&str, &str); 5] = [
        ("Strict-Transport-Security", "max-age=31536000"),
        ("Content-Security-Policy", "default-src 'self'"),
        ("X-Content-Type-Options", "nosniff"),
        ("X-Frame-Options", "DENY"),
        ("Referrer-Policy", "no-referrer, strict-origin"),
    ];

    /// The test site has no HTTPS, so the HTTPS-only checks are covered here.
    #[test]
    fn https_pages() {
        let body = r#"<a href="/b">Good link</a><img src="https://a.test/i.png" alt="x" width=1 height=1>"#;
        let r = check("https://a.test/", body, &SAFE_HEADERS);
        assert!(!r.keys().any(|k| k.starts_with("security.")), "{r:?}");

        let mixed = r#"<link rel=stylesheet href="http://a.test/s.css"><img src="http://a.test/i.png">
            <a href="http://a.test/plain-link">An ordinary link is not mixed content</a>
            <form action="http://a.test/send"></form>"#;
        let r = check("https://a.test/", mixed, &[]);
        assert_eq!(
            r["security.mixed_content"],
            ["http://a.test/s.css", "http://a.test/i.png"]
        );
        assert_eq!(r["security.insecure_form"], ["http://a.test/send"]);
        assert!(r.contains_key("security.missing_hsts"));
        assert!(!r.contains_key("security.http_url"));
        // HSTS means nothing over plain HTTP.
        let r = check("http://a.test/", "", &[]);
        assert!(r.contains_key("security.http_url") && !r.contains_key("security.missing_hsts"));
    }

    #[test]
    fn header_alternatives_are_accepted() {
        let r = check(
            "https://a.test/",
            "<head><meta http-equiv=Content-Security-Policy content=\"default-src 'self'\">\
             <meta name=referrer content=same-origin></head>",
            &[("content-security-policy", "frame-ancestors 'none'")],
        );
        for id in [
            "security.missing_csp",
            "security.missing_frame_options",
            "security.weak_referrer_policy",
        ] {
            assert!(!r.contains_key(id), "{id}");
        }
        let r = check("https://a.test/", "", &[("referrer-policy", "unsafe-url")]);
        assert_eq!(r["security.weak_referrer_policy"], ["unsafe-url"]);
    }

    #[test]
    fn url_rules_look_at_the_decoded_address() {
        let r = check("http://a.test/caf%C3%A9/", "", &[]);
        assert!(r.contains_key("url.non_ascii"));
        assert!(!r.contains_key("url.uppercase"), "%C3 is not upper case");
        let r = check("http://a.test/2026/05/05/post", "", &[]);
        assert!(!r.contains_key("url.repeated_segment"));
        assert!(parameter_matches("utm_*", "UTM_source") && !parameter_matches("utm_*", "utm"));
        assert!(!parameter_matches("_ga", "_gat"));
    }

    #[test]
    fn heading_order() {
        let ids = |html| check("http://a.test/", html, &[]);
        assert!(!ids("<h1>a</h1><h1>b</h1><h2>c</h2><h4>d</h4>").contains_key("h2.non_sequential"));
        assert!(ids("<h1>a</h1><h3>b</h3><h2>c</h2>").contains_key("h2.non_sequential"));
        let r = ids("<h3>a</h3><h1>b</h1><h2>c</h2>");
        assert!(r.contains_key("h1.non_sequential") && !r.contains_key("h2.non_sequential"));
        let r = ids("<h1>a</h1><h2>b</h2><h4>c</h4><h3>d</h3><h5>e</h5>");
        assert_eq!(r["h3.non_sequential"], ["H2 → H4"]);
        assert_eq!(r["h4.non_sequential"], ["H3 → H5"]);
        let r = ids("<h1>a</h1><h2>b</h2><h3>c</h3><h2>d</h2><h3>e</h3><h4>f</h4><h2>g</h2>");
        assert!(!r.contains_key("h3.non_sequential") && !r.contains_key("h4.non_sequential"));
    }

    #[test]
    fn anchors() {
        let r = check(
            "http://a.test/",
            r#"<a href="/1">Läs mer »</a><a href="/2">Read more about cats</a><a href="/3"><img alt="Here" src="x"></a>
               <a href="/4"><img alt="" src="x"></a><a href="/5"><svg><title>Cart</title></svg></a>
               <a href="/6" aria-label="Start page"><canvas></canvas></a><a href="/7" title="Search"></a>
               <a href="/8"><svg aria-label="Menu"></svg></a><a href="/9" aria-labelledby="x n"></a><b id="n">News</b>
               <a href="/10" aria-label=" " aria-labelledby="gone"></a><a href="/11" aria-label="Click here"></a>"#,
            &[],
        );
        assert_eq!(
            r["link.non_descriptive_anchor"],
            [
                "Läs mer » → http://a.test/1",
                "Here → http://a.test/3",
                "Click here → http://a.test/11"
            ]
        );
        assert_eq!(
            r["link.empty_anchor"],
            ["http://a.test/4", "http://a.test/10"]
        );
    }

    #[test]
    fn robots_directives_and_noindex() {
        let r = check(
            "http://a.test/",
            "<head><meta name=robots content='max-snippet:20, NOINDEX'><meta name=googlebot content=nofollow></head>",
            &[("x-robots-tag", "bingbot: none")],
        );
        assert_eq!(
            r["directive.noindex"],
            ["meta robots: max-snippet:20, NOINDEX"]
        );
        assert_eq!(r["directive.nofollow"], ["meta googlebot: nofollow"]);
        assert_eq!(r["directive.none"], ["X-Robots-Tag bingbot: none"]);
        assert_eq!(r["directive.other"].len(), 1);
        let only_bing = [("x-robots-tag".to_string(), "bingbot: noindex".to_string())];
        assert!(!is_noindex(
            &PageFacts::default(),
            &only_bing,
            "SpiderCraft"
        ));
        assert!(is_noindex(&PageFacts::default(), &only_bing, "bingbot"));
    }

    #[test]
    fn content_types() {
        let cfg = CheckConfig::default();
        let found = |header: Option<&str>, sniffed: Option<&str>| {
            let mut s = Sink::new(&cfg);
            content_type(
                &AuditUrl {
                    is_internal: true,
                    outcome: Some("ok".into()),
                    status: Some(200),
                    size: Some(10),
                    content_type: header.map(str::to_string),
                    sniffed_type: sniffed.map(str::to_string),
                    ..Default::default()
                },
                &mut s,
            );
            !s.take().is_empty()
        };
        assert!(found(None, None));
        assert!(found(Some("html"), None));
        assert!(found(Some("text/html"), Some("image/png")));
        assert!(found(Some("text/plain"), Some("text/html")));
        assert!(!found(Some("text/html; charset=utf-8"), Some("text/html")));
        assert!(!found(
            Some("application/octet-stream"),
            Some("application/pdf")
        ));
        assert!(!found(
            Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
            Some("application/zip")
        ));
        assert!(!found(Some("text/css"), None));
    }
}
