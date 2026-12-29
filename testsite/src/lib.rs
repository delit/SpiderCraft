//! Local test site with deliberately planted faults, used by integration tests, benchmarks
//! and manual checks. It only listens on 127.0.0.1.
//!
//! "External" links point at `http://localhost:<same port>/external/…`: a different host name
//! for the crawler, served by this same process, so no internet access is needed.
//! The expected crawl results are in `testsite/expected/`.

mod checks;
mod scripted;

use axum::Router;
use axum::extract::{OriginalUri, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::net::TcpListener;

#[derive(Debug)]
pub struct SiteState {
    pub port: u16,
    /// Number of pages under `/gen/` (benchmark site).
    pub generated_pages: u64,
    flaky_hits: AtomicU64,
    rate_hits: AtomicU64,
    /// Total requests served, for tests that check request counts.
    pub requests: AtomicU64,
}

type St = State<Arc<SiteState>>;

/// Serve the test site on an already-bound listener until the task is dropped.
pub async fn serve(listener: TcpListener, generated_pages: u64) -> std::io::Result<()> {
    let port = listener.local_addr()?.port();
    let state = Arc::new(SiteState {
        port,
        generated_pages,
        flaky_hits: AtomicU64::new(0),
        rate_hits: AtomicU64::new(0),
        requests: AtomicU64::new(0),
    });
    axum::serve(listener, router(state)).await
}

pub fn router(state: Arc<SiteState>) -> Router {
    Router::new()
        .route("/", get(home))
        .route("/robots.txt", get(robots))
        .route(
            "/about/",
            get(|| page("About us", "<p>Who we are.</p>", "")),
        )
        .route(
            "/contact.html",
            get(|| page("Contact", "<p>Write to us.</p>", "")),
        )
        .route("/blog/", get(blog))
        .route(
            "/blog/post-1.html",
            get(|| {
                page(
                    "First post",
                    r#"<p>Hello.</p><a href="post-2.html">Next post</a>"#,
                    "",
                )
            }),
        )
        .route(
            "/blog/post-2.html",
            get(|| {
                page(
                    "Second post",
                    r#"<p>Again.</p><a href="../blog/post-1.html">Previous</a>"#,
                    "",
                )
            }),
        )
        .route(
            "/blog/page/2/",
            get(|| {
                page(
                    "Blog page 2",
                    r#"<a href="/blog/">Page 1</a>"#,
                    r#"<link rel="prev" href="/blog/">"#,
                )
            }),
        )
        .route(
            "/old-page",
            get(|| redirect(StatusCode::MOVED_PERMANENTLY, "/about/")),
        )
        .route("/chain-1", get(|| redirect(StatusCode::FOUND, "/chain-2")))
        .route(
            "/chain-2",
            get(|| redirect(StatusCode::MOVED_PERMANENTLY, "/chain-3")),
        )
        .route(
            "/chain-3",
            get(|| redirect(StatusCode::PERMANENT_REDIRECT, "/contact.html")),
        )
        .route(
            "/loop-a",
            get(|| redirect(StatusCode::MOVED_PERMANENTLY, "/loop-b")),
        )
        .route(
            "/loop-b",
            get(|| redirect(StatusCode::MOVED_PERMANENTLY, "/loop-a")),
        )
        .route("/to-external", get(to_external))
        .route(
            "/gone",
            get(|| async { (StatusCode::GONE, html_doc("Gone", "<p>Removed.</p>", "")) }),
        )
        .route(
            "/error",
            get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "server error") }),
        )
        .route(
            "/unavailable",
            get(|| async {
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    [(header::RETRY_AFTER, "1")],
                    "down for maintenance",
                )
            }),
        )
        .route("/flaky", get(flaky))
        .route("/rate-limited", get(rate_limited))
        .route(
            "/slow",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(2)).await;
                page("Slow page", "<p>Took a while.</p>", "").await
            }),
        )
        .route(
            "/very-slow",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(30)).await;
                page("Very slow page", "", "").await
            }),
        )
        .route("/private/secret.html", get(|| page("Secret", "", "")))
        .route(
            "/private/public.html",
            get(|| page("Public in private", "", "")),
        )
        .route(
            "/no-crawl/page.html",
            get(|| page("Blocked for SpiderCraft only", "", "")),
        )
        .route(
            "/star-only/page.html",
            get(|| page("Blocked for other bots only", "", "")),
        )
        .route(
            "/nofollow-target.html",
            get(|| page("Only linked with nofollow", "", "")),
        )
        .route(
            "/meta-nofollow.html",
            get(|| {
                page(
                    "Meta nofollow",
                    r#"<a href="/meta-nofollow-target.html">Not followed</a>"#,
                    r#"<meta name="robots" content="index, nofollow">"#,
                )
            }),
        )
        .route(
            "/meta-nofollow-target.html",
            get(|| page("Behind meta nofollow", "", "")),
        )
        .route("/header-nofollow.html", get(header_nofollow))
        .route(
            "/header-nofollow-target.html",
            get(|| page("Behind header nofollow", "", "")),
        )
        .route(
            "/meta-refresh.html",
            get(|| {
                page(
                    "Meta refresh",
                    "<p>Moving…</p>",
                    r#"<meta http-equiv="refresh" content="0; url=/refresh-target.html">"#,
                )
            }),
        )
        .route(
            "/refresh-target.html",
            get(|| page("Refresh target", "", "")),
        )
        .route(
            "/http-refresh",
            get(|| async {
                (
                    [("refresh", "0; url=/refresh-target-2.html")],
                    html_doc("HTTP refresh", "", ""),
                )
            }),
        )
        .route(
            "/refresh-target-2.html",
            get(|| page("Refresh target 2", "", "")),
        )
        .route(
            "/dup.html",
            get(|| {
                page(
                    "Duplicate with canonical",
                    "",
                    r#"<link rel="canonical" href="/canonical-target.html">"#,
                )
            }),
        )
        .route(
            "/canonical-target.html",
            get(|| page("Canonical target", "", "")),
        )
        .route(
            "/iframe.html",
            get(|| {
                page(
                    "Has iframe",
                    r#"<iframe src="/frame-content.html"></iframe>"#,
                    "",
                )
            }),
        )
        .route("/frame-content.html", get(|| page("Framed", "", "")))
        .route("/encoding/latin1.html", get(latin1))
        .route("/encoding/broken-utf8.html", get(broken_utf8))
        .route("/large.html", get(large))
        .route("/images/logo.png", get(png))
        .route(
            "/assets/style.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css")],
                    "body{font-family:sans-serif}",
                )
            }),
        )
        .route(
            "/assets/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    "console.log('ok');",
                )
            }),
        )
        .route(
            "/external/page.html",
            get(|| {
                page(
                    "External page",
                    r#"<a href="/external/deeper.html">Not followed (external)</a>"#,
                    "",
                )
            }),
        )
        .route(
            "/checks/",
            get(
                |State(st): St, OriginalUri(uri)| async move { checks::respond("", &uri, st.port) },
            ),
        )
        .route(
            "/checks/{*page}",
            get(
                |State(st): St, OriginalUri(uri), Path(page): Path<String>| async move {
                    checks::respond(&page, &uri, st.port)
                },
            ),
        )
        .route(
            "/sitemap.xml",
            get(|State(st): St| async move {
                let urls: String = checks::IN_SITEMAP
                    .iter()
                    .map(|p| format!("<url><loc>http://127.0.0.1:{}{p}</loc></url>\n", st.port))
                    .collect();
                (
                    [(header::CONTENT_TYPE, "application/xml")],
                    format!(
                        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n{urls}</urlset>\n"
                    ),
                )
            }),
        )
        .route(
            "/js/",
            get(|State(st): St| async move { scripted::respond("", st.port) }),
        )
        .route(
            "/js/{*page}",
            get(|State(st): St, Path(page): Path<String>| async move {
                scripted::respond(&page, st.port)
            }),
        )
        .route("/login/{*page}", any(scripted::behind_login))
        .route("/external/app/{*page}", get(scripted::app))
        .route("/external/soft-404", get(scripted::soft_404))
        .route("/gen/", get(gen_index))
        .route("/gen/{n}", get(gen_page))
        .fallback(not_found)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            count_requests,
        ))
        .with_state(state)
}

async fn count_requests(
    State(st): St,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    st.requests.fetch_add(1, Ordering::Relaxed);
    // A firewall that turns away one AI crawler, for the check that notices it.
    let agent = req
        .headers()
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if agent.contains("Claude-SearchBot") {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }
    next.run(req).await
}

fn html_doc(title: &str, body: &str, head: &str) -> Response {
    let html = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{title}</title>{head}</head>\
         <body><nav><a href=\"/\">Home</a></nav><h1>{title}</h1>{body}</body></html>"
    );
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response()
}

async fn page(title: &'static str, body: &'static str, head: &'static str) -> Response {
    html_doc(title, body, head)
}

async fn redirect(code: StatusCode, to: &'static str) -> Response {
    (code, [(header::LOCATION, to)]).into_response()
}

async fn robots() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/plain")],
        "# SpiderCraft test site\n\
         User-agent: *\n\
         Disallow: /private/\n\
         Allow: /private/public.html\n\
         Disallow: /star-only/\n\
         \n\
         User-agent: SpiderCraft\n\
         Disallow: /private/\n\
         Allow: /private/public.html\n\
         Disallow: /no-crawl/\n\
         Disallow: /checks/blocked\n\
         \n\
         User-agent: GPTBot\n\
         Disallow: /\n\
         \n\
         User-agent: PerplexityBot\n\
         Disallow: /checks/ai-search-blocked\n\
         \n\
         User-agent: Perplexity-User\n\
         Disallow: /checks/ai-user-blocked\n",
    )
}

async fn home(State(st): St) -> Response {
    let ext = format!("http://localhost:{}", st.port);
    let body = format!(
        r##"<p>SpiderCraft test site. Every link below exercises one crawler behaviour.</p>
<ul>
<li><a href="/about/">About</a> <a href="/about/#team">About, with fragment</a> <a href="/blog/../about/">About, with dot segments</a></li>
<li><a href="/contact.html">Contact</a> <a href="/contact.html?utm_source=newsletter">Contact with tracking parameter</a></li>
<li><a href="/blog/">Blog</a></li>
<li><a href="/old-page">Moved page (301)</a> <a href="/chain-1">Redirect chain</a> <a href="/loop-a">Redirect loop</a> <a href="/to-external">Redirect to another host</a></li>
<li><a href="/missing.html">Missing page (404)</a> <a href="/gone">Gone (410)</a> <a href="/error">Server error (500)</a> <a href="/unavailable">Unavailable (503)</a></li>
<li><a href="/flaky">Fails once, then works</a> <a href="/rate-limited">Rate-limited once</a> <a href="/slow">Slow page</a></li>
<li><a href="/private/secret.html">Blocked by robots.txt</a> <a href="/private/public.html">Allowed inside a blocked folder</a>
    <a href="/no-crawl/page.html">Blocked for SpiderCraft only</a> <a href="/star-only/page.html">Blocked for other bots only</a></li>
<li><a href="/nofollow-target.html" rel="nofollow">Nofollow link</a> <a href="/meta-nofollow.html">Page with meta nofollow</a> <a href="/header-nofollow.html">Page with X-Robots-Tag nofollow</a></li>
<li><a href="/meta-refresh.html">Meta refresh</a> <a href="/http-refresh">HTTP refresh header</a> <a href="/dup.html">Page with canonical</a> <a href="/iframe.html">Page with iframe</a></li>
<li><a href="/encoding/latin1.html">Latin-1 page</a> <a href="/encoding/broken-utf8.html">Broken UTF-8</a> <a href="/large.html">Large page (3 MB)</a></li>
<li><a href="{ext}/external/page.html" target="_blank">External page</a> <a href="{ext}/external/missing.html">Broken external link</a> <a href="http://localhost:1/">Refused connection</a></li>
<li><a href="mailto:info@example.invalid">Email</a> <a href="tel:+46000000">Phone</a> <a href="javascript:void(0)">Script link</a></li>
</ul>
<img src="/images/logo.png" alt="Logo" width="10" height="10"><img src="/images/missing.png" alt="Broken image">"##
    );
    html_doc(
        "SpiderCraft test site",
        &body,
        r#"<link rel="stylesheet" href="/assets/style.css"><script src="/assets/app.js"></script>"#,
    )
}

async fn blog() -> Response {
    html_doc(
        "Blog",
        r#"<a href="post-1.html">First post</a> <a href="/blog/post-2.html">Second post</a> <a href="/blog/page/2/">Older posts</a>"#,
        r#"<link rel="next" href="/blog/page/2/">"#,
    )
}

async fn to_external(State(st): St) -> Response {
    let to = format!("http://localhost:{}/external/page.html", st.port);
    (StatusCode::MOVED_PERMANENTLY, [(header::LOCATION, to)]).into_response()
}

/// 503 on odd-numbered hits, 200 on even: the first request fails and its retry succeeds.
async fn flaky(State(st): St) -> Response {
    if st.flaky_hits.fetch_add(1, Ordering::SeqCst) % 2 == 0 {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            [(header::RETRY_AFTER, "1")],
            "try again",
        )
            .into_response()
    } else {
        html_doc("Flaky page", "<p>Worked on retry.</p>", "")
    }
}

async fn rate_limited(State(st): St) -> Response {
    if st.rate_hits.fetch_add(1, Ordering::SeqCst) % 2 == 0 {
        (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, "1")],
            "slow down",
        )
            .into_response()
    } else {
        html_doc("Rate-limited page", "<p>Worked after waiting.</p>", "")
    }
}

async fn header_nofollow() -> Response {
    let mut r = html_doc(
        "Header nofollow",
        r#"<a href="/header-nofollow-target.html">Not followed</a>"#,
        "",
    );
    r.headers_mut()
        .insert("x-robots-tag", HeaderValue::from_static("nofollow"));
    r
}

async fn latin1() -> Response {
    let mut body = b"<!doctype html><html><head><title>R\xe4ksm\xf6rg\xe5s</title></head><body><h1>\xc5ngstr\xf6m</h1><a href=\"/\">Hem</a></body></html>".to_vec();
    body.shrink_to_fit();
    (
        [(header::CONTENT_TYPE, "text/html; charset=iso-8859-1")],
        body,
    )
        .into_response()
}

async fn broken_utf8() -> Response {
    let body = b"<!doctype html><html><head><meta charset=\"utf-8\"><title>Broken \xff\xfe bytes</title></head><body><a href=\"/\">Home</a></body></html>".to_vec();
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response()
}

async fn large() -> Response {
    let para =
        "<p>Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor.</p>\n";
    let body = para.repeat(3 * 1024 * 1024 / para.len() + 1);
    html_doc("Large page", &body, "")
}

/// A valid 1×1 PNG.
async fn png() -> Response {
    const PNG: [u8; 67] = [
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    ([(header::CONTENT_TYPE, "image/png")], PNG.to_vec()).into_response()
}

async fn not_found(headers: HeaderMap) -> Response {
    let _ = headers;
    (
        StatusCode::NOT_FOUND,
        html_doc("Not found", "<p>No such page.</p>", ""),
    )
        .into_response()
}

fn gen_links(st: &SiteState, children: impl Iterator<Item = u64>) -> String {
    children
        .filter(|c| *c <= st.generated_pages)
        .map(|c| format!("<a href=\"/gen/{c}\">Page {c}</a>\n"))
        .collect()
}

/// Benchmark site: `/gen/` links to pages 1–10; page n links to 10n+1 … 10n+10.
async fn gen_index(State(st): St) -> Response {
    let links = gen_links(&st, 1..=10);
    html_doc("Generated site", &links, "")
}

async fn gen_page(State(st): St, Path(n): Path<u64>) -> Response {
    if n == 0 || n > st.generated_pages {
        return (StatusCode::NOT_FOUND, "no such generated page").into_response();
    }
    let mut links = gen_links(&st, (10 * n + 1)..=(10 * n + 10));
    links.push_str(&format!("<a href=\"/gen/{}\">Up</a>", n / 10));
    let title = format!("Generated page {n}");
    html_doc(
        &title,
        &format!("<p>Generated content number {n}.</p>{links}"),
        "",
    )
}
