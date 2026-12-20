//! URL normalisation, rewriting, include/exclude filtering and crawl scope.

use crate::config::{CrawlConfig, ScopeMode};
use anyhow::Result;
use regex::Regex;
use url::Url;

/// Compiled URL rules from the configuration.
#[derive(Debug, Clone)]
pub struct UrlRules {
    keep_fragment: bool,
    remove_params: Vec<String>,
    replaces: Vec<(Regex, String)>,
    include: Vec<Regex>,
    exclude: Vec<Regex>,
    max_len: usize,
}

impl UrlRules {
    pub fn from_config(cfg: &CrawlConfig) -> Result<UrlRules> {
        let compile =
            |v: &[String]| -> Result<Vec<Regex>> { v.iter().map(|p| Ok(Regex::new(p)?)).collect() };
        Ok(UrlRules {
            keep_fragment: cfg.rewrite.keep_fragment,
            remove_params: cfg.rewrite.remove_parameters.clone(),
            replaces: cfg
                .rewrite
                .regex_replace
                .iter()
                .map(|r| Ok((Regex::new(&r.pattern)?, r.replacement.clone())))
                .collect::<Result<_>>()?,
            include: compile(&cfg.include)?,
            exclude: compile(&cfg.exclude)?,
            max_len: cfg.limits.max_url_length,
        })
    }

    /// Normalise a URL given by the user (start URL or list entry): only the fragment rule
    /// applies; rewriting and filters are for discovered URLs.
    pub fn normalise_input(&self, mut url: Url) -> Url {
        if !self.keep_fragment {
            url.set_fragment(None);
        }
        url
    }

    /// Normalise and rewrite a discovered URL. Returns `None` if a rewrite made it invalid,
    /// it is not http(s), or it exceeds the maximum length.
    pub fn normalise_discovered(&self, mut url: Url) -> Option<Url> {
        if !self.keep_fragment {
            url.set_fragment(None);
        }
        if !self.remove_params.is_empty() && url.query().is_some() {
            let kept: Vec<(String, String)> = url
                .query_pairs()
                .filter(|(k, _)| !self.remove_params.iter().any(|p| p == k))
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();
            if kept.is_empty() {
                url.set_query(None);
            } else {
                url.query_pairs_mut().clear().extend_pairs(kept);
            }
        }
        if !self.replaces.is_empty() {
            let mut s = url.to_string();
            for (re, rep) in &self.replaces {
                s = re.replace_all(&s, rep.as_str()).into_owned();
            }
            url = Url::parse(&s).ok()?;
        }
        if !matches!(url.scheme(), "http" | "https") || url.as_str().len() > self.max_len {
            return None;
        }
        Some(url)
    }

    /// Include/exclude filters for discovered URLs.
    pub fn allowed(&self, url: &Url) -> bool {
        let s = url.as_str();
        if self.exclude.iter().any(|r| r.is_match(s)) {
            return false;
        }
        self.include.is_empty() || self.include.iter().any(|r| r.is_match(s))
    }
}

/// Host identity used for "same site" decisions: host plus explicit (non-default) port.
/// http and https on the same host count as the same site.
fn host_key(url: &Url) -> Option<(String, Option<u16>)> {
    Some((url.host_str()?.to_ascii_lowercase(), url.port()))
}

fn registrable_domain(host: &str) -> String {
    psl::domain_str(host).unwrap_or(host).to_ascii_lowercase()
}

#[derive(Debug, Clone)]
struct Root {
    url: Url,
    key: (String, Option<u16>),
    site: String,
    folder: String,
}

/// Decides which URLs are internal and which are crawled (fetched and parsed for links).
#[derive(Debug, Clone)]
pub struct Scope {
    mode: ScopeMode,
    roots: Vec<Root>,
}

impl Scope {
    /// `roots`: the start URL (spider mode) or every listed URL (list mode).
    pub fn new(mode: ScopeMode, roots: &[Url]) -> Scope {
        let roots = roots
            .iter()
            .filter_map(|u| {
                let key = host_key(u)?;
                let path = u.path();
                let folder = match path.rfind('/') {
                    Some(i) => path[..=i].to_string(),
                    None => "/".to_string(),
                };
                Some(Root {
                    url: u.clone(),
                    site: registrable_domain(&key.0),
                    key,
                    folder,
                })
            })
            .collect();
        Scope { mode, roots }
    }

    /// The start URL redirects to `url`. If that is another host of the same site (typically
    /// with or without `www.`), that host joins the crawl with the same start folder; otherwise
    /// the crawl would end after one request. Another site is never added.
    pub fn follow_start_redirect(&mut self, url: &Url) {
        let Some(key) = host_key(url) else { return };
        if self.mode == ScopeMode::SingleUrl || self.roots.iter().any(|r| r.key == key) {
            return;
        }
        let site = registrable_domain(&key.0);
        let same_site = |r: &&Root| r.site == site && r.key.1 == key.1;
        if let Some(root) = self.roots.iter().find(same_site).cloned() {
            self.roots.push(Root { key, ..root });
        }
    }

    /// Internal = same host as a root (or same registrable domain with `all_subdomains`).
    pub fn is_internal(&self, url: &Url) -> bool {
        let Some(key) = host_key(url) else {
            return false;
        };
        match self.mode {
            ScopeMode::AllSubdomains => {
                let site = registrable_domain(&key.0);
                self.roots
                    .iter()
                    .any(|r| r.site == site && r.key.1 == key.1)
            }
            _ => self.roots.iter().any(|r| r.key == key),
        }
    }

    /// Crawlable = fetched *and* parsed for further links.
    pub fn is_crawlable(&self, url: &Url) -> bool {
        if !self.is_internal(url) {
            return false;
        }
        match self.mode {
            ScopeMode::Host | ScopeMode::AllSubdomains => true,
            ScopeMode::Folder => {
                let key = host_key(url);
                self.roots
                    .iter()
                    .any(|r| Some(&r.key) == key.as_ref() && url.path().starts_with(&r.folder))
            }
            ScopeMode::SingleUrl => self.roots.iter().any(|r| same_resource(&r.url, url)),
        }
    }
}

fn same_resource(a: &Url, b: &Url) -> bool {
    a.host_str() == b.host_str()
        && a.port() == b.port()
        && a.path() == b.path()
        && a.query() == b.query()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::RegexReplace;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn normalises_discovered_urls() {
        let mut cfg = CrawlConfig::default();
        cfg.rewrite.remove_parameters = vec!["utm_source".into(), "sid".into()];
        cfg.rewrite.regex_replace = vec![RegexReplace {
            pattern: "^http://".into(),
            replacement: "https://".into(),
        }];
        let rules = UrlRules::from_config(&cfg).unwrap();
        let n = |s: &str| rules.normalise_discovered(u(s)).map(|u| u.to_string());
        assert_eq!(
            n("HTTP://Example.TEST:80/a/./b/../c#frag").as_deref(),
            Some("https://example.test/a/c")
        );
        assert_eq!(
            n("https://x.test/p?utm_source=n&id=3&sid=9").as_deref(),
            Some("https://x.test/p?id=3")
        );
        assert_eq!(
            n("https://x.test/p?sid=9").as_deref(),
            Some("https://x.test/p")
        );
        assert_eq!(
            n("https://x.test/å ö").as_deref(),
            Some("https://x.test/%C3%A5%20%C3%B6")
        );
    }

    #[test]
    fn applies_length_include_and_exclude() {
        let mut cfg = CrawlConfig::default();
        cfg.limits.max_url_length = 30;
        cfg.include = vec!["/blog/".into()];
        cfg.exclude = vec![r"\?print=".into()];
        let rules = UrlRules::from_config(&cfg).unwrap();
        assert!(
            rules
                .normalise_discovered(u("https://x.test/this-path-is-way-too-long"))
                .is_none()
        );
        assert!(rules.allowed(&u("https://x.test/blog/a")));
        assert!(!rules.allowed(&u("https://x.test/shop/a")));
        assert!(!rules.allowed(&u("https://x.test/blog/a?print=1")));
    }

    #[test]
    fn scope_modes() {
        let start = [u("https://www.example.co.uk/blog/index.html")];
        let folder = Scope::new(ScopeMode::Folder, &start);
        assert!(folder.is_crawlable(&u("http://www.example.co.uk/blog/post")));
        assert!(!folder.is_crawlable(&u("https://www.example.co.uk/shop/")));
        assert!(folder.is_internal(&u("https://www.example.co.uk/shop/")));
        assert!(!folder.is_internal(&u("https://cdn.example.co.uk/x.png")));

        let host = Scope::new(ScopeMode::Host, &start);
        assert!(host.is_crawlable(&u("https://www.example.co.uk/shop/")));

        let subs = Scope::new(ScopeMode::AllSubdomains, &start);
        assert!(subs.is_crawlable(&u("https://cdn.example.co.uk/x.png")));
        assert!(!subs.is_internal(&u("https://other.co.uk/")));

        let single = Scope::new(ScopeMode::SingleUrl, &start);
        assert!(single.is_crawlable(&u("https://www.example.co.uk/blog/index.html")));
        assert!(!single.is_crawlable(&u("https://www.example.co.uk/blog/other.html")));

        // The start URL may lead to another host of the same site, but not to another site.
        let mut moved = folder.clone();
        moved.follow_start_redirect(&u("https://example.co.uk/blog/"));
        assert!(moved.is_crawlable(&u("https://example.co.uk/blog/post")));
        assert!(moved.is_crawlable(&u("https://www.example.co.uk/blog/post")));
        assert!(!moved.is_crawlable(&u("https://example.co.uk/shop/")));
        moved.follow_start_redirect(&u("https://other.co.uk/blog/"));
        assert!(!moved.is_internal(&u("https://other.co.uk/blog/")));
        let mut single_moved = single.clone();
        single_moved.follow_start_redirect(&u("https://example.co.uk/blog/"));
        assert!(!single_moved.is_internal(&u("https://example.co.uk/blog/")));

        let local = Scope::new(ScopeMode::Folder, &[u("http://127.0.0.1:8080/")]);
        assert!(local.is_internal(&u("http://127.0.0.1:8080/a")));
        assert!(!local.is_internal(&u("http://127.0.0.1:9090/a")));
        assert!(!local.is_internal(&u("http://localhost:8080/a")));
    }
}
