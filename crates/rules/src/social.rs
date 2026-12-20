//! Checks of what a page tells other services: language versions (hreflang), sharing tags
//! (Open Graph) and structured data. Pages read before SpiderCraft looked at these are skipped.

use crate::Sink;
use crate::page::PageCtx;
use std::collections::{HashMap, HashSet};

/// The Open Graph tags every shared page should have.
const OG_NEEDED: [&str; 4] = ["og:title", "og:type", "og:image", "og:url"];

/// A language code as hreflang wants it: a language, maybe a script and maybe a region, or
/// `x-default`. Only the form is checked, not whether the language exists.
pub(crate) fn valid_lang(code: &str) -> bool {
    let code = code.trim().to_ascii_lowercase();
    if code == "x-default" {
        return true;
    }
    let mut parts = code.split('-');
    let lang = parts.next().unwrap_or("");
    if !(2..=3).contains(&lang.len()) || !lang.bytes().all(|b| b.is_ascii_lowercase()) {
        return false;
    }
    let mut rest: Vec<&str> = parts.collect();
    if rest
        .first()
        .is_some_and(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_lowercase()))
    {
        rest.remove(0);
    }
    match rest.as_slice() {
        [] => true,
        // "uk" is a language (Ukrainian), not a region; the United Kingdom is "gb".
        [region] if *region == "uk" => false,
        [region] => {
            (region.len() == 2 && region.bytes().all(|b| b.is_ascii_lowercase()))
                || (region.len() == 3 && region.bytes().all(|b| b.is_ascii_digit()))
        }
        _ => false,
    }
}

fn same(a: &str, b: &str) -> bool {
    crate::without_fragment(a) == crate::without_fragment(b)
}

/// Checks of one page's language versions; they count whether or not it can be indexed.
pub(crate) fn hreflang(c: &PageCtx, s: &mut Sink) {
    let f = c.facts;
    if !f.read_social || f.hreflangs.is_empty() {
        return;
    }
    for h in &f.hreflangs {
        if !valid_lang(&h.lang) {
            s.add("hreflang.invalid_code", c.page.id, h.lang.clone());
        }
        if !h.in_head {
            let to = h.url.clone().unwrap_or_default();
            s.add(
                "hreflang.outside_head",
                c.page.id,
                format!("{} {to}", h.lang),
            );
        }
    }
    let in_head: Vec<_> = f.hreflangs.iter().filter(|h| h.in_head).collect();
    if !in_head.is_empty()
        && !in_head
            .iter()
            .any(|h| h.url.as_deref().is_some_and(|u| same(u, &c.page.url)))
    {
        s.flag("hreflang.no_self", c.page.id);
    }
}

/// Checks of how the page looks when shared and what it says about itself to machines.
pub(crate) fn sharing(c: &PageCtx, s: &mut Sink) {
    let f = c.facts;
    if !f.read_social {
        return;
    }
    let og: HashSet<&str> = f
        .share_tags
        .iter()
        .filter(|t| t.key.starts_with("og:") && !t.value.is_empty())
        .map(|t| t.key.as_str())
        .collect();
    if og.is_empty() {
        s.flag("social.og_missing", c.page.id);
    } else {
        let missing: Vec<&str> = OG_NEEDED
            .iter()
            .copied()
            .filter(|k| !og.contains(k))
            .collect();
        if !missing.is_empty() {
            s.add("social.og_incomplete", c.page.id, missing.join(", "));
        }
    }
    if f.structured.is_empty() {
        s.flag("structured.missing", c.page.id);
    }
    for d in &f.structured {
        match d.problem.as_deref() {
            Some(p) if p.starts_with("not valid JSON") || p.starts_with("not an object") => {
                s.add("structured.invalid_json", c.page.id, p.to_string());
            }
            Some(p) => s.add(
                "structured.no_type",
                c.page.id,
                format!("{}: {p}", d.format),
            ),
            None => {}
        }
    }
}

/// The language versions each page names, for the checks that need both ends.
#[derive(Default)]
pub(crate) struct Alternates {
    /// Every page that was read for them: its id, its address and the addresses it names in
    /// its head. Pages that name none are kept too, since they don't link back either.
    pages: Vec<(i64, String, Vec<String>)>,
}

impl Alternates {
    pub(crate) fn note(&mut self, c: &PageCtx) {
        let f = c.facts;
        if !f.read_social {
            return;
        }
        let named: Vec<String> = f
            .hreflangs
            .iter()
            .filter(|h| h.in_head)
            .filter_map(|h| h.url.as_deref())
            .map(|u| crate::without_fragment(u).to_string())
            .collect();
        self.pages.push((c.page.id, c.page.url.clone(), named));
    }

    /// `why_not` tells why an address can't be a language version (it fails, redirects or
    /// can't be indexed), or `None` when it is fine or wasn't requested.
    pub(crate) fn report(self, why_not: impl Fn(&str) -> Option<String>, s: &mut Sink) {
        let names: HashMap<&str, &Vec<String>> = self
            .pages
            .iter()
            .map(|(_, url, named)| (crate::without_fragment(url), named))
            .collect();
        for (id, url, named) in &self.pages {
            let own = crate::without_fragment(url);
            let mut seen = HashSet::new();
            for target in named.iter().filter(|t| *t != own && seen.insert(*t)) {
                if let Some(why) = why_not(target) {
                    s.add("hreflang.bad_target", *id, format!("{target} ({why})"));
                } else if let Some(back) = names.get(target.as_str())
                    && !back.iter().any(|b| b == own)
                {
                    s.add("hreflang.no_return", *id, target.clone());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::valid_lang;

    #[test]
    fn language_codes() {
        for ok in ["sv", "en-GB", "zh-Hant-TW", "es-419", "x-default", "fil"] {
            assert!(valid_lang(ok), "{ok}");
        }
        for bad in ["", "english", "en_GB", "en-UK", "e", "en-GBR", "sv-SE-x"] {
            assert!(!valid_lang(bad), "{bad}");
        }
    }
}
