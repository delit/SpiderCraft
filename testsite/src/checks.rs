//! Pages under `/checks/`: one planted fault per SEO check.
//!
//! Every page starts out correct in all respects and then gets exactly one thing wrong, so a
//! crawl of `/checks/` shows both missed faults and false alarms. The `pass-…` pages are correct
//! pages that a careless check would flag. Expected findings: `testsite/expected/checks.json`.

use axum::body::Body;
use axum::http::{HeaderName, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};

/// Links on the hub page `/checks/`, relative to it. Some pages are only reachable in other
/// ways (redirects, canonical links, deeper pages) and are left out on purpose.
const LINKED: &[&str] = &[
    "pass",
    "pass-svg-title",
    "pass-optional-tags",
    "pass-404-article",
    "pass-http-canonical",
    "pass-link-label",
    "pass-date/2026/05/05",
    "redirect",
    "chain-a",
    "loop-a",
    "missing",
    "server-error",
    "no-response",
    "blocked",
    "meta-refresh",
    "http-refresh",
    "external-links",
    "title-missing",
    "title-empty",
    "title-duplicate-a",
    "title-duplicate-b",
    "title-multiple",
    "title-long",
    "title-wide",
    "title-short",
    "title-same-as-h1",
    "title-outside-head",
    "description-missing",
    "description-duplicate-a",
    "description-duplicate-b",
    "description-multiple",
    "description-long",
    "description-short",
    "description-outside-head",
    "h1-missing",
    "h1-duplicate-a",
    "h1-duplicate-b",
    "h1-multiple",
    "h1-long",
    "h1-non-sequential",
    "h1-alt-only",
    "h2-missing",
    "h2-duplicate-a",
    "h2-duplicate-b",
    "h2-multiple",
    "h2-long",
    "h2-non-sequential",
    "h3-missing",
    "h3-duplicate-a",
    "h3-duplicate-b",
    "h3-long",
    "h3-non-sequential",
    "h4-missing",
    "h4-duplicate-a",
    "h4-duplicate-b",
    "h4-long",
    "h4-non-sequential",
    "a11y-text-alternatives",
    "a11y-controls",
    "a11y-aria",
    "a11y-structure",
    "a11y-landmarks",
    "a11y-no-landmarks",
    "a11y-page",
    "a11y-no-lang",
    "a11y-zoom-limited",
    "url-long-name-that-goes-on-and-on-without-ever-coming-to-the-point-and-then-continues-a-little-more-just-to-be-sure",
    "url-å",
    "url_underscore",
    "URL-Upper",
    "url space",
    "/checks//url-slashes",
    "repeat/x/repeat",
    "url-parameters?color=red",
    "url-tracking?utm_source=news",
    "content-duplicate-a",
    "content-duplicate-b",
    "content-low",
    "content-lorem",
    "content-soft-404",
    "content-soft-404-short",
    "image-large",
    "image-alt-missing",
    "image-alt-empty",
    "image-alt-long",
    "image-no-dimensions",
    "canonical-missing",
    "canonical-multiple",
    "canonical-conflicting",
    "canonical-relative",
    "canonical-fragment",
    "canonical-outside-head",
    "canonical-nonindexable",
    "canonical-hidden",
    "directive-noindex",
    "directive-noindex-header",
    "directive-bot-only",
    "directive-nofollow",
    "directive-none",
    "directive-other",
    "directive-outside-head",
    "deep-1",
    "link-none",
    "link-many-internal",
    "link-many-external",
    "link-empty-anchor",
    "link-non-descriptive",
    "link-internal-nofollow",
    "security-form",
    "security-blank",
    "security-protocol-relative",
    "security-no-csp",
    "security-no-nosniff",
    "security-no-frame-options",
    "security-weak-referrer",
    "mislabelled.png",
    "html-as-text",
    "no-type",
    "validation-invalid-head",
    "validation-missing-head",
    "validation-multiple-head",
    "validation-missing-body",
    "validation-multiple-body",
    "validation-element-order",
    "validation-large",
    "hreflang-pair-a",
    "hreflang-pair-b",
    "hreflang-invalid",
    "hreflang-outside-head",
    "hreflang-no-self",
    "hreflang-no-return",
    "hreflang-bad-target",
    "social-none",
    "social-incomplete",
    "structured-none",
    "structured-broken",
    "structured-untyped",
    "structured-incomplete",
    "ai-search-blocked",
    "ai-user-blocked",
    "ai-app-shell",
    "ai-noai",
];

/// The addresses `/sitemap.xml` lists: a linked page, one that no link leads to and two that
/// can't be indexed. `/` is outside a crawl of `/checks/` and doesn't count there.
pub const IN_SITEMAP: &[&str] = &[
    "/",
    "/checks/pass",
    "/checks/sitemap-orphan",
    "/checks/redirect",
    "/checks/directive-noindex",
];

const GOOD_IMAGE: &str =
    r#"<img src="/images/logo.png" alt="SpiderCraft logo" width="10" height="10">"#;

#[derive(Default, PartialEq)]
enum Layout {
    #[default]
    Normal,
    /// `</head>` left out, which HTML allows.
    NoHeadEnd,
    NoHeadTag,
    TwoHeads,
    NoBodyTag,
    TwoBodies,
    /// A meta tag before `<head>`.
    HeadLate,
}

struct Doc {
    name: String,
    titles: Vec<String>,
    descriptions: Vec<String>,
    canonicals: Vec<String>,
    head: String,
    nav: bool,
    before_h1: String,
    h1: Vec<String>,
    after_h1: String,
    h2: Vec<String>,
    /// Right after the H2s, before the H3s.
    after_h2: String,
    /// Shown only under an H2, and H4s only under an H3, so that no level is skipped.
    h3: Vec<String>,
    h4: Vec<String>,
    sentences: usize,
    body: String,
    headers: Vec<(&'static str, String)>,
    layout: Layout,
    /// Attributes of <html> and <body>.
    html_attrs: String,
    body_attrs: String,
    /// The content is wrapped in <main>.
    main: bool,
    /// After the main content.
    outside: String,
    /// Open Graph tags in the head.
    og: String,
    /// Structured data in the head.
    structured: String,
}

impl Doc {
    fn good(name: &str, address: &str) -> Doc {
        Doc {
            titles: vec![format!("{name} sample page for SpiderCraft")],
            descriptions: vec![format!(
                "A sample page about {name}, where every other part of the page is kept correct for the test."
            )],
            canonicals: vec![address.to_string()],
            head: String::new(),
            nav: true,
            before_h1: String::new(),
            h1: vec![format!("{name} sample")],
            after_h1: String::new(),
            h2: vec![format!("About {name}")],
            after_h2: String::new(),
            h3: vec![format!("Details of {name}")],
            h4: vec![format!("Notes on {name}")],
            sentences: 25,
            body: String::new(),
            headers: vec![
                (
                    "content-security-policy",
                    "default-src 'self'; frame-ancestors 'self'".into(),
                ),
                ("x-content-type-options", "nosniff".into()),
                ("x-frame-options", "SAMEORIGIN".into()),
                ("referrer-policy", "strict-origin-when-cross-origin".into()),
            ],
            layout: Layout::Normal,
            html_attrs: " lang=\"en\"".into(),
            body_attrs: String::new(),
            main: true,
            outside: String::new(),
            // Without the page's own address, so that identical pages stay identical.
            og: format!(
                "<meta property=\"og:title\" content=\"{name} sample\">\n\
                 <meta property=\"og:type\" content=\"website\">\n\
                 <meta property=\"og:image\" content=\"/images/logo.png\">\n\
                 <meta property=\"og:url\" content=\"/checks/{}\">\n",
                name.replace(' ', "-")
            ),
            structured: format!(
                "<script type=\"application/ld+json\">{{\"@context\": \"https://schema.org\", \"@type\": \"WebPage\", \"name\": \"{name} sample\"}}</script>\n"
            ),
            name: name.to_string(),
        }
    }

    fn header(&mut self, name: &'static str, value: Option<&str>) {
        self.headers.retain(|(n, _)| *n != name);
        if let Some(v) = value {
            self.headers.push((name, v.to_string()));
        }
    }

    fn html(&self) -> String {
        let mut head = String::from("<meta charset=\"utf-8\">\n");
        for t in &self.titles {
            head += &format!("<title>{t}</title>\n");
        }
        for d in &self.descriptions {
            head += &format!("<meta name=\"description\" content=\"{d}\">\n");
        }
        for c in &self.canonicals {
            head += &format!("<link rel=\"canonical\" href=\"{c}\">\n");
        }
        head += &self.og;
        head += &self.structured;
        head += &self.head;

        let mut body = String::new();
        if self.nav {
            body += "<nav><a href=\"/checks/\">All check pages</a></nav>\n";
        }
        if self.main {
            body += "<main>\n";
        }
        body += &self.before_h1;
        for h in &self.h1 {
            body += &format!("<h1>{h}</h1>\n");
        }
        body += &self.after_h1;
        for h in &self.h2 {
            body += &format!("<h2>{h}</h2>\n");
        }
        if !self.h2.is_empty() {
            body += &self.after_h2;
            for h in &self.h3 {
                body += &format!("<h3>{h}</h3>\n");
            }
            if !self.h3.is_empty() {
                for h in &self.h4 {
                    body += &format!("<h4>{h}</h4>\n");
                }
            }
        }
        for i in 1..=self.sentences {
            body += &format!(
                "<p>Sentence {i} about {} is here to give the page text.</p>\n",
                self.name
            );
        }
        body += &self.body;
        if self.main {
            body += "\n</main>";
        }
        body += &self.outside;

        let start = format!("<!doctype html>\n<html{}>\n", self.html_attrs);
        let body_attrs = &self.body_attrs;
        match self.layout {
            Layout::Normal => format!(
                "{start}<head>\n{head}</head>\n<body{body_attrs}>\n{body}\n</body>\n</html>\n"
            ),
            Layout::NoHeadEnd => {
                format!("{start}<head>\n{head}<body>\n{body}\n</body>\n</html>\n")
            }
            Layout::NoHeadTag => format!("{start}{head}<body>\n{body}\n</body>\n</html>\n"),
            Layout::TwoHeads => format!(
                "{start}<head>\n{head}</head>\n<head></head>\n<body>\n{body}\n</body>\n</html>\n"
            ),
            Layout::NoBodyTag => format!("{start}<head>\n{head}</head>\n{body}\n</html>\n"),
            Layout::TwoBodies => {
                format!("{start}<head>\n{head}</head>\n<body>\n<body>\n{body}\n</body>\n</html>\n")
            }
            Layout::HeadLate => format!(
                "{start}<meta name=\"generator\" content=\"none\">\n<head>\n{head}</head>\n<body>\n{body}\n</body>\n</html>\n"
            ),
        }
    }

    fn respond(self) -> Response {
        let mut r = (
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            self.html(),
        )
            .into_response();
        for (n, v) in &self.headers {
            r.headers_mut().append(
                HeaderName::from_static(n),
                HeaderValue::from_str(v).expect("valid header value"),
            );
        }
        r
    }
}

fn redirect(to: &str) -> Response {
    (
        StatusCode::MOVED_PERMANENTLY,
        [(header::LOCATION, format!("/checks/{to}"))],
    )
        .into_response()
}

/// A PNG signature followed by padding: enough for anything that only looks at type and size.
fn png_of(size: usize) -> Vec<u8> {
    let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
    v.resize(size, 0);
    v
}

/// Answer for `/checks/<page>`; `page` is percent-decoded.
pub fn respond(page: &str, uri: &Uri, port: u16) -> Response {
    let origin = format!("http://127.0.0.1:{port}");
    let external = format!("http://localhost:{port}");
    let address = format!("{origin}{uri}");
    let slug = page.trim_start_matches('/');

    // Answers that aren't ordinary pages.
    match slug {
        "redirect" => return redirect("pass"),
        "chain-a" => return redirect("chain-b"),
        "chain-b" => return redirect("chain-c"),
        "chain-c" => return redirect("pass"),
        "loop-a" => return redirect("loop-b"),
        "loop-b" => return redirect("loop-a"),
        "server-error" => {
            return (StatusCode::INTERNAL_SERVER_ERROR, "planted server error").into_response();
        }
        "no-response" => {
            // Break the connection halfway through the answer.
            let parts = [
                Ok(axum::body::Bytes::from_static(b"<html>")),
                Err(std::io::Error::other("planted disconnect")),
            ];
            return Response::new(Body::from_stream(futures_util::stream::iter(parts)));
        }
        "big.png" => {
            return ([(header::CONTENT_TYPE, "image/png")], png_of(500_000)).into_response();
        }
        "mislabelled.png" => {
            return ([(header::CONTENT_TYPE, "text/html")], png_of(100)).into_response();
        }
        "html-as-text" => {
            let html = Doc::good("html as text", &address).html();
            return ([(header::CONTENT_TYPE, "text/plain")], html).into_response();
        }
        "no-type" => {
            return Response::new(Body::from(Doc::good("no type", &address).html()));
        }
        _ => {}
    }

    let name = match slug {
        "" => "check pages".to_string(),
        "content-duplicate-a" | "content-duplicate-b" => "content duplicate".to_string(),
        s if s.starts_with("url-long") => "url long".to_string(),
        s => s.replace(['-', '/', '_'], " ").to_lowercase(),
    };
    let mut d = Doc::good(&name, &address);
    match slug {
        "" => {
            d.body = LINKED
                .iter()
                .map(|l| format!("<p><a href=\"{l}\">Test: {l}</a></p>\n"))
                .collect();
        }
        "pass" | "blocked" | "canonical-hidden-target" | "url_underscore" | "URL-Upper"
        | "url space" | "url-å" | "url-slashes" | "url-parameters" | "url-tracking"
        | "repeat/x/repeat" | "pass-date/2026/05/05" => {}
        s if s.starts_with("url-long") => {}
        "pass-svg-title" => {
            d.body = "<svg width=\"10\" height=\"10\"><title>An icon, not a page title</title></svg>"
                .into();
        }
        "pass-optional-tags" => d.layout = Layout::NoHeadEnd,
        "pass-404-article" => {
            d.body = "<p>Visitors see the words page not found when a link is broken.</p>".into();
        }
        "pass-link-label" => {
            d.body = "<a href=\"/checks/pass\" aria-label=\"A correct page\"></a>".into();
        }
        "pass-http-canonical" => {
            d.canonicals.clear();
            d.header("link", Some(&format!("<{address}>; rel=\"canonical\"")));
        }

        "meta-refresh" => {
            d.head = "<meta http-equiv=\"refresh\" content=\"0; url=/checks/pass\">".into();
        }
        "http-refresh" => d.header("refresh", Some("0; url=/checks/pass")),
        "external-links" => {
            d.body = format!(
                "<a href=\"{external}/external/page.html\">Working external page</a>\
                 <a href=\"{external}/external/missing.html\">Broken external page</a>\
                 <a href=\"http://localhost:1/\">Server that isn't there</a>"
            );
        }

        "title-missing" => d.titles.clear(),
        "title-empty" => d.titles = vec!["  ".into()],
        "title-duplicate-a" | "title-duplicate-b" => {
            d.titles = vec!["The very same title on two sample pages".into()];
        }
        "title-multiple" => d.titles.push("A second title that shouldn't be here".into()),
        "title-long" => {
            d.titles =
                vec!["This title keeps adding words until it no longer fits in any result list".into()];
        }
        "title-wide" => d.titles = vec!["WWWWWWWWW WWWWWWWWW WWWWWWWWW WWWWWWWWW".into()],
        "title-short" => d.titles = vec!["Short title".into()],
        "title-same-as-h1" => d.h1 = d.titles.clone(),
        "title-outside-head" => {
            d.body = format!("<title>{}</title>", d.titles[0]);
            d.titles.clear();
        }

        "description-missing" => d.descriptions.clear(),
        "description-duplicate-a" | "description-duplicate-b" => {
            d.descriptions = vec![
                "Exactly the same description is used on two different sample pages, which is the fault here."
                    .into(),
            ];
        }
        "description-multiple" => d.descriptions.push(
            "A second description that has no business being here, however nicely it may be written."
                .into(),
        ),
        "description-long" => {
            d.descriptions = vec![
                "This description goes on for much longer than a search result has room for, \
                 because it repeats itself, adds details nobody asked for and then, finally, stops here."
                    .into(),
            ];
        }
        "description-short" => d.descriptions = vec!["Too short to say much.".into()],
        "description-outside-head" => {
            d.body = format!(
                "<meta name=\"description\" content=\"{}\">",
                d.descriptions[0]
            );
            d.descriptions.clear();
        }

        "h1-missing" => d.h1.clear(),
        "h1-duplicate-a" | "h1-duplicate-b" => d.h1 = vec!["The same main heading".into()],
        "h1-multiple" => d.h1.push("Another main heading".into()),
        "h1-long" => {
            d.h1 = vec![
                "This main heading is far too long to be taken in at a glance by anyone who reads it, and then it goes on and on"
                    .into(),
            ];
        }
        "h1-non-sequential" => {
            d.before_h1 = "<h2>A subheading that comes first</h2>".into();
            d.h2.clear();
        }
        "h1-alt-only" => d.h1 = vec![GOOD_IMAGE.into()],
        "h2-missing" => d.h2.clear(),
        "h2-duplicate-a" | "h2-duplicate-b" => d.h2 = vec!["The same subheading".into()],
        "h2-multiple" => d.h2.push("Another subheading".into()),
        "h2-long" => {
            d.h2 = vec![
                "This subheading is far too long to be taken in at a glance by anyone who reads it, and then it goes on and on"
                    .into(),
            ];
        }
        "h2-non-sequential" => d.after_h1 = "<h3>A level was skipped</h3>".into(),
        "h3-missing" => d.h3.clear(),
        "h3-duplicate-a" | "h3-duplicate-b" => d.h3 = vec!["The same third heading".into()],
        "h3-long" => {
            d.h3 = vec![
                "This third-level heading is far too long to be taken in at a glance by anyone who reads it, and then it goes on and on"
                    .into(),
            ];
        }
        "h3-non-sequential" => d.after_h2 = "<h4>A third level was skipped</h4>\n".into(),
        "h4-non-sequential" => {
            d.after_h2 = "<h3>Parts</h3>\n<h5>A fourth level was skipped</h5>\n".into()
        }
        "h4-missing" => d.h4.clear(),

        // Accessibility, a few faults on each page.
        "a11y-text-alternatives" => {
            d.body = concat!(
                r#"<map name="m"><area shape="rect" coords="0,0,5,5" href="/checks/pass"></map>"#,
                r#"<input type="image" src="/images/logo.png">"#,
                r#"<object data="/images/logo.png" type="image/png"></object>"#,
                r#"<span role="img"></span>"#,
                r#"<a href="/checks/pass"><img src="/images/logo.png" alt="Logo" width="40" height="40" ismap></a>"#,
                r#"<video controls></video>"#,
            )
            .into();
        }
        "a11y-controls" => {
            d.body = concat!(
                r#"<button></button><input type="button"><input type="text">"#,
                r#"<label for="a11y-twice">One</label><label>Two <input id="a11y-twice" type="text"></label>"#,
                r#"<iframe src="/checks/pass"></iframe>"#,
                r#"<div role="button"></div><div role="textbox"></div><div role="switch" aria-checked="false"></div>"#,
                r#"<div role="meter" aria-valuenow="1"></div><div role="progressbar"></div><span role="tooltip"></span>"#,
                r#"<div role="dialog"></div><div role="treeitem"></div>"#,
                r#"<a href="/checks/pass" aria-label="Open">Prices</a>"#,
                r#"<a href="/checks/pass"><button>Inner</button></a>"#,
                r#"<a href="/checks/pass"><img src="/images/logo.png" alt="Go" width="16" height="16"></a>"#,
                r#"<a href="/checks/pass">Logo <img src="/images/logo.png" alt="Logo" width="40" height="40"></a>"#,
                r#"<input type="text" aria-label="Birthday" autocomplete="birthday">"#,
            )
            .into();
        }
        "a11y-aria" => {
            d.body = concat!(
                r#"<div role="buton">x</div><div role="directory">x</div><div aria-lable="x">x</div>"#,
                r#"<div aria-hidden="yes">x</div><div aria-checked="true">x</div>"#,
                r#"<div role="checkbox" tabindex="0">Agree</div>"#,
                r#"<div aria-hidden="true"><a href="/checks/pass">Hidden link</a></div>"#,
                r#"<p id="a11y-twice">a</p><p id="a11y-twice">b</p>"#,
                r#"<input type="text" aria-label="Note" aria-describedby="a11y-twice">"#,
            )
            .into();
        }
        "a11y-structure" => {
            d.body = concat!(
                r#"<ul><p>x</p></ul><li>alone</li><dl><p>x</p></dl><dd>alone</dd>"#,
                r#"<table summary="Prices"><caption>Prices</caption><tr><th></th><td headers="nowhere" scope="row">1</td></tr></table>"#,
                r##"<h3></h3><a href="#nowhere">Skip</a>"##,
                r#"<a href="/checks/pass" accesskey="s">A</a><a href="/checks/pass" accesskey="s">B</a>"#,
                r#"<span tabindex="3">x</span><p style="line-height: 1 !important">x</p><p lang="12">x</p>"#,
                r#"<blink>old</blink><iframe title="Ad" src="/checks/pass"></iframe><iframe title="ad" src="/checks/pass"></iframe>"#,
            )
            .into();
        }
        "a11y-landmarks" => {
            d.body = concat!(
                r#"<header role="banner">b</header><footer role="contentinfo">f</footer>"#,
                r#"<div role="complementary">a</div><main>inner</main>"#,
            )
            .into();
            d.outside = "<header>Top</header><header>Again</header><footer>One</footer><footer>Two</footer><main>Second</main>".into();
        }
        "a11y-no-landmarks" => {
            d.main = false;
            d.nav = false;
            d.h1.clear();
            d.h2.clear();
        }
        "a11y-page" => {
            d.html_attrs = r#" lang="english" xml:lang="sv""#.into();
            d.body_attrs = r#" aria-hidden="true""#.into();
            d.head = concat!(
                r#"<meta name="viewport" content="width=device-width, maximum-scale=1">"#,
                r#"<meta http-equiv="refresh" content="7200">"#,
            )
            .into();
        }
        "a11y-no-lang" => d.html_attrs.clear(),
        "a11y-zoom-limited" => {
            d.head = r#"<meta name="viewport" content="width=device-width, maximum-scale=3">"#.into();
        }
        "h4-duplicate-a" | "h4-duplicate-b" => d.h4 = vec!["The same fourth heading".into()],
        "h4-long" => {
            d.h4 = vec![
                "This fourth-level heading is far too long to be taken in at a glance by anyone who reads it, and then it goes on and on"
                    .into(),
            ];
        }

        // Byte-for-byte the same page at two addresses, so it can't name its own address.
        "content-duplicate-a" | "content-duplicate-b" => d.canonicals.clear(),
        "content-low" => d.sentences = 4,
        "content-lorem" => {
            d.body = "<p>Lorem ipsum dolor sit amet, consectetur adipiscing elit.</p>".into();
        }
        "content-soft-404" => d.titles = vec!["Page not found on the SpiderCraft site".into()],
        "content-soft-404-short" => {
            d.sentences = 1;
            d.body = "<p>Sorry, the page couldn’t be shown. Sidan hittades inte.</p>".into();
        }

        "image-large" => {
            d.body = "<img src=\"/checks/big.png\" alt=\"A heavy image\" width=\"10\" height=\"10\">"
                .into();
        }
        "image-alt-missing" => {
            d.body = "<img src=\"/images/logo.png\" width=\"10\" height=\"10\">".into();
        }
        "image-alt-empty" => {
            d.body = "<img src=\"/images/logo.png\" alt=\"\" width=\"10\" height=\"10\">".into();
        }
        "image-alt-long" => {
            d.body = format!(
                "<img src=\"/images/logo.png\" alt=\"{}\" width=\"10\" height=\"10\">",
                "far too many words ".repeat(7)
            );
        }
        "image-no-dimensions" => {
            d.body = "<img src=\"/images/logo.png\" alt=\"Logo\" width=\"10\">".into();
        }

        "canonical-missing" => d.canonicals.clear(),
        "canonical-multiple" => d.canonicals.push(address.clone()),
        "canonical-conflicting" => d.canonicals.push(format!("{origin}/checks/pass")),
        "canonical-relative" => d.canonicals = vec!["/checks/canonical-relative".into()],
        "canonical-fragment" => d.canonicals = vec![format!("{address}#top")],
        "canonical-outside-head" => {
            d.canonicals.clear();
            d.body = format!("<link rel=\"canonical\" href=\"{address}\">");
        }
        "canonical-nonindexable" => d.canonicals = vec![format!("{origin}/checks/missing")],
        "canonical-hidden" => {
            d.canonicals = vec![format!("{origin}/checks/canonical-hidden-target")];
        }

        // The short title must not be reported here: the page isn't indexable.
        "directive-noindex" => {
            d.titles = vec!["Short".into()];
            d.head = "<meta name=\"robots\" content=\"noindex\">".into();
        }
        "directive-noindex-header" => d.header("x-robots-tag", Some("noindex")),
        // Here it must be: only one other crawler is told to stay away.
        "directive-bot-only" => {
            d.titles = vec!["Short for bots".into()];
            d.header("x-robots-tag", Some("bingbot: noindex"));
        }
        "directive-nofollow" => {
            d.head = "<meta name=\"robots\" content=\"index, nofollow\">".into();
        }
        "directive-none" => d.head = "<meta name=\"robots\" content=\"none\">".into(),
        "directive-other" => {
            d.head = "<meta name=\"robots\" content=\"max-snippet:50, noarchive\">".into();
        }
        "directive-outside-head" => {
            d.body = "<meta name=\"robots\" content=\"index, follow\">".into();
        }

        "deep-1" | "deep-2" | "deep-3" | "deep-4" => {
            let next = slug.trim_start_matches("deep-").parse::<u32>().unwrap_or(0) + 1;
            d.body = format!("<a href=\"/checks/deep-{next}\">One level further down</a>");
        }
        "deep-5" => {}
        "link-none" => d.nav = false,
        "link-many-internal" => {
            d.body = "<a href=\"/checks/pass\">A passing page</a>\n".repeat(1001);
        }
        "link-many-external" => {
            d.body =
                format!("<a href=\"{external}/external/page.html\">An external page</a>\n").repeat(101);
        }
        "link-empty-anchor" => d.body = "<a href=\"/checks/pass\"></a>".into(),
        "link-non-descriptive" => {
            d.body = "<a href=\"/checks/pass\">Click here!</a> <a href=\"/checks/deep-1\">Läs mer »</a>"
                .into();
        }
        "link-internal-nofollow" => {
            d.body = "<a href=\"/checks/pass\" rel=\"nofollow\">A page we don't trust</a>".into();
        }

        "security-form" => {
            d.body = "<form action=\"/checks/pass\"><button>Send</button></form>".into();
        }
        "security-blank" => {
            d.body = format!(
                "<a href=\"{external}/external/page.html\" target=\"_blank\">Opens in a new tab</a>"
            );
        }
        "security-protocol-relative" => {
            d.body = format!(
                "<img src=\"//127.0.0.1:{port}/images/logo.png\" alt=\"Logo\" width=\"10\" height=\"10\">"
            );
        }
        "security-no-csp" => d.header("content-security-policy", None),
        "security-no-nosniff" => d.header("x-content-type-options", None),
        "security-no-frame-options" => {
            d.header("x-frame-options", None);
            d.header("content-security-policy", Some("default-src 'self'"));
        }
        "security-weak-referrer" => d.header("referrer-policy", Some("unsafe-url")),

        "validation-invalid-head" => d.head = "<div>Stray element</div>".into(),
        "validation-missing-head" => d.layout = Layout::NoHeadTag,
        "validation-multiple-head" => d.layout = Layout::TwoHeads,
        "validation-missing-body" => d.layout = Layout::NoBodyTag,
        "validation-multiple-body" => d.layout = Layout::TwoBodies,
        "validation-element-order" => d.layout = Layout::HeadLate,
        "validation-large" => d.body = format!("<!--{}-->", "x".repeat(2_200_000)),

        "hreflang-pair-a" | "hreflang-pair-b" => {
            d.head = format!(
                "<link rel=\"alternate\" hreflang=\"en\" href=\"{origin}/checks/hreflang-pair-a\">\n\
                 <link rel=\"alternate\" hreflang=\"sv\" href=\"{origin}/checks/hreflang-pair-b\">\n"
            );
        }
        "hreflang-invalid" => {
            d.head = format!("<link rel=\"alternate\" hreflang=\"en-UK\" href=\"{address}\">\n");
        }
        "hreflang-outside-head" => {
            d.body = format!("<link rel=\"alternate\" hreflang=\"sv\" href=\"{address}\">");
        }
        "hreflang-no-self" => {
            d.head = format!(
                "<link rel=\"alternate\" hreflang=\"sv\" href=\"{origin}/checks/hreflang-elsewhere\">\n"
            );
        }
        "hreflang-no-return" => {
            d.head = format!(
                "<link rel=\"alternate\" hreflang=\"en\" href=\"{address}\">\n\
                 <link rel=\"alternate\" hreflang=\"sv\" href=\"{origin}/checks/hreflang-pair-a\">\n"
            );
        }
        "hreflang-bad-target" => {
            d.head = format!(
                "<link rel=\"alternate\" hreflang=\"en\" href=\"{address}\">\n\
                 <link rel=\"alternate\" hreflang=\"sv\" href=\"{origin}/checks/missing\">\n"
            );
        }
        "social-none" => d.og.clear(),
        "social-incomplete" => {
            d.og = "<meta property=\"og:title\" content=\"Only a title\">\n".into();
        }
        "structured-none" => d.structured.clear(),
        "structured-broken" => {
            d.structured = "<script type=\"application/ld+json\">{\"@type\": \"WebPage\", \"name\": \"x\",}</script>\n".into();
        }
        "structured-untyped" => {
            d.structured = "<script type=\"application/ld+json\">{\"@context\": \"https://schema.org\", \"name\": \"x\"}</script>\n".into();
        }
        "structured-incomplete" => {
            d.structured = "<script type=\"application/ld+json\">{\"@context\": \"https://schema.org\", \"@type\": \"Article\", \"headline\": \"x\"}</script>\n".into();
        }
        // robots.txt keeps PerplexityBot out of this page only.
        "ai-search-blocked" => {}
        // robots.txt keeps Perplexity-User, which fetches for a user, out of this page only.
        "ai-user-blocked" => {}
        // Almost no text, and the empty element a script-built app mounts in.
        "ai-app-shell" => {
            d.sentences = 0;
            d.body = "<div id=\"root\"></div>".into();
        }
        "ai-noai" => d.head = "<meta name=\"robots\" content=\"noai, noimageai\">\n".into(),
        // In the sitemap only; no link leads here.
        "sitemap-orphan" => {}

        _ => return (StatusCode::NOT_FOUND, d.respond()).into_response(),
    }
    d.respond()
}
