//! Everything the SEO checks need to know about one HTML page, read from the parsed tree.
//!
//! Facts are stored with the crawl, so checks can be re-run with other settings without
//! fetching the page again.

use crate::access::AccessFact;
use crate::social::{self, HreflangFact, ShareTag, StructuredFact};
use crate::structure::StructureFacts;
use crate::{Searches, collapse_ws, resolve, sel};
use anyhow::{Result, anyhow};
use ego_tree::iter::Edge;
use scraper::{ElementRef, Html, Node, Selector};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use url::Url;

const HTML_NS: &str = "http://www.w3.org/1999/xhtml";
/// Longest text kept for one value; a page can put megabytes in a title.
const MAX_VALUE_CHARS: usize = 2_000;
const MAX_HEADINGS: usize = 500;
/// Pages below this word count keep their text, for the "not found" page check.
const SHORT_PAGE_WORDS: u32 = 300;
const MAX_ANCESTORS: usize = 256;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Placed {
    pub text: String,
    pub in_head: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    /// The text comes only from the alt text of images.
    pub alt_only: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CanonicalFact {
    pub raw: String,
    pub url: Option<String>,
    pub in_head: bool,
    /// From an HTTP `Link` header instead of the HTML.
    pub http: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RobotsMeta {
    /// `robots` or a specific crawler such as `googlebot`.
    pub name: String,
    pub content: String,
    pub in_head: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageFact {
    pub src: String,
    /// `None` = no alt attribute; `Some("")` = empty.
    pub alt: Option<String>,
    pub has_width: bool,
    pub has_height: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FormFact {
    /// Resolved submit address; the page itself when there is no `action`.
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageFacts {
    pub titles: Vec<Placed>,
    pub descriptions: Vec<Placed>,
    pub keywords: Option<String>,
    pub headings: Vec<Heading>,
    pub canonicals: Vec<CanonicalFact>,
    pub robots: Vec<RobotsMeta>,
    pub word_count: u32,
    /// Placeholder phrase found in the content, if any.
    pub placeholder: Option<String>,
    /// Content text, kept only for short pages.
    pub short_text: Option<String>,
    pub images: Vec<ImageFact>,
    pub forms: Vec<FormFact>,
    pub meta_csp: bool,
    pub meta_referrer: Option<String>,
    pub structure: StructureFacts,
    /// Accessibility problems, each with where it is. Empty for crawls made before they were read.
    pub access: Vec<AccessFact>,
    /// Language versions, sharing tags and structured data were read. False for crawls made
    /// before they were, so their absence means nothing there.
    pub read_social: bool,
    pub hreflangs: Vec<HreflangFact>,
    pub share_tags: Vec<ShareTag>,
    pub structured: Vec<StructuredFact>,
    /// The fields structured data lacks and the signs of a page built by JavaScript were read.
    /// False for crawls made before they were.
    pub read_ai: bool,
    /// Why the page seems to need JavaScript to show its content, such as an empty `#root`.
    pub app_shell: Option<String>,
    /// What JavaScript changed, when a browser was asked to run the page.
    pub rendered: Option<crate::RenderFacts>,
}

impl PageFacts {
    /// Text of the first non-empty heading of a level.
    pub fn first_heading(&self, level: u8) -> Option<&str> {
        self.headings
            .iter()
            .find(|h| h.level == level && !h.text.is_empty())
            .map(|h| h.text.as_str())
    }
}

/// What counts as page content, applied while crawling.
#[derive(Debug, Clone)]
pub struct ExtractOptions {
    pub(crate) include: Vec<Selector>,
    pub(crate) exclude: Vec<Selector>,
    /// Each phrase, and how it is compared.
    placeholder_phrases: Vec<(String, String)>,
    pub(crate) searches: Searches,
}

impl ExtractOptions {
    /// `include` and `exclude` are CSS selectors. An empty `include` means the whole `<body>`.
    pub fn new(
        include: &[String],
        exclude: &[String],
        placeholder_phrases: &[String],
    ) -> Result<Self> {
        let parse = |list: &[String]| -> Result<Vec<Selector>> {
            list.iter()
                .map(|s| Selector::parse(s).map_err(|e| anyhow!("invalid CSS selector '{s}': {e}")))
                .collect()
        };
        Ok(ExtractOptions {
            include: parse(include)?,
            exclude: parse(exclude)?,
            placeholder_phrases: placeholder_phrases
                .iter()
                .map(|p| collapse_ws(p).to_lowercase())
                .filter(|p| !p.is_empty())
                .map(|p| (p.clone(), crate::fold(&p)))
                .collect(),
            searches: Searches::default(),
        })
    }

    /// Also look for these words and phrases.
    pub fn with_searches(mut self, searches: Searches) -> Self {
        self.searches = searches;
        self
    }
}

impl Default for ExtractOptions {
    fn default() -> Self {
        ExtractOptions::new(
            &[],
            &["nav".into(), "footer".into()],
            &["lorem ipsum".into()],
        )
        .expect("built-in selectors are valid")
    }
}

struct Sels {
    title: Selector,
    meta: Selector,
    canonical: Selector,
    headings: Selector,
    img: Selector,
    form: Selector,
    body: Selector,
    mount: Selector,
    script: Selector,
    noscript: Selector,
}

fn sels() -> &'static Sels {
    static S: OnceLock<Sels> = OnceLock::new();
    S.get_or_init(|| Sels {
        title: sel("title"),
        meta: sel("meta"),
        canonical: sel("link[rel][href]"),
        headings: sel("h1, h2, h3, h4, h5, h6"),
        img: sel("img"),
        form: sel("form"),
        body: sel("body"),
        mount: sel(
            "#root, #app, #__next, #__nuxt, #___gatsby, #svelte, app-root, [ng-version], [data-reactroot]",
        ),
        script: sel("script[src]"),
        noscript: sel("noscript"),
    })
}

fn is_html_element(el: &ElementRef) -> bool {
    &*el.value().name.ns == HTML_NS
}

fn ancestors<'a>(el: &ElementRef<'a>) -> impl Iterator<Item = ElementRef<'a>> {
    el.ancestors()
        .take(MAX_ANCESTORS)
        .filter_map(ElementRef::wrap)
}

fn in_head(el: &ElementRef) -> bool {
    ancestors(el).any(|a| a.value().name() == "head")
}

/// Where on the page an element sits: the nearest landmark around it.
pub(crate) fn position(el: &ElementRef) -> &'static str {
    ancestors(el)
        .find_map(|a| match a.value().name() {
            "nav" => Some("nav"),
            "header" => Some("header"),
            "footer" => Some("footer"),
            "aside" => Some("aside"),
            "head" => Some("head"),
            "main" | "article" => Some("content"),
            _ => None,
        })
        .unwrap_or("content")
}

fn cap(s: String) -> String {
    match s.char_indices().nth(MAX_VALUE_CHARS) {
        Some((i, _)) => s[..i].to_string(),
        None => s,
    }
}

/// Elements that flow inside a line of text, so they don't separate words.
fn is_inline(name: &str) -> bool {
    matches!(
        name,
        "a" | "abbr"
            | "b"
            | "bdi"
            | "bdo"
            | "cite"
            | "code"
            | "data"
            | "dfn"
            | "em"
            | "font"
            | "i"
            | "kbd"
            | "mark"
            | "q"
            | "s"
            | "samp"
            | "small"
            | "span"
            | "strong"
            | "sub"
            | "sup"
            | "time"
            | "u"
            | "var"
            | "wbr"
    )
}

/// Visible text of `root`, with a space between blocks. Walks the tree without recursion, so
/// deeply nested (hostile) pages can't overflow the stack.
pub(crate) fn visible_text(root: ElementRef, include: &[Selector], exclude: &[Selector]) -> String {
    let mut out = String::new();
    let mut skip = None;
    let mut included = u32::from(include.is_empty());
    for edge in root.traverse() {
        match edge {
            Edge::Open(node) => {
                if skip.is_some() {
                    continue;
                }
                match node.value() {
                    Node::Text(t) if included > 0 => out.push_str(t),
                    Node::Element(e) => {
                        let hidden = matches!(
                            e.name(),
                            "script" | "style" | "noscript" | "template" | "head"
                        );
                        let el = ElementRef::wrap(node).expect("element node");
                        if hidden || exclude.iter().any(|s| s.matches(&el)) {
                            skip = Some(node.id());
                            out.push(' ');
                            continue;
                        }
                        if include.iter().any(|s| s.matches(&el)) {
                            included += 1;
                        }
                        if !is_inline(e.name()) {
                            out.push(' ');
                        }
                    }
                    _ => {}
                }
            }
            Edge::Close(node) => {
                if let Some(id) = skip {
                    if id == node.id() {
                        skip = None;
                    }
                    continue;
                }
                if let Some(el) = ElementRef::wrap(node) {
                    if include.iter().any(|s| s.matches(&el)) {
                        included -= 1;
                    }
                    if !is_inline(el.value().name()) {
                        out.push(' ');
                    }
                }
            }
        }
    }
    collapse_ws(&out)
}

fn heading(el: &ElementRef) -> Heading {
    let level = el.value().name().as_bytes()[1] - b'0';
    let text = visible_text(*el, &[], &[]);
    if !text.is_empty() {
        return Heading {
            level,
            text: cap(text),
            alt_only: false,
        };
    }
    let alt = el
        .select(&sels().img)
        .filter_map(|i| i.value().attr("alt"))
        .collect::<Vec<_>>()
        .join(" ");
    let alt = cap(collapse_ws(&alt));
    Heading {
        level,
        alt_only: !alt.is_empty(),
        text: alt,
    }
}

/// Crawlers whose own robots meta tag we record besides the general `robots`.
fn is_robots_name(name: &str) -> bool {
    matches!(
        name,
        "robots"
            | "googlebot"
            | "googlebot-news"
            | "bingbot"
            | "msnbot"
            | "slurp"
            | "duckduckbot"
            | "baiduspider"
            | "yandex"
            | "applebot"
            | "spidercraft"
    )
}

fn image_source(el: &ElementRef) -> String {
    let v = el.value();
    let src = v
        .attr("src")
        .filter(|s| !s.trim().is_empty())
        .or_else(|| v.attr("srcset").and_then(|s| s.split_whitespace().next()))
        .or_else(|| v.attr("data-src"))
        .unwrap_or("(no address)")
        .trim();
    // Inline images carry the whole file in the address; the start is enough to recognise one.
    if src.starts_with("data:") {
        src.chars().take(60).collect::<String>() + "…"
    } else {
        cap(src.to_string())
    }
}

pub(crate) fn extract(
    doc: &Html,
    structure: StructureFacts,
    base: &Url,
    page_url: &Url,
    opts: &ExtractOptions,
) -> PageFacts {
    let s = sels();
    let mut f = PageFacts {
        structure,
        ..Default::default()
    };
    f.titles = doc
        .select(&s.title)
        .filter(is_html_element)
        .map(|t| Placed {
            text: cap(collapse_ws(&t.text().collect::<String>())),
            in_head: in_head(&t),
        })
        .collect();
    for meta in doc.select(&s.meta) {
        let v = meta.value();
        let content = v.attr("content").unwrap_or("");
        let text = || cap(collapse_ws(content));
        if v.attr("http-equiv")
            .is_some_and(|h| h.trim().eq_ignore_ascii_case("content-security-policy"))
        {
            f.meta_csp = true;
        }
        let Some(name) = v.attr("name").map(|n| n.trim().to_ascii_lowercase()) else {
            continue;
        };
        match name.as_str() {
            "description" => f.descriptions.push(Placed {
                text: text(),
                in_head: in_head(&meta),
            }),
            "keywords" if f.keywords.is_none() => f.keywords = Some(text()),
            "referrer" => f.meta_referrer = Some(content.trim().to_ascii_lowercase()),
            n if is_robots_name(n) => f.robots.push(RobotsMeta {
                content: text(),
                in_head: in_head(&meta),
                name,
            }),
            _ => {}
        }
    }
    for link in doc.select(&s.canonical) {
        let v = link.value();
        let is_canonical = v.attr("rel").is_some_and(|r| {
            r.split_ascii_whitespace()
                .any(|t| t.eq_ignore_ascii_case("canonical"))
        });
        if is_canonical {
            let raw = v.attr("href").unwrap_or("").trim();
            f.canonicals.push(CanonicalFact {
                raw: cap(raw.to_string()),
                url: resolve(base, raw).map(|u| u.to_string()),
                in_head: in_head(&link),
                http: false,
            });
        }
    }
    f.headings = doc
        .select(&s.headings)
        .take(MAX_HEADINGS)
        .map(|h| heading(&h))
        .collect();
    f.images = doc
        .select(&s.img)
        .map(|i| ImageFact {
            src: image_source(&i),
            alt: i.value().attr("alt").map(|a| cap(collapse_ws(a))),
            has_width: i.value().attr("width").is_some(),
            has_height: i.value().attr("height").is_some(),
        })
        .collect();
    f.forms = doc
        .select(&s.form)
        .map(|form| {
            let action = form.value().attr("action").unwrap_or("").trim();
            FormFact {
                url: if action.is_empty() {
                    Some(page_url.to_string())
                } else {
                    resolve(base, action).map(|u| u.to_string())
                },
            }
        })
        .collect();
    f.read_social = true;
    f.hreflangs = social::hreflangs(doc, base);
    f.share_tags = social::share_tags(doc);
    f.structured = social::structured(doc);

    if let Some(body) = doc.select(&s.body).next() {
        let text = visible_text(body, &opts.include, &opts.exclude);
        f.word_count = text
            .split(' ')
            .filter(|w| w.chars().any(char::is_alphanumeric))
            .count() as u32;
        let folded = crate::fold(&text);
        f.placeholder = opts
            .placeholder_phrases
            .iter()
            .find(|(_, p)| folded.contains(p.as_str()))
            .map(|(p, _)| p.clone());
        if f.word_count < SHORT_PAGE_WORDS {
            f.short_text = Some(cap(text));
        }
    }
    f.read_ai = true;
    f.app_shell = app_shell(doc, f.word_count);
    f
}

/// Below this many words, a page whose app element is empty shows nothing without JavaScript.
const APP_SHELL_WORDS: u32 = 50;
/// Without an empty app element, a <noscript> that asks for JavaScript only counts on a page
/// with fewer words than this, and many scripts only on one with fewer than [`BARE_WORDS`].
const NOSCRIPT_WORDS: u32 = 20;
const BARE_WORDS: u32 = 5;

/// Why a page with almost no text seems to be filled in by JavaScript: the empty element such
/// apps mount in, a <noscript> that asks for JavaScript, or many scripts around next to no
/// text. A page rendered on the server has its text inside the app element, so it isn't one.
fn app_shell(doc: &Html, words: u32) -> Option<String> {
    if words >= APP_SHELL_WORDS {
        return None;
    }
    let s = sels();
    let scripts = doc.select(&s.script).count();
    let mut why = Vec::new();
    let empty = doc
        .select(&s.mount)
        .find(|m| m.text().all(|t| t.trim().is_empty()));
    if let Some(m) = empty {
        let v = m.value();
        why.push(match v.id() {
            Some(id) => format!("#{id} is empty"),
            None => format!("<{}> is empty", v.name()),
        });
    }
    let asks = words < NOSCRIPT_WORDS
        && doc.select(&s.noscript).any(|n| {
            n.text()
                .collect::<String>()
                .to_ascii_lowercase()
                .contains("javascript")
        });
    if asks {
        why.push("<noscript> asks for JavaScript".into());
    }
    if why.is_empty() && !(scripts >= 3 && words < BARE_WORDS) {
        return None;
    }
    if scripts > 0 {
        why.push(format!("{scripts} script files"));
    }
    Some(why.join(", "))
}

/// Recognise a file by its first bytes. `None` means unknown, not wrong.
pub fn sniff_type(body: &[u8]) -> Option<&'static str> {
    const MAGIC: [(&[u8], &str); 6] = [
        (b"\x89PNG\r\n\x1a\n", "image/png"),
        (b"\xff\xd8\xff", "image/jpeg"),
        (b"GIF87a", "image/gif"),
        (b"GIF89a", "image/gif"),
        (b"%PDF-", "application/pdf"),
        (b"PK\x03\x04", "application/zip"),
    ];
    if let Some((_, t)) = MAGIC.iter().find(|(m, _)| body.starts_with(m)) {
        return Some(t);
    }
    if body.len() >= 12 && body.starts_with(b"RIFF") && &body[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    let start = String::from_utf8_lossy(&body[..body.len().min(512)]).to_ascii_lowercase();
    let start = start.trim_start_matches('\u{feff}').trim_start();
    if start.starts_with("<!doctype html") || start.starts_with("<html") {
        return Some("text/html");
    }
    if start.starts_with("<svg") || (start.starts_with("<?xml") && start.contains("<svg")) {
        return Some("image/svg+xml");
    }
    None
}

/// One `X-Robots-Tag` header: the crawler it names (if any) and its directives.
pub fn parse_x_robots(value: &str) -> (Option<String>, String) {
    const WITH_COLON: [&str; 4] = [
        "unavailable_after",
        "max-snippet",
        "max-image-preview",
        "max-video-preview",
    ];
    let v = value.trim();
    if let Some((prefix, rest)) = v.split_once(':') {
        let p = prefix.trim().to_ascii_lowercase();
        if !p.contains([',', ' ']) && !WITH_COLON.contains(&p.as_str()) {
            return (Some(p), rest.trim().to_string());
        }
    }
    (None, v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts_with(html: &str, opts: &ExtractOptions) -> PageFacts {
        let url = Url::parse("http://site.test/dir/page.html").unwrap();
        crate::parse_html(html, &url, opts).facts
    }

    fn facts(html: &str) -> PageFacts {
        facts_with(html, &ExtractOptions::default())
    }

    #[test]
    fn titles_and_meta_know_where_they_ended_up() {
        let f = facts(
            "<html><head><title> One  title </title><meta name=Description content=' A  text '>\
             <meta name=googlebot content=noindex></head>\
             <body><svg><title>icon</title></svg><meta name=description content=late></body></html>",
        );
        assert_eq!(f.titles.len(), 1, "an SVG title is not a page title");
        assert_eq!(f.titles[0].text, "One title");
        assert!(f.titles[0].in_head);
        assert_eq!(f.descriptions[0].text, "A text");
        assert!(f.descriptions[0].in_head && !f.descriptions[1].in_head);
        assert_eq!(f.robots[0].name, "googlebot");
        // A stray element closes the head early, so what follows lands in the body.
        let f = facts("<html><head><div></div><title>t</title></head><body></body></html>");
        assert!(!f.titles[0].in_head);
    }

    #[test]
    fn headings_keep_order_and_alt_text() {
        let f = facts("<h2>B</h2><h1><img alt='Logo text'></h1><h3> C <b>d</b></h3><h1></h1>");
        let got: Vec<_> = f
            .headings
            .iter()
            .map(|h| (h.level, h.text.as_str(), h.alt_only))
            .collect();
        assert_eq!(
            got,
            [
                (2, "B", false),
                (1, "Logo text", true),
                (3, "C d", false),
                (1, "", false)
            ]
        );
        assert_eq!(f.first_heading(1), Some("Logo text"));
    }

    #[test]
    fn counts_words_in_the_content_area_only() {
        let html = "<body><nav>skip these words</nav><main><p>one tw<b>o</b></p><p>three</p>\
                    <script>not words</script><div class=ad>buy now</div> – </main><footer>skip</footer></body>";
        assert_eq!(facts(html).word_count, 5);
        let o = ExtractOptions::new(&[], &["nav, footer, .ad".into()], &[]).unwrap();
        assert_eq!(facts_with(html, &o).word_count, 3);
        let o = ExtractOptions::new(&["main p".into()], &[], &[]).unwrap();
        assert_eq!(facts_with(html, &o).word_count, 3);
        assert!(ExtractOptions::new(&["<<".into()], &[], &[]).is_err());
        assert_eq!(
            facts("<p>Lorem\n IPSUM dolor</p>").placeholder.as_deref(),
            Some("lorem ipsum")
        );
    }

    #[test]
    fn images_forms_and_canonicals() {
        let f = facts(
            "<head><link rel=canonical href='/c#x'></head><body><img src=a.png><img src=b.png alt='' width=1 height=1>\
             <form action='http://other.test/go'></form><form></form></body>",
        );
        assert_eq!(f.images[0].alt, None);
        assert_eq!(f.images[1].alt.as_deref(), Some(""));
        assert!(f.images[1].has_width && !f.images[0].has_height);
        assert_eq!(f.forms[0].url.as_deref(), Some("http://other.test/go"));
        assert_eq!(
            f.forms[1].url.as_deref(),
            Some("http://site.test/dir/page.html")
        );
        assert_eq!(f.canonicals[0].url.as_deref(), Some("http://site.test/c#x"));
        assert!(f.canonicals[0].in_head);
    }

    #[test]
    fn extreme_nesting_is_refused_quickly() {
        let url = Url::parse("http://site.test/").unwrap();
        let nested = |n: usize| {
            let html = format!("<body>{}deep word{}", "<div>".repeat(n), "</div>".repeat(n));
            crate::parse_html(&html, &url, &ExtractOptions::default())
        };
        let ok = nested(1_000);
        assert!(!ok.too_deep);
        assert_eq!(ok.facts.word_count, 2);
        // Building this tree would take minutes; the scan alone takes milliseconds.
        assert!(nested(200_000).too_deep);
        // Many siblings with omitted end tags are not deep.
        let url2 = Url::parse("http://site.test/").unwrap();
        let list = format!("<ul>{}</ul>", "<li>item".repeat(20_000));
        assert!(!crate::parse_html(&list, &url2, &ExtractOptions::default()).too_deep);
    }

    #[test]
    fn sniffs_types_and_splits_x_robots() {
        assert_eq!(sniff_type(b"\x89PNG\r\n\x1a\n123"), Some("image/png"));
        assert_eq!(sniff_type(b"\n <!DOCTYPE HTML><p>"), Some("text/html"));
        assert_eq!(sniff_type(b"body{color:red}"), None);
        assert_eq!(
            parse_x_robots("googlebot: noindex, nofollow"),
            (Some("googlebot".into()), "noindex, nofollow".into())
        );
        assert_eq!(parse_x_robots("max-snippet: 5").0, None);
        assert_eq!(parse_x_robots("noindex, max-snippet:5").0, None);
    }

    #[test]
    fn a_page_built_by_javascript_is_told_from_a_short_one() {
        let shell = |body: &str| facts(&format!("<html><body>{body}</body></html>")).app_shell;
        let scripts =
            "<script src=a.js></script><script src=b.js></script><script src=c.js></script>";
        assert_eq!(
            shell("<div id=root></div><script src=app.js></script>").as_deref(),
            Some("#root is empty, 1 script files")
        );
        assert!(shell("<noscript>Please enable JavaScript.</noscript>").is_some());
        assert!(shell(scripts).is_some());
        // Rendered on the server: the text is inside the app element.
        assert_eq!(
            shell(
                "<div id=app><h1>Log in</h1><button>Log in</button></div><script src=app.js></script>"
            ),
            None
        );
        assert_eq!(
            shell(&format!("<p>Five words are here now.</p>{scripts}")),
            None
        );
        assert_eq!(shell("<p>A short page.</p>"), None);
    }
}
