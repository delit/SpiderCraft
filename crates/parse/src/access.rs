//! Accessibility of one page, read from its HTML alone: text alternatives, names of controls,
//! valid ARIA, language, structure and landmarks.
//!
//! The rules follow the public WCAG 2.x success criteria and the WAI-ARIA 1.2 and HTML-AAM
//! specifications. Without a browser there is no style sheet or script, so what only shows when
//! a page is drawn (contrast, focus, sizes from CSS) is not judged here.

use crate::collapse_ws;
use ego_tree::iter::Edge;
use scraper::{ElementRef, Html, Node};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Most places kept per check and page; the rest are counted in the last one.
const MAX_PER_CHECK: usize = 10;
const MAX_ANCESTORS: usize = 256;
const MAX_SNIPPET: usize = 140;

/// One problem on a page: the check it belongs to and where it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AccessFact {
    pub check: String,
    pub detail: String,
}

/// Every valid role of WAI-ARIA 1.2, DPUB-ARIA and Graphics-ARIA (abstract roles are not).
const ROLES: &[&str] = &[
    "alert",
    "alertdialog",
    "application",
    "article",
    "banner",
    "blockquote",
    "button",
    "caption",
    "cell",
    "checkbox",
    "code",
    "columnheader",
    "combobox",
    "comment",
    "complementary",
    "contentinfo",
    "definition",
    "deletion",
    "dialog",
    "directory",
    "document",
    "emphasis",
    "feed",
    "figure",
    "form",
    "generic",
    "grid",
    "gridcell",
    "group",
    "heading",
    "image",
    "img",
    "insertion",
    "link",
    "list",
    "listbox",
    "listitem",
    "log",
    "main",
    "mark",
    "marquee",
    "math",
    "menu",
    "menubar",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "meter",
    "navigation",
    "none",
    "note",
    "option",
    "paragraph",
    "presentation",
    "progressbar",
    "radio",
    "radiogroup",
    "region",
    "row",
    "rowgroup",
    "rowheader",
    "scrollbar",
    "search",
    "searchbox",
    "separator",
    "slider",
    "spinbutton",
    "status",
    "strong",
    "subscript",
    "suggestion",
    "superscript",
    "switch",
    "tab",
    "table",
    "tablist",
    "tabpanel",
    "term",
    "textbox",
    "time",
    "timer",
    "toolbar",
    "tooltip",
    "tree",
    "treegrid",
    "treeitem",
    "doc-abstract",
    "doc-acknowledgments",
    "doc-afterword",
    "doc-appendix",
    "doc-backlink",
    "doc-biblioentry",
    "doc-bibliography",
    "doc-biblioref",
    "doc-chapter",
    "doc-colophon",
    "doc-conclusion",
    "doc-cover",
    "doc-credit",
    "doc-credits",
    "doc-dedication",
    "doc-endnote",
    "doc-endnotes",
    "doc-epigraph",
    "doc-epilogue",
    "doc-errata",
    "doc-example",
    "doc-footnote",
    "doc-foreword",
    "doc-glossary",
    "doc-glossref",
    "doc-index",
    "doc-introduction",
    "doc-noteref",
    "doc-notice",
    "doc-pagebreak",
    "doc-pagefooter",
    "doc-pageheader",
    "doc-pagelist",
    "doc-part",
    "doc-preface",
    "doc-prologue",
    "doc-pullquote",
    "doc-qna",
    "doc-subtitle",
    "doc-tip",
    "doc-toc",
    "graphics-document",
    "graphics-object",
    "graphics-symbol",
];

const DEPRECATED_ROLES: &[&str] = &["directory", "doc-biblioentry", "doc-endnote"];

/// Every `aria-*` attribute of WAI-ARIA 1.2 and 1.3.
const ATTRIBUTES: &[&str] = &[
    "aria-activedescendant",
    "aria-atomic",
    "aria-autocomplete",
    "aria-braillelabel",
    "aria-brailleroledescription",
    "aria-busy",
    "aria-checked",
    "aria-colcount",
    "aria-colindex",
    "aria-colindextext",
    "aria-colspan",
    "aria-controls",
    "aria-current",
    "aria-describedby",
    "aria-description",
    "aria-details",
    "aria-disabled",
    "aria-dropeffect",
    "aria-errormessage",
    "aria-expanded",
    "aria-flowto",
    "aria-grabbed",
    "aria-haspopup",
    "aria-hidden",
    "aria-invalid",
    "aria-keyshortcuts",
    "aria-label",
    "aria-labelledby",
    "aria-level",
    "aria-live",
    "aria-modal",
    "aria-multiline",
    "aria-multiselectable",
    "aria-orientation",
    "aria-owns",
    "aria-placeholder",
    "aria-posinset",
    "aria-pressed",
    "aria-readonly",
    "aria-relevant",
    "aria-required",
    "aria-roledescription",
    "aria-rowcount",
    "aria-rowindex",
    "aria-rowindextext",
    "aria-rowspan",
    "aria-selected",
    "aria-setsize",
    "aria-sort",
    "aria-valuemax",
    "aria-valuemin",
    "aria-valuenow",
    "aria-valuetext",
];

/// Attributes that only some roles may have, with those roles.
const ROLE_ATTRIBUTES: &[(&str, &[&str])] = &[
    (
        "aria-checked",
        &[
            "checkbox",
            "menuitemcheckbox",
            "menuitemradio",
            "option",
            "radio",
            "switch",
            "treeitem",
        ],
    ),
    (
        "aria-selected",
        &[
            "gridcell",
            "option",
            "row",
            "tab",
            "columnheader",
            "rowheader",
            "treeitem",
        ],
    ),
    ("aria-pressed", &["button"]),
    ("aria-modal", &["dialog", "alertdialog"]),
    ("aria-multiline", &["textbox", "searchbox"]),
    (
        "aria-multiselectable",
        &["grid", "listbox", "tablist", "tree", "treegrid"],
    ),
    ("aria-sort", &["columnheader", "rowheader"]),
    ("aria-autocomplete", &["combobox", "searchbox", "textbox"]),
    ("aria-placeholder", &["textbox", "searchbox"]),
    (
        "aria-valuenow",
        &[
            "meter",
            "progressbar",
            "scrollbar",
            "separator",
            "slider",
            "spinbutton",
        ],
    ),
    (
        "aria-valuemin",
        &[
            "meter",
            "progressbar",
            "scrollbar",
            "separator",
            "slider",
            "spinbutton",
        ],
    ),
    (
        "aria-valuemax",
        &[
            "meter",
            "progressbar",
            "scrollbar",
            "separator",
            "slider",
            "spinbutton",
        ],
    ),
    (
        "aria-level",
        &["heading", "listitem", "row", "treeitem", "comment"],
    ),
];

/// Roles that need an attribute to work, unless the element itself already gives it.
const REQUIRED: &[(&str, &str)] = &[
    ("checkbox", "aria-checked"),
    ("menuitemcheckbox", "aria-checked"),
    ("menuitemradio", "aria-checked"),
    ("radio", "aria-checked"),
    ("switch", "aria-checked"),
    ("combobox", "aria-expanded"),
    ("heading", "aria-level"),
    ("slider", "aria-valuenow"),
    ("scrollbar", "aria-valuenow"),
    ("meter", "aria-valuenow"),
];

/// Values a browser can fill in by itself, from the HTML standard.
const AUTOCOMPLETE: &[&str] = &[
    "on",
    "off",
    "name",
    "honorific-prefix",
    "given-name",
    "additional-name",
    "family-name",
    "honorific-suffix",
    "nickname",
    "email",
    "username",
    "new-password",
    "current-password",
    "one-time-code",
    "organization-title",
    "organization",
    "street-address",
    "address-line1",
    "address-line2",
    "address-line3",
    "address-level1",
    "address-level2",
    "address-level3",
    "address-level4",
    "country",
    "country-name",
    "postal-code",
    "cc-name",
    "cc-given-name",
    "cc-additional-name",
    "cc-family-name",
    "cc-number",
    "cc-exp",
    "cc-exp-month",
    "cc-exp-year",
    "cc-csc",
    "cc-type",
    "transaction-currency",
    "transaction-amount",
    "language",
    "bday",
    "bday-day",
    "bday-month",
    "bday-year",
    "sex",
    "url",
    "photo",
    "tel",
    "tel-country-code",
    "tel-national",
    "tel-area-code",
    "tel-local",
    "tel-local-prefix",
    "tel-local-suffix",
    "tel-extension",
    "impp",
    "webauthn",
];

fn has(list: &[&str], value: &str) -> bool {
    list.contains(&value)
}

fn attr<'a>(el: &ElementRef<'a>, name: &str) -> Option<&'a str> {
    el.value().attr(name)
}

fn filled(value: Option<&str>) -> Option<String> {
    value.map(collapse_ws).filter(|v| !v.is_empty())
}

/// The first role named, in lower case.
fn explicit_role(el: &ElementRef) -> Option<String> {
    attr(el, "role")
        .and_then(|r| r.split_ascii_whitespace().next())
        .map(str::to_ascii_lowercase)
}

/// The role an element has by itself, for the elements whose role matters here.
fn native_role(el: &ElementRef) -> Option<&'static str> {
    let e = el.value();
    Some(match e.name() {
        "a" | "area" if e.attr("href").is_some() => "link",
        "button" => "button",
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading",
        "li" => "listitem",
        "ul" | "ol" | "menu" => "list",
        "select" => "listbox",
        "textarea" => "textbox",
        "option" => "option",
        "progress" => "progressbar",
        "meter" => "meter",
        "dialog" => "dialog",
        "tr" => "row",
        "td" => "cell",
        "th" => "columnheader",
        "img" => "img",
        "input" => match input_type(el).as_str() {
            "checkbox" => "checkbox",
            "radio" => "radio",
            "range" => "slider",
            "number" => "spinbutton",
            "button" | "submit" | "reset" | "image" => "button",
            "search" => "searchbox",
            "hidden" => return None,
            _ => "textbox",
        },
        _ => return None,
    })
}

fn role(el: &ElementRef) -> Option<String> {
    explicit_role(el)
        .filter(|r| has(ROLES, r))
        .or_else(|| native_role(el).map(str::to_string))
}

fn input_type(el: &ElementRef) -> String {
    attr(el, "type")
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "text".into())
}

fn ancestors<'a>(el: &ElementRef<'a>) -> impl Iterator<Item = ElementRef<'a>> {
    el.ancestors()
        .take(MAX_ANCESTORS)
        .filter_map(ElementRef::wrap)
}

fn parent<'a>(el: &ElementRef<'a>) -> Option<ElementRef<'a>> {
    el.parent().and_then(ElementRef::wrap)
}

fn child_elements<'a>(el: &ElementRef<'a>) -> impl Iterator<Item = ElementRef<'a>> {
    el.children().filter_map(ElementRef::wrap)
}

fn styled_hidden(el: &ElementRef) -> bool {
    attr(el, "style").is_some_and(|s| {
        let s: String = s
            .to_ascii_lowercase()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        s.contains("display:none") || s.contains("visibility:hidden")
    })
}

/// Hidden from everyone, so nothing about it can be a problem.
fn hidden(el: &ElementRef) -> bool {
    std::iter::once(*el).chain(ancestors(el)).any(|a| {
        let name = a.value().name();
        a.value().attr("hidden").is_some()
            || matches!(name, "template" | "script" | "style" | "noscript" | "head")
            || styled_hidden(&a)
    })
}

/// Hidden from assistive technology, or from everyone.
fn unheard(el: &ElementRef) -> bool {
    hidden(el)
        || std::iter::once(*el).chain(ancestors(el)).any(|a| {
            a.value()
                .attr("aria-hidden")
                .is_some_and(|v| v.trim() == "true")
        })
}

fn disabled(el: &ElementRef) -> bool {
    attr(el, "disabled").is_some()
}

fn tabindex(el: &ElementRef) -> Option<i64> {
    attr(el, "tabindex").and_then(|t| t.trim().parse().ok())
}

/// Can be reached with the keyboard.
fn focusable(el: &ElementRef) -> bool {
    if disabled(el) || tabindex(el).is_some_and(|t| t < 0) {
        return false;
    }
    let e = el.value();
    let native = match e.name() {
        "a" | "area" => e.attr("href").is_some(),
        "button" | "select" | "textarea" | "iframe" | "summary" => true,
        "input" => input_type(el) != "hidden",
        _ => false,
    };
    native
        || tabindex(el).is_some()
        || e.attr("contenteditable")
            .is_some_and(|v| !v.eq_ignore_ascii_case("false"))
}

/// Something a user can act on, such as a link, a button or a field.
fn interactive(el: &ElementRef) -> bool {
    let e = el.value();
    let native = match e.name() {
        "a" => e.attr("href").is_some(),
        "button" | "select" | "textarea" => true,
        "input" => input_type(el) != "hidden",
        _ => false,
    };
    native
        || explicit_role(el).is_some_and(|r| {
            matches!(
                r.as_str(),
                "button"
                    | "link"
                    | "checkbox"
                    | "radio"
                    | "switch"
                    | "menuitem"
                    | "menuitemcheckbox"
                    | "menuitemradio"
                    | "tab"
                    | "textbox"
                    | "searchbox"
                    | "combobox"
                    | "slider"
                    | "spinbutton"
                    | "option"
                    | "treeitem"
            )
        })
}

/// The element's start tag, short: what it is and the attributes that tell which one.
fn snippet(el: &ElementRef) -> String {
    const SHOWN: &[&str] = &[
        "id",
        "role",
        "type",
        "name",
        "href",
        "src",
        "alt",
        "lang",
        "title",
        "aria-label",
        "for",
        "class",
    ];
    let e = el.value();
    let mut out = format!("<{}", e.name());
    let mut shown = 0;
    for key in SHOWN {
        if shown == 3 {
            break;
        }
        if let Some(v) = e.attr(key) {
            let v = collapse_ws(v);
            let v: String = if v.chars().count() > 40 {
                format!("{}…", v.chars().take(40).collect::<String>())
            } else {
                v
            };
            out += &format!(" {key}=\"{v}\"");
            shown += 1;
        }
    }
    out.push('>');
    if out.chars().count() > MAX_SNIPPET {
        out = out.chars().take(MAX_SNIPPET).collect::<String>() + "…";
    }
    out
}

/// Text inside an element as assistive technology reads it: text, the alt text of images and
/// the labels of things inside, leaving out what is hidden.
fn content_text(el: &ElementRef) -> String {
    let mut out = String::new();
    let mut skip = None;
    for edge in el.traverse() {
        match edge {
            Edge::Open(node) => {
                if skip.is_some() {
                    continue;
                }
                match node.value() {
                    Node::Text(t) => out.push_str(t),
                    Node::Element(e) => {
                        let child = ElementRef::wrap(node).expect("element node");
                        let gone = matches!(e.name(), "script" | "style" | "template")
                            || e.attr("hidden").is_some()
                            || e.attr("aria-hidden").is_some_and(|v| v.trim() == "true")
                            || styled_hidden(&child);
                        if gone && node.id() != el.id() {
                            skip = Some(node.id());
                            continue;
                        }
                        if node.id() != el.id() {
                            let label = e.attr("aria-label").map(collapse_ws);
                            if let Some(label) = label.filter(|l| !l.is_empty()) {
                                out += &format!(" {label} ");
                                skip = Some(node.id());
                                continue;
                            }
                        }
                        if matches!(e.name(), "img" | "area")
                            || (e.name() == "input" && input_type(&child) == "image")
                        {
                            out += &format!(" {} ", e.attr("alt").unwrap_or(""));
                        }
                        if e.name() == "svg" {
                            let title = child
                                .children()
                                .filter_map(ElementRef::wrap)
                                .find(|c| c.value().name() == "title")
                                .map(|t| t.text().collect::<String>());
                            if let Some(title) = title {
                                out += &format!(" {title} ");
                            }
                            skip = Some(node.id());
                            continue;
                        }
                        out.push(' ');
                    }
                    _ => {}
                }
            }
            Edge::Close(node) => {
                if skip == Some(node.id()) {
                    skip = None;
                }
            }
        }
    }
    collapse_ws(&out)
}

/// What the page knows about all of its elements at once.
struct Page<'a> {
    ids: HashMap<&'a str, Vec<ElementRef<'a>>>,
    /// Labels pointing at an id with `for`.
    labels_for: HashMap<&'a str, Vec<ElementRef<'a>>>,
}

impl<'a> Page<'a> {
    fn new(doc: &'a Html) -> Page<'a> {
        let mut ids: HashMap<&str, Vec<ElementRef>> = HashMap::new();
        let mut labels_for: HashMap<&str, Vec<ElementRef>> = HashMap::new();
        for e in doc.root_element().descendent_elements() {
            if let Some(id) = e.value().attr("id").filter(|i| !i.is_empty()) {
                ids.entry(id).or_default().push(e);
            }
            if e.value().name() == "label"
                && let Some(f) = e.value().attr("for")
            {
                labels_for.entry(f).or_default().push(e);
            }
        }
        Page { ids, labels_for }
    }

    fn exists(&self, id: &str) -> bool {
        self.ids.contains_key(id)
    }

    /// Text of the elements named by `aria-labelledby`.
    fn labelled_by(&self, el: &ElementRef) -> Option<String> {
        let ids = attr(el, "aria-labelledby")?;
        let names: Vec<String> = ids
            .split_ascii_whitespace()
            .filter_map(|id| self.ids.get(id).and_then(|e| e.first()))
            .map(|e| filled(e.value().attr("aria-label")).unwrap_or_else(|| content_text(e)))
            .collect();
        filled(Some(&names.join(" ")))
    }

    /// Name given by ARIA or a title, without the element's own content.
    fn given_name(&self, el: &ElementRef) -> Option<String> {
        self.labelled_by(el)
            .or_else(|| filled(attr(el, "aria-label")))
            .or_else(|| filled(attr(el, "title")))
    }

    /// Name given by ARIA, or from the content, or a title.
    fn name_from_content(&self, el: &ElementRef) -> Option<String> {
        self.labelled_by(el)
            .or_else(|| filled(attr(el, "aria-label")))
            .or_else(|| filled(Some(&content_text(el))))
            .or_else(|| filled(attr(el, "title")))
    }

    /// The labels of a form field: those that point at it and the one around it.
    fn labels(&self, el: &ElementRef<'a>) -> Vec<ElementRef<'a>> {
        let mut out: Vec<ElementRef> = attr(el, "id")
            .and_then(|id| self.labels_for.get(id))
            .cloned()
            .unwrap_or_default();
        if let Some(around) = ancestors(el).find(|a| a.value().name() == "label")
            && !out.iter().any(|l| l.id() == around.id())
        {
            out.push(around);
        }
        out
    }

    fn field_name(&self, el: &ElementRef<'a>) -> Option<String> {
        self.labelled_by(el)
            .or_else(|| filled(attr(el, "aria-label")))
            .or_else(|| {
                let text: Vec<String> = self.labels(el).iter().map(content_text).collect();
                filled(Some(&text.join(" ")))
            })
            .or_else(|| filled(attr(el, "title")))
            .or_else(|| filled(attr(el, "placeholder")))
    }
}

/// Problems found so far, in the order of the page, with at most a few places per check.
#[derive(Default)]
struct Found {
    places: BTreeMap<&'static str, Vec<String>>,
    counts: BTreeMap<&'static str, usize>,
    order: Vec<&'static str>,
}

impl Found {
    fn add(&mut self, check: &'static str, detail: String) {
        let count = self.counts.entry(check).or_insert(0);
        *count += 1;
        if *count == 1 {
            self.order.push(check);
        }
        let places = self.places.entry(check).or_default();
        if places.len() < MAX_PER_CHECK {
            places.push(detail);
        }
    }

    fn at(&mut self, check: &'static str, el: &ElementRef) {
        self.add(check, snippet(el));
    }

    fn into_facts(mut self) -> Vec<AccessFact> {
        let mut out = Vec::new();
        for check in self.order {
            let places = self.places.remove(check).unwrap_or_default();
            let more = self.counts[check].saturating_sub(places.len());
            let last = places.len().saturating_sub(1);
            for (i, detail) in places.into_iter().enumerate() {
                let detail = if i == last && more > 0 {
                    format!("{detail} (+{more})")
                } else {
                    detail
                };
                out.push(AccessFact {
                    check: format!("a11y.{check}"),
                    detail,
                });
            }
        }
        out
    }
}

fn valid_lang(value: &str) -> bool {
    let mut parts = value.split('-');
    let first = parts.next().unwrap_or("");
    (2..=3).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|p| (1..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn primary(lang: &str) -> String {
    lang.trim()
        .split('-')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Whether an ARIA attribute's value is one it can have.
fn valid_value(page: &Page, name: &str, value: &str) -> bool {
    let v = value.trim().to_ascii_lowercase();
    let one_of = |list: &[&str]| list.contains(&v.as_str());
    let whole = |v: &str| v.parse::<i64>().is_ok();
    match name {
        "aria-atomic"
        | "aria-busy"
        | "aria-disabled"
        | "aria-modal"
        | "aria-multiline"
        | "aria-multiselectable"
        | "aria-readonly"
        | "aria-required" => one_of(&["true", "false"]),
        "aria-hidden" | "aria-expanded" | "aria-selected" | "aria-grabbed" => {
            one_of(&["true", "false", "undefined"])
        }
        "aria-checked" | "aria-pressed" => one_of(&["true", "false", "mixed", "undefined"]),
        "aria-current" => one_of(&["page", "step", "location", "date", "time", "true", "false"]),
        "aria-live" => one_of(&["assertive", "off", "polite"]),
        "aria-autocomplete" => one_of(&["inline", "list", "both", "none"]),
        "aria-haspopup" => one_of(&["false", "true", "menu", "listbox", "tree", "grid", "dialog"]),
        "aria-orientation" => one_of(&["horizontal", "vertical", "undefined"]),
        "aria-sort" => one_of(&["ascending", "descending", "none", "other"]),
        "aria-relevant" => v
            .split_ascii_whitespace()
            .all(|t| matches!(t, "additions" | "removals" | "text" | "all")),
        "aria-level" | "aria-posinset" | "aria-colindex" | "aria-rowindex" | "aria-colspan"
        | "aria-rowspan" => whole(&v) && v.parse::<i64>().unwrap_or(0) >= 1,
        "aria-setsize" | "aria-colcount" | "aria-rowcount" => whole(&v),
        "aria-valuemax" | "aria-valuemin" | "aria-valuenow" => v.parse::<f64>().is_ok(),
        "aria-labelledby" | "aria-describedby" | "aria-controls" | "aria-owns" | "aria-flowto"
        | "aria-details" => {
            v.is_empty() || value.split_ascii_whitespace().any(|id| page.exists(id))
        }
        "aria-activedescendant" | "aria-errormessage" => v.is_empty() || page.exists(value.trim()),
        _ => true,
    }
}

/// The landmark an element is: banner, main and so on, or nothing.
fn landmark(el: &ElementRef) -> Option<&'static str> {
    if let Some(r) = explicit_role(el) {
        return match r.as_str() {
            "banner" => Some("banner"),
            "main" => Some("main"),
            "contentinfo" => Some("contentinfo"),
            "complementary" => Some("complementary"),
            "navigation" => Some("navigation"),
            "search" => Some("search"),
            "form" => Some("form"),
            "region" => Some("region"),
            _ => None,
        };
    }
    let sectioned = || {
        ancestors(el).any(|a| {
            matches!(
                a.value().name(),
                "article" | "aside" | "main" | "nav" | "section"
            )
        })
    };
    match el.value().name() {
        "main" => Some("main"),
        "nav" => Some("navigation"),
        "aside" if !sectioned() => Some("complementary"),
        "header" if !sectioned() => Some("banner"),
        "footer" if !sectioned() => Some("contentinfo"),
        _ => None,
    }
}

/// Look for accessibility problems on a parsed page.
pub fn scan(doc: &Html) -> Vec<AccessFact> {
    let page = Page::new(doc);
    let mut f = Found::default();
    let root = doc.root_element();

    // The page as a whole: its language and title.
    let lang = attr(&root, "lang").map(str::trim).filter(|l| !l.is_empty());
    let xml_lang = attr(&root, "xml:lang")
        .map(str::trim)
        .filter(|l| !l.is_empty());
    match (lang, xml_lang) {
        (None, None) => f.add("html_lang", "<html>".into()),
        _ => {
            for l in lang.iter().chain(xml_lang.iter()) {
                if !valid_lang(l) {
                    f.add("html_lang_valid", format!("lang=\"{l}\""));
                }
            }
            if let (Some(a), Some(b)) = (lang, xml_lang)
                && primary(a) != primary(b)
            {
                f.add("lang_mismatch", format!("lang=\"{a}\" xml:lang=\"{b}\""));
            }
        }
    }
    let titles: Vec<ElementRef> = root
        .descendent_elements()
        .filter(|e| e.value().name() == "title" && !ancestors(e).any(|a| a.value().name() == "svg"))
        .collect();
    if !titles
        .iter()
        .any(|t| !collapse_ws(&t.text().collect::<String>()).is_empty())
    {
        f.add("document_title", "<title>".into());
    }

    let mut headings: Vec<u8> = Vec::new();
    let mut accesskeys: HashMap<String, usize> = HashMap::new();
    let mut frame_titles: HashMap<String, usize> = HashMap::new();
    let mut landmarks: Vec<(&'static str, ElementRef)> = Vec::new();
    let mut has_main = false;
    let mut skip_target = false;
    let mut referenced: HashSet<&str> = HashSet::new();

    for el in root.descendent_elements() {
        let e = el.value();
        let name = e.name();
        if matches!(name, "head" | "html") {
            if name == "head" {
                for meta in child_elements(&el).filter(|m| m.value().name() == "meta") {
                    meta_rules(&meta, &mut f);
                }
            }
            continue;
        }
        if hidden(&el) {
            continue;
        }
        let silent = unheard(&el);

        // ARIA: valid roles and attributes.
        if let Some(r) = attr(&el, "role").map(str::trim).filter(|r| !r.is_empty()) {
            let first = r
                .split_ascii_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if !has(ROLES, &first) {
                f.at("aria_roles", &el);
            } else if has(DEPRECATED_ROLES, &first) {
                f.at("aria_deprecated_role", &el);
            }
        }
        let element_role = role(&el);
        let explicit = explicit_role(&el).filter(|r| has(ROLES, r));
        for (key, value) in e.attrs() {
            let key = key.to_ascii_lowercase();
            if !key.starts_with("aria-") {
                continue;
            }
            if !has(ATTRIBUTES, &key) {
                f.add("aria_valid_attr", format!("{key} · {}", snippet(&el)));
                continue;
            }
            if !valid_value(&page, &key, value) {
                f.add(
                    "aria_valid_attr_value",
                    format!("{key}=\"{}\" · {}", collapse_ws(value), snippet(&el)),
                );
            }
            if let Some((_, roles)) = ROLE_ATTRIBUTES.iter().find(|(a, _)| *a == key) {
                let generic = element_role.is_none() && matches!(name, "div" | "span");
                let wrong = explicit
                    .as_ref()
                    .is_some_and(|r| !roles.contains(&r.as_str()));
                if generic || wrong {
                    f.add("aria_allowed_attr", format!("{key} · {}", snippet(&el)));
                }
            }
            if matches!(key.as_str(), "aria-labelledby" | "aria-describedby") {
                referenced.extend(value.split_ascii_whitespace());
            }
        }
        if let Some(r) = &explicit {
            let native = native_role(&el) == Some(r.as_str());
            if let Some((_, needed)) = REQUIRED.iter().find(|(role, _)| role == r)
                && !native
                && attr(&el, needed).is_none()
            {
                f.add("aria_required_attr", format!("{needed} · {}", snippet(&el)));
            }
            let natively_named = matches!(
                name,
                "a" | "button" | "input" | "select" | "textarea" | "img"
            );
            if !silent && !natively_named {
                let by_content = page.name_from_content(&el).is_none();
                let by_label = page.given_name(&el).is_none();
                let check = match r.as_str() {
                    "button" | "link" | "menuitem" if by_content => Some("aria_command_name"),
                    "combobox" | "listbox" | "searchbox" | "slider" | "spinbutton" | "textbox"
                        if by_label =>
                    {
                        Some("aria_input_field_name")
                    }
                    "checkbox" | "menuitemcheckbox" | "menuitemradio" | "radio" | "switch"
                    | "option"
                        if by_content =>
                    {
                        Some("aria_toggle_field_name")
                    }
                    "meter" if by_label => Some("aria_meter_name"),
                    "progressbar" if by_label => Some("aria_progressbar_name"),
                    "tooltip" if by_content => Some("aria_tooltip_name"),
                    "treeitem" if by_content => Some("aria_treeitem_name"),
                    "img" | "image" | "graphics-document" | "graphics-symbol"
                        if page.given_name(&el).is_none()
                            && !(name == "svg" && !content_text(&el).is_empty()) =>
                    {
                        Some("role_img_alt")
                    }
                    _ => None,
                };
                if let Some(check) = check {
                    f.at(check, &el);
                }
            }
            if matches!(r.as_str(), "dialog" | "alertdialog") && page.given_name(&el).is_none() {
                f.at("aria_dialog_name", &el);
            }
        }
        if name == "dialog" && explicit.is_none() && page.given_name(&el).is_none() {
            f.at("aria_dialog_name", &el);
        }
        if attr(&el, "aria-hidden").is_some_and(|v| v.trim() == "true") {
            if name == "body" {
                f.add("aria_hidden_body", "<body aria-hidden=\"true\">".into());
            } else if let Some(inside) = std::iter::once(el)
                .chain(el.descendent_elements())
                .find(focusable)
            {
                f.at("aria_hidden_focus", &inside);
            }
        }

        // Text alternatives.
        match name {
            "img" if !silent => {
                let presentational = matches!(explicit.as_deref(), Some("none" | "presentation"));
                if e.attr("alt").is_none() && !presentational && page.given_name(&el).is_none() {
                    f.at("image_alt", &el);
                }
                if e.attr("ismap").is_some() {
                    f.at("server_image_map", &el);
                }
                if let Some(alt) = filled(e.attr("alt"))
                    && let Some(holder) =
                        ancestors(&el).find(|a| matches!(a.value().name(), "a" | "button"))
                {
                    let around: String = holder.text().collect();
                    if collapse_ws(&around).eq_ignore_ascii_case(&alt) {
                        f.at("image_redundant_alt", &el);
                    }
                }
            }
            "area" if !silent && e.attr("href").is_some() => {
                if filled(e.attr("alt")).is_none() && page.given_name(&el).is_none() {
                    f.at("area_alt", &el);
                }
            }
            "object" if !silent => {
                if page.given_name(&el).is_none() && content_text(&el).is_empty() {
                    f.at("object_alt", &el);
                }
            }
            "video" if !silent => {
                let captions = child_elements(&el).any(|t| {
                    t.value().name() == "track"
                        && t.value().attr("kind").is_some_and(|k| {
                            matches!(
                                k.trim().to_ascii_lowercase().as_str(),
                                "captions" | "subtitles"
                            )
                        })
                });
                if !captions && e.attr("muted").is_none() {
                    f.at("video_caption", &el);
                }
            }
            "blink" | "marquee" => f.at("blink", &el),
            _ => {}
        }

        // Names of links, buttons, fields and frames.
        match name {
            "a" if !silent
                && e.attr("href").is_some()
                && !matches!(explicit.as_deref(), Some("none" | "presentation")) =>
            {
                if page.name_from_content(&el).is_none() {
                    f.at("link_name", &el);
                }
                label_in_name(&el, &mut f);
                small_target(&el, &mut f);
            }
            "button" if !silent => {
                if page.name_from_content(&el).is_none() {
                    f.at("button_name", &el);
                }
                label_in_name(&el, &mut f);
                small_target(&el, &mut f);
            }
            "input" if !silent && !disabled(&el) => {
                let kind = input_type(&el);
                match kind.as_str() {
                    "hidden" => {}
                    "image" => {
                        if filled(e.attr("alt")).is_none() && page.given_name(&el).is_none() {
                            f.at("input_image_alt", &el);
                        }
                    }
                    "button" | "submit" | "reset" => {
                        let value = e.attr("value");
                        let nameless = match kind.as_str() {
                            "button" => filled(value).is_none(),
                            _ => value.is_some_and(|v| v.trim().is_empty()),
                        };
                        if nameless && page.given_name(&el).is_none() {
                            f.at("input_button_name", &el);
                        }
                    }
                    _ => field_rules(&page, &el, &mut f),
                }
            }
            "select" | "textarea" if !silent && !disabled(&el) => field_rules(&page, &el, &mut f),
            "iframe" | "frame" if !silent => match page.given_name(&el) {
                None => f.at("frame_title", &el),
                Some(title) => *frame_titles.entry(title.to_lowercase()).or_insert(0) += 1,
            },
            _ => {}
        }

        // Things inside things that can be clicked, which can't be reached or are read twice.
        if !silent
            && interactive(&el)
            && el.descendent_elements().any(|d| {
                d.id() != el.id()
                    && !hidden(&d)
                    && (interactive(&d) || tabindex(&d).is_some_and(|t| t >= 0))
            })
        {
            f.at("nested_interactive", &el);
        }

        // Structure: headings, lists, definition lists and tables.
        let level = match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" if explicit.is_none() => {
                Some(name.as_bytes()[1] - b'0')
            }
            _ if explicit.as_deref() == Some("heading") => Some(
                attr(&el, "aria-level")
                    .and_then(|l| l.trim().parse::<u8>().ok())
                    .unwrap_or(2)
                    .clamp(1, 9),
            ),
            _ => None,
        };
        if let Some(level) = level.filter(|_| !silent) {
            if page.name_from_content(&el).is_none() {
                f.at("empty_heading", &el);
            }
            if let Some(&before) = headings.last()
                && level > before + 1
            {
                f.add(
                    "heading_order",
                    format!("H{before} → H{level} · {}", snippet(&el)),
                );
            }
            headings.push(level);
        }
        let list_role = explicit.is_none();
        match name {
            "ul" | "ol" if list_role => {
                if child_elements(&el)
                    .any(|c| !matches!(c.value().name(), "li" | "script" | "template"))
                {
                    f.at("list", &el);
                }
            }
            "li" => {
                let fine = parent(&el).is_some_and(|p| {
                    let pr = explicit_role(&p);
                    (matches!(p.value().name(), "ul" | "ol" | "menu")
                        && pr.as_deref().is_none_or(|r| r == "list"))
                        || pr.as_deref() == Some("list")
                });
                if !fine {
                    f.at("listitem", &el);
                }
            }
            "dl" if list_role => {
                let allowed = |c: &ElementRef| {
                    matches!(c.value().name(), "dt" | "dd" | "script" | "template")
                };
                let wrong = child_elements(&el).any(|c| {
                    if c.value().name() == "div" {
                        child_elements(&c).any(|g| !allowed(&g))
                    } else {
                        !allowed(&c)
                    }
                });
                if wrong {
                    f.at("dl", &el);
                }
            }
            "dt" | "dd" => {
                let p = parent(&el);
                let in_list = p.is_some_and(|p| {
                    p.value().name() == "dl"
                        || (p.value().name() == "div"
                            && parent(&p).is_some_and(|g| g.value().name() == "dl"))
                });
                if !in_list {
                    f.at("dlitem", &el);
                }
            }
            "th" => {
                if content_text(&el).is_empty() && page.given_name(&el).is_none() {
                    f.at("empty_table_header", &el);
                }
            }
            "td" => {
                if let Some(headers) = attr(&el, "headers") {
                    let table = ancestors(&el).find(|a| a.value().name() == "table");
                    let in_table = |id: &str| {
                        table.is_some_and(|t| {
                            t.descendent_elements()
                                .any(|d| d.value().attr("id") == Some(id) && d.id() != el.id())
                        })
                    };
                    if headers.split_ascii_whitespace().any(|id| !in_table(id)) {
                        f.at("td_headers", &el);
                    }
                }
            }
            "table" => {
                let caption = child_elements(&el)
                    .find(|c| c.value().name() == "caption")
                    .map(|c| content_text(&c));
                if let (Some(summary), Some(caption)) = (filled(e.attr("summary")), caption)
                    && summary.eq_ignore_ascii_case(&caption)
                {
                    f.at("table_duplicate_name", &el);
                }
            }
            _ => {}
        }
        if let Some(scope) = attr(&el, "scope") {
            let good = matches!(
                scope.trim().to_ascii_lowercase().as_str(),
                "row" | "col" | "rowgroup" | "colgroup"
            );
            if name != "th" || !good {
                f.at("scope_attr", &el);
            }
        }

        // Language of parts, keys, order and spacing.
        if let Some(l) = attr(&el, "lang").map(str::trim).filter(|l| !l.is_empty())
            && !valid_lang(l)
        {
            f.add("lang_valid", format!("lang=\"{l}\" · {}", snippet(&el)));
        }
        if let Some(key) = filled(attr(&el, "accesskey")) {
            *accesskeys.entry(key.to_lowercase()).or_insert(0) += 1;
        }
        if tabindex(&el).is_some_and(|t| t > 0) {
            f.at("tabindex", &el);
        }
        if let Some(style) = attr(&el, "style") {
            let style = style.to_ascii_lowercase();
            let forced = style.split(';').any(|d| {
                let d: String = d.chars().filter(|c| !c.is_whitespace()).collect();
                (d.starts_with("line-height:")
                    || d.starts_with("letter-spacing:")
                    || d.starts_with("word-spacing:"))
                    && d.ends_with("!important")
            });
            if forced {
                f.at("inline_spacing", &el);
            }
        }
        if let Some(value) = attr(&el, "autocomplete")
            && matches!(name, "input" | "select" | "textarea")
            && !valid_autocomplete(value)
        {
            f.add(
                "autocomplete_valid",
                format!("autocomplete=\"{}\" · {}", collapse_ws(value), snippet(&el)),
            );
        }

        // Landmarks and ways to skip past what repeats.
        if let Some(mark) = landmark(&el) {
            if mark == "main" {
                has_main = true;
            }
            landmarks.push((mark, el));
        }
        if name == "a"
            && let Some(fragment) = attr(&el, "href").and_then(|h| h.trim().strip_prefix('#'))
        {
            let fragment = percent_decode(fragment);
            if !fragment.is_empty() && !fragment.eq_ignore_ascii_case("top") {
                let named = || {
                    root.descendent_elements().any(|a| {
                        a.value().name() == "a" && a.value().attr("name") == Some(fragment.as_str())
                    })
                };
                if page.exists(&fragment) || named() {
                    skip_target = true;
                } else {
                    f.at("skip_link", &el);
                }
            }
        }
    }

    // Landmarks: one main, one banner and one footer, none of them inside another.
    let inside_other = |el: &ElementRef| ancestors(el).any(|a| landmark(&a).is_some());
    let mut tops: HashMap<&str, usize> = HashMap::new();
    for (mark, el) in &landmarks {
        let nested = inside_other(el);
        let check = match *mark {
            "banner" if nested => Some("landmark_banner_top"),
            "contentinfo" if nested => Some("landmark_contentinfo_top"),
            "main" if nested => Some("landmark_main_top"),
            "complementary"
                if ancestors(el)
                    .any(|a| matches!(landmark(&a), Some(m) if m != "region" && m != "form")) =>
            {
                Some("landmark_complementary_top")
            }
            _ => None,
        };
        if let Some(check) = check {
            f.at(check, el);
        }
        if !nested {
            *tops.entry(mark).or_insert(0) += 1;
        }
    }
    for (mark, check) in [
        ("banner", "landmark_one_banner"),
        ("contentinfo", "landmark_one_contentinfo"),
        ("main", "landmark_one_main_only"),
    ] {
        if tops.get(mark).copied().unwrap_or(0) > 1 {
            let tag = match mark {
                "banner" => "<header>",
                "contentinfo" => "<footer>",
                _ => "<main>",
            };
            f.add(check, format!("{} × {tag}", tops[mark]));
        }
    }
    let body = root
        .descendent_elements()
        .find(|e| e.value().name() == "body");
    let frameset = root
        .descendent_elements()
        .any(|e| e.value().name() == "frameset");
    if !frameset && body.is_some() {
        if !has_main {
            f.add("landmark_main", "<main>".into());
        }
        if !headings.contains(&1) {
            f.add("page_has_h1", "<h1>".into());
        }
        if !has_main && headings.is_empty() && !skip_target {
            f.add("bypass", "<body>".into());
        }
    }

    // Values used more than once.
    for (key, n) in accesskeys.into_iter().filter(|(_, n)| *n > 1) {
        f.add("accesskeys", format!("accesskey=\"{key}\" × {n}"));
    }
    for (title, n) in frame_titles.into_iter().filter(|(_, n)| *n > 1) {
        f.add("frame_title_unique", format!("title=\"{title}\" × {n}"));
    }
    let mut twice: Vec<&str> = referenced
        .into_iter()
        .chain(page.labels_for.keys().copied())
        .filter(|id| page.ids.get(id).is_some_and(|e| e.len() > 1))
        .collect();
    twice.sort_unstable();
    twice.dedup();
    for id in twice {
        f.add(
            "duplicate_id_aria",
            format!("id=\"{id}\" × {}", page.ids[id].len()),
        );
    }
    f.into_facts()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(
                std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"),
                16,
            )
        {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn valid_autocomplete(value: &str) -> bool {
    let tokens: Vec<String> = value
        .split_ascii_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    let Some((last, rest)) = tokens.split_last() else {
        return true;
    };
    let last = if last == "webauthn" && rest.last().is_some() {
        &rest[rest.len() - 1]
    } else {
        last
    };
    has(AUTOCOMPLETE, last)
        && tokens
            .iter()
            .filter(|t| *t != last && *t != "webauthn")
            .all(|t| {
                t.starts_with("section-")
                    || matches!(
                        t.as_str(),
                        "shipping" | "billing" | "home" | "work" | "mobile" | "fax" | "pager"
                    )
            })
}

/// A form field needs a name, and only one label.
fn field_rules<'a>(page: &Page<'a>, el: &ElementRef<'a>, f: &mut Found) {
    if page.field_name(el).is_none() {
        f.at("label", el);
    }
    if page.labels(el).len() > 1 {
        f.at("multiple_labels", el);
    }
}

/// A visible text that is not part of the name set with `aria-label`: speech users say what
/// they see.
fn label_in_name(el: &ElementRef, f: &mut Found) {
    let Some(label) = filled(attr(el, "aria-label")) else {
        return;
    };
    let seen = content_text(el);
    if seen.chars().count() >= 2 && !label.to_lowercase().contains(&seen.to_lowercase()) {
        f.at("label_in_name", el);
    }
}

/// A link or button made only of a small image, likely smaller than 24 by 24 pixels.
fn small_target(el: &ElementRef, f: &mut Found) {
    let text: String = el.text().collect();
    if !collapse_ws(&text).is_empty() {
        return;
    }
    let mut images = el
        .descendent_elements()
        .filter(|d| matches!(d.value().name(), "img" | "svg"));
    let (Some(image), None) = (images.next(), images.next()) else {
        return;
    };
    let size = |key| {
        image
            .value()
            .attr(key)
            .and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok())
    };
    if let (Some(w), Some(h)) = (size("width"), size("height"))
        && w < 24.0
        && h < 24.0
    {
        f.at("target_size", el);
    }
}

/// A page that reloads itself or can't be zoomed.
fn meta_rules(meta: &ElementRef, f: &mut Found) {
    let e = meta.value();
    let content = e.attr("content").unwrap_or("").to_ascii_lowercase();
    if e.attr("http-equiv")
        .is_some_and(|h| h.trim().eq_ignore_ascii_case("refresh"))
    {
        let delay = content
            .split([';', ','])
            .next()
            .and_then(|d| d.trim().parse::<f64>().ok());
        if let Some(delay) = delay.filter(|d| *d > 0.0) {
            let detail = format!(
                "<meta http-equiv=\"refresh\" content=\"{}\">",
                collapse_ws(&content)
            );
            if delay <= 72_000.0 {
                f.add("meta_refresh", detail.clone());
            }
            f.add("meta_refresh_any", detail);
        }
    }
    if e.attr("name")
        .is_some_and(|n| n.trim().eq_ignore_ascii_case("viewport"))
    {
        let mut no_zoom = false;
        let mut largest = None;
        for part in content.split([',', ';']) {
            let mut kv = part.splitn(2, '=');
            let key = kv.next().unwrap_or("").trim();
            let value = kv.next().unwrap_or("").trim();
            match key {
                "user-scalable" => {
                    no_zoom |=
                        value == "no" || value.parse::<f64>().is_ok_and(|v| v > -1.0 && v < 1.0);
                }
                "maximum-scale" => largest = value.parse::<f64>().ok(),
                _ => {}
            }
        }
        let detail = format!(
            "<meta name=\"viewport\" content=\"{}\">",
            collapse_ws(&content)
        );
        if no_zoom || largest.is_some_and(|m| m < 2.0) {
            f.add("meta_viewport", detail);
        } else if largest.is_some_and(|m| m < 5.0) {
            f.add("meta_viewport_large", detail);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(html: &str) -> BTreeMap<String, Vec<String>> {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for a in scan(&Html::parse_document(html)) {
            out.entry(a.check.trim_start_matches("a11y.").to_string())
                .or_default()
                .push(a.detail);
        }
        out
    }

    const GOOD_HEAD: &str = r#"<!doctype html><html lang="en"><head><title>Fine</title>
        <meta name="viewport" content="width=device-width, initial-scale=1"></head>"#;

    fn page(body: &str) -> String {
        format!(
            "{GOOD_HEAD}<body><header>Site</header><nav><a href=\"/\">Home</a></nav><main><h1>Fine</h1>{body}</main><footer>Foot</footer></body></html>"
        )
    }

    #[test]
    fn a_careful_page_has_nothing() {
        let html = page(
            r##"<a href="#c">Skip</a><h2 id="c">Part</h2>
            <img src="a.png" alt="A cat"><img src="b.png" alt="">
            <form><label for="n">Name</label><input id="n" autocomplete="name">
              <label>Mail <input type="email" autocomplete="work email"></label>
              <input type="search" aria-label="Search"><input type="submit">
              <select title="Size"><option>S</option></select></form>
            <button aria-label="Close the menu">Close</button>
            <div role="checkbox" aria-checked="false" tabindex="0">Agree</div>
            <ul><li>One</li></ul><dl><dt>T</dt><dd>D</dd><div><dt>U</dt><dd>E</dd></div></dl>
            <table><caption>Prices</caption><tr><th scope="col">Item</th></tr><tr><td>Tea</td></tr></table>
            <iframe src="x" title="Map"></iframe><video controls><track kind="captions" src="c.vtt"></video>
            <aside>More</aside><p lang="sv-SE">Hej</p>
            <div aria-hidden="true"><span>Decoration</span></div>
            <svg role="img" aria-label="Logo"></svg><a href="/x"><img src="i.png" alt="Help" width="32" height="32"></a>"##,
        );
        assert_eq!(found(&html), BTreeMap::new());
    }

    #[test]
    fn missing_names_and_text_alternatives() {
        let html = page(
            r#"<img src="a.png"><a href="/x"></a><button></button><input type="button">
            <input type="submit" value=""><input type="image" src="go.png"><input id="q">
            <label for="d">One</label><label>Two <input id="d"></label>
            <map><area href="/m"></map><iframe src="f"></iframe><object data="o.swf"></object>
            <div role="button"></div><div role="textbox">typed</div><div role="switch" aria-checked="true"></div>
            <div role="progressbar"></div><div role="meter" aria-valuenow="1"></div><span role="tooltip"></span>
            <div role="dialog"></div><div role="treeitem"></div><span role="img"></span>
            <a href="/y" aria-label="Read more">Prices</a><video src="v.mp4"></video><img src="m.png" alt="Map" ismap>"#,
        );
        let got = found(&html);
        for check in [
            "image_alt",
            "link_name",
            "button_name",
            "input_button_name",
            "input_image_alt",
            "label",
            "multiple_labels",
            "area_alt",
            "frame_title",
            "object_alt",
            "aria_command_name",
            "aria_input_field_name",
            "aria_toggle_field_name",
            "aria_progressbar_name",
            "aria_meter_name",
            "aria_tooltip_name",
            "aria_dialog_name",
            "aria_treeitem_name",
            "role_img_alt",
            "label_in_name",
            "video_caption",
            "server_image_map",
        ] {
            assert!(got.contains_key(check), "{check}: {got:?}");
        }
        assert_eq!(got["input_button_name"].len(), 2);
    }

    #[test]
    fn aria_that_does_not_work() {
        let html = page(
            r#"<div role="buton">x</div><div role="directory">x</div><div aria-lable="x">x</div>
            <div aria-hidden="yes">x</div><span aria-labelledby="nobody">x</span>
            <div aria-checked="true">x</div><div role="link" aria-pressed="true">x</div>
            <div role="checkbox">x</div><div role="heading">x</div>
            <div aria-hidden="true"><a href="/z">z</a></div>
            <a href="/w"><button>Inner</button></a>
            <p id="twice">a</p><p id="twice">b</p><input aria-describedby="twice" aria-label="x">"#,
        );
        let got = found(&html);
        for check in [
            "aria_roles",
            "aria_deprecated_role",
            "aria_valid_attr",
            "aria_valid_attr_value",
            "aria_allowed_attr",
            "aria_required_attr",
            "aria_hidden_focus",
            "nested_interactive",
            "duplicate_id_aria",
        ] {
            assert!(got.contains_key(check), "{check}: {got:?}");
        }
        assert_eq!(got["aria_required_attr"].len(), 2, "{got:?}");
        assert_eq!(got["aria_valid_attr_value"].len(), 2, "{got:?}");
    }

    #[test]
    fn structure_language_and_landmarks() {
        let html = r##"<!doctype html><html lang="english" xml:lang="sv"><head>
            <meta http-equiv="refresh" content="30"><meta name="viewport" content="width=device-width, maximum-scale=1">
            </head><body><main><main>x</main><header role="banner">b</header></main>
            <nav><footer role="contentinfo">f</footer><div role="complementary">a</div></nav>
            <h2>Two</h2><h4>Four</h4><h3></h3><ul><p>x</p></ul><li>alone</li><dl><p>x</p></dl><dd>alone</dd>
            <table summary="Prices"><caption>Prices</caption><tr><th></th><td headers="nope" scope="row">1</td></tr></table>
            <a href="#nowhere">Skip</a><a href="/a" accesskey="s">A</a><a href="/b" accesskey="S">B</a>
            <span tabindex="3">x</span><p style="line-height: 1 !important">x</p><p lang="12">x</p>
            <input aria-label="x" autocomplete="birthday"><blink>old</blink>
            <iframe title="Ad" src="1"></iframe><iframe title="ad" src="2"></iframe></body></html>"##;
        let got = found(html);
        for check in [
            "html_lang_valid",
            "lang_mismatch",
            "meta_refresh",
            "meta_refresh_any",
            "meta_viewport",
            "landmark_main_top",
            "landmark_banner_top",
            "landmark_contentinfo_top",
            "landmark_complementary_top",
            "heading_order",
            "empty_heading",
            "list",
            "listitem",
            "dl",
            "dlitem",
            "table_duplicate_name",
            "empty_table_header",
            "td_headers",
            "scope_attr",
            "skip_link",
            "accesskeys",
            "tabindex",
            "inline_spacing",
            "lang_valid",
            "autocomplete_valid",
            "blink",
            "frame_title_unique",
            "page_has_h1",
        ] {
            assert!(got.contains_key(check), "{check}: {got:?}");
        }
        assert!(!got.contains_key("html_lang"));
        let bare = found(
            "<html><head></head><body aria-hidden=\"true\"><main>x</main><main>y</main><header>a</header><header>b</header><p>text</p></body></html>",
        );
        for check in [
            "html_lang",
            "document_title",
            "landmark_one_main_only",
            "landmark_one_banner",
            "aria_hidden_body",
        ] {
            assert!(bare.contains_key(check), "{check}: {bare:?}");
        }
        let nothing =
            found("<html lang=\"en\"><head><title>t</title></head><body><p>text</p></body></html>");
        assert!(
            nothing.contains_key("bypass") && nothing.contains_key("landmark_main"),
            "{nothing:?}"
        );
        let large = found(
            "<html lang=\"en\"><head><meta name=\"viewport\" content=\"maximum-scale=3\"></head><body></body></html>",
        );
        assert!(large.contains_key("meta_viewport_large") && !large.contains_key("meta_viewport"));
    }

    #[test]
    fn small_linked_images_and_many_places() {
        let mut body =
            String::from(r#"<a href="/i"><img src="i.png" alt="Help" width="16" height="16"></a>"#);
        for i in 0..15 {
            body += &format!("<img src=\"{i}.png\">");
        }
        let got = found(&page(&body));
        assert!(got.contains_key("target_size"));
        assert_eq!(got["image_alt"].len(), MAX_PER_CHECK);
        assert!(got["image_alt"].last().unwrap().ends_with("(+5)"));
    }
}
