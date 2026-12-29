//! Segments: named, coloured groups of addresses, such as product pages or the blog, chosen by
//! what their address contains, or by rules on what the crawl found about them. An address can be in several. They label the rows of every view
//! and its exports, have a view with a filter each, and a ring on the summary.

use crate::theme;
use eframe::egui::{self, Color32, Ui};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use spidercraft_store::{Side, Store, UrlReportRow};
use std::collections::HashMap;

/// Most segments; each is a bit in a mask.
pub const MAX: usize = 24;

/// The colours to choose from, as hues. Any other hue can be chosen too.
pub const HUES: [u16; 11] = [243, 195, 150, 100, 60, 25, 350, 300, 270, 125, 325];

/// The colours that words get, in turn: pink first, and blue, which the app itself is full of,
/// last.
pub const WORD_HUES: [u16; 11] = [350, 195, 100, 300, 150, 60, 270, 25, 125, 325, 243];

/// The colours that new segments get, in turn: orange first.
pub const SEGMENT_HUES: [u16; 11] = [60, 243, 150, 350, 195, 300, 100, 25, 270, 125, 325];

/// The colour of the word at a place in the list, when none was chosen.
pub fn nth_hue(i: usize) -> u16 {
    WORD_HUES[i % WORD_HUES.len()]
}

/// The colours with their names.
pub fn hues() -> [(u16, &'static str); 11] {
    use crate::i18n::tr;
    [
        (243, tr("Blue")),
        (195, tr("Turquoise")),
        (150, tr("Green")),
        (100, tr("Yellow")),
        (60, tr("Orange")),
        (25, tr("Red")),
        (350, tr("Pink")),
        (300, tr("Purple")),
        (270, tr("Indigo")),
        (125, tr("Lime")),
        (325, tr("Magenta")),
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Segment {
    pub name: String,
    pub hue: u16,
    /// What the address contains, or a pattern it matches.
    pub contains: String,
    pub pattern: bool,
    /// Rules decide instead of `contains`.
    pub use_rules: bool,
    /// An address is in the segment when every rule of one group holds.
    pub groups: Vec<Vec<Rule>>,
}

impl Default for Segment {
    fn default() -> Self {
        Segment {
            name: String::new(),
            hue: HUES[0],
            contains: String::new(),
            pattern: false,
            use_rules: false,
            groups: Vec::new(),
        }
    }
}

impl Segment {
    /// Something has been written in it: a name, a text or a rule.
    pub fn is_filled(&self) -> bool {
        !self.name.trim().is_empty() || !self.contains.trim().is_empty() || self.has_rules()
    }

    /// It has at least one rule that says something.
    pub fn has_rules(&self) -> bool {
        self.use_rules && self.groups.iter().flatten().any(Rule::says_something)
    }
}

/// One rule: a fact about an address, a way to compare and a value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub field: Field,
    pub op: Op,
    pub value: String,
    /// Capital letters must be the same.
    pub case: bool,
}

impl Default for Rule {
    fn default() -> Self {
        Rule {
            field: Field::Address,
            op: Op::Contains,
            value: String::new(),
            case: false,
        }
    }
}

impl Rule {
    /// A rule without a value is left out, unless it asks whether there is one.
    pub fn says_something(&self) -> bool {
        matches!(self.op, Op::Empty | Op::NotEmpty) || !self.value.trim().is_empty()
    }
}

/// What a rule looks at: the facts of an address that the lists show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Address,
    Path,
    Internal,
    ContentType,
    Code,
    ResponseMs,
    SizeKb,
    Depth,
    Indexable,
    Title,
    TitleLength,
    Description,
    DescriptionLength,
    H1,
    H2,
    H3,
    H4,
    Words,
    Canonical,
    MetaRobots,
    LinksIn,
    LinksOut,
    RedirectTo,
    LastModified,
}

/// How a field's value is compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Number,
    YesNo,
}

impl Field {
    pub const ALL: [Field; 24] = [
        Field::Address,
        Field::Path,
        Field::Internal,
        Field::ContentType,
        Field::Code,
        Field::ResponseMs,
        Field::SizeKb,
        Field::Depth,
        Field::Indexable,
        Field::Title,
        Field::TitleLength,
        Field::Description,
        Field::DescriptionLength,
        Field::H1,
        Field::H2,
        Field::H3,
        Field::H4,
        Field::Words,
        Field::Canonical,
        Field::MetaRobots,
        Field::LinksIn,
        Field::LinksOut,
        Field::RedirectTo,
        Field::LastModified,
    ];

    pub fn name(self) -> &'static str {
        use crate::i18n::tr;
        match self {
            Field::Address => tr("Address"),
            Field::Path => tr("Path of the address"),
            Field::Internal => tr("On the website itself"),
            Field::ContentType => tr("Type"),
            Field::Code => tr("Response code"),
            Field::ResponseMs => tr("Response time (ms)"),
            Field::SizeKb => tr("Size (kB)"),
            Field::Depth => tr("Clicks from the start"),
            Field::Indexable => tr("Indexable"),
            Field::Title => tr("Title"),
            Field::TitleLength => tr("Title length"),
            Field::Description => tr("Description"),
            Field::DescriptionLength => tr("Description length"),
            Field::H1 => "H1",
            Field::H2 => "H2",
            Field::H3 => "H3",
            Field::H4 => "H4",
            Field::Words => tr("Words"),
            Field::Canonical => tr("Canonical"),
            Field::MetaRobots => tr("Meta robots"),
            Field::LinksIn => tr("Inlinks"),
            Field::LinksOut => tr("Outlinks"),
            Field::RedirectTo => tr("Redirects to"),
            Field::LastModified => tr("Last changed on the server"),
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Field::Internal | Field::Indexable => Kind::YesNo,
            Field::Code
            | Field::ResponseMs
            | Field::SizeKb
            | Field::Depth
            | Field::TitleLength
            | Field::DescriptionLength
            | Field::Words
            | Field::LinksIn
            | Field::LinksOut => Kind::Number,
            _ => Kind::Text,
        }
    }

    /// Only the address is known without reading the rest of the crawl.
    fn needs_row(self) -> bool {
        !matches!(self, Field::Address | Field::Path)
    }

    /// The value of the field for an address, as text; `None` when it has none.
    fn value(self, url: &str, row: Option<&UrlReportRow>) -> Option<String> {
        let text = |s: &Option<String>| s.clone().filter(|s| !s.trim().is_empty());
        let yes_no = |b: bool| if b { "yes" } else { "no" }.to_string();
        if self == Field::Address {
            return Some(url.to_string());
        }
        if self == Field::Path {
            return url::Url::parse(url).ok().map(|u| u.path().to_string());
        }
        let r = row?;
        match self {
            Field::Address | Field::Path => None,
            Field::Internal => Some(yes_no(r.is_internal)),
            Field::ContentType => text(&r.content_type),
            Field::Code => r.status.map(|c| c.to_string()),
            Field::ResponseMs => r.response_ms.map(|v| v.to_string()),
            Field::SizeKb => r.size.map(|v| format!("{:.1}", v as f64 / 1024.0)),
            Field::Depth => Some(r.depth.to_string()),
            Field::Indexable => r.indexable.map(yes_no),
            Field::Title => text(&r.title),
            Field::TitleLength => text(&r.title).map(|t| t.chars().count().to_string()),
            Field::Description => text(&r.description),
            Field::DescriptionLength => text(&r.description).map(|t| t.chars().count().to_string()),
            Field::H1 => text(&r.h1),
            Field::H2 => text(&r.h2),
            Field::H3 => text(&r.h3),
            Field::H4 => text(&r.h4),
            Field::Words => r.word_count.map(|v| v.to_string()),
            Field::Canonical => text(&r.canonical),
            Field::MetaRobots => text(&r.meta_robots),
            Field::LinksIn => Some(r.inlinks.to_string()),
            Field::LinksOut => Some(r.outlinks.to_string()),
            Field::RedirectTo => text(&r.redirect_to),
            Field::LastModified => text(&r.last_modified),
        }
    }
}

/// The ways to compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Contains,
    NotContains,
    Is,
    IsNot,
    StartsWith,
    NotStartsWith,
    EndsWith,
    NotEndsWith,
    Matches,
    NotMatches,
    More,
    AtMost,
    Less,
    AtLeast,
    Empty,
    NotEmpty,
}

impl Op {
    pub fn name(self) -> &'static str {
        use crate::i18n::tr;
        match self {
            Op::Contains => tr("contains"),
            Op::NotContains => tr("does not contain"),
            Op::Is => tr("is exactly"),
            Op::IsNot => tr("is not"),
            Op::StartsWith => tr("begins with"),
            Op::NotStartsWith => tr("does not begin with"),
            Op::EndsWith => tr("ends with"),
            Op::NotEndsWith => tr("does not end with"),
            Op::Matches => tr("matches the pattern"),
            Op::NotMatches => tr("does not match the pattern"),
            Op::More => tr("is more than"),
            Op::AtMost => tr("is at most"),
            Op::Less => tr("is less than"),
            Op::AtLeast => tr("is at least"),
            Op::Empty => tr("is empty"),
            Op::NotEmpty => tr("has a value"),
        }
    }

    /// The ways that suit a kind of field.
    pub fn for_kind(kind: Kind) -> &'static [Op] {
        match kind {
            Kind::Text => &[
                Op::Contains,
                Op::NotContains,
                Op::Is,
                Op::IsNot,
                Op::StartsWith,
                Op::NotStartsWith,
                Op::EndsWith,
                Op::NotEndsWith,
                Op::Matches,
                Op::NotMatches,
                Op::Empty,
                Op::NotEmpty,
            ],
            Kind::Number => &[
                Op::Is,
                Op::IsNot,
                Op::More,
                Op::AtMost,
                Op::Less,
                Op::AtLeast,
                Op::Empty,
                Op::NotEmpty,
            ],
            Kind::YesNo => &[Op::Is, Op::IsNot],
        }
    }
}

/// A rule ready to be tried on addresses.
#[derive(Debug)]
struct Test {
    field: Field,
    op: Op,
    value: String,
    number: f64,
    case: bool,
    regex: Option<Regex>,
}

impl Test {
    fn new(r: &Rule) -> Result<Test, String> {
        use crate::i18n::{fill, tr};
        let kind = r.field.kind();
        let op = if Op::for_kind(kind).contains(&r.op) {
            r.op
        } else {
            Op::for_kind(kind)[0]
        };
        let value = r.value.trim().to_string();
        let number = if kind == Kind::Number && !matches!(op, Op::Empty | Op::NotEmpty) {
            value
                .replace(',', ".")
                .parse::<f64>()
                .map_err(|_| fill(tr("{field} needs a number."), &[("field", r.field.name())]))?
        } else {
            0.0
        };
        let regex = if matches!(op, Op::Matches | Op::NotMatches) {
            Some(
                RegexBuilder::new(&value)
                    .case_insensitive(!r.case)
                    .size_limit(1 << 20)
                    .build()
                    .map_err(|e| e.to_string())?,
            )
        } else {
            None
        };
        let value = if r.case || kind != Kind::Text {
            value
        } else {
            value.to_lowercase()
        };
        Ok(Test {
            field: r.field,
            op,
            value,
            number,
            case: r.case,
            regex,
        })
    }

    fn holds(&self, url: &str, row: Option<&UrlReportRow>) -> bool {
        let found = self.field.value(url, row);
        let Some(have) = found else {
            // Without a value, only the rules that say what it isn't hold.
            return matches!(
                self.op,
                Op::Empty
                    | Op::NotContains
                    | Op::IsNot
                    | Op::NotStartsWith
                    | Op::NotEndsWith
                    | Op::NotMatches
            );
        };
        let kind = self.field.kind();
        if kind == Kind::YesNo {
            let yes = self.value == "yes";
            let is = (have == "yes") == yes;
            return if self.op == Op::IsNot { !is } else { is };
        }
        if kind == Kind::Number {
            let n = have.parse::<f64>().unwrap_or(f64::NAN);
            return match self.op {
                Op::Is => n == self.number,
                Op::IsNot => n != self.number,
                Op::More => n > self.number,
                Op::AtMost => n <= self.number,
                Op::Less => n < self.number,
                Op::AtLeast => n >= self.number,
                Op::Empty => false,
                _ => true,
            };
        }
        let have = if self.case { have } else { have.to_lowercase() };
        let v = self.value.as_str();
        match self.op {
            Op::Contains => have.contains(v),
            Op::NotContains => !have.contains(v),
            Op::Is => have == v,
            Op::IsNot => have != v,
            Op::StartsWith => have.starts_with(v),
            Op::NotStartsWith => !have.starts_with(v),
            Op::EndsWith => have.ends_with(v),
            Op::NotEndsWith => !have.ends_with(v),
            Op::Matches => self.regex.as_ref().is_some_and(|r| r.is_match(&have)),
            Op::NotMatches => !self.regex.as_ref().is_some_and(|r| r.is_match(&have)),
            Op::Empty => false,
            Op::NotEmpty => true,
            Op::More | Op::AtMost | Op::Less | Op::AtLeast => false,
        }
    }
}

/// How one segment decides.
#[derive(Debug)]
enum Decide {
    Text(Regex),
    /// Every rule of one group holds.
    Rules(Vec<Vec<Test>>),
}

/// The segments, ready to label addresses.
#[derive(Debug, Default)]
pub struct Matcher {
    list: Vec<(String, u16, Decide)>,
}

impl Matcher {
    /// Segments without a name or anything to look for are left out. A pattern or a rule that
    /// can't be read gives the place of its segment and why.
    pub fn new(segments: &[Segment]) -> Result<Matcher, (usize, String)> {
        let mut list = Vec::new();
        for (i, s) in segments.iter().enumerate().take(MAX) {
            let name = s.name.trim();
            if name.is_empty() {
                continue;
            }
            let decide = if s.use_rules {
                if !s.has_rules() {
                    continue;
                }
                let mut groups = Vec::new();
                for g in &s.groups {
                    let tests = g
                        .iter()
                        .filter(|r| r.says_something())
                        .map(Test::new)
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|why| (i, why))?;
                    if !tests.is_empty() {
                        groups.push(tests);
                    }
                }
                Decide::Rules(groups)
            } else {
                let find = s.contains.trim();
                if find.is_empty() {
                    continue;
                }
                let pattern = if s.pattern {
                    find.to_string()
                } else {
                    regex::escape(find)
                };
                let regex = RegexBuilder::new(&pattern)
                    .case_insensitive(true)
                    .size_limit(1 << 20)
                    .build()
                    .map_err(|e| (i, e.to_string()))?;
                Decide::Text(regex)
            };
            list.push((name.to_string(), s.hue, decide));
        }
        Ok(Matcher { list })
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn name(&self, i: usize) -> &str {
        self.list.get(i).map_or("", |s| s.0.as_str())
    }

    pub fn hue(&self, i: usize) -> u16 {
        self.list.get(i).map_or(HUES[0], |s| s.1)
    }

    /// Some rule looks at more than the address, so the rest of each row is needed.
    pub fn needs_rows(&self) -> bool {
        self.list.iter().any(|(_, _, d)| match d {
            Decide::Text(_) => false,
            Decide::Rules(groups) => groups.iter().flatten().any(|t| t.field.needs_row()),
        })
    }

    /// The segments of an address, one bit each.
    pub fn of(&self, row: &UrlReportRow) -> u32 {
        self.mask(&row.url, Some(row))
    }

    /// The segments of an address when only the address is known; enough unless
    /// [`Matcher::needs_rows`].
    pub fn of_url(&self, url: &str) -> u32 {
        self.mask(url, None)
    }

    fn mask(&self, url: &str, row: Option<&UrlReportRow>) -> u32 {
        self.list
            .iter()
            .enumerate()
            .filter(|(_, (_, _, d))| match d {
                Decide::Text(r) => r.is_match(url),
                Decide::Rules(groups) => groups.iter().any(|g| g.iter().all(|t| t.holds(url, row))),
            })
            .fold(0, |mask, (i, _)| mask | 1 << i)
    }

    /// Names of the segments in a mask, in order.
    pub fn names(&self, mask: u32) -> Vec<&str> {
        (0..self.len())
            .filter(|i| mask & 1 << i != 0)
            .map(|i| self.name(i))
            .collect()
    }
}

/// How many crawled addresses each segment has.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// Addresses per segment; the last place counts those in none.
    pub urls: Vec<u64>,
    pub internal: Vec<u64>,
}

impl Facts {
    /// The addresses per segment on one side.
    pub fn on(&self, side: Side) -> Vec<u64> {
        let both = self.urls.iter().zip(&self.internal);
        both.map(|(all, own)| side.pick(*all, *own)).collect()
    }
}

/// Count the segments of the crawled addresses. Nothing is counted without segments.
pub fn facts(s: &Store, m: &Matcher) -> anyhow::Result<Facts> {
    if m.is_empty() {
        return Ok(Facts::default());
    }
    let places = m.len() + 1;
    let mut f = Facts {
        urls: vec![0; places],
        internal: vec![0; places],
    };
    for (_, internal, mask) in masks(s, m)? {
        for i in places_of(mask, places) {
            f.urls[i] += 1;
            if internal {
                f.internal[i] += 1;
            }
        }
    }
    Ok(f)
}

/// The places a mask counts in: its segments, or the last place when it has none.
fn places_of(mask: u32, places: usize) -> Vec<usize> {
    if mask == 0 {
        return vec![places - 1];
    }
    (0..places - 1).filter(|i| mask & 1 << i != 0).collect()
}

/// The segments of every requested address, by its number: its address, whether it is
/// internal, and its mask. The rest of each row is read only when a rule needs it.
fn masks(s: &Store, m: &Matcher) -> anyhow::Result<Vec<(i64, bool, u32)>> {
    if m.needs_rows() {
        return Ok(s
            .url_report_ids()?
            .into_iter()
            .map(|(id, row)| (id, row.is_internal, m.of(&row)))
            .collect());
    }
    Ok(s.requested_urls()?
        .into_iter()
        .map(|(id, url, internal)| (id, internal, m.of_url(&url)))
        .collect())
}

/// Addresses of one segment, out of these.
pub fn keep(s: &Store, m: &Matcher, segment: usize, ids: Vec<i64>) -> anyhow::Result<Vec<i64>> {
    let masks: HashMap<i64, u32> = masks(s, m)?
        .into_iter()
        .map(|(id, _, mask)| (id, mask))
        .collect();
    Ok(ids
        .into_iter()
        .filter(|id| masks.get(id).is_some_and(|mask| mask & 1 << segment != 0))
        .collect())
}

/// The colour of a segment.
pub fn color(ui: &Ui, hue: u16) -> Color32 {
    theme::with_accent(ui.visuals().dark_mode, Some(hue)).accent
}

/// The colour of addresses in no segment.
pub fn none_color(ui: &Ui) -> Color32 {
    theme::palette(ui).line
}

/// Small coloured labels with the names of an address's segments.
pub fn labels(ui: &mut Ui, m: &Matcher, mask: u32) {
    ui.spacing_mut().item_spacing.x = 3.0;
    for i in 0..m.len() {
        if mask & 1 << i == 0 {
            continue;
        }
        label(ui, m.name(i), color(ui, m.hue(i)));
    }
}

/// Small coloured labels with the words that were found on a page.
pub fn words(ui: &mut Ui, hues: &[u16], found: &[spidercraft_store::Found]) {
    ui.spacing_mut().item_spacing.x = 3.0;
    for f in found {
        let hue = hues.get(f.search).copied().unwrap_or(nth_hue(f.search));
        let name = crate::views::search_name(&f.name, f.missing);
        label(ui, crate::views::shorten(&name), color(ui, hue));
    }
}

pub fn label(ui: &mut Ui, name: &str, fill: Color32) {
    let p = theme::palette(ui);
    let text = egui::RichText::new(name).small().color(p.on_accent);
    egui::Frame::new()
        .fill(fill)
        .corner_radius(3)
        .inner_margin(egui::Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.add(egui::Label::new(text).selectable(false).extend());
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(name: &str, contains: &str, pattern: bool) -> Segment {
        Segment {
            name: name.into(),
            contains: contains.into(),
            pattern,
            ..Default::default()
        }
    }

    #[test]
    fn labels_by_address() {
        let m = Matcher::new(&[
            seg("Blog", "/blog/", false),
            seg("", "/ignored/", false),
            seg("Posts", r"post-\d+\.html$", true),
        ])
        .unwrap();
        assert_eq!(m.len(), 2, "a segment without a name is left out");
        assert_eq!(m.of_url("https://example.com/BLOG/post-1.html"), 0b11);
        assert_eq!(m.of_url("https://example.com/blog/"), 0b01);
        assert_eq!(m.of_url("https://example.com/about/"), 0);
        assert!(!m.needs_rows());
        assert_eq!(m.names(0b11), ["Blog", "Posts"]);
        assert_eq!(places_of(0, 3), [2]);
        assert_eq!(places_of(0b10, 3), [1]);
    }

    fn row(url: &str, status: u16, title: &str, words: u32, indexable: bool) -> UrlReportRow {
        UrlReportRow {
            url: url.into(),
            is_internal: true,
            depth: 1,
            outcome: "fetched".into(),
            outcome_detail: None,
            status: Some(status),
            reason: None,
            content_type: Some("text/html".into()),
            size: Some(2048),
            response_ms: Some(80),
            redirect_to: None,
            title: (!title.is_empty()).then(|| title.into()),
            inlinks: 3,
            outlinks: 7,
            attempts: 1,
            indexable: Some(indexable),
            index_reason: None,
            title_px: None,
            description: None,
            description_px: None,
            h1: None,
            h2: None,
            h3: None,
            h4: None,
            canonical: None,
            meta_robots: None,
            x_robots: None,
            word_count: Some(words),
            unique_inlinks: 3,
            unique_outlinks: 7,
            external_outlinks: 0,
            last_modified: None,
            image_alt: None,
            og_title: None,
            og_description: None,
            og_image: None,
            structured_types: None,
            structured_formats: None,
            structured_problems: None,
            hreflangs: None,
        }
    }

    fn rule(field: Field, op: Op, value: &str) -> Rule {
        Rule {
            field,
            op,
            value: value.into(),
            case: false,
        }
    }

    fn ruled(name: &str, groups: Vec<Vec<Rule>>) -> Segment {
        Segment {
            name: name.into(),
            use_rules: true,
            groups,
            ..Default::default()
        }
    }

    #[test]
    fn rules_look_at_what_was_found() {
        let m = Matcher::new(&[
            // Short pages that can be indexed, or pages that answered with an error.
            ruled(
                "Thin or broken",
                vec![
                    vec![
                        rule(Field::Words, Op::Less, "300"),
                        rule(Field::Indexable, Op::Is, "yes"),
                    ],
                    vec![rule(Field::Code, Op::AtLeast, "400")],
                ],
            ),
            ruled(
                "Shop titles",
                vec![vec![rule(Field::Title, Op::Contains, "SHOP")]],
            ),
            ruled("No title", vec![vec![rule(Field::Title, Op::Empty, "")]]),
            ruled(
                "Under /a/",
                vec![vec![rule(Field::Path, Op::StartsWith, "/a/")]],
            ),
        ])
        .unwrap();
        assert!(m.needs_rows());
        let short = row("https://e.com/a/1", 200, "Our shop", 120, true);
        let long = row("https://e.com/b/2", 200, "", 900, true);
        let gone = row("https://e.com/a/3", 404, "", 0, false);
        let hidden = row("https://e.com/b/4", 200, "Shopping", 50, false);
        assert_eq!(m.of(&short), 0b1011);
        assert_eq!(m.of(&long), 0b0100);
        assert_eq!(m.of(&gone), 0b1101);
        assert_eq!(m.of(&hidden), 0b0010, "not indexable, so not thin");
        // Capital letters, when they must be the same.
        let mut exact = rule(Field::Title, Op::Contains, "SHOP");
        exact.case = true;
        let m = Matcher::new(&[ruled("Exact", vec![vec![exact]])]).unwrap();
        assert_eq!(m.of(&short), 0);
        // Rules on the address alone don't need the rest of the row.
        let m = Matcher::new(&[ruled(
            "Pattern",
            vec![vec![rule(Field::Address, Op::Matches, r"/a/\d$")]],
        )])
        .unwrap();
        assert!(!m.needs_rows());
        assert_eq!(m.of_url("https://e.com/a/7"), 1);
    }

    #[test]
    fn rules_that_cant_be_read_name_their_segment() {
        let words = ruled("Words", vec![vec![rule(Field::Words, Op::More, "many")]]);
        let (at, why) = Matcher::new(&[seg("Ok", "a", false), words]).unwrap_err();
        assert_eq!(at, 1);
        assert!(why.contains("number"), "{why}");
        let bad = ruled("Bad", vec![vec![rule(Field::Title, Op::Matches, "(")]]);
        assert_eq!(Matcher::new(&[bad]).unwrap_err().0, 0);
        // Rules without a value say nothing, and a segment of only such rules is left out.
        let empty = ruled("Empty", vec![vec![rule(Field::Title, Op::Contains, " ")]]);
        assert!(!empty.has_rules());
        assert!(Matcher::new(&[empty]).unwrap().is_empty());
    }

    #[test]
    fn a_bad_pattern_names_its_segment() {
        let bad = Matcher::new(&[seg("Ok", "a", false), seg("Bad", "(", true)]);
        assert_eq!(bad.unwrap_err().0, 1);
        // Without the pattern switch the text is taken as it is.
        assert!(Matcher::new(&[seg("Text", "(", false)]).is_ok());
    }
}
