#![allow(clippy::field_reassign_with_default)] // tests read better as "default, then change one thing"
//! Engine tests against the local test site: pause/resume, stop/resume, limits, timeouts
//! and scope.

use spidercraft_core::config::ScopeMode;
use spidercraft_core::{CrawlConfig, CrawlInput, Crawler, RunState};
use spidercraft_store::{CrawlState, Store};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;
use url::Url;

async fn start_site() -> u16 {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(spidercraft_testsite::serve(l, 100));
    port
}

fn db_path(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    std::env::temp_dir().join(format!(
        "spidercraft-engine-{name}-{}-{nanos}.sqlite",
        std::process::id()
    ))
}

fn statuses(db: &std::path::Path) -> BTreeMap<String, (String, Option<u16>, Option<String>)> {
    Store::open(db)
        .unwrap()
        .url_report()
        .unwrap()
        .into_iter()
        .map(|r| (r.url, (r.outcome, r.status, r.title)))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn pause_holds_requests_and_resume_finishes() {
    let port = start_site().await;
    let db = db_path("pause");
    let start = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
    let crawler = Crawler::create(CrawlInput::Spider(start), CrawlConfig::default(), &db).unwrap();
    let handle = crawler.handle();
    handle.pause();
    let task = tokio::spawn(crawler.run());

    tokio::time::sleep(Duration::from_millis(800)).await;
    let p = handle.progress();
    assert_eq!(p.state, RunState::Paused);
    assert_eq!(p.crawled, 0, "nothing is requested while paused");
    assert_eq!(
        Store::open(&db).unwrap().crawl_info().unwrap().state,
        CrawlState::Paused
    );

    handle.resume();
    let summary = task.await.unwrap().unwrap();
    assert_eq!(summary.state, CrawlState::Finished);
    assert_eq!(summary.crawled, 47, "the pages and the sitemap");
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_then_resume_gives_the_full_result() {
    let port = start_site().await;
    let db = db_path("stop");
    let start = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
    let crawler = Crawler::create(CrawlInput::Spider(start), CrawlConfig::default(), &db).unwrap();
    let handle = crawler.handle();
    let task = tokio::spawn(crawler.run());
    let mut rx = handle.subscribe();
    while rx.borrow().crawled < 5 {
        rx.changed().await.unwrap();
    }
    handle.stop();
    let first = task.await.unwrap().unwrap();
    assert_eq!(first.state, CrawlState::Stopped);
    assert!(first.crawled < 46);
    let info = Store::open(&db).unwrap().crawl_info().unwrap();
    assert_eq!(info.state, CrawlState::Stopped);
    assert_eq!(info.stop_reason.as_deref(), Some("stopped by user"));

    let resumed = Crawler::resume(&db).unwrap().run().await.unwrap();
    assert_eq!(resumed.state, CrawlState::Finished);
    assert_eq!(resumed.crawled, 47);
    assert_eq!(statuses(&db).len(), 47);
}

#[tokio::test(flavor = "multi_thread")]
async fn max_urls_limits_requests() {
    let port = start_site().await;
    let db = db_path("limit");
    let mut cfg = CrawlConfig::default();
    cfg.limits.max_urls = Some(5);
    let start = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
    let summary = Crawler::create(CrawlInput::Spider(start), cfg, &db)
        .unwrap()
        .run()
        .await
        .unwrap();
    assert_eq!(summary.crawled, 5);
    assert!(summary.limit_reached);
    let info = Store::open(&db).unwrap().crawl_info().unwrap();
    assert_eq!(info.state, CrawlState::Finished);
    assert_eq!(info.stop_reason.as_deref(), Some("URL limit reached"));
}

#[tokio::test(flavor = "multi_thread")]
async fn slow_responses_time_out() {
    let port = start_site().await;
    let db = db_path("timeout");
    let mut cfg = CrawlConfig::default();
    cfg.limits.timeout_secs = 1;
    cfg.retries.connection = 0;
    let url = Url::parse(&format!("http://127.0.0.1:{port}/very-slow")).unwrap();
    let started = std::time::Instant::now();
    Crawler::create(CrawlInput::List(vec![url.clone()]), cfg, &db)
        .unwrap()
        .run()
        .await
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(10));
    let s = statuses(&db);
    assert_eq!(s[url.as_str()].0, "timeout");
}

#[tokio::test(flavor = "multi_thread")]
async fn folder_scope_crawls_below_the_start_folder_only() {
    let port = start_site().await;
    let db = db_path("folder");
    let mut cfg = CrawlConfig::default();
    cfg.check_external = false;
    assert_eq!(cfg.scope, ScopeMode::Folder);
    let o = format!("http://127.0.0.1:{port}");
    let start = Url::parse(&format!("{o}/blog/")).unwrap();
    Crawler::create(CrawlInput::Spider(start), cfg, &db)
        .unwrap()
        .run()
        .await
        .unwrap();
    let s = statuses(&db);
    let urls: Vec<&str> = s.keys().map(String::as_str).collect();
    let o = o.as_str();
    assert_eq!(
        urls,
        vec![
            format!("{o}/").as_str(),
            &format!("{o}/blog/"),
            &format!("{o}/blog/page/2/"),
            &format!("{o}/blog/post-1.html"),
            &format!("{o}/blog/post-2.html"),
            &format!("{o}/sitemap.xml"),
        ]
    );
    // The home page is outside the start folder: its status is checked, it is not parsed.
    assert_eq!(s[&format!("{o}/")].1, Some(200));
    assert_eq!(s[&format!("{o}/")].2, None);
    assert_eq!(
        s[&format!("{o}/blog/post-1.html")].2.as_deref(),
        Some("First post")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ignoring_robots_crawls_blocked_pages() {
    let port = start_site().await;
    let db = db_path("robots-ignore");
    let mut cfg = CrawlConfig::default();
    cfg.robots.mode = spidercraft_core::config::RobotsMode::Ignore;
    let o = format!("http://127.0.0.1:{port}");
    let urls = vec![
        Url::parse(&format!("{o}/private/secret.html")).unwrap(),
        Url::parse(&format!("{o}/no-crawl/page.html")).unwrap(),
    ];
    Crawler::create(CrawlInput::List(urls), cfg, &db)
        .unwrap()
        .run()
        .await
        .unwrap();
    let s = statuses(&db);
    assert_eq!(s[&format!("{o}/private/secret.html")].1, Some(200));
    assert_eq!(s[&format!("{o}/no-crawl/page.html")].1, Some(200));
}

#[tokio::test(flavor = "multi_thread")]
async fn live_checks_lock_and_saved_source() {
    let port = start_site().await;
    let db = db_path("live");
    let mut cfg = CrawlConfig::default();
    cfg.content.save_source = true;
    // Slow enough for the checks to run while the crawl is still going.
    cfg.speed.max_requests_per_second = Some(12.0);
    cfg.check_external = false;
    let start = Url::parse(&format!("http://127.0.0.1:{port}/gen/")).unwrap();
    cfg.limits.max_urls = Some(90);
    let crawler = Crawler::create(CrawlInput::Spider(start.clone()), cfg, &db)
        .unwrap()
        .with_live_checks();
    let handle = crawler.handle();
    let task = tokio::spawn(crawler.run());
    let mut rx = handle.subscribe();
    while rx.borrow().checks_done == 0 {
        rx.changed().await.unwrap();
    }
    assert_eq!(handle.progress().state, RunState::Running);
    let store = Store::open(&db).unwrap();
    assert!(store.audit_info().unwrap().is_some());
    let err = Crawler::resume(&db).err().expect("locked").to_string();
    assert!(err.contains("already running"), "{err}");

    let summary = task.await.unwrap().unwrap();
    assert!(summary.audit.is_ok());
    assert!(handle.progress().checks_done >= 2);
    let id = store.url_id(start.as_str()).unwrap().unwrap();
    let html = store.source_of(id).unwrap().expect("saved");
    assert!(html.contains("<a href=\"/gen/1\">"), "{html}");
    assert!(!db.with_extension("lock").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn passwords_can_be_given_for_the_session_and_are_never_stored() {
    let port = start_site().await;
    let db = db_path("password");
    let cfg = CrawlConfig::from_json(&format!(
        r#"{{"request": {{"basic_auth": [{{"host": "127.0.0.1:{port}", "username": "u", "password_env": ""}}]}}}}"#
    ))
    .unwrap();
    let list = || {
        CrawlInput::List(vec![
            Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap(),
        ])
    };
    let without = Crawler::create(list(), cfg.clone(), &db_path("password-missing")).unwrap();
    let err = without.run().await.unwrap_err().to_string();
    assert!(err.contains("has not been entered"), "{err}");
    Crawler::create(list(), cfg, &db)
        .unwrap()
        .with_passwords([(format!("127.0.0.1:{port}"), "s3cret-word".to_string())])
        .run()
        .await
        .unwrap();
    assert!(!is_saved("s3cret-word", &db));
}

/// Whether a text, or a login with it, is anywhere in the files of a crawl.
fn is_saved(text: &str, db: &std::path::Path) -> bool {
    let name = db.file_name().unwrap().to_string_lossy().into_owned();
    let mut files = 0;
    let found = std::fs::read_dir(db.parent().unwrap())
        .unwrap()
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().starts_with(&name))
        .any(|f| {
            files += 1;
            let bytes = std::fs::read(f.path()).unwrap_or_default();
            // As it is, and the end of what is sent for "u" with the password "s3cret-word".
            [text, "zM2NyZXQtd29yZA"]
                .iter()
                .any(|t| bytes.windows(t.len()).any(|w| w == t.as_bytes()))
        });
    assert!(found || files > 0);
    found
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_in_the_address_is_used_but_not_saved() {
    let port = start_site().await;
    let db = db_path("password-address");
    let start = Url::parse(&format!("http://u:s3cret-word@127.0.0.1:{port}/login/data")).unwrap();
    let mut cfg = CrawlConfig::default();
    cfg.scope = ScopeMode::SingleUrl;
    let crawler = Crawler::create(CrawlInput::Spider(start), cfg, &db).unwrap();
    crawler.run().await.unwrap();
    let pages = statuses(&db);
    let data = &pages[&format!("http://127.0.0.1:{port}/login/data")];
    assert_eq!(data.1, Some(200));
    assert!(!is_saved("s3cret-word", &db));
}

#[tokio::test(flavor = "multi_thread")]
async fn javascript_works_behind_a_login() {
    if spidercraft_core::browser::find().is_none() {
        eprintln!("skipped: no Edge or Chrome on this computer");
        return;
    }
    let port = start_site().await;
    let db = db_path("password-js");
    let start = Url::parse(&format!(
        "http://u:s3cret-word@127.0.0.1:{port}/login/start"
    ))
    .unwrap();
    let mut cfg = CrawlConfig::default();
    cfg.scope = ScopeMode::SingleUrl;
    cfg.javascript.run = true;
    cfg.content.save_source = true;
    let crawler = Crawler::create(CrawlInput::Spider(start), cfg, &db).unwrap();
    crawler.run().await.unwrap();
    let store = Store::open(&db).unwrap();
    let id = store
        .url_id(&format!("http://127.0.0.1:{port}/login/start"))
        .unwrap()
        .unwrap();
    let source = store.source_of(id).unwrap().unwrap();
    assert!(
        source.contains("Unlocked data sent hello cookie true"),
        "{source}"
    );
    assert!(!is_saved("s3cret-word", &db));
}

/// Every finding as "check address detail", the port left out.
fn findings(db: &std::path::Path, port: u16) -> Vec<String> {
    let mut out = Vec::new();
    Store::open(db)
        .unwrap()
        .for_each_finding(None, |f| {
            let line = format!("{} {} {}", f.check_id, f.url, f.detail.unwrap_or_default());
            out.push(line.replace(&format!(":{port}"), ""));
            Ok(())
        })
        .unwrap();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn javascript_is_run_when_asked_for() {
    if spidercraft_core::browser::find().is_none() {
        eprintln!("skipped: no Edge or Chrome on this computer");
        return;
    }
    let port = start_site().await;
    let start = Url::parse(&format!("http://127.0.0.1:{port}/js/")).unwrap();

    // Off, as it is by default: only the empty page, and nothing is judged about JavaScript.
    let db = db_path("js-off");
    let crawl = Crawler::create(
        CrawlInput::Spider(start.clone()),
        CrawlConfig::default(),
        &db,
    );
    crawl.unwrap().run().await.unwrap();
    assert!(!statuses(&db).keys().any(|u| u.ends_with("/js/plain")));
    assert!(
        !findings(&db, port)
            .iter()
            .any(|f| f.starts_with("javascript."))
    );

    let db = db_path("js-on");
    let mut cfg = CrawlConfig::default();
    cfg.javascript.run = true;
    cfg.javascript.wait_secs = 5;
    cfg.content.save_source = true;
    let crawler = Crawler::create(CrawlInput::Spider(start), cfg, &db).unwrap();
    crawler.run().await.unwrap();
    let pages = statuses(&db);
    let title = |path: &str| pages[&format!("http://127.0.0.1:{port}{path}")].2.clone();
    assert_eq!(title("/js/").as_deref(), Some("Filled in by JavaScript"));
    assert_eq!(title("/js/target").as_deref(), Some("Where it led"));
    assert_eq!(
        title("/js/busy").as_deref(),
        Some("Busy"),
        "read when the wait is over"
    );

    let store = Store::open(&db).unwrap();
    let report = store.url_report().unwrap();
    let row = |end: &str| report.iter().find(|r| r.url.ends_with(end)).unwrap();
    assert!(row("/js/").word_count.unwrap() > 80);
    assert_eq!(row("/js/noindex").index_reason.as_deref(), Some("noindex"));
    assert!(
        row("/js/moved")
            .redirect_to
            .as_ref()
            .unwrap()
            .ends_with("/js/target")
    );

    let found = findings(&db, port);
    let of = |check: &str| -> Vec<&str> {
        let start = format!("{check} http://");
        let mut v: Vec<&str> = found
            .iter()
            .filter_map(|f| f.strip_prefix(start.as_str()))
            .collect();
        v.sort_unstable();
        v
    };
    assert_eq!(
        of("javascript.content"),
        ["127.0.0.1/js/ 0 → 94 words"],
        "{found:#?}"
    );
    assert_eq!(
        of("javascript.links"),
        ["127.0.0.1/js/ 5: http://127.0.0.1/js/plain"]
    );
    assert_eq!(
        of("javascript.directives_changed"),
        ["127.0.0.1/js/noindex robots: – → “robots: noindex”"]
    );
    assert_eq!(of("javascript.redirect"), ["127.0.0.1/js/moved "]);
    assert!(of("javascript.failed").is_empty(), "{found:#?}");
    // What AI crawlers get is still the empty page.
    assert_eq!(of("ai.js_only_content").len(), 1);
    // A page on another website that only says "not found" once its JavaScript has run, and one
    // that says so at once. The page that works is left alone.
    assert_eq!(
        of("response.external_not_found"),
        [
            "localhost/external/app/gone http://localhost/external/app/404 “404 - Sidan kunde inte hittas | Bank”",
            "localhost/external/soft-404 http://localhost/external/soft-404 “Page not found”",
        ]
    );
    let source = |end: &str| {
        let id = store.url_id(&row(end).url).unwrap().unwrap();
        store.source_of(id).unwrap().unwrap()
    };
    assert!(
        source("/js/secret").contains("Refused"),
        "robots.txt holds for scripts too"
    );
    assert!(source("/js/").contains("<h1>Filled in"));
}
