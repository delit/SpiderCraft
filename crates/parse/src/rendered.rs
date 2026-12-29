//! What JavaScript changed: a page as the server sent it, compared with the same page after a
//! browser has run its scripts.

use crate::{LinkKind, PageFacts, ParsedPage};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use url::Url;

/// Kept with the facts of a page that a browser was asked to run.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RenderFacts {
    /// Why the page could not be run; its facts are then those of the HTML the server sent.
    pub problem: Option<String>,
    /// Words of content in the HTML the server sent.
    pub sent_words: u32,
    /// Links to the same website that are only there after JavaScript: how many, and the first.
    pub new_links: u32,
    pub new_link: Option<String>,
    /// Title, description or H1 that JavaScript added or changed, each as a line to read.
    pub tags: Vec<String>,
    /// The same for the canonical link and for robots directives.
    pub directives: Vec<String>,
}

impl RenderFacts {
    pub fn failed(problem: String) -> RenderFacts {
        RenderFacts {
            problem: Some(problem),
            ..Default::default()
        }
    }

    pub fn compare(url: &Url, sent: &ParsedPage, done: &ParsedPage) -> RenderFacts {
        let mut out = RenderFacts {
            sent_words: sent.facts.word_count,
            ..Default::default()
        };
        let links = |p: &ParsedPage| -> Vec<String> {
            p.links
                .iter()
                .filter(|l| l.kind == LinkKind::Hyperlink)
                .filter_map(|l| l.url.clone())
                .filter(|u| {
                    u.host_str() == url.host_str() && matches!(u.scheme(), "http" | "https")
                })
                .map(|mut u| {
                    u.set_fragment(None);
                    u.to_string()
                })
                .collect()
        };
        let mut known: HashSet<String> = links(sent).into_iter().collect();
        for l in links(done) {
            if known.insert(l.clone()) {
                out.new_links += 1;
                out.new_link.get_or_insert(l);
            }
        }
        type Read = fn(&PageFacts) -> Option<&str>;
        let title: Read = |f| f.titles.first().map(|t| t.text.as_str());
        let description: Read = |f| f.descriptions.first().map(|t| t.text.as_str());
        let h1: Read = |f| f.first_heading(1);
        for (name, read) in [("title", title), ("description", description), ("H1", h1)] {
            out.tags
                .extend(change(name, read(&sent.facts), read(&done.facts)));
        }
        let canonical: Read = |f| f.canonicals.first().and_then(|c| c.url.as_deref());
        out.directives.extend(change(
            "canonical",
            canonical(&sent.facts),
            canonical(&done.facts),
        ));
        let robots = |f: &PageFacts| {
            let mut all: Vec<String> = f
                .robots
                .iter()
                .map(|r| format!("{}: {}", r.name.to_lowercase(), r.content.to_lowercase()))
                .collect();
            all.sort();
            all.dedup();
            all.join("; ")
        };
        out.directives.extend(change(
            "robots",
            Some(&robots(&sent.facts)),
            Some(&robots(&done.facts)),
        ));
        out
    }
}

fn change(name: &str, sent: Option<&str>, done: Option<&str>) -> Option<String> {
    let (sent, done) = (sent.unwrap_or("").trim(), done.unwrap_or("").trim());
    let show = |s: &str| {
        if s.is_empty() {
            "–".into()
        } else {
            format!("“{s}”")
        }
    };
    (sent != done).then(|| format!("{name}: {} → {}", show(sent), show(done)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ExtractOptions, parse_html};

    #[test]
    fn tells_what_javascript_changed() {
        let url = Url::parse("https://a.test/x").unwrap();
        let page =
            |html: &str| parse_html(html, &url, &ExtractOptions::new(&[], &[], &[]).unwrap());
        let sent = page("<title>App</title><a href=/one#top>1</a><p>Two words");
        let done = page(
            "<title>Shoes</title><meta name=robots content=noindex><link rel=canonical href=/y>\
             <h1>Shoes</h1><a href=/one>1</a><a href=/two>2</a><a href=/two#b>2</a>\
             <a href=https://b.test/>b</a>",
        );
        let r = RenderFacts::compare(&url, &sent, &done);
        assert_eq!(
            (r.new_links, r.new_link.as_deref()),
            (1, Some("https://a.test/two"))
        );
        assert_eq!(r.tags, ["title: “App” → “Shoes”", "H1: – → “Shoes”"]);
        assert_eq!(
            r.directives,
            [
                "canonical: – → “https://a.test/y”",
                "robots: – → “robots: noindex”"
            ]
        );
        let same = RenderFacts::compare(&url, &sent, &sent);
        assert!(same.new_links == 0 && same.tags.is_empty() && same.directives.is_empty());
    }
}
