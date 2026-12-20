//! Settings for the checks: the `checks` section of the crawl configuration.

use crate::catalogue::{CheckDef, Kind, Priority, find};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct CheckConfig {
    /// Title, description, heading, content and depth checks skip pages that search engines
    /// won't index anyway (noindex, canonicalised, redirecting).
    pub only_indexable: bool,
    /// Per check id: switch it off, or change its type or priority.
    pub overrides: BTreeMap<String, Override>,
    pub thresholds: Thresholds,
    /// Link texts that say nothing about the target. Compared without case and punctuation.
    pub non_descriptive_anchors: Vec<String>,
    /// Phrases that suggest a "not found" page.
    pub soft_404_phrases: Vec<String>,
    /// Query parameters used for tracking. A trailing `*` matches any ending.
    pub tracking_parameters: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Override {
    pub enabled: Option<bool>,
    #[serde(rename = "type")]
    pub kind: Option<Kind>,
    pub priority: Option<Priority>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Thresholds {
    pub title_min_chars: u32,
    pub title_max_chars: u32,
    pub title_min_px: u32,
    pub title_max_px: u32,
    pub description_min_chars: u32,
    pub description_max_chars: u32,
    pub description_min_px: u32,
    pub description_max_px: u32,
    pub heading_max_chars: u32,
    pub url_max_chars: u32,
    pub min_words: u32,
    /// Longer pages are only checked for "not found" phrases in their title and H1.
    pub soft_404_max_words: u32,
    pub max_image_bytes: u64,
    pub alt_max_chars: u32,
    pub max_depth: u32,
    pub max_internal_links: u32,
    pub max_external_links: u32,
    pub max_document_bytes: u64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds {
            title_min_chars: 30,
            title_max_chars: 60,
            title_min_px: 200,
            title_max_px: 600,
            description_min_chars: 70,
            description_max_chars: 155,
            description_min_px: 400,
            description_max_px: 1000,
            heading_max_chars: 100,
            url_max_chars: 115,
            min_words: 200,
            soft_404_max_words: 150,
            max_image_bytes: 450 * 1024,
            alt_max_chars: 125,
            max_depth: 4,
            max_internal_links: 1000,
            max_external_links: 100,
            max_document_bytes: 2 * 1024 * 1024,
        }
    }
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

impl Default for CheckConfig {
    fn default() -> Self {
        CheckConfig {
            only_indexable: true,
            overrides: BTreeMap::new(),
            thresholds: Thresholds::default(),
            non_descriptive_anchors: strings(&[
                "click here",
                "click",
                "here",
                "read more",
                "more",
                "learn more",
                "more info",
                "more information",
                "this page",
                "this link",
                "link",
                "see more",
                "continue",
                "continue reading",
                "details",
                "go",
                "klicka här",
                "klicka",
                "här",
                "läs mer",
                "läs mer här",
                "mer",
                "mer info",
                "mer information",
                "se mer",
                "visa mer",
                "denna sida",
                "den här sidan",
                "länk",
                "fortsätt",
                "fortsätt läsa",
                "detaljer",
            ]),
            soft_404_phrases: strings(&[
                "page not found",
                "404 not found",
                "error 404",
                "404 error",
                "page cannot be found",
                "page can't be found",
                "page could not be found",
                "page doesn't exist",
                "page does not exist",
                "sidan hittades inte",
                "sidan kunde inte hittas",
                "sidan kan inte hittas",
                "sidan finns inte",
                "hittar inte sidan",
                "hittade inte sidan",
            ]),
            tracking_parameters: strings(&[
                "utm_*", "gclid", "gbraid", "wbraid", "dclid", "fbclid", "msclkid", "_ga", "_gl",
                "mc_cid", "mc_eid",
            ]),
        }
    }
}

impl CheckConfig {
    pub fn validate(&self) -> Result<()> {
        for id in self.overrides.keys() {
            if find(id).is_none() {
                bail!("checks.overrides: there is no check called '{id}'");
            }
        }
        let t = &self.thresholds;
        for (name, min, max) in [
            ("title_*_chars", t.title_min_chars, t.title_max_chars),
            ("title_*_px", t.title_min_px, t.title_max_px),
            (
                "description_*_chars",
                t.description_min_chars,
                t.description_max_chars,
            ),
            (
                "description_*_px",
                t.description_min_px,
                t.description_max_px,
            ),
        ] {
            if min > max {
                bail!("checks.thresholds.{name}: the minimum is larger than the maximum");
            }
        }
        Ok(())
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.overrides
            .get(id)
            .and_then(|o| o.enabled)
            .unwrap_or(true)
    }

    /// Type and priority of a check after overrides.
    pub fn effective(&self, def: &CheckDef) -> (Kind, Priority) {
        let o = self.overrides.get(def.id);
        (
            o.and_then(|o| o.kind).unwrap_or(def.kind),
            o.and_then(|o| o.priority).unwrap_or(def.priority),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_and_bad_values() {
        let c: CheckConfig = serde_json::from_str(
            r#"{"overrides": {"title.missing": {"priority": "low"}, "h2.missing": {"enabled": false}}}"#,
        )
        .unwrap();
        c.validate().unwrap();
        assert!(!c.is_enabled("h2.missing") && c.is_enabled("title.missing"));
        assert_eq!(
            c.effective(find("title.missing").unwrap()),
            (Kind::Issue, Priority::Low)
        );
        let bad: CheckConfig =
            serde_json::from_str(r#"{"overrides": {"title.mising": {}}}"#).unwrap();
        assert!(bad.validate().is_err());
        let bad: CheckConfig =
            serde_json::from_str(r#"{"thresholds": {"title_min_chars": 99}}"#).unwrap();
        assert!(bad.validate().is_err());
    }
}
