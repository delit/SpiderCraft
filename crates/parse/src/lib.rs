//! HTML and HTTP header parsing: decoding, link discovery and basic page facts.
//!
//! Pages are parsed with an HTML5-compliant parser (html5ever via `scraper`), so the tree is
//! the one a browser would build. Crawled content is treated as untrusted data: it is only
//! read, never executed.

mod access;
mod facts;
mod pixel;
mod rendered;
pub mod robots;
mod search;
mod social;
mod structure;

pub use access::{AccessFact, scan as scan_access};
pub use facts::{
    CanonicalFact, ExtractOptions, FormFact, Heading, ImageFact, PageFacts, Placed, RobotsMeta,
    parse_x_robots, sniff_type,
};
pub use pixel::{DESCRIPTION_FONT_PX, TITLE_FONT_PX, text_width_px};
pub use rendered::RenderFacts;
pub use search::{
    MAX_KEPT, MAX_SEARCHES, Match, SearchHits, SearchPlace, SearchRule, Searches, search_html,
};
pub use social::{HreflangFact, ShareTag, StructuredFact, is_entity_type};
pub use structure::{StructureFacts, scan_structure};

use encoding_rs::Encoding;
use scraper::{ElementRef, Html, Selector};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use url::Url;

/// How a link was found. Each kind can be switched on or off for storing and crawling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinkKind {
    Hyperlink,
    Image,
    Css,
    Script,
    Canonical,
    Pagination,
    Hreflang,
    MetaRefresh,
    Iframe,
}

impl LinkKind {
    pub fn as_str(self) -> &'static str {
        match self {
            LinkKind::Hyperlink => "hyperlink",
            LinkKind::Image => "image",
            LinkKind::Css => "css",
            LinkKind::Script => "script",
            LinkKind::Canonical => "canonical",
            LinkKind::Pagination => "pagination",
            LinkKind::Hreflang => "hreflang",
            LinkKind::MetaRefresh => "meta_refresh",
            LinkKind::Iframe => "iframe",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FoundLink {
    pub kind: LinkKind,
    /// The attribute value exactly as written.
    pub raw: String,
    /// Resolved absolute URL (http/https only); `None` if it could not be resolved.
    pub url: Option<Url>,
    pub anchor: Option<String>,
    pub alt: Option<String>,
    /// For hyperlinks without text and alt text: the name given by `aria-labelledby`,
    /// `aria-label` or `title`.
    pub label: Option<String>,
    pub rel: Option<String>,
    pub target: Option<String>,
    /// `rel` contains nofollow, sponsored or ugc.
    pub nofollow_rel: bool,
    /// Nearest landmark: head, header, nav, content, aside, footer, or `http` for a header.
    pub position: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParsedPage {
    pub titles: Vec<String>,
    /// Contents of every `<meta name="robots">`.
    pub meta_robots: Vec<String>,
    pub canonicals: Vec<String>,
    pub links: Vec<FoundLink>,
    /// Input for the SEO checks.
    pub facts: PageFacts,
    /// What the searches found, if there are any.
    pub hits: Vec<SearchHits>,
    /// Elements are nested beyond [`MAX_NESTING`]; nothing else was read from the page.
    pub too_deep: bool,
}

/// Deepest nesting we build a tree for. Tree building takes time proportional to the square of
/// the depth, so a hostile page could stall a crawl. Browsers stop at about 512 levels.
pub const MAX_NESTING: u32 = 5_000;

impl ParsedPage {
    /// Page-level nofollow from meta robots (`nofollow` or `none`).
    pub fn meta_nofollow(&self) -> bool {
        self.meta_robots
            .iter()
            .any(|c| directives_contain_nofollow(c))
    }
}

/// True if a robots directive string (meta or header) contains `nofollow` or `none`.
pub fn directives_contain_nofollow(value: &str) -> bool {
    value
        .split(',')
        .map(|d| d.trim().to_ascii_lowercase())
        .any(|d| d == "nofollow" || d == "none")
}

/// Decode a response body to text. Order: BOM, `charset` in the Content-Type header,
/// `<meta charset>` / `http-equiv` in the first 1024 bytes, then UTF-8. Invalid byte
/// sequences become U+FFFD. Returns the text and the encoding name used.
pub fn decode_body(bytes: &[u8], content_type: Option<&str>) -> (String, &'static str) {
    if let Some((enc, bom_len)) = Encoding::for_bom(bytes) {
        let (text, _) = enc.decode_without_bom_handling(&bytes[bom_len..]);
        return (text.into_owned(), enc.name());
    }
    let enc = content_type
        .and_then(charset_from_content_type)
        .and_then(|l| Encoding::for_label(l.as_bytes()))
        .or_else(|| sniff_meta_charset(&bytes[..bytes.len().min(1024)]))
        .unwrap_or(encoding_rs::UTF_8);
    // A page declared as UTF-16 but without a BOM is almost always mislabelled; HTML says
    // to treat it as UTF-8.
    let enc = if enc == encoding_rs::UTF_16LE || enc == encoding_rs::UTF_16BE {
        encoding_rs::UTF_8
    } else {
        enc
    };
    let (text, _) = enc.decode_without_bom_handling(bytes);
    (text.into_owned(), enc.name())
}

fn charset_from_content_type(ct: &str) -> Option<String> {
    ct.split(';').skip(1).find_map(|p| {
        let (k, v) = p.split_once('=')?;
        k.trim()
            .eq_ignore_ascii_case("charset")
            .then(|| v.trim().trim_matches(['"', '\'']).to_string())
    })
}

fn sniff_meta_charset(head: &[u8]) -> Option<&'static Encoding> {
    let text = String::from_utf8_lossy(head).to_ascii_lowercase();
    let mut search = text.as_str();
    while let Some(pos) = search.find("charset") {
        let rest = search[pos + 7..].trim_start();
        if let Some(rest) = rest.strip_prefix('=') {
            let rest = rest.trim_start().trim_start_matches(['"', '\'']);
            let label: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
                .collect();
            if let Some(enc) = Encoding::for_label(label.as_bytes()) {
                return Some(enc);
            }
        }
        search = &search[pos + 7..];
    }
    None
}

/// Collapse runs of whitespace to single spaces and trim.
pub fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text as it is compared with a phrase: small letters, straight apostrophes, single spaces, and
/// no difference between the Turkish i with and without a dot, whose capitals are easily mixed up.
pub fn fold(s: &str) -> String {
    let small = s.to_lowercase().replace('’', "'").replace('ı', "i");
    collapse_ws(&small.replace('\u{307}', ""))
}

fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("valid built-in selector")
}

struct Selectors {
    base: Selector,
    meta: Selector,
    link: Selector,
    anchors: Selector,
    img: Selector,
    script: Selector,
    iframe: Selector,
}

fn selectors() -> &'static Selectors {
    static S: OnceLock<Selectors> = OnceLock::new();
    S.get_or_init(|| Selectors {
        base: sel("base[href]"),
        meta: sel("meta"),
        link: sel("link[href]"),
        anchors: sel("a[href], area[href]"),
        img: sel("img"),
        script: sel("script[src]"),
        iframe: sel("iframe[src]"),
    })
}

fn resolve(base: &Url, raw: &str) -> Option<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let url = base.join(trimmed).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(url)
}

fn rel_tokens(rel: Option<&str>) -> Vec<String> {
    rel.map(|r| {
        r.split_ascii_whitespace()
            .map(|t| t.to_ascii_lowercase())
            .collect()
    })
    .unwrap_or_default()
}

fn is_nofollow_rel(tokens: &[String]) -> bool {
    tokens
        .iter()
        .any(|t| t == "nofollow" || t == "sponsored" || t == "ugc")
}

/// Text of an element for use as anchor text, plus alt text of images inside it.
fn anchor_text(el: &ElementRef) -> (String, Option<String>) {
    // Blocks inside a link, such as a heading and a text, are kept apart by a space.
    let text = facts::visible_text(*el, &[], &[]);
    // An image map's <area> carries its own alt text.
    let alt = el
        .value()
        .attr("alt")
        .filter(|_| el.value().name() == "area")
        .or_else(|| {
            el.select(&selectors().img)
                .find_map(|img| img.value().attr("alt"))
        })
        .map(collapse_ws);
    (text, alt)
}

/// The text with collapsed spaces, or `None` if nothing is left.
fn filled(s: &str) -> Option<String> {
    Some(collapse_ws(s)).filter(|t| !t.is_empty())
}

/// Name of a link that has neither text nor alt text, the way assistive technology finds it:
/// `aria-labelledby`, then `aria-label` on the link or on something inside it, then `title`.
/// `name_of` gives the name of the element with a certain id.
fn hidden_label(el: &ElementRef, name_of: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let labelled_by = el.value().attr("aria-labelledby").and_then(|ids| {
        let names: Vec<_> = ids.split_ascii_whitespace().filter_map(name_of).collect();
        filled(&names.join(" "))
    });
    labelled_by
        .or_else(|| {
            el.descendent_elements()
                .filter_map(|e| e.value().attr("aria-label"))
                .find_map(filled)
        })
        .or_else(|| el.value().attr("title").and_then(filled))
}

/// Parse the URL out of a refresh value such as `5; url=/next` (meta or HTTP header).
pub fn parse_refresh(content: &str) -> Option<String> {
    let (_, rest) = content.split_once([';', ','])?;
    let rest = rest.trim_start();
    let rest = if rest.len() >= 3 && rest[..3].eq_ignore_ascii_case("url") {
        rest[3..].trim_start().strip_prefix('=')?.trim_start()
    } else {
        rest
    };
    let rest = rest.trim();
    let unquoted = rest
        .strip_prefix(['"', '\''])
        .map(|r| r.trim_end_matches(['"', '\'']))
        .unwrap_or(rest);
    (!unquoted.is_empty()).then(|| unquoted.to_string())
}

/// Parse an HTTP `Link` header into `(raw target, rel value)` pairs.
pub fn parse_link_header(value: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find('<') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('>') else { break };
        let target = after[..end].trim().to_string();
        let tail = &after[end + 1..];
        let params_end = tail.find('<').unwrap_or(tail.len());
        let params = tail[..params_end].trim().trim_end_matches(',');
        let rel = params
            .split(';')
            .filter_map(|p| p.split_once('='))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case("rel"))
            .map(|(_, v)| v.trim().trim_matches('"').to_ascii_lowercase());
        if let Some(rel) = rel {
            out.push((target, rel));
        }
        rest = &tail[params_end..];
    }
    out
}

/// Parse an HTML document fetched from `page_url`.
pub fn parse_html(html: &str, page_url: &Url, opts: &ExtractOptions) -> ParsedPage {
    let structure = scan_structure(html);
    if structure.max_depth > MAX_NESTING {
        return ParsedPage {
            too_deep: true,
            ..Default::default()
        };
    }
    let doc = Html::parse_document(html);
    let s = selectors();
    let base = doc
        .select(&s.base)
        .next()
        .and_then(|b| b.value().attr("href"))
        .and_then(|h| page_url.join(h.trim()).ok())
        .unwrap_or_else(|| page_url.clone());

    let mut facts = facts::extract(&doc, structure, &base, page_url, opts);
    facts.access = access::scan(&doc);
    let mut page = ParsedPage {
        titles: facts.titles.iter().map(|t| t.text.clone()).collect(),
        facts,
        hits: opts.searches.run(html, &doc, opts),
        ..Default::default()
    };

    // Built on first use: few pages name their links by reference. The first of equal ids counts.
    let ids: OnceCell<HashMap<&str, ElementRef>> = OnceCell::new();
    let name_of = |id: &str| {
        let map = ids.get_or_init(|| {
            let mut map = HashMap::new();
            for e in doc.root_element().descendent_elements() {
                if let Some(id) = e.value().attr("id") {
                    map.entry(id).or_insert(e);
                }
            }
            map
        });
        let e = map.get(id)?;
        let label = e.value().attr("aria-label").and_then(filled);
        label.or_else(|| filled(&e.text().collect::<String>()))
    };

    let push = |page: &mut ParsedPage, kind: LinkKind, raw: &str, el: Option<&ElementRef>| {
        let rel = el.and_then(|e| e.value().attr("rel")).map(str::to_string);
        let tokens = rel_tokens(rel.as_deref());
        let (anchor, alt) = match (kind, el) {
            (LinkKind::Hyperlink, Some(e)) => {
                let (t, a) = anchor_text(e);
                (Some(t), a)
            }
            (LinkKind::Image, Some(e)) => (None, e.value().attr("alt").map(collapse_ws)),
            _ => (None, None),
        };
        let nameless = anchor.as_deref() == Some("") && alt.as_deref().unwrap_or("").is_empty();
        page.links.push(FoundLink {
            label: el
                .filter(|_| nameless)
                .and_then(|e| hidden_label(e, &name_of)),
            kind,
            raw: raw.to_string(),
            url: resolve(&base, raw),
            anchor,
            alt,
            rel,
            target: el
                .and_then(|e| e.value().attr("target"))
                .map(str::to_string),
            nofollow_rel: is_nofollow_rel(&tokens),
            position: el.map_or("head", facts::position),
        });
    };

    for meta in doc.select(&s.meta) {
        let v = meta.value();
        let name = v.attr("name").map(str::to_ascii_lowercase);
        let http_equiv = v.attr("http-equiv").map(str::to_ascii_lowercase);
        let content = v.attr("content").unwrap_or("");
        if name.as_deref() == Some("robots") {
            page.meta_robots.push(content.trim().to_string());
        }
        if http_equiv.as_deref() == Some("refresh")
            && let Some(target) = parse_refresh(content)
        {
            push(&mut page, LinkKind::MetaRefresh, &target, None);
        }
    }

    for link in doc.select(&s.link) {
        let v = link.value();
        let href = v.attr("href").unwrap_or("");
        let tokens = rel_tokens(v.attr("rel"));
        let has = |t: &str| tokens.iter().any(|x| x == t);
        if has("canonical") {
            page.canonicals.push(href.to_string());
            push(&mut page, LinkKind::Canonical, href, Some(&link));
        } else if has("stylesheet") {
            push(&mut page, LinkKind::Css, href, Some(&link));
        } else if has("next") || has("prev") || has("previous") {
            push(&mut page, LinkKind::Pagination, href, Some(&link));
        } else if has("alternate") && v.attr("hreflang").is_some() {
            push(&mut page, LinkKind::Hreflang, href, Some(&link));
        }
    }

    for a in doc.select(&s.anchors) {
        let href = a.value().attr("href").unwrap_or("");
        push(&mut page, LinkKind::Hyperlink, href, Some(&a));
    }
    for img in doc.select(&s.img) {
        if let Some(src) = img.value().attr("src") {
            push(&mut page, LinkKind::Image, src, Some(&img));
        }
    }
    for script in doc.select(&s.script) {
        let src = script.value().attr("src").unwrap_or("");
        push(&mut page, LinkKind::Script, src, Some(&script));
    }
    for iframe in doc.select(&s.iframe) {
        let src = iframe.value().attr("src").unwrap_or("");
        push(&mut page, LinkKind::Iframe, src, Some(&iframe));
    }
    page
}

/// True if a Content-Type header value denotes HTML.
pub fn is_html(content_type: Option<&str>) -> bool {
    content_type
        .map(|ct| {
            let mime = ct
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            mime == "text/html" || mime == "application/xhtml+xml"
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(html: &str) -> ParsedPage {
        parse_html(
            html,
            &Url::parse("http://site.test/dir/page.html").unwrap(),
            &ExtractOptions::default(),
        )
    }

    #[test]
    fn finds_links_of_each_kind() {
        let p = page(
            r#"<html><head><title> Hello   world </title>
            <link rel="stylesheet" href="/s.css"><link rel="canonical" href="page.html">
            <link rel="next" href="?p=2"><link rel="alternate" hreflang="sv" href="/sv/">
            <meta http-equiv="refresh" content="3; URL='/moved'"><script src="app.js"></script></head>
            <body><a href="a.html" rel="NoFollow" target="_blank">A <b>link</b></a>
            <a href="/b"><img src="i.png" alt="Logo"></a><a href="mailto:x@y.z">mail</a>
            <iframe src="//other.test/f"></iframe></body></html>"#,
        );
        assert_eq!(p.titles, vec!["Hello world"]);
        let kinds: Vec<_> = p
            .links
            .iter()
            .map(|l| (l.kind, l.url.as_ref().map(|u| u.to_string())))
            .collect();
        assert!(kinds.contains(&(LinkKind::Css, Some("http://site.test/s.css".into()))));
        assert!(kinds.contains(&(
            LinkKind::Canonical,
            Some("http://site.test/dir/page.html".into())
        )));
        assert!(kinds.contains(&(
            LinkKind::Pagination,
            Some("http://site.test/dir/page.html?p=2".into())
        )));
        assert!(kinds.contains(&(LinkKind::Hreflang, Some("http://site.test/sv/".into()))));
        assert!(kinds.contains(&(LinkKind::MetaRefresh, Some("http://site.test/moved".into()))));
        assert!(kinds.contains(&(LinkKind::Script, Some("http://site.test/dir/app.js".into()))));
        assert!(kinds.contains(&(LinkKind::Iframe, Some("http://other.test/f".into()))));
        assert!(kinds.contains(&(LinkKind::Image, Some("http://site.test/dir/i.png".into()))));
        let a = p.links.iter().find(|l| l.raw == "a.html").unwrap();
        assert!(a.nofollow_rel);
        assert_eq!(a.anchor.as_deref(), Some("A link"));
        assert_eq!(a.target.as_deref(), Some("_blank"));
        let b = p.links.iter().find(|l| l.raw == "/b").unwrap();
        assert_eq!(b.alt.as_deref(), Some("Logo"));
        let card = page("<a href=c><h3>Course</h3><p>For be<b>ginn</b>ers</p></a>");
        assert_eq!(
            card.links[0].anchor.as_deref(),
            Some("Course For beginners")
        );
        let mail = p
            .links
            .iter()
            .find(|l| l.raw.starts_with("mailto"))
            .unwrap();
        assert!(mail.url.is_none(), "non-http schemes are not crawlable");
    }

    #[test]
    fn honours_base_href_and_meta_robots() {
        let p = page(
            r#"<head><base href="/root/"><meta name="ROBOTS" content="noindex, NoFollow"></head><a href="x">x</a>"#,
        );
        assert_eq!(
            p.links[0].url.as_ref().unwrap().as_str(),
            "http://site.test/root/x"
        );
        assert!(p.meta_nofollow());
        assert!(directives_contain_nofollow("none"));
        assert!(!directives_contain_nofollow("noindex"));
    }

    #[test]
    fn decodes_declared_and_broken_encodings() {
        let latin1 = b"<p>R\xe4ksm\xf6rg\xe5s</p>";
        let (t, e) = decode_body(latin1, Some("text/html; charset=ISO-8859-1"));
        assert_eq!(e, "windows-1252");
        assert!(t.contains("Räksmörgås"));
        let (t, e) = decode_body(
            b"<meta charset=\"iso-8859-1\"><p>\xe5</p>",
            Some("text/html"),
        );
        assert_eq!(e, "windows-1252");
        assert!(t.contains('å'));
        let (t, e) = decode_body(b"<p>ok \xff\xfe broken</p>", None);
        assert_eq!(e, "UTF-8");
        assert!(t.contains('\u{FFFD}'));
    }

    #[test]
    fn parses_refresh_and_link_headers() {
        assert_eq!(parse_refresh("0;url=/a").as_deref(), Some("/a"));
        assert_eq!(
            parse_refresh("5; URL = 'http://x.test/b'").as_deref(),
            Some("http://x.test/b")
        );
        assert_eq!(parse_refresh("5"), None);
        let l = parse_link_header(
            r#"<https://x.test/c>; rel="canonical", <https://x.test/p2>; rel=next"#,
        );
        assert_eq!(
            l,
            vec![
                ("https://x.test/c".to_string(), "canonical".to_string()),
                ("https://x.test/p2".to_string(), "next".to_string())
            ]
        );
    }

    #[test]
    fn recognises_html_content_types() {
        assert!(is_html(Some("text/html; charset=utf-8")));
        assert!(is_html(Some("application/xhtml+xml")));
        assert!(!is_html(Some("text/css")));
        assert!(!is_html(None));
    }
}
