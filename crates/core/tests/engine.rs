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
    let bytes = std::fs::read(&db).unwrap();
    assert!(!bytes.windows(11).any(|w| w == b"s3cret-word"));
}
