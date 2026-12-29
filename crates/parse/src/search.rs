//! Looking for words and phrases on a page, while it is crawled or in its saved source.

use crate::facts::visible_text;
use crate::{ExtractOptions, MAX_NESTING, collapse_ws, scan_structure, sel};
use anyhow::{Result, anyhow, bail};
use regex::{Regex, RegexBuilder};
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use std::cell::OnceCell;

/// More would make every page slow to read; it is also the most a person can look through.
pub const MAX_SEARCHES: usize = 200;
/// Matches kept with the text around them, per page and search. All of them are counted.
pub const MAX_KEPT: usize = 25;
const AROUND_CHARS: usize = 60;
const MAX_MATCH_CHARS: usize = 200;

/// Where on a page to look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchPlace {
    /// All text a visitor can read.
    #[default]
    Text,
    /// The same without the text of links, which menus repeat on every page.
    TextWithoutLinks,
    /// The parts that count as content (`content.include` and `content.exclude`).
    Content,
    /// The text of the elements that match `selector`.
    Part,
    /// The page's HTML, as it was received.
    Source,
}

/// Something to look for on every page.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SearchRule {
    /// Shown in lists and exports. Empty: the text itself.
    pub name: String,
    pub find: String,
    /// `find` is a regular expression.
    pub pattern: bool,
    /// Don't match inside longer words.
    pub whole_words: bool,
    /// Capital and small letters are different.
    pub match_case: bool,
    /// Report the pages that don't have it instead of those that do.
    pub missing: bool,
    pub place: SearchPlace,
    /// CSS selector, for the place `part`.
    pub selector: String,
    /// The hue of its colour in the app, 0–359. It says nothing about what is found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hue: Option<u16>,
}

/// Rules are the same when they find the same, whatever their colours.
impl PartialEq for SearchRule {
    fn eq(&self, other: &Self) -> bool {
        let SearchRule {
            name,
            find,
            pattern,
            whole_words,
            match_case,
            missing,
            place,
            selector,
            hue: _,
        } = self;
        *find == other.find
            && *name == other.name
            && *pattern == other.pattern
            && *whole_words == other.whole_words
            && *match_case == other.match_case
            && *missing == other.missing
            && *place == other.place
            && *selector == other.selector
    }
}

impl SearchRule {
    pub fn shown_name(&self) -> String {
        let name = collapse_ws(&self.name);
        if name.is_empty() {
            collapse_ws(&self.find)
        } else {
            name
        }
    }

    fn regex(&self) -> Result<Regex> {
        if self.find.trim().is_empty() {
            bail!("there is nothing to look for");
        }
        let mut pattern = if self.pattern {
            self.find.clone()
        } else {
            // A line break or a hard space in the page is as good as a space.
            let words: Vec<_> = self.find.split_whitespace().map(regex::escape).collect();
            words.join(r"\s+")
        };
        if self.whole_words {
            pattern = format!(r"\b{{start-half}}(?:{pattern})\b{{end-half}}");
        }
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.match_case)
            .build()
            .map_err(|e| {
                // The last line is the reason; the others point at the pattern.
                let text = e.to_string();
                let why = text.lines().last().unwrap_or("");
                anyhow!("{}", why.trim_start_matches("error: "))
            })
    }

    /// What is wrong with the rule, if anything.
    pub fn check(&self) -> Result<()> {
        Compiled::new(self).map(|_| ())
    }
}

#[derive(Debug, Clone)]
struct Compiled {
    regex: Regex,
    place: SearchPlace,
    part: Option<Selector>,
}

impl Compiled {
    fn new(r: &SearchRule) -> Result<Compiled> {
        let part = match r.place {
            SearchPlace::Part if r.selector.trim().is_empty() => {
                bail!("the CSS selector is missing")
            }
            SearchPlace::Part => Some(
                Selector::parse(&r.selector)
                    .map_err(|e| anyhow!("invalid CSS selector '{}': {e}", r.selector))?,
            ),
            _ => None,
        };
        Ok(Compiled {
            regex: r.regex()?,
            place: r.place,
            part,
        })
    }
}

/// One match with the text around it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Match {
    pub before: String,
    pub text: String,
    pub after: String,
}

/// What one search found on one page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchHits {
    /// The search's place in the list.
    pub search: u32,
    pub count: u32,
    /// The first [`MAX_KEPT`] matches.
    pub kept: Vec<Match>,
}

/// Searches ready to run on pages.
#[derive(Debug, Clone, Default)]
pub struct Searches(Vec<Compiled>);

impl Searches {
    pub fn new(rules: &[SearchRule]) -> Result<Searches> {
        if rules.len() > MAX_SEARCHES {
            bail!("at most {MAX_SEARCHES} searches are possible");
        }
        rules
            .iter()
            .map(|r| Compiled::new(r).map_err(|e| anyhow!("the search '{}': {e}", r.shown_name())))
            .collect::<Result<_>>()
            .map(Searches)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The searches that found something.
    pub(crate) fn run(&self, html: &str, doc: &Html, opts: &ExtractOptions) -> Vec<SearchHits> {
        if self.is_empty() {
            return Vec::new();
        }
        let body_sel = sel("body");
        let body = doc.select(&body_sel).next();
        let read = |include: &[Selector], exclude: &[Selector]| {
            body.map(|b: ElementRef| visible_text(b, include, exclude))
                .unwrap_or_default()
        };
        // Many searches look in the same place, so its text is put together once.
        let (all, linkless, content) = (OnceCell::new(), OnceCell::new(), OnceCell::new());
        let mut out = Vec::new();
        for (i, s) in self.0.iter().enumerate() {
            let part;
            let text: &str = match s.place {
                SearchPlace::Source => html,
                SearchPlace::Text => all.get_or_init(|| read(&[], &[])),
                SearchPlace::TextWithoutLinks => linkless.get_or_init(|| read(&[], &[sel("a")])),
                SearchPlace::Content => content.get_or_init(|| read(&opts.include, &opts.exclude)),
                SearchPlace::Part => {
                    part = read(s.part.as_slice(), &[]);
                    &part
                }
            };
            let mut hits = SearchHits {
                search: i as u32,
                ..Default::default()
            };
            // A pattern such as `a*` also matches nothing at all, everywhere.
            for m in s.regex.find_iter(text).filter(|m| !m.is_empty()) {
                hits.count = hits.count.saturating_add(1);
                if hits.kept.len() < MAX_KEPT {
                    hits.kept.push(around(text, m.start(), m.end()));
                }
            }
            if hits.count > 0 {
                out.push(hits);
            }
        }
        out
    }
}

fn around(text: &str, start: usize, end: usize) -> Match {
    let from = text[..start]
        .char_indices()
        .rev()
        .nth(AROUND_CHARS - 1)
        .map_or(0, |(i, _)| i);
    let to = text[end..]
        .char_indices()
        .nth(AROUND_CHARS)
        .map_or(text.len(), |(i, _)| end + i);
    // Spaces next to the match are kept, so that the three pieces can be put together again.
    let tidy = |piece: &str| {
        let mut out = collapse_ws(piece);
        if piece.starts_with(char::is_whitespace) {
            out.insert(0, ' ');
        }
        if piece.ends_with(char::is_whitespace) && out != " " {
            out.push(' ');
        }
        out
    };
    let mut before = tidy(&text[from..start]).trim_start().to_string();
    if from > 0 {
        before.insert(0, '…');
    }
    let mut after = tidy(&text[end..to]).trim_end().to_string();
    if to < text.len() {
        after.push('…');
    }
    let mut found = collapse_ws(&text[start..end]);
    if let Some((i, _)) = found.char_indices().nth(MAX_MATCH_CHARS) {
        found.truncate(i);
        found.push('…');
    }
    Match {
        before,
        text: found,
        after,
    }
}

/// Search a page's saved HTML. `None` if its elements are nested too deep to read it.
pub fn search_html(html: &str, opts: &ExtractOptions) -> Option<Vec<SearchHits>> {
    if scan_structure(html).max_depth > MAX_NESTING {
        return None;
    }
    Some(opts.searches.run(html, &Html::parse_document(html), opts))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<html><head><title>Sale</title><script>gtag('GTM-1')</script></head><body>\
        <nav><a href=/>Lån och räntor</a></nav>\
        <main><h1>Out of stock</h1><p>This item is <b>out</b>\n of&nbsp;stock. Promotion by PR.</p>\
        <p class=note>Ränta: 5 % (out of stock)</p></main>\
        <footer>Bolån</footer></body></html>";

    fn rule(find: &str) -> SearchRule {
        SearchRule {
            find: find.into(),
            ..Default::default()
        }
    }

    fn hits(r: SearchRule) -> SearchHits {
        let opts = ExtractOptions::default().with_searches(Searches::new(&[r]).unwrap());
        search_html(PAGE, &opts).unwrap().pop().unwrap_or_default()
    }

    fn count(r: SearchRule) -> u32 {
        hits(r).count
    }

    #[test]
    fn finds_phrases_across_tags_and_line_breaks() {
        let h = hits(rule("out of stock"));
        assert_eq!((h.count, h.kept.len()), (3, 3));
        assert_eq!(h.kept[1].text, "out of stock");
        assert!(h.kept[1].before.ends_with("This item is "), "{h:?}");
        assert!(h.kept[1].after.starts_with(". Promotion"), "{h:?}");
        let exact = SearchRule {
            match_case: true,
            ..rule("out of stock")
        };
        assert_eq!(count(exact), 2);
        assert_eq!(count(rule("LÅN")), 2, "Swedish letters have capitals too");
        assert_eq!(count(rule("(OUT")), 1, "signs mean themselves");
        assert_eq!(count(rule("nowhere")), 0);
    }

    #[test]
    fn whole_words_and_patterns() {
        let whole = |find: &str, pattern| {
            count(SearchRule {
                whole_words: true,
                pattern,
                ..rule(find)
            })
        };
        assert_eq!(count(rule("pr")), 2);
        assert_eq!(whole("pr", false), 1);
        assert_eq!(whole("lån", false), 1, "not in Bolån");
        assert_eq!(whole("5 %", false), 1, "also when it ends in a sign");
        assert_eq!(whole("item|promotion|pro", true), 2);
        let empty = SearchRule {
            pattern: true,
            ..rule("x*")
        };
        assert_eq!(count(empty), 0, "matching nothing is not a match");
    }

    #[test]
    fn looks_only_where_told() {
        let at = |find: &str, place, selector: &str| {
            count(SearchRule {
                place,
                selector: selector.into(),
                ..rule(find)
            })
        };
        assert_eq!(at("gtm-1", SearchPlace::Text, ""), 0);
        assert_eq!(at("gtm-1", SearchPlace::Source, ""), 1);
        assert_eq!(at("räntor", SearchPlace::Text, ""), 1);
        assert_eq!(at("räntor", SearchPlace::TextWithoutLinks, ""), 0);
        assert_eq!(at("bolån", SearchPlace::Content, ""), 0, "in the footer");
        assert_eq!(at("out of stock", SearchPlace::Part, "h1, .note"), 2);
    }

    #[test]
    fn mistakes_are_explained() {
        let why = |r: SearchRule| r.check().unwrap_err().to_string();
        assert!(why(rule("  ")).contains("nothing to look for"));
        let open = SearchRule {
            pattern: true,
            ..rule("(")
        };
        assert_eq!(why(open), "unclosed group");
        for selector in ["", "<<"] {
            let part = SearchRule {
                place: SearchPlace::Part,
                selector: selector.into(),
                ..rule("x")
            };
            assert!(why(part).contains("CSS selector"));
        }
        assert!(Searches::new(&vec![rule("x"); MAX_SEARCHES + 1]).is_err());
    }

    #[test]
    fn long_pages_keep_only_the_first_matches_but_count_all() {
        let html = format!("<body>{}</body>", "word å ".repeat(1_000));
        let opts = ExtractOptions::default().with_searches(Searches::new(&[rule("word")]).unwrap());
        let h = search_html(&html, &opts).unwrap().pop().unwrap();
        assert_eq!((h.count as usize, h.kept.len()), (1_000, MAX_KEPT));
        assert!(h.kept[20].before.starts_with('…') && h.kept[20].after.ends_with('…'));
    }
}
