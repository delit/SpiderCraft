//! HTTP fetching: one request per call, no automatic redirects (each hop is recorded),
//! a cap on body size, and classification of failures.

use crate::config::{CookieMode, CrawlConfig};
use anyhow::{Context, Result};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use std::error::Error as _;
use std::sync::Arc;
use std::time::{Duration, Instant};
use url::Url;

#[derive(Debug, Clone)]
pub struct Fetched {
    pub status: u16,
    pub reason: Option<String>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Bytes on the wire if knowable (no content-encoding and a body was read).
    pub transferred: Option<u64>,
    pub truncated: bool,
    pub elapsed_ms: u64,
    pub http_version: String,
}

impl Fetched {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Why no HTTP response was received.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailKind {
    Dns,
    Timeout,
    Refused,
    Reset,
    Tls,
    Connect,
    Other,
}

impl FailKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FailKind::Dns => "dns",
            FailKind::Timeout => "timeout",
            FailKind::Refused => "refused",
            FailKind::Reset => "reset",
            FailKind::Tls => "tls",
            FailKind::Connect => "connect",
            FailKind::Other => "error",
        }
    }

    /// Failures that suggest the host is overloaded or dropping us.
    pub fn is_pushback(self) -> bool {
        matches!(
            self,
            FailKind::Timeout | FailKind::Refused | FailKind::Reset
        )
    }
}

#[derive(Debug, Clone)]
pub struct FetchFailure {
    pub kind: FailKind,
    pub detail: String,
}

/// Build the HTTP client used for crawling.
pub fn build_client(cfg: &CrawlConfig) -> Result<reqwest::Client> {
    let mut headers = HeaderMap::new();
    for (k, v) in &cfg.request.headers {
        headers.insert(
            HeaderName::from_bytes(k.as_bytes()).context("header name")?,
            HeaderValue::from_str(v).context("header value")?,
        );
    }
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(cfg.request.user_agent.clone())
        .default_headers(headers)
        .timeout(Duration::from_secs(cfg.limits.timeout_secs))
        .connect_timeout(Duration::from_secs(cfg.limits.timeout_secs.min(10)))
        .pool_max_idle_per_host(cfg.speed.concurrency)
        .gzip(true)
        .brotli(true)
        .deflate(true);
    if cfg.request.cookies == CookieMode::Persistent {
        builder = builder.cookie_provider(Arc::new(reqwest::cookie::Jar::default()));
    }
    builder.build().context("building HTTP client")
}

/// Client for robots.txt: follows up to 5 redirects as RFC 9309 asks.
pub fn build_robots_client(cfg: &CrawlConfig) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent(cfg.request.user_agent.clone())
        .timeout(Duration::from_secs(cfg.limits.timeout_secs))
        .gzip(true)
        .brotli(true)
        .deflate(true)
        .build()
        .context("building robots.txt client")
}

/// A client that presents itself with another user agent, such as an AI crawler's, to see
/// how the server answers it. Follows redirects like the robots.txt client, and waits at most
/// [`AGENT_TIMEOUT_SECS`]: a slow answer says enough.
pub fn build_agent_client(cfg: &CrawlConfig, user_agent: &str) -> Result<reqwest::Client> {
    let secs = cfg.limits.timeout_secs.min(AGENT_TIMEOUT_SECS);
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent(user_agent)
        .timeout(Duration::from_secs(secs))
        .connect_timeout(Duration::from_secs(secs))
        .gzip(true)
        .brotli(true)
        .deflate(true)
        .build()
        .context("building HTTP client")
}

/// The longest wait for an answer when asking as another user agent.
pub const AGENT_TIMEOUT_SECS: u64 = 8;

pub struct RequestExtras<'a> {
    pub cookie: Option<&'a str>,
    pub basic_auth: Option<(&'a str, &'a str)>,
}

/// Fetch one URL. Reads at most `max_bytes` of the decoded body.
pub async fn fetch(
    client: &reqwest::Client,
    url: &Url,
    max_bytes: u64,
    extras: RequestExtras<'_>,
) -> Result<Fetched, FetchFailure> {
    let mut req = client.get(url.clone());
    if let Some(c) = extras.cookie {
        req = req.header(reqwest::header::COOKIE, c);
    }
    if let Some((u, p)) = extras.basic_auth {
        req = req.basic_auth(u, Some(p));
    }
    send(req, max_bytes).await
}

/// Send a request. Reads at most `max_bytes` of the decoded body.
pub async fn send(req: reqwest::RequestBuilder, max_bytes: u64) -> Result<Fetched, FetchFailure> {
    let started = Instant::now();
    let mut resp = req.send().await.map_err(classify)?;
    let status = resp.status();
    let http_version = format!("{:?}", resp.version());
    let headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .map(|(n, v)| {
            (
                n.as_str().to_string(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect();
    let encoded = resp
        .headers()
        .contains_key(reqwest::header::CONTENT_ENCODING);
    let mut body = Vec::new();
    let mut truncated = false;
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                let room = max_bytes.saturating_sub(body.len() as u64) as usize;
                if chunk.len() > room {
                    body.extend_from_slice(&chunk[..room]);
                    truncated = true;
                    break;
                }
                body.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(e) => return Err(classify(e)),
        }
    }
    Ok(Fetched {
        status: status.as_u16(),
        reason: status.canonical_reason().map(str::to_string),
        transferred: (!encoded && !truncated).then_some(body.len() as u64),
        headers,
        body,
        truncated,
        elapsed_ms: started.elapsed().as_millis() as u64,
        http_version,
    })
}

fn classify(e: reqwest::Error) -> FetchFailure {
    let mut chain = e.to_string();
    let mut src = e.source();
    while let Some(s) = src {
        chain.push_str(": ");
        chain.push_str(&s.to_string());
        src = s.source();
    }
    let lower = chain.to_ascii_lowercase();
    let kind = if e.is_timeout() || lower.contains("timed out") {
        FailKind::Timeout
    } else if lower.contains("dns")
        || lower.contains("failed to lookup")
        || lower.contains("no such host")
        || lower.contains("name or service not known")
        || lower.contains("os error 11001")
    {
        FailKind::Dns
    } else if lower.contains("refused") || lower.contains("os error 10061") {
        FailKind::Refused
    } else if lower.contains("certificate") || lower.contains("tls") || lower.contains("handshake")
    {
        FailKind::Tls
    } else if lower.contains("reset")
        || lower.contains("closed")
        || lower.contains("os error 10054")
    {
        FailKind::Reset
    } else if e.is_connect() {
        FailKind::Connect
    } else {
        FailKind::Other
    };
    FetchFailure {
        kind,
        detail: chain,
    }
}
