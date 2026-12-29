//! Crawl configuration: one JSON document, editable by hand, with defaults for every key.
//! Unknown keys are rejected so typos are caught. See `docs/CLI.md` for each setting.

use anyhow::{Context, Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use spidercraft_parse::{ExtractOptions, SearchRule, Searches};
use spidercraft_rules::CheckConfig;
use std::collections::BTreeMap;
use std::path::Path;

pub const CONFIG_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct CrawlConfig {
    /// Version of this configuration format.
    pub schema_version: u32,
    /// Which URLs are crawled (followed) from the start URL.
    pub scope: ScopeMode,
    /// Request external and out-of-scope URLs once to record their status (never followed further).
    pub check_external: bool,
    /// Store/crawl switches per kind of link.
    pub discovery: Discovery,
    pub robots: RobotsConfig,
    /// Follow internal links marked nofollow/sponsored/ugc (or on a page-level nofollow page).
    pub follow_internal_nofollow: bool,
    /// Same for external links.
    pub follow_external_nofollow: bool,
    pub limits: Limits,
    pub speed: Speed,
    pub retries: Retries,
    /// Regular expressions; if any are given, discovered URLs must match at least one.
    pub include: Vec<String>,
    /// Regular expressions; discovered URLs matching any are not stored or crawled.
    pub exclude: Vec<String>,
    pub rewrite: Rewrite,
    pub request: RequestConfig,
    /// Running the JavaScript of pages in a hidden browser.
    pub javascript: JavaScript,
    /// What counts as page content; applied while crawling.
    pub content: ContentConfig,
    /// Words and phrases to look for on every page; applied while crawling.
    pub searches: Vec<SearchRule>,
    /// The SEO checks; can be changed and re-run after the crawl.
    pub checks: CheckConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ContentConfig {
    /// CSS selectors for the parts to count; empty means the whole page body.
    pub include: Vec<String>,
    /// CSS selectors for parts to leave out.
    pub exclude: Vec<String>,
    /// Filler phrases that should never be published.
    pub placeholder_phrases: Vec<String>,
    /// Save each page's HTML in the crawl, so it can be read afterwards. Takes disk space.
    pub save_source: bool,
}

impl Default for ContentConfig {
    fn default() -> Self {
        ContentConfig {
            include: Vec::new(),
            exclude: vec!["nav".into(), "footer".into()],
            placeholder_phrases: spidercraft_rules::together(&spidercraft_rules::STANDARD, |p| {
                p.filler
            }),
            save_source: false,
        }
    }
}

impl ContentConfig {
    pub fn extract_options(&self) -> Result<ExtractOptions> {
        ExtractOptions::new(&self.include, &self.exclude, &self.placeholder_phrases)
            .context("content")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct JavaScript {
    /// Open every page in Edge or Chrome, as installed on the computer, and read it as it is
    /// after its scripts have run. Much slower. Off unless chosen: it runs what the website
    /// sends, in a browser without a window and with an empty profile.
    pub run: bool,
    /// Also open links to other websites whose answer is an empty page that scripts fill in,
    /// to see whether they lead to a "not found" page. Only when `run` is on.
    pub check_external: bool,
    /// The longest wait for a page to be ready, in seconds.
    pub wait_secs: u64,
}

impl Default for JavaScript {
    fn default() -> Self {
        JavaScript {
            run: false,
            check_external: true,
            wait_secs: 8,
        }
    }
}

impl Default for CrawlConfig {
    fn default() -> Self {
        CrawlConfig {
            schema_version: CONFIG_SCHEMA_VERSION,
            scope: ScopeMode::Folder,
            check_external: true,
            discovery: Discovery::default(),
            robots: RobotsConfig::default(),
            follow_internal_nofollow: false,
            follow_external_nofollow: false,
            limits: Limits::default(),
            speed: Speed::default(),
            retries: Retries::default(),
            include: Vec::new(),
            exclude: Vec::new(),
            rewrite: Rewrite::default(),
            request: RequestConfig::default(),
            javascript: JavaScript::default(),
            content: ContentConfig::default(),
            searches: Vec::new(),
            checks: CheckConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScopeMode {
    /// Same host, at or below the start URL's folder (default).
    Folder,
    /// Whole host of the start URL.
    Host,
    /// Every subdomain of the start URL's registrable domain.
    AllSubdomains,
    /// Only the start URL itself (its links are checked, not followed).
    SingleUrl,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    /// Record these links and their targets.
    pub store: bool,
    /// Request the targets.
    pub crawl: bool,
}

impl Switch {
    pub const ON: Switch = Switch {
        store: true,
        crawl: true,
    };
    pub const STORE_ONLY: Switch = Switch {
        store: true,
        crawl: false,
    };
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Discovery {
    pub images: Switch,
    pub css: Switch,
    pub scripts: Switch,
    pub canonicals: Switch,
    pub pagination: Switch,
    pub hreflang: Switch,
    pub meta_refresh: Switch,
    pub iframes: Switch,
}

impl Default for Discovery {
    fn default() -> Self {
        Discovery {
            images: Switch::ON,
            css: Switch::ON,
            scripts: Switch::ON,
            canonicals: Switch::ON,
            pagination: Switch::STORE_ONLY,
            hreflang: Switch::STORE_ONLY,
            meta_refresh: Switch::ON,
            iframes: Switch::ON,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RobotsMode {
    /// Obey robots.txt (default).
    Respect,
    /// Do not download robots.txt at all.
    Ignore,
    /// Download and report what would be blocked, but crawl anyway.
    Report,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct RobotsConfig {
    pub mode: RobotsMode,
    /// Product token used to pick the robots.txt group (case-insensitive).
    pub user_agent_token: String,
    /// At the start of a crawl, also ask for the start page as each AI crawler and as a web
    /// browser, to see whether the server turns AI crawlers away. One request each. Off unless
    /// chosen: the requests carry the crawlers' names, and a firewall that checks where crawlers
    /// come from may take them for fake crawlers.
    pub try_ai_crawlers: bool,
}

impl Default for RobotsConfig {
    fn default() -> Self {
        RobotsConfig {
            mode: RobotsMode::Respect,
            user_agent_token: "SpiderCraft".into(),
            try_ai_crawlers: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    /// Maximum link depth from the start URL (start = 0). `null` = unlimited.
    pub max_depth: Option<u32>,
    /// Maximum number of URLs to request. `null` = unlimited.
    pub max_urls: Option<u64>,
    pub max_url_length: usize,
    pub max_links_per_page: usize,
    /// Body bytes read per response; the rest is skipped and the response marked truncated.
    pub max_page_bytes: u64,
    pub timeout_secs: u64,
    pub max_redirects: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_depth: None,
            max_urls: None,
            max_url_length: 10_000,
            max_links_per_page: 10_000,
            max_page_bytes: 50 * 1024 * 1024,
            timeout_secs: 20,
            max_redirects: 10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Speed {
    /// Simultaneous requests.
    pub concurrency: usize,
    /// Upper limit on requests per second per host. `null` = no limit.
    pub max_requests_per_second: Option<f64>,
    /// Slow down automatically on 429, 503 and dropped connections, then recover gradually.
    pub auto_throttle: bool,
    /// Longest `Retry-After` wait that is honoured, in seconds.
    pub max_retry_after_secs: u64,
}

impl Default for Speed {
    fn default() -> Self {
        Speed {
            concurrency: 5,
            max_requests_per_second: None,
            auto_throttle: true,
            max_retry_after_secs: 600,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Retries {
    /// Extra attempts for 5xx responses (other than 503).
    pub server_error: u32,
    /// Extra attempts for timeouts and connection failures.
    pub connection: u32,
    /// Extra attempts for 429 and 503 responses.
    pub rate_limited: u32,
}

impl Default for Retries {
    fn default() -> Self {
        Retries {
            server_error: 1,
            connection: 1,
            rate_limited: 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Rewrite {
    /// Keep `#fragment` (normally removed, as search engines ignore it).
    pub keep_fragment: bool,
    /// Query parameters to remove from discovered URLs (exact names, case-sensitive).
    pub remove_parameters: Vec<String>,
    /// Applied in order to every discovered URL.
    pub regex_replace: Vec<RegexReplace>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RegexReplace {
    pub pattern: String,
    pub replacement: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CookieMode {
    /// Cookies set by a redirect are sent to its target only; nothing is kept between pages.
    Session,
    /// One cookie jar for the whole crawl.
    Persistent,
    /// Never send cookies.
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct RequestConfig {
    pub user_agent: String,
    /// Extra request headers, sent with every request.
    pub headers: BTreeMap<String, String>,
    pub cookies: CookieMode,
    /// HTTP basic authentication per host. The password is read from the named environment
    /// variable and is never stored in the crawl or in exports.
    pub basic_auth: Vec<BasicAuth>,
}

impl Default for RequestConfig {
    fn default() -> Self {
        RequestConfig {
            user_agent: format!(
                "Mozilla/5.0 (compatible; SpiderCraft/{})",
                env!("CARGO_PKG_VERSION")
            ),
            headers: BTreeMap::new(),
            cookies: CookieMode::Session,
            basic_auth: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BasicAuth {
    /// Host name, optionally with `:port`.
    pub host: String,
    pub username: String,
    pub password_env: String,
}

impl CrawlConfig {
    /// Everything that is read from a page's HTML.
    pub fn extract_options(&self) -> Result<ExtractOptions> {
        let searches = Searches::new(&self.searches).context("searches")?;
        Ok(self.content.extract_options()?.with_searches(searches))
    }

    pub fn from_json(text: &str) -> Result<CrawlConfig> {
        let cfg: CrawlConfig = serde_json::from_str(text).context("invalid configuration JSON")?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn load(path: &Path) -> Result<CrawlConfig> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading config {}", path.display()))?;
        CrawlConfig::from_json(&text).with_context(|| format!("in {}", path.display()))
    }

    pub fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).expect("config serialises")
    }

    /// Check values that serde can't: ranges, regexes, header names.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != CONFIG_SCHEMA_VERSION {
            bail!(
                "schema_version {} is not supported (expected {CONFIG_SCHEMA_VERSION})",
                self.schema_version
            );
        }
        if !(1..=200).contains(&self.speed.concurrency) {
            bail!("speed.concurrency must be between 1 and 200");
        }
        if let Some(rps) = self.speed.max_requests_per_second
            && !(rps > 0.0 && rps.is_finite())
        {
            bail!("speed.max_requests_per_second must be a positive number or null");
        }
        if self.limits.timeout_secs == 0 {
            bail!("limits.timeout_secs must be at least 1");
        }
        if !(1..=60).contains(&self.javascript.wait_secs) {
            bail!("javascript.wait_secs must be between 1 and 60");
        }
        if self.limits.max_url_length < 10 {
            bail!("limits.max_url_length is too small");
        }
        for (field, list) in [("include", &self.include), ("exclude", &self.exclude)] {
            for p in list {
                Regex::new(p)
                    .with_context(|| format!("{field}: invalid regular expression '{p}'"))?;
            }
        }
        for r in &self.rewrite.regex_replace {
            Regex::new(&r.pattern).with_context(|| {
                format!("rewrite.regex_replace: invalid pattern '{}'", r.pattern)
            })?;
        }
        for (name, value) in &self.request.headers {
            reqwest::header::HeaderName::from_bytes(name.as_bytes())
                .with_context(|| format!("request.headers: invalid header name '{name}'"))?;
            reqwest::header::HeaderValue::from_str(value)
                .with_context(|| format!("request.headers: invalid value for '{name}'"))?;
        }
        if self.request.user_agent.trim().is_empty() {
            bail!("request.user_agent must not be empty");
        }
        if self.robots.user_agent_token.trim().is_empty() {
            bail!("robots.user_agent_token must not be empty");
        }
        self.extract_options()?;
        self.checks.validate()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip_and_partial_files_work() {
        let d = CrawlConfig::default();
        assert_eq!(CrawlConfig::from_json(&d.to_json_pretty()).unwrap(), d);
        let partial =
            CrawlConfig::from_json(r#"{"speed": {"concurrency": 2}, "scope": "host"}"#).unwrap();
        assert_eq!(partial.speed.concurrency, 2);
        assert_eq!(partial.speed.max_retry_after_secs, 600);
        assert_eq!(partial.scope, ScopeMode::Host);
        assert_eq!(partial.limits.timeout_secs, 20);
    }

    #[test]
    fn rejects_unknown_keys_and_bad_values() {
        assert!(CrawlConfig::from_json(r#"{"speeed": {}}"#).is_err());
        assert!(CrawlConfig::from_json(r#"{"exclude": ["("]}"#).is_err());
        assert!(CrawlConfig::from_json(r#"{"speed": {"concurrency": 0}}"#).is_err());
        assert!(CrawlConfig::from_json(r#"{"schema_version": 99}"#).is_err());
        assert!(CrawlConfig::from_json(r#"{"content": {"exclude": ["<<"]}}"#).is_err());
        assert!(CrawlConfig::from_json(r#"{"searches": [{"find": "x"}]}"#).is_ok());
        assert!(CrawlConfig::from_json(r#"{"searches": [{"find": ""}]}"#).is_err());
        assert!(CrawlConfig::from_json(r#"{"checks": {"overrides": {"no.such": {}}}}"#).is_err());
    }
}
