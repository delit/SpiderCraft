//! What a page tells about itself to other services: its language versions (hreflang), how it
//! looks when shared (Open Graph and similar tags) and machine-readable descriptions
//! (structured data as JSON-LD, microdata or RDFa).
//!
//! JSON-LD is only read as data with a JSON parser; nothing in it is ever run.

use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;
use url::Url;

/// More than this many of one kind are not kept; a page can repeat a tag endlessly.
const MAX_KEPT: usize = 100;
const MAX_TEXT_CHARS: usize = 500;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HreflangFact {
    /// The language code as written.
    pub lang: String,
    pub url: Option<String>,
    pub in_head: bool,
}

/// One Open Graph (`og:…`) or similar sharing tag.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShareTag {
    /// Lower case, such as `og:title`.
    pub key: String,
    pub value: String,
}

/// One block of structured data.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StructuredFact {
    /// `json-ld`, `microdata` or `rdfa`.
    pub format: String,
    /// The types it describes, such as `Article`.
    pub types: Vec<String>,
    /// What is wrong with it, if anything.
    pub problem: Option<String>,
}

struct Sels {
    hreflang: Selector,
    meta: Selector,
    json_ld: Selector,
    microdata: Selector,
    rdfa: Selector,
}

fn sels() -> &'static Sels {
    static S: OnceLock<Sels> = OnceLock::new();
    S.get_or_init(|| Sels {
        hreflang: crate::sel("link[hreflang]"),
        meta: crate::sel("meta[property], meta[name]"),
        json_ld: crate::sel("script[type]"),
        microdata: crate::sel("[itemscope]"),
        rdfa: crate::sel("[typeof]"),
    })
}

fn cut(text: &str) -> String {
    let text = crate::collapse_ws(text);
    match text.char_indices().nth(MAX_TEXT_CHARS) {
        Some((i, _)) => text[..i].to_string(),
        None => text,
    }
}

fn in_head(el: &ElementRef) -> bool {
    el.ancestors()
        .filter_map(ElementRef::wrap)
        .any(|a| a.value().name() == "head")
}

pub(crate) fn hreflangs(doc: &Html, base: &Url) -> Vec<HreflangFact> {
    doc.select(&sels().hreflang)
        .filter(|l| {
            l.value().attr("rel").is_some_and(|r| {
                r.split_ascii_whitespace()
                    .any(|t| t.eq_ignore_ascii_case("alternate"))
            })
        })
        .take(MAX_KEPT)
        .map(|l| HreflangFact {
            lang: cut(l.value().attr("hreflang").unwrap_or("")),
            url: l
                .value()
                .attr("href")
                .and_then(|h| crate::resolve(base, h.trim()))
                .map(|u| u.to_string()),
            in_head: in_head(&l),
        })
        .collect()
}

pub(crate) fn share_tags(doc: &Html) -> Vec<ShareTag> {
    let mut out = Vec::new();
    for m in doc.select(&sels().meta) {
        let v = m.value();
        let key = v
            .attr("property")
            .or_else(|| v.attr("name"))
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if (key.starts_with("og:") || key.starts_with("twitter:")) && out.len() < MAX_KEPT {
            out.push(ShareTag {
                key,
                value: cut(v.attr("content").unwrap_or("")),
            });
        }
    }
    out
}

/// The types named by `@type`, which may be one name or a list.
fn types_of(v: &Value) -> Vec<String> {
    match v.get("@type") {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|t| t.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

fn json_ld(text: &str) -> StructuredFact {
    let mut fact = StructuredFact {
        format: "json-ld".into(),
        ..Default::default()
    };
    let value: Value = match serde_json::from_str(text.trim()) {
        Ok(v) => v,
        Err(e) => {
            fact.problem = Some(format!("not valid JSON: {e}"));
            return fact;
        }
    };
    // The items are the block itself, a list of them, or the list under `@graph`.
    let items: Vec<&Value> = match &value {
        Value::Array(a) => a.iter().collect(),
        Value::Object(o) => match o.get("@graph") {
            Some(Value::Array(g)) => g.iter().collect(),
            _ => vec![&value],
        },
        _ => {
            fact.problem = Some("not an object or a list of objects".into());
            return fact;
        }
    };
    for item in items {
        let types = types_of(item);
        if types.is_empty() && fact.problem.is_none() {
            fact.problem = Some("an item has no @type".into());
        }
        fact.types.extend(types);
    }
    fact
}

pub(crate) fn structured(doc: &Html) -> Vec<StructuredFact> {
    let s = sels();
    let mut out = Vec::new();
    for script in doc.select(&s.json_ld) {
        let kind = script.value().attr("type").unwrap_or("").trim();
        if kind.eq_ignore_ascii_case("application/ld+json") {
            out.push(json_ld(&script.text().collect::<String>()));
        }
    }
    // Only outermost microdata items; the ones inside belong to them.
    for item in doc.select(&s.microdata) {
        if item.value().attr("itemprop").is_some() {
            continue;
        }
        let types: Vec<String> = item
            .value()
            .attr("itemtype")
            .map(|t| t.split_ascii_whitespace().map(short_type).collect())
            .unwrap_or_default();
        out.push(StructuredFact {
            format: "microdata".into(),
            problem: types
                .is_empty()
                .then(|| "an itemscope without an itemtype".into()),
            types,
        });
    }
    for item in doc.select(&s.rdfa) {
        let inside = item
            .ancestors()
            .filter_map(ElementRef::wrap)
            .any(|a| a.value().attr("typeof").is_some());
        if inside {
            continue;
        }
        let types: Vec<String> = item
            .value()
            .attr("typeof")
            .unwrap_or("")
            .split_ascii_whitespace()
            .map(short_type)
            .collect();
        out.push(StructuredFact {
            format: "rdfa".into(),
            problem: types.is_empty().then(|| "an empty typeof".into()),
            types,
        });
    }
    out.truncate(MAX_KEPT);
    out
}

/// `https://schema.org/Article` becomes `Article`.
fn short_type(t: &str) -> String {
    let t = t.trim_end_matches('/');
    let name = t.rsplit(['/', '#', ':']).next().unwrap_or(t);
    cut(name)
}

#[cfg(test)]
mod tests {
    use crate::{ExtractOptions, parse_html};
    use url::Url;

    fn facts(html: &str) -> crate::PageFacts {
        let url = Url::parse("http://site.test/en/page").unwrap();
        parse_html(html, &url, &ExtractOptions::default()).facts
    }

    #[test]
    fn reads_language_versions_and_sharing_tags() {
        let f = facts(
            "<head><link rel=alternate hreflang=sv href=/sv/page>\
             <link rel='alternate' hreflang='x-default' href='http://site.test/'>\
             <meta property='og:title' content=' Hello '><meta name='twitter:card' content='summary'>\
             <meta name='description' content='not shared'></head>\
             <body><link rel=alternate hreflang=de href=/de/></body>",
        );
        assert!(f.read_social);
        let langs: Vec<_> = f
            .hreflangs
            .iter()
            .map(|h| (h.lang.as_str(), h.url.as_deref().unwrap(), h.in_head))
            .collect();
        assert_eq!(
            langs,
            [
                ("sv", "http://site.test/sv/page", true),
                ("x-default", "http://site.test/", true),
                ("de", "http://site.test/de/", false)
            ]
        );
        let tags: Vec<_> = f
            .share_tags
            .iter()
            .map(|t| (t.key.as_str(), t.value.as_str()))
            .collect();
        assert_eq!(tags, [("og:title", "Hello"), ("twitter:card", "summary")]);
    }

    #[test]
    fn reads_structured_data_in_three_formats() {
        let f = facts(
            r#"<script type="application/ld+json">{"@context":"https://schema.org","@graph":[{"@type":"Organization"},{"@type":["WebPage","FAQPage"]}]}</script>
            <script type="application/ld+json">{"@context":"https://schema.org", "name": "x",}</script>
            <script type="application/ld+json">{"@context":"https://schema.org","name":"x"}</script>
            <div itemscope itemtype="https://schema.org/Product"><span itemprop="offers" itemscope itemtype="https://schema.org/Offer"></span></div>
            <div itemscope></div>
            <p vocab="https://schema.org/" typeof="Person"><span property="name">A</span></p>"#,
        );
        let got: Vec<_> = f
            .structured
            .iter()
            .map(|s| (s.format.as_str(), s.types.join(","), s.problem.is_some()))
            .collect();
        assert_eq!(
            got,
            [
                ("json-ld", "Organization,WebPage,FAQPage".into(), false),
                ("json-ld", String::new(), true),
                ("json-ld", String::new(), true),
                ("microdata", "Product".into(), false),
                ("microdata", String::new(), true),
                ("rdfa", "Person".into(), false),
            ]
        );
        assert!(
            f.structured[1]
                .problem
                .as_ref()
                .unwrap()
                .starts_with("not valid JSON")
        );
        assert_eq!(
            f.structured[2].problem.as_deref(),
            Some("an item has no @type")
        );
    }
}
