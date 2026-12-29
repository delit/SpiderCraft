//! The list of checks: stable id, default type and priority. Names and explanations live in
//! `texts/<language>.json`, so they can be edited and translated without code.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Wrong; should be fixed.
    Issue,
    /// May be wrong; look at it.
    Warning,
    /// Not wrong, but could be better.
    Opportunity,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Issue => "issue",
            Kind::Warning => "warning",
            Kind::Opportunity => "opportunity",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    High,
    Medium,
    Low,
}

impl Priority {
    pub fn as_str(self) -> &'static str {
        match self {
            Priority::High => "high",
            Priority::Medium => "medium",
            Priority::Low => "low",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CheckDef {
    /// `category.name`; never changes once released.
    pub id: &'static str,
    pub kind: Kind,
    pub priority: Priority,
}

impl CheckDef {
    pub fn category(&self) -> &'static str {
        self.id.split('.').next().unwrap_or(self.id)
    }
}

const fn def(id: &'static str, kind: Kind, priority: Priority) -> CheckDef {
    CheckDef { id, kind, priority }
}

use Kind::{Issue as I, Opportunity as O, Warning as W};
use Priority::{High as H, Low as L, Medium as M};

pub const CHECKS: &[CheckDef] = &[
    def("response.no_response", I, H),
    def("response.redirect_3xx", W, L),
    def("response.client_error", I, H),
    def("response.server_error", I, H),
    def("response.blocked_robots", W, H),
    def("response.refresh_redirect", W, M),
    def("response.redirect_chain", W, M),
    def("response.redirect_loop", I, H),
    def("response.external_error", I, M),
    def("response.external_not_found", I, M),
    def("title.missing", I, H),
    def("title.duplicate", O, M),
    def("title.multiple", I, M),
    def("title.too_long", O, M),
    def("title.too_short", O, L),
    def("title.same_as_h1", O, L),
    def("title.outside_head", I, H),
    def("description.missing", O, L),
    def("description.duplicate", O, L),
    def("description.multiple", I, M),
    def("description.too_long", O, L),
    def("description.too_short", O, L),
    def("description.outside_head", I, H),
    def("h1.missing", I, M),
    def("h1.duplicate", O, L),
    def("h1.multiple", W, L),
    def("h1.too_long", O, L),
    def("h1.non_sequential", W, L),
    def("h1.alt_text_only", W, L),
    def("h2.missing", W, L),
    def("h2.duplicate", O, L),
    def("h2.multiple", O, L),
    def("h2.too_long", O, L),
    def("h2.non_sequential", W, L),
    def("h3.missing", O, L),
    def("h3.duplicate", O, L),
    def("h3.too_long", O, L),
    def("h3.non_sequential", W, L),
    def("h4.missing", O, L),
    def("h4.duplicate", O, L),
    def("h4.too_long", O, L),
    def("h4.non_sequential", W, L),
    def("url.too_long", O, L),
    def("url.non_ascii", W, L),
    def("url.underscores", O, L),
    def("url.uppercase", O, L),
    def("url.space", W, L),
    def("url.multiple_slashes", W, L),
    def("url.repeated_segment", O, L),
    def("url.parameters", O, L),
    def("url.tracking_parameters", W, M),
    def("content.exact_duplicate", I, H),
    def("content.low_word_count", O, M),
    def("content.lorem_ipsum", I, M),
    def("content.soft_404", W, H),
    def("image.too_large", O, M),
    def("image.alt_missing", I, L),
    def("image.alt_empty", W, L),
    def("image.alt_too_long", O, L),
    def("image.missing_dimensions", O, L),
    def("canonical.missing", W, M),
    def("canonical.multiple", W, M),
    def("canonical.conflicting", I, H),
    def("canonical.relative", W, L),
    def("canonical.fragment", W, L),
    def("canonical.outside_head", I, H),
    def("canonical.non_indexable_target", I, H),
    def("canonical.unlinked", W, L),
    def("directive.noindex", W, H),
    def("directive.nofollow", W, M),
    def("directive.none", W, H),
    def("directive.other", O, L),
    def("directive.outside_head", I, M),
    def("link.deep_page", O, L),
    def("link.no_internal_outlinks", W, M),
    def("link.many_internal_outlinks", W, L),
    def("link.many_external_outlinks", W, L),
    def("link.empty_anchor", W, L),
    def("link.non_descriptive_anchor", O, L),
    def("link.internal_nofollow", W, L),
    def("link.localhost", I, H),
    def("security.http_url", I, H),
    def("security.mixed_content", I, H),
    def("security.insecure_form", I, H),
    def("security.unsafe_blank_target", W, L),
    def("security.protocol_relative", W, L),
    def("security.missing_hsts", W, M),
    def("security.missing_csp", W, L),
    def("security.missing_nosniff", W, L),
    def("security.missing_frame_options", W, L),
    def("security.weak_referrer_policy", W, L),
    def("security.bad_content_type", W, M),
    def("validation.invalid_head_element", I, H),
    def("validation.missing_head", W, M),
    def("validation.multiple_head", I, H),
    def("validation.missing_body", W, M),
    def("validation.multiple_body", I, H),
    def("validation.element_order", I, H),
    def("validation.document_too_large", W, M),
    def("hreflang.invalid_code", I, M),
    def("hreflang.outside_head", I, M),
    def("hreflang.no_self", W, L),
    def("hreflang.no_return", I, M),
    def("hreflang.bad_target", I, M),
    def("social.og_missing", O, L),
    def("social.og_incomplete", O, L),
    def("structured.missing", O, L),
    def("structured.invalid_json", I, M),
    def("structured.no_type", W, L),
    def("structured.incomplete", O, M),
    def("structured.no_organization", O, M),
    def("sitemap.none", O, L),
    def("sitemap.unlinked", W, M),
    def("sitemap.non_indexable", I, M),
    def("ai.search_bot_blocked", I, H),
    def("ai.user_bot_blocked", W, L),
    def("ai.firewall_blocked", W, H),
    def("ai.js_only_content", W, H),
    def("ai.noai_directive", W, M),
    def("ai.training_bot_blocked", W, L),
    def("ai.llms_txt_missing", O, L),
    def("ai.llms_txt_invalid", W, L),
    def("javascript.content", W, M),
    def("javascript.links", O, M),
    def("javascript.tags_changed", O, L),
    def("javascript.directives_changed", W, H),
    def("javascript.redirect", W, M),
    def("javascript.failed", W, L),
    def("a11y.image_alt", I, M),
    def("a11y.area_alt", I, M),
    def("a11y.input_image_alt", I, M),
    def("a11y.object_alt", I, M),
    def("a11y.role_img_alt", I, M),
    def("a11y.button_name", I, M),
    def("a11y.input_button_name", I, M),
    def("a11y.link_name", I, M),
    def("a11y.label", I, M),
    def("a11y.multiple_labels", W, M),
    def("a11y.frame_title", I, M),
    def("a11y.html_lang", I, M),
    def("a11y.html_lang_valid", I, M),
    def("a11y.lang_mismatch", W, L),
    def("a11y.document_title", I, M),
    def("a11y.bypass", I, M),
    def("a11y.blink", I, M),
    def("a11y.meta_refresh", I, M),
    def("a11y.dl", W, L),
    def("a11y.dlitem", W, L),
    def("a11y.list", W, L),
    def("a11y.listitem", W, L),
    def("a11y.aria_hidden_body", I, H),
    def("a11y.aria_hidden_focus", I, M),
    def("a11y.aria_roles", I, M),
    def("a11y.aria_deprecated_role", W, L),
    def("a11y.aria_valid_attr", I, M),
    def("a11y.aria_valid_attr_value", I, M),
    def("a11y.aria_required_attr", I, M),
    def("a11y.aria_allowed_attr", W, M),
    def("a11y.aria_command_name", I, M),
    def("a11y.aria_input_field_name", I, M),
    def("a11y.aria_toggle_field_name", I, M),
    def("a11y.aria_meter_name", I, M),
    def("a11y.aria_progressbar_name", I, M),
    def("a11y.aria_tooltip_name", I, M),
    def("a11y.duplicate_id_aria", I, M),
    def("a11y.nested_interactive", I, M),
    def("a11y.server_image_map", W, M),
    def("a11y.td_headers", W, L),
    def("a11y.video_caption", W, M),
    def("a11y.lang_valid", W, M),
    def("a11y.meta_viewport", I, M),
    def("a11y.meta_refresh_any", O, L),
    def("a11y.label_in_name", I, M),
    def("a11y.autocomplete_valid", W, M),
    def("a11y.inline_spacing", W, L),
    def("a11y.target_size", W, L),
    def("a11y.accesskeys", W, L),
    def("a11y.aria_dialog_name", W, L),
    def("a11y.aria_treeitem_name", W, L),
    def("a11y.empty_heading", W, L),
    def("a11y.empty_table_header", W, L),
    def("a11y.frame_title_unique", W, L),
    def("a11y.heading_order", W, L),
    def("a11y.image_redundant_alt", O, L),
    def("a11y.landmark_banner_top", W, L),
    def("a11y.landmark_complementary_top", W, L),
    def("a11y.landmark_contentinfo_top", W, L),
    def("a11y.landmark_main_top", W, L),
    def("a11y.landmark_one_banner", W, L),
    def("a11y.landmark_one_contentinfo", W, L),
    def("a11y.landmark_one_main_only", W, L),
    def("a11y.landmark_main", W, L),
    def("a11y.meta_viewport_large", O, L),
    def("a11y.page_has_h1", W, L),
    def("a11y.scope_attr", W, L),
    def("a11y.skip_link", W, L),
    def("a11y.tabindex", W, L),
    def("a11y.table_duplicate_name", O, L),
];

/// The WCAG version and level an accessibility check belongs to, or good practice beyond them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Wcag {
    A20,
    AA20,
    AAA20,
    A21,
    AA21,
    AA22,
    Practice,
}

impl Wcag {
    pub const ALL: [Wcag; 7] = [
        Wcag::A20,
        Wcag::AA20,
        Wcag::AAA20,
        Wcag::A21,
        Wcag::AA21,
        Wcag::AA22,
        Wcag::Practice,
    ];

    /// A stable name, such as `wcag20a`.
    pub fn key(self) -> &'static str {
        match self {
            Wcag::A20 => "wcag20a",
            Wcag::AA20 => "wcag20aa",
            Wcag::AAA20 => "wcag20aaa",
            Wcag::A21 => "wcag21a",
            Wcag::AA21 => "wcag21aa",
            Wcag::AA22 => "wcag22aa",
            Wcag::Practice => "practice",
        }
    }

    /// The checks of this level.
    pub fn checks(self) -> impl Iterator<Item = &'static str> {
        ACCESS
            .iter()
            .filter(move |(_, w, _)| *w == self)
            .map(|(id, _, _)| *id)
    }
}

/// Each accessibility check with its level and the success criterion it tests (none for good
/// practice). The criteria are those of the public WCAG 2.x recommendation.
const ACCESS: &[(&str, Wcag, &str)] = &[
    ("a11y.image_alt", Wcag::A20, "1.1.1"),
    ("a11y.area_alt", Wcag::A20, "1.1.1"),
    ("a11y.input_image_alt", Wcag::A20, "1.1.1"),
    ("a11y.object_alt", Wcag::A20, "1.1.1"),
    ("a11y.role_img_alt", Wcag::A20, "1.1.1"),
    ("a11y.button_name", Wcag::A20, "4.1.2"),
    ("a11y.input_button_name", Wcag::A20, "4.1.2"),
    ("a11y.link_name", Wcag::A20, "2.4.4"),
    ("a11y.label", Wcag::A20, "4.1.2"),
    ("a11y.multiple_labels", Wcag::A20, "3.3.2"),
    ("a11y.frame_title", Wcag::A20, "4.1.2"),
    ("a11y.html_lang", Wcag::A20, "3.1.1"),
    ("a11y.html_lang_valid", Wcag::A20, "3.1.1"),
    ("a11y.lang_mismatch", Wcag::A20, "3.1.1"),
    ("a11y.document_title", Wcag::A20, "2.4.2"),
    ("a11y.bypass", Wcag::A20, "2.4.1"),
    ("a11y.blink", Wcag::A20, "2.2.2"),
    ("a11y.meta_refresh", Wcag::A20, "2.2.1"),
    ("a11y.dl", Wcag::A20, "1.3.1"),
    ("a11y.dlitem", Wcag::A20, "1.3.1"),
    ("a11y.list", Wcag::A20, "1.3.1"),
    ("a11y.listitem", Wcag::A20, "1.3.1"),
    ("a11y.aria_hidden_body", Wcag::A20, "4.1.2"),
    ("a11y.aria_hidden_focus", Wcag::A20, "4.1.2"),
    ("a11y.aria_roles", Wcag::A20, "4.1.2"),
    ("a11y.aria_deprecated_role", Wcag::A20, "4.1.2"),
    ("a11y.aria_valid_attr", Wcag::A20, "4.1.2"),
    ("a11y.aria_valid_attr_value", Wcag::A20, "4.1.2"),
    ("a11y.aria_required_attr", Wcag::A20, "4.1.2"),
    ("a11y.aria_allowed_attr", Wcag::A20, "4.1.2"),
    ("a11y.aria_command_name", Wcag::A20, "4.1.2"),
    ("a11y.aria_input_field_name", Wcag::A20, "4.1.2"),
    ("a11y.aria_toggle_field_name", Wcag::A20, "4.1.2"),
    ("a11y.aria_meter_name", Wcag::A20, "1.1.1"),
    ("a11y.aria_progressbar_name", Wcag::A20, "1.1.1"),
    ("a11y.aria_tooltip_name", Wcag::A20, "4.1.2"),
    ("a11y.duplicate_id_aria", Wcag::A20, "4.1.2"),
    ("a11y.nested_interactive", Wcag::A20, "4.1.2"),
    ("a11y.server_image_map", Wcag::A20, "2.1.1"),
    ("a11y.td_headers", Wcag::A20, "1.3.1"),
    ("a11y.video_caption", Wcag::A20, "1.2.2"),
    ("a11y.lang_valid", Wcag::AA20, "3.1.2"),
    ("a11y.meta_viewport", Wcag::AA20, "1.4.4"),
    ("a11y.meta_refresh_any", Wcag::AAA20, "2.2.4"),
    ("a11y.label_in_name", Wcag::A21, "2.5.3"),
    ("a11y.autocomplete_valid", Wcag::AA21, "1.3.5"),
    ("a11y.inline_spacing", Wcag::AA21, "1.4.12"),
    ("a11y.target_size", Wcag::AA22, "2.5.8"),
    ("a11y.accesskeys", Wcag::Practice, ""),
    ("a11y.aria_dialog_name", Wcag::Practice, ""),
    ("a11y.aria_treeitem_name", Wcag::Practice, ""),
    ("a11y.empty_heading", Wcag::Practice, ""),
    ("a11y.empty_table_header", Wcag::Practice, ""),
    ("a11y.frame_title_unique", Wcag::Practice, ""),
    ("a11y.heading_order", Wcag::Practice, ""),
    ("a11y.image_redundant_alt", Wcag::Practice, ""),
    ("a11y.landmark_banner_top", Wcag::Practice, ""),
    ("a11y.landmark_complementary_top", Wcag::Practice, ""),
    ("a11y.landmark_contentinfo_top", Wcag::Practice, ""),
    ("a11y.landmark_main_top", Wcag::Practice, ""),
    ("a11y.landmark_one_banner", Wcag::Practice, ""),
    ("a11y.landmark_one_contentinfo", Wcag::Practice, ""),
    ("a11y.landmark_one_main_only", Wcag::Practice, ""),
    ("a11y.landmark_main", Wcag::Practice, ""),
    ("a11y.meta_viewport_large", Wcag::Practice, ""),
    ("a11y.page_has_h1", Wcag::Practice, ""),
    ("a11y.scope_attr", Wcag::Practice, ""),
    ("a11y.skip_link", Wcag::Practice, ""),
    ("a11y.tabindex", Wcag::Practice, ""),
    ("a11y.table_duplicate_name", Wcag::Practice, ""),
];

/// Level and success criterion of an accessibility check.
pub fn wcag(id: &str) -> Option<(Wcag, &'static str)> {
    ACCESS
        .iter()
        .find(|(i, _, _)| *i == id)
        .map(|(_, w, c)| (*w, *c))
}

pub fn find(id: &str) -> Option<&'static CheckDef> {
    CHECKS.iter().find(|c| c.id == id)
}

/// A language of the texts. English is the original; the others are translations in
/// `texts/<code>.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    De,
    Es,
    Fr,
    Ja,
    Ko,
    Pt,
    Sv,
    Tr,
}

impl Lang {
    pub const ALL: [Lang; 9] = [
        Lang::En,
        Lang::De,
        Lang::Es,
        Lang::Fr,
        Lang::Ja,
        Lang::Ko,
        Lang::Pt,
        Lang::Sv,
        Lang::Tr,
    ];

    /// The language code, also the name of its text files.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::De => "de",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::Ja => "ja",
            Lang::Ko => "ko",
            Lang::Pt => "pt",
            Lang::Sv => "sv",
            Lang::Tr => "tr",
        }
    }

    /// The language whose code starts `locale`, such as `sv-SE` or `pt_BR`.
    pub fn from_locale(locale: &str) -> Option<Lang> {
        let code = locale.get(..2)?.to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }

    /// Whether numbers are written with a decimal comma, as in 1,5.
    pub fn decimal_comma(self) -> bool {
        matches!(
            self,
            Lang::De | Lang::Es | Lang::Fr | Lang::Pt | Lang::Sv | Lang::Tr
        )
    }

    /// What separates thousands, as in 12 345.
    pub fn thousands(self) -> char {
        match self {
            Lang::En | Lang::Ja | Lang::Ko => ',',
            Lang::De | Lang::Es | Lang::Pt | Lang::Tr => '.',
            Lang::Fr | Lang::Sv => '\u{a0}',
        }
    }
}

/// Name and plain-language explanation of a check.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckText {
    pub name: String,
    /// What it is.
    pub what: String,
    /// Why it matters.
    pub why: String,
    /// How to fix it.
    pub fix: String,
}

type Texts = HashMap<String, CheckText>;

fn texts(lang: Lang) -> &'static Texts {
    static TEXTS: [OnceLock<Texts>; 9] = [const { OnceLock::new() }; 9];
    let source = match lang {
        Lang::En => include_str!("../texts/en.json"),
        Lang::De => include_str!("../texts/de.json"),
        Lang::Es => include_str!("../texts/es.json"),
        Lang::Fr => include_str!("../texts/fr.json"),
        Lang::Ja => include_str!("../texts/ja.json"),
        Lang::Ko => include_str!("../texts/ko.json"),
        Lang::Pt => include_str!("../texts/pt.json"),
        Lang::Sv => include_str!("../texts/sv.json"),
        Lang::Tr => include_str!("../texts/tr.json"),
    };
    let i = Lang::ALL.iter().position(|l| *l == lang).unwrap_or(0);
    TEXTS[i].get_or_init(|| {
        serde_json::from_str(source)
            .unwrap_or_else(|e| panic!("texts/{}.json is not valid: {e}", lang.code()))
    })
}

pub fn text(id: &str, lang: Lang) -> Option<&'static CheckText> {
    texts(lang).get(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// The HTML tags a text mentions, such as `<head>`, in order.
    fn regex_lite_tags(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = text;
        while let Some(i) = rest.find('<') {
            rest = &rest[i + 1..];
            let name: String = rest
                .chars()
                .take_while(|c| *c == '/' || c.is_ascii_alphanumeric())
                .collect();
            if name
                .trim_start_matches('/')
                .starts_with(|c: char| c.is_ascii_alphabetic())
            {
                out.push(name);
            }
        }
        out.sort();
        out
    }

    #[test]
    fn every_accessibility_check_has_a_level() {
        for c in CHECKS.iter().filter(|c| c.category() == "a11y") {
            assert!(wcag(c.id).is_some(), "{}", c.id);
        }
        assert_eq!(
            ACCESS.len(),
            CHECKS.iter().filter(|c| c.category() == "a11y").count()
        );
        assert!(Wcag::ALL.iter().all(|w| w.checks().next().is_some()));
    }

    #[test]
    fn ids_are_unique_and_every_check_is_explained_in_every_language() {
        let ids: HashSet<_> = CHECKS.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), CHECKS.len());
        for lang in Lang::ALL {
            for id in &ids {
                let t = text(id, lang).unwrap_or_else(|| panic!("{id} has no {lang:?} text"));
                for part in [&t.name, &t.what, &t.why, &t.fix] {
                    assert!(!part.trim().is_empty(), "{id} {lang:?} has an empty part");
                }
            }
            for id in texts(lang).keys() {
                assert!(ids.contains(id.as_str()), "{lang:?} text for unknown {id}");
            }
        }
        let tags = regex_lite_tags;
        for id in ids {
            let en = text(id, Lang::En).unwrap();
            for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
                let other = text(id, lang).unwrap();
                assert_ne!(en.what, other.what, "{id} is not translated to {lang:?}");
                for (a, b) in [
                    (&en.name, &other.name),
                    (&en.what, &other.what),
                    (&en.why, &other.why),
                    (&en.fix, &other.fix),
                ] {
                    assert_eq!(tags(a), tags(b), "{id} {lang:?} has other HTML tags");
                }
            }
        }
    }
}
