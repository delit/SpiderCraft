//! The views in the left column: what each one lists, its filters and its columns.

use crate::i18n::{self, fill, tr};
use crate::segments::{Facts, Matcher};
use spidercraft_core::rules;
use spidercraft_export::Cell;
use spidercraft_store::{
    Base, Class, CodeCount, Content, Filter, Overview, SearchCounts, Side, UrlCol, UrlRow,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum View {
    Summary,
    All,
    Internal,
    External,
    Responses,
    Addresses,
    Titles,
    Descriptions,
    H1,
    H2,
    H3,
    H4,
    Content,
    Words,
    Images,
    Canonicals,
    Directives,
    Sitemaps,
    Hreflang,
    Links,
    Security,
    Validation,
    /// What only appears once JavaScript has run.
    JavaScript,
    Sharing,
    Structured,
    Ai,
    Segments,
    Accessibility,
    /// What changed since an earlier crawl of the same website. Last in the list.
    Changes,
}

impl View {
    pub const ALL: [View; 29] = [
        View::Summary,
        View::All,
        View::Internal,
        View::External,
        View::Responses,
        View::Addresses,
        View::Titles,
        View::Descriptions,
        View::H1,
        View::H2,
        View::H3,
        View::H4,
        View::Content,
        View::Words,
        View::Images,
        View::Canonicals,
        View::Directives,
        View::Sitemaps,
        View::Hreflang,
        View::Links,
        View::Security,
        View::Validation,
        View::JavaScript,
        View::Sharing,
        View::Structured,
        View::Ai,
        View::Segments,
        View::Accessibility,
        View::Changes,
    ];

    /// Stable name for the settings file.
    pub fn key(self) -> &'static str {
        match self {
            View::Summary => "summary",
            View::All => "all",
            View::Internal => "internal",
            View::External => "external",
            View::Responses => "responses",
            View::Addresses => "addresses",
            View::Titles => "titles",
            View::Descriptions => "descriptions",
            View::H1 => "h1",
            View::H2 => "h2",
            View::H3 => "h3",
            View::H4 => "h4",
            View::Content => "content",
            View::Words => "words",
            View::Images => "images",
            View::Canonicals => "canonicals",
            View::Directives => "directives",
            View::Sitemaps => "sitemaps",
            View::Hreflang => "hreflang",
            View::Sharing => "sharing",
            View::Structured => "structured",
            View::Ai => "ai",
            View::Links => "links",
            View::Security => "security",
            View::Validation => "validation",
            View::JavaScript => "javascript",
            View::Segments => "segments",
            View::Accessibility => "accessibility",
            View::Changes => "changes",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            View::Summary => tr("Summary"),
            View::All => tr("All addresses"),
            View::Internal => tr("Internal"),
            View::External => tr("External"),
            View::Responses => tr("Responses"),
            View::Addresses => tr("URL format"),
            View::Titles => tr("Titles"),
            View::Descriptions => tr("Descriptions"),
            View::H1 => tr("H1 headings"),
            View::H2 => tr("H2 headings"),
            View::H3 => tr("H3 headings"),
            View::H4 => tr("H4 headings"),
            View::Content => tr("Content"),
            View::Words => tr("Words and phrases"),
            View::Images => tr("Images"),
            View::Canonicals => tr("Canonicals"),
            View::Directives => tr("Robots directives"),
            View::Sitemaps => tr("Sitemaps"),
            View::Hreflang => tr("Language versions"),
            View::Sharing => tr("Sharing (Open Graph)"),
            View::Structured => tr("Structured data"),
            View::Ai => tr("AI readiness"),
            View::Links => tr("Links"),
            View::Security => tr("Security"),
            View::Validation => tr("HTML structure"),
            View::JavaScript => tr("JavaScript"),
            View::Segments => tr("Segments"),
            View::Accessibility => tr("Accessibility"),
            View::Changes => tr("Changes since the last crawl"),
        }
    }

    pub fn base(self) -> Base {
        match self {
            View::Summary | View::All | View::Responses | View::Segments => Base::All,
            View::Internal | View::Addresses | View::Security => Base::Internal,
            View::External => Base::External,
            View::Images => Base::Images,
            View::Words => Base::Found,
            View::Sitemaps => Base::Sitemap,
            _ => Base::Pages,
        }
    }

    /// The view shows a page of its own with this filter: the AI view is an overview until one
    /// of its checks is chosen.
    pub fn is_overview(self, filter: &Filter) -> bool {
        !self.lists_addresses() || (self == View::Ai && *filter == Filter::None)
    }

    /// The view is a list of addresses, not a page of its own like the summary.
    pub fn lists_addresses(self) -> bool {
        !matches!(self, View::Summary | View::Changes)
    }

    /// Whether the view can list addresses on this side. Pages that were read are always on the
    /// crawled website.
    pub fn fits(self, side: Side) -> bool {
        side != Side::External
            || matches!(
                self.base(),
                Base::All | Base::External | Base::Images | Base::Sitemap
            )
            || self == View::Changes
    }

    /// A view of headings lists the pages that have its heading; those without are in its filter.
    pub fn headed(self) -> Option<u8> {
        Some(match self {
            View::H1 => 1,
            View::H2 => 2,
            View::H3 => 3,
            View::H4 => 4,
            _ => return None,
        })
    }

    /// The group of checks shown as filters in this view.
    pub fn checks(self) -> Option<&'static str> {
        Some(match self {
            View::Responses => "response",
            View::Addresses => "url",
            View::Titles => "title",
            View::Descriptions => "description",
            View::H1 => "h1",
            View::H2 => "h2",
            View::H3 => "h3",
            View::H4 => "h4",
            View::Content => "content",
            View::Images => "image",
            View::Canonicals => "canonical",
            View::Directives => "directive",
            View::Sitemaps => "sitemap",
            View::Hreflang => "hreflang",
            View::Sharing => "social",
            View::Structured => "structured",
            View::Ai => "ai",
            View::Links => "link",
            View::Security => "security",
            View::Validation => "validation",
            View::JavaScript => "javascript",
            View::Accessibility => "a11y",
            View::Summary
            | View::All
            | View::Internal
            | View::External
            | View::Words
            | View::Segments
            | View::Changes => {
                return None;
            }
        })
    }

    /// The view where a check is a filter.
    pub fn of_check(id: &str) -> View {
        let category = id.split('.').next();
        View::ALL
            .into_iter()
            .find(|v| v.checks() == category)
            .unwrap_or(View::All)
    }

    /// The filters of this view; those for words depend on what the crawl looked for.
    pub fn filters(self, o: &Overview, segments: usize) -> Vec<Filter> {
        let mut out = vec![];
        match self {
            View::Segments => out.extend((0..segments as u32).map(Filter::Segment)),
            View::All | View::Internal | View::External => {
                out.extend(Content::ALL.map(Filter::Content));
            }
            View::Responses => out.extend(Class::ALL.map(Filter::Class)),
            View::Words => out.extend((0..o.searches.len() as u32).map(Filter::Search)),
            View::Canonicals | View::Directives => {
                out.extend([Filter::Indexable(true), Filter::Indexable(false)]);
            }
            View::Accessibility => out.extend(rules::Wcag::ALL.map(level_filter)),
            _ => {}
        }
        if let Some(category) = self.checks() {
            out.extend(
                rules::CHECKS
                    .iter()
                    .filter(|c| c.category() == category)
                    .map(|c| Filter::Check(c.id.into())),
            );
        }
        out
    }

    /// Where the columns chosen for this view and filter are kept. Each kind of file has its own.
    pub fn columns_key(self, filter: &Filter) -> String {
        match file_kind(self, filter) {
            Some(kind) => format!("{}/{kind}", self.key()),
            None => self.key().into(),
        }
    }

    /// The columns shown until others are chosen. Files that aren't pages have no title,
    /// headings, words or links of their own; images show their alt texts instead.
    pub fn columns_for(self, filter: &Filter) -> Vec<UrlCol> {
        use UrlCol::*;
        let mut out = self.standard_columns();
        if let Some(kind) = file_kind(self, filter) {
            out.retain(|c| !matches!(c, IndexReason | Title | H1 | WordCount | Inlinks));
            if kind == "images" {
                out.insert(1, ImageAlt);
            }
        }
        out
    }

    pub fn standard_columns(self) -> Vec<UrlCol> {
        use UrlCol::*;
        match self {
            // How deep each kind of page lies, and how it is linked.
            View::Segments => vec![
                Address,
                Status,
                ContentType,
                Indexable,
                Depth,
                UniqueInlinks,
                Title,
                ResponseMs,
            ],
            View::Ai => vec![Address, Status, Indexable, Title, H1, WordCount, ResponseMs],
            View::Summary | View::All | View::Internal | View::Changes => vec![
                Address,
                Status,
                ContentType,
                Indexable,
                IndexReason,
                Title,
                H1,
                WordCount,
                Inlinks,
                Outlinks,
                Depth,
                Size,
                ResponseMs,
            ],
            View::External => vec![
                Address,
                Status,
                StatusText,
                OutcomeDetail,
                ContentType,
                UniqueInlinks,
                ResponseMs,
                RedirectTo,
            ],
            View::Responses => vec![
                Address,
                Status,
                StatusText,
                Outcome,
                OutcomeDetail,
                RedirectTo,
                ResponseMs,
                UniqueInlinks,
                Attempts,
                ContentType,
            ],
            View::Addresses => vec![
                Address,
                Status,
                ContentType,
                Indexable,
                Depth,
                UniqueInlinks,
            ],
            View::Titles => vec![
                Address,
                Title,
                TitleLength,
                TitlePx,
                H1,
                Indexable,
                IndexReason,
            ],
            View::Descriptions => vec![
                Address,
                Description,
                DescriptionLength,
                DescriptionPx,
                Indexable,
                IndexReason,
            ],
            View::H1 => vec![Address, H1, H1Length, Title, Indexable, IndexReason],
            View::H2 => vec![Address, H2, H2Length, H1, Indexable, IndexReason],
            View::H3 => vec![Address, H3, H3Length, H2, Indexable, IndexReason],
            View::H4 => vec![Address, H4, H4Length, H3, Indexable, IndexReason],
            View::Content => vec![Address, WordCount, Title, Size, Indexable, LastModified],
            View::Words => vec![Address, Hits, Searches, Title, WordCount, Indexable],
            View::Images => vec![
                Address,
                Size,
                ContentType,
                Status,
                UniqueInlinks,
                ResponseMs,
            ],
            View::Canonicals => vec![Address, Canonical, Indexable, IndexReason, Title],
            View::Directives => vec![Address, MetaRobots, XRobots, Indexable, IndexReason],
            View::Sitemaps => vec![
                Address,
                Status,
                ContentType,
                Indexable,
                IndexReason,
                UniqueInlinks,
            ],
            View::Hreflang => vec![Address, Hreflangs, Title, Indexable, IndexReason],
            View::Sharing => vec![Address, OgTitle, OgDescription, OgImage, Title, Indexable],
            View::Structured => vec![
                Address,
                StructuredTypes,
                StructuredFormats,
                StructuredProblems,
                Title,
                Indexable,
            ],
            View::Links => vec![
                Address,
                Depth,
                Inlinks,
                UniqueInlinks,
                Outlinks,
                UniqueOutlinks,
                ExternalOutlinks,
            ],
            View::Security => vec![Address, Status, ContentType, Indexable],
            View::Validation => vec![Address, Size, Status, Indexable],
            View::JavaScript => vec![Address, Title, H1, WordCount, Canonical, Indexable],
            View::Accessibility => vec![Address, Title, H1, Status, Indexable],
        }
    }
}

/// The kind of file a list of addresses is narrowed to, when it is not pages.
fn file_kind(view: View, filter: &Filter) -> Option<&'static str> {
    if !matches!(view, View::All | View::Internal | View::External) {
        return None;
    }
    match filter {
        Filter::Content(Content::Image) => Some("images"),
        Filter::Content(Content::Css) => Some("css"),
        Filter::Content(Content::Script) => Some("scripts"),
        Filter::Content(Content::Pdf) => Some("pdf"),
        Filter::Content(Content::Other) => Some("other"),
        _ => None,
    }
}

pub fn class_name(c: Class) -> &'static str {
    match c {
        Class::Ok => tr("Working (2xx)"),
        Class::Redirect => tr("Redirecting (3xx)"),
        Class::ClientError => tr("Not found (4xx)"),
        Class::ServerError => tr("Server error (5xx)"),
        Class::NoResponse => tr("No answer"),
        Class::Blocked => tr("Blocked by robots.txt"),
    }
}

pub fn content_name(c: Content) -> &'static str {
    match c {
        Content::Page => tr("Pages read"),
        Content::OtherHtml => tr("Other HTML"),
        Content::Image => tr("Images"),
        Content::Css => tr("Style sheets"),
        Content::Script => tr("Scripts"),
        Content::Pdf => tr("PDF files"),
        Content::Other => tr("Other files"),
        Content::Unknown => tr("Unknown type"),
    }
}

pub fn check_name(id: &str) -> &str {
    rules::text(id, i18n::current()).map_or(id, |t| t.name.as_str())
}

/// What a check looks for, in a sentence or two.
pub fn check_what(id: &str) -> &str {
    rules::text(id, i18n::current()).map_or("", |t| t.what.as_str())
}

/// All accessibility checks of a WCAG level, as one filter.
pub fn level_filter(level: rules::Wcag) -> Filter {
    Filter::Checks {
        key: level.key().into(),
        ids: level.checks().map(str::to_string).collect(),
    }
}

/// Where the number of addresses of a level is kept among the numbers of findings.
pub fn level_count_key(key: &str) -> String {
    format!("level:{key}")
}

/// The name of a WCAG level, or of good practice.
pub fn level_name(key: &str) -> &'static str {
    match key {
        "wcag20a" => tr("WCAG 2.0 level A"),
        "wcag20aa" => tr("WCAG 2.0 level AA"),
        "wcag20aaa" => tr("WCAG 2.0 level AAA"),
        "wcag21a" => tr("WCAG 2.1 level A"),
        "wcag21aa" => tr("WCAG 2.1 level AA"),
        "wcag22aa" => tr("WCAG 2.2 level AA"),
        _ => tr("Good practice"),
    }
}

/// What a search is called. One that reports the pages without it says so.
pub fn search_name(name: &str, missing: bool) -> String {
    if missing {
        fill(tr("Without: {name}"), &[("name", name)])
    } else {
        name.into()
    }
}

pub fn filter_name(f: &Filter, searches: &[SearchCounts], segments: &Matcher) -> String {
    match f {
        Filter::Segment(n) => segments.name(*n as usize).into(),
        Filter::None => tr("Everything").into(),
        Filter::Class(c) => class_name(*c).into(),
        Filter::Code(code) => code_name(*code, &[]),
        Filter::Content(c) => content_name(*c).into(),
        Filter::Indexable(true) => tr("Can be indexed").into(),
        Filter::Indexable(false) => tr("Cannot be indexed").into(),
        Filter::Check(id) => check_name(id).into(),
        Filter::Checks { key, .. } => level_name(key).into(),
        Filter::Search(n) => searches.get(*n as usize).map_or(String::new(), |s| {
            search_name(&s.search.name, s.search.missing)
        }),
    }
}

/// A response code with the words that came with it, if the crawl has them.
pub fn code_name(code: u16, codes: &[CodeCount]) -> String {
    match codes
        .iter()
        .find(|c| c.code == code)
        .and_then(|c| c.reason.as_deref())
    {
        Some(words) if !words.trim().is_empty() => format!("{code} {}", words.trim()),
        _ => code.to_string(),
    }
}

/// The response codes in a kind of answer, with their number of addresses in the view.
pub fn codes_of(view: View, class: Class, o: &Overview, side: Side) -> Vec<(u16, u64)> {
    let base = view.base();
    let mut out: Vec<(u16, u64)> = Vec::new();
    for c in &o.codes {
        let counted = match base {
            Base::All => true,
            Base::Internal => c.internal,
            Base::External => !c.internal,
            _ => false,
        } && side.has(c.internal);
        if !counted || Class::of_code(c.code) != class {
            continue;
        }
        match out.last_mut() {
            Some((code, n)) if *code == c.code => *n += c.urls,
            _ => out.push((c.code, c.urls)),
        }
    }
    out
}

fn in_base(base: Base, t: &spidercraft_store::Tally) -> bool {
    match base {
        Base::All => true,
        Base::Internal => t.internal,
        Base::External => !t.internal,
        Base::Pages => t.content == Content::Page,
        Base::Images => t.content == Content::Image,
        // Not counted by kind; the overview has the number.
        Base::Found | Base::Sitemap => false,
    }
}

/// Number of addresses a filter shows, or `None` when it isn't known without asking.
pub fn filter_count(
    view: View,
    f: &Filter,
    o: &Overview,
    findings: &BTreeMap<String, u64>,
    side: Side,
    segments: &Facts,
) -> Option<u64> {
    let base = view.base();
    // Pages, words and indexability are about pages, which are all internal.
    let in_base =
        |base: Base, t: &spidercraft_store::Tally| in_base(base, t) && side.has(t.internal);
    let pages = |n: u64| side.pick(n, n);
    Some(match f {
        Filter::Search(n) => pages(o.searches.get(*n as usize)?.pages),
        Filter::None if base == Base::Found => pages(o.found),
        Filter::None if base == Base::Sitemap => side.pick(o.in_sitemap, o.in_sitemap_internal),
        Filter::None => match view.headed() {
            Some(level) => pages(o.headed[level as usize - 1]),
            None => o.count(|t| in_base(base, t)),
        },
        Filter::Class(c) => o.count(|t| in_base(base, t) && t.class == *c),
        Filter::Segment(n) => segments.on(side).get(*n as usize).copied().unwrap_or(0),
        Filter::Code(code) => codes_of(view, Class::of_code(*code), o, side)
            .into_iter()
            .find(|(c, _)| c == code)
            .map_or(0, |(_, n)| n),
        Filter::Content(c) => o.count(|t| in_base(base, t) && t.content == *c),
        Filter::Check(id) => findings.get(id).copied().unwrap_or(0),
        Filter::Checks { key, .. } => findings.get(&level_count_key(key)).copied().unwrap_or(0),
        Filter::Indexable(yes) if base == Base::Pages => {
            pages(if *yes { o.indexable } else { o.not_indexable })
        }
        Filter::Indexable(_) => return None,
    })
}

pub fn column_name(c: UrlCol) -> &'static str {
    match c {
        UrlCol::Address => tr("Address"),
        UrlCol::Status => tr("Code"),
        UrlCol::StatusText => tr("Status"),
        UrlCol::Outcome => tr("Outcome"),
        UrlCol::OutcomeDetail => tr("Note"),
        UrlCol::ContentType => tr("Type"),
        UrlCol::Indexable => tr("Indexable"),
        UrlCol::IndexReason => tr("Why not indexable"),
        UrlCol::Title => tr("Title"),
        UrlCol::TitleLength => tr("Title length"),
        UrlCol::TitlePx => tr("Title width"),
        UrlCol::Description => tr("Description"),
        UrlCol::DescriptionLength => tr("Description length"),
        UrlCol::DescriptionPx => tr("Description width"),
        UrlCol::H1 => tr("H1"),
        UrlCol::H1Length => tr("H1 length"),
        UrlCol::H2 => tr("First H2"),
        UrlCol::H2Length => tr("H2 length"),
        UrlCol::H3 => tr("First H3"),
        UrlCol::H3Length => tr("H3 length"),
        UrlCol::H4 => tr("First H4"),
        UrlCol::H4Length => tr("H4 length"),
        UrlCol::WordCount => tr("Words"),
        UrlCol::Canonical => tr("Canonical"),
        UrlCol::MetaRobots => tr("Meta robots"),
        UrlCol::XRobots => tr("X-Robots-Tag"),
        UrlCol::Inlinks => tr("Inlinks"),
        UrlCol::UniqueInlinks => tr("Pages linking in"),
        UrlCol::Outlinks => tr("Outlinks"),
        UrlCol::UniqueOutlinks => tr("Different links out"),
        UrlCol::ExternalOutlinks => tr("External links out"),
        UrlCol::Depth => tr("Depth"),
        UrlCol::Size => tr("Size"),
        UrlCol::ResponseMs => tr("Response time"),
        UrlCol::RedirectTo => tr("Redirects to"),
        UrlCol::LastModified => tr("Last changed"),
        UrlCol::Attempts => tr("Attempts"),
        UrlCol::Searches => tr("Words and phrases"),
        UrlCol::Hits => tr("Times found"),
        UrlCol::ImageAlt => tr("Alt text"),
        UrlCol::OgTitle => tr("Open Graph title"),
        UrlCol::OgDescription => tr("Open Graph description"),
        UrlCol::OgImage => tr("Open Graph image"),
        UrlCol::StructuredTypes => tr("Structured data types"),
        UrlCol::StructuredFormats => tr("Structured data formats"),
        UrlCol::StructuredProblems => tr("Structured data problems"),
        UrlCol::Hreflangs => tr("Language versions"),
    }
}

/// The name of a column in a file, where the values don't have their unit.
pub fn exported_name(c: UrlCol) -> &'static str {
    match c {
        UrlCol::Size => tr("Size (bytes)"),
        UrlCol::ResponseMs => tr("Response time (ms)"),
        c => column_name(c),
    }
}

pub fn column_width(c: UrlCol) -> f32 {
    match c {
        UrlCol::Address => 380.0,
        UrlCol::Title | UrlCol::Description | UrlCol::RedirectTo | UrlCol::Canonical => 280.0,
        UrlCol::H1
        | UrlCol::H2
        | UrlCol::H3
        | UrlCol::H4
        | UrlCol::OutcomeDetail
        | UrlCol::Searches
        | UrlCol::ImageAlt
        | UrlCol::OgTitle
        | UrlCol::OgDescription
        | UrlCol::OgImage
        | UrlCol::StructuredTypes
        | UrlCol::StructuredProblems => 220.0,
        UrlCol::Status => 64.0,
        UrlCol::Depth | UrlCol::WordCount | UrlCol::Indexable => 76.0,
        c if c.is_number() => 104.0,
        _ => 140.0,
    }
}

/// How the request ended, for people.
pub fn outcome_name(outcome: &str) -> &str {
    match outcome {
        "ok" => tr("Answered"),
        "blocked_robots" => tr("Blocked by robots.txt"),
        "dns" => tr("Host not found"),
        "timeout" => tr("Timed out"),
        "refused" => tr("Connection refused"),
        "connect" => tr("Could not connect"),
        "tls" => tr("Security certificate problem"),
        "error" => tr("Failed"),
        other => other,
    }
}

pub fn reason_name(reason: &str) -> &str {
    match reason {
        "blocked_robots" => tr("Blocked by robots.txt"),
        "no_response" => tr("No answer"),
        "redirect" => tr("Redirects"),
        "client_error" => tr("Not found (4xx)"),
        "server_error" => tr("Server error (5xx)"),
        "noindex" => tr("noindex"),
        "canonicalised" => tr("Canonical points elsewhere"),
        other => other,
    }
}

fn length(text: &Option<String>) -> Option<u64> {
    text.as_ref().map(|t| t.chars().count() as u64)
}

enum Value<'a> {
    Text(Option<&'a str>),
    Made(String),
    Number(Option<u64>),
    Size(Option<u64>),
    Millis(Option<u64>),
    YesNo(Option<bool>),
}

fn value(c: UrlCol, r: &UrlRow) -> Value<'_> {
    use Value::*;
    let UrlRow {
        row: r,
        found,
        hits,
        ..
    } = r;
    match c {
        UrlCol::Address => Text(Some(&r.url)),
        UrlCol::Status => Number(r.status.map(u64::from)),
        UrlCol::StatusText => Text(r.reason.as_deref()),
        UrlCol::Outcome => Text(Some(outcome_name(&r.outcome))),
        UrlCol::OutcomeDetail => Text(r.outcome_detail.as_deref()),
        UrlCol::ContentType => Text(r.content_type.as_deref()),
        UrlCol::Indexable => YesNo(r.indexable),
        UrlCol::IndexReason => Text(r.index_reason.as_deref().map(reason_name)),
        UrlCol::Title => Text(r.title.as_deref()),
        UrlCol::TitleLength => Number(length(&r.title)),
        UrlCol::TitlePx => Number(r.title_px.map(u64::from)),
        UrlCol::Description => Text(r.description.as_deref()),
        UrlCol::DescriptionLength => Number(length(&r.description)),
        UrlCol::DescriptionPx => Number(r.description_px.map(u64::from)),
        UrlCol::H1 => Text(r.h1.as_deref()),
        UrlCol::H1Length => Number(length(&r.h1)),
        UrlCol::H2 => Text(r.h2.as_deref()),
        UrlCol::H2Length => Number(length(&r.h2)),
        UrlCol::H3 => Text(r.h3.as_deref()),
        UrlCol::H3Length => Number(length(&r.h3)),
        UrlCol::H4 => Text(r.h4.as_deref()),
        UrlCol::H4Length => Number(length(&r.h4)),
        UrlCol::WordCount => Number(r.word_count.map(u64::from)),
        UrlCol::Canonical => Text(r.canonical.as_deref()),
        UrlCol::MetaRobots => Text(r.meta_robots.as_deref()),
        UrlCol::XRobots => Text(r.x_robots.as_deref()),
        UrlCol::Inlinks => Number(Some(r.inlinks)),
        UrlCol::UniqueInlinks => Number(Some(r.unique_inlinks)),
        UrlCol::Outlinks => Number(Some(r.outlinks)),
        UrlCol::UniqueOutlinks => Number(Some(r.unique_outlinks)),
        UrlCol::ExternalOutlinks => Number(Some(r.external_outlinks)),
        UrlCol::Depth => Number(Some(r.depth.into())),
        UrlCol::Size => Size(r.size),
        UrlCol::ResponseMs => Millis(r.response_ms),
        UrlCol::RedirectTo => Text(r.redirect_to.as_deref()),
        UrlCol::LastModified => Text(r.last_modified.as_deref()),
        UrlCol::Attempts => Number(Some(r.attempts.into())),
        UrlCol::Searches => {
            let names: Vec<_> = found
                .iter()
                .map(|f| search_name(&f.name, f.missing))
                .collect();
            Made(names.join(", "))
        }
        UrlCol::Hits => Number((!found.is_empty()).then_some(*hits)),
        UrlCol::ImageAlt => Text(r.image_alt.as_deref()),
        UrlCol::OgTitle => Text(r.og_title.as_deref()),
        UrlCol::OgDescription => Text(r.og_description.as_deref()),
        UrlCol::OgImage => Text(r.og_image.as_deref()),
        UrlCol::StructuredTypes => Text(r.structured_types.as_deref()),
        UrlCol::StructuredFormats => Text(r.structured_formats.as_deref()),
        UrlCol::StructuredProblems => Text(r.structured_problems.as_deref()),
        UrlCol::Hreflangs => Text(r.hreflangs.as_deref()),
    }
}

/// Cells never lay out more text than anyone can see; pages can contain megabytes of it.
const MAX_CELL_CHARS: usize = 400;

pub fn shorten(text: &str) -> &str {
    match text.char_indices().nth(MAX_CELL_CHARS) {
        Some((i, _)) => &text[..i],
        None => text,
    }
}

/// The cell as shown on screen.
pub fn shown(c: UrlCol, r: &UrlRow) -> String {
    match value(c, r) {
        Value::Text(t) => shorten(t.unwrap_or("")).replace(['\n', '\r', '\t'], " "),
        Value::Made(t) => shorten(&t).into(),
        Value::Number(n) => n.map(i18n::number).unwrap_or_default(),
        Value::Size(n) => n.map(i18n::size).unwrap_or_default(),
        Value::Millis(n) => n
            .map(|ms| format!("{} ms", i18n::number(ms)))
            .unwrap_or_default(),
        Value::YesNo(b) => yes_no(b),
    }
}

/// The cell as exported: whole texts, and numbers a spreadsheet can count with.
pub fn exported(c: UrlCol, r: &UrlRow) -> Cell {
    match value(c, r) {
        Value::Text(t) => t.into(),
        Value::Made(t) => t.into(),
        Value::Number(n) | Value::Size(n) | Value::Millis(n) => n.into(),
        Value::YesNo(b) => yes_no(b).into(),
    }
}

pub fn yes_no(b: Option<bool>) -> String {
    match b {
        Some(true) => tr("Yes").into(),
        Some(false) => tr("No").into(),
        None => String::new(),
    }
}

/// The detail of the finding a view is filtered on, or the first match of the search, with the
/// number of further ones.
pub fn finding_text(r: &UrlRow, about: &Filter) -> String {
    match &r.finding {
        Some((detail, count)) => {
            let detail = detail.as_deref().unwrap_or("");
            match count {
                0 | 1 => detail.to_string(),
                n => format!("{detail}  (+{})", i18n::number(n - 1)),
            }
        }
        None if matches!(about, Filter::Search(_)) => tr("Not on the page").into(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_check_is_a_filter_in_exactly_one_view() {
        for c in rules::CHECKS {
            let filter = Filter::Check(c.id.into());
            let views: Vec<_> = View::ALL
                .into_iter()
                .filter(|v| v.filters(&Overview::default(), 0).contains(&filter))
                .collect();
            assert_eq!(views, [View::of_check(c.id)], "{}", c.id);
        }
        for v in View::ALL {
            assert_eq!(v.standard_columns()[0], UrlCol::Address);
        }
    }

    #[test]
    fn files_that_are_not_pages_show_fewer_columns() {
        use UrlCol::*;
        let page_only = [IndexReason, Title, H1, WordCount, Inlinks];
        let images = View::Internal.columns_for(&Filter::Content(Content::Image));
        assert_eq!(images[..2], [Address, ImageAlt]);
        for c in [
            Content::Image,
            Content::Css,
            Content::Script,
            Content::Pdf,
            Content::Other,
        ] {
            let filter = Filter::Content(c);
            for v in [View::All, View::Internal, View::External] {
                let shown = v.columns_for(&filter);
                assert!(!shown.iter().any(|c| page_only.contains(c)), "{c:?}");
                assert_eq!(shown.contains(&ImageAlt), c == Content::Image);
                assert_ne!(v.columns_key(&filter), v.key());
            }
        }
        let pages = Filter::Content(Content::Page);
        assert_eq!(
            View::Internal.columns_for(&pages),
            View::Internal.standard_columns()
        );
        assert_eq!(View::Internal.columns_key(&pages), View::Internal.key());
    }
}
