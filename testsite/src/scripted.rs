//! Pages under `/js/` that JavaScript fills in, changes or sends on, and an app on the "external"
//! website that answers 200 for every address and shows its "not found" page with JavaScript.
//! Nothing links here from the rest of the site.

use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

fn html(body: &str) -> Response {
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        format!("<!DOCTYPE html><html lang=\"en\">{body}</html>"),
    )
        .into_response()
}

fn script(body: String) -> Response {
    ([(header::CONTENT_TYPE, "text/javascript")], body).into_response()
}

pub fn respond(page: &str, port: u16) -> Response {
    match page {
        "" => html(
            "<head><title>App</title></head><body><div id=\"root\"></div>\
             <script src=\"/js/app.js\"></script></body>",
        ),
        "app.js" => script(format!(
            r#"fetch('/js/data.json').then(r => r.json()).then(d => {{
  document.title = d.title;
  const links = ['/js/plain', '/js/moved', '/js/noindex', '/js/secret', '/js/busy',
    'http://localhost:{port}/external/app/gone', 'http://localhost:{port}/external/app/here',
    'http://localhost:{port}/external/soft-404'];
  document.getElementById('root').innerHTML = '<h1>' + d.title + ' and more</h1><p>'
    + 'word '.repeat(80) + '</p><img src="/js/never.png" alt="x">'
    + links.map(l => `<a href="${{l}}">${{l}}</a>`).join(' ');
}});"#
        )),
        "data.json" => (
            [(header::CONTENT_TYPE, "application/json")],
            r#"{"title": "Filled in by JavaScript"}"#,
        )
            .into_response(),
        "plain" => html(
            "<head><title>The same either way</title><script>console.log(1)</script></head>\
             <body><h1>Plain</h1><p>Nothing changes.</p></body>",
        ),
        "moved" => html(
            "<head><title>On the move</title></head><body><p>Moving</p>\
             <script>location.href = '/js/target';</script></body>",
        ),
        "target" => html("<head><title>Where it led</title></head><body><h1>Here</h1></body>"),
        "noindex" => html(
            "<head><title>Hidden</title></head><body><h1>Hidden</h1><script>\
             const m = document.createElement('meta'); m.name = 'robots'; m.content = 'noindex';\
             document.head.append(m);</script></body>",
        ),
        // robots.txt keeps the script's file from being loaded.
        "secret" => html(
            "<head><title>Secret</title></head><body><h1>Secret</h1><p id=\"p\">Before</p><script>\
             fetch('/private/public.html').then(() => { p.textContent = 'Loaded'; })\
             .catch(() => { p.textContent = 'Refused'; });</script></body>",
        ),
        // Never stops loading; read when the wait is over.
        "busy" => html(
            "<head><title>Busy</title></head><body><h1>Busy</h1><script>\
             setInterval(() => fetch('/js/data.json'), 50);</script></body>",
        ),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The external app: the same page whatever is asked for.
pub async fn app(Path(_): Path<String>) -> Response {
    html(
        "<head><title>Bank</title><base href=\"/external/app/\"></head><body><div id=\"app\"></div>\
         <script>setTimeout(() => {\
           if (!location.pathname.endsWith('/here')) history.pushState({}, '', '404');\
           const gone = location.pathname.endsWith('/404');\
           document.title = gone ? '404 - Sidan kunde inte hittas | Bank' : 'Log in | Bank';\
           document.getElementById('app').textContent = document.title;\
         }, 200);</script></body>",
    )
}

pub async fn soft_404() -> Response {
    html("<head><title>Page not found</title></head><body><h1>Sorry</h1></body>")
}

/// What a request to a page behind the login needs: the user "u" with "s3cret-word".
const LOGIN: &str = "Basic dTpzM2NyZXQtd29yZA==";

/// Pages under `/login/` that ask for a name and a password. The first is filled in by a script
/// that reads data, follows a redirect and sends something, all behind the login too.
pub async fn behind_login(
    Path(page): Path<String>,
    headers: axum::http::HeaderMap,
    body: String,
) -> Response {
    let has = |name: header::HeaderName, value: &str| {
        headers.get(name).and_then(|v| v.to_str().ok()) == Some(value)
    };
    if !has(header::AUTHORIZATION, LOGIN) {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Basic realm=\"test\"")],
        )
            .into_response();
    }
    match page.as_str() {
        "start" => html(
            "<head><title>Locked</title></head><body><h1>Locked</h1><p id=\"p\">Before</p><script>\
             document.cookie = 'seen=yes'; \
             (async () => { const a = await (await fetch('/login/moved')).text(); \
             const b = await (await fetch('/login/send', {method: 'POST', body: 'hello'})).text(); \
             p.textContent = a + ' ' + b; })().catch(e => { p.textContent = 'Failed ' + e; });\
             </script></body>",
        ),
        "moved" => (StatusCode::FOUND, [(header::LOCATION, "/login/data")]).into_response(),
        "data" => "Unlocked data".into_response(),
        "send" => {
            let cookie = has(header::COOKIE, "seen=yes");
            format!("sent {body} cookie {cookie}").into_response()
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}
