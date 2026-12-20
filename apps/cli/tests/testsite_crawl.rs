//! End-to-end tests: run the real `spidercraft-cli` binary against the local test site and
//! compare the stored results with `testsite/expected/default-crawl.json`.

use serde_json::Value;
use spidercraft_store::{CrawlState, Store};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Start a test site on a free port in a background thread; returns the port.
fn start_site() -> u16 {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("runtime");
        rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind");
            tx.send(l.local_addr().expect("addr").port())
                .expect("send port");
            spidercraft_testsite::serve(l, 100).await.expect("serve");
        });
    });
    rx.recv().expect("port")
}

fn temp_dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    let d = std::env::temp_dir().join(format!(
        "spidercraft-it-{name}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_spidercraft-cli"))
}

fn expected(port: u16) -> Value {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testsite/expected/default-crawl.json");
    let text = std::fs::read_to_string(path)
        .unwrap()
        .replace("{origin}", &format!("http://127.0.0.1:{port}"))
        .replace("{external}", &format!("http://localhost:{port}"));
    serde_json::from_str(&text).unwrap()
}

/// Compare a crawl database with the expected results. `check_attempts` is off for resumed
/// crawls, where a retry may have happened before the interruption.
fn assert_matches_expected(db: &Path, port: u16, check_attempts: bool) {
    let exp = expected(port);
    let store = Store::open(db).unwrap();
    let rows: BTreeMap<String, _> = store
        .url_report()
        .unwrap()
        .into_iter()
        .map(|r| (r.url.clone(), r))
        .collect();
    let want: BTreeMap<String, &Value> = exp["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["url"].as_str().unwrap().to_string(), v))
        .collect();

    let got_urls: BTreeSet<_> = rows.keys().cloned().collect();
    let want_urls: BTreeSet<_> = want.keys().cloned().collect();
    let missing: Vec<_> = want_urls.difference(&got_urls).collect();
    let extra: Vec<_> = got_urls.difference(&want_urls).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing {missing:#?}\nunexpected {extra:#?}"
    );

    let mut problems = Vec::new();
    for (url, w) in &want {
        let r = &rows[url];
        if r.outcome != w["outcome"].as_str().unwrap() {
            problems.push(format!(
                "{url}: outcome {} (expected {})",
                r.outcome, w["outcome"]
            ));
        }
        if let Some(s) = w["status"].as_u64()
            && r.status != Some(s as u16)
        {
            problems.push(format!("{url}: status {:?} (expected {s})", r.status));
        }
        if let Some(t) = w["redirect_to"].as_str() {
            if r.redirect_to.as_deref() != Some(t) {
                problems.push(format!(
                    "{url}: redirect_to {:?} (expected {t})",
                    r.redirect_to
                ));
            }
        } else if r.redirect_to.is_some() {
            problems.push(format!("{url}: unexpected redirect_to {:?}", r.redirect_to));
        }
        if let Some(d) = w["detail_contains"].as_str()
            && !r.outcome_detail.as_deref().unwrap_or("").contains(d)
        {
            problems.push(format!(
                "{url}: detail {:?} should contain {d}",
                r.outcome_detail
            ));
        }
        if let Some(t) = w["title"].as_str()
            && r.title.as_deref() != Some(t)
        {
            problems.push(format!("{url}: title {:?} (expected {t})", r.title));
        }
        if check_attempts {
            let a = w["attempts"].as_u64().unwrap_or(1) as u32;
            if r.attempts != a {
                problems.push(format!("{url}: attempts {} (expected {a})", r.attempts));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    let unrequested: BTreeSet<String> = store.unrequested_urls().unwrap().into_iter().collect();
    let want_unrequested: BTreeSet<String> = exp["known_but_not_requested"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        unrequested, want_unrequested,
        "known-but-not-requested URLs"
    );
    assert_eq!(store.crawl_info().unwrap().state, CrawlState::Finished);
}

#[test]
fn full_cli_crawl_matches_expected_urls_and_statuses() {
    let port = start_site();
    let dir = temp_dir("full");
    let out = cli()
        .args([
            "crawl",
            &format!("http://127.0.0.1:{port}/"),
            "--progress",
            "json",
            "--out",
        ])
        .arg(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "stderr: {stderr}");

    // Machine-readable progress: every stderr line is JSON; the last one says finished.
    let events: Vec<Value> = stderr
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("not JSON: {l} ({e})")))
        .collect();
    assert!(events.iter().any(|e| e["event"] == "progress"));
    let last = events.last().unwrap();
    assert_eq!(last["event"], "finished");
    assert_eq!(last["state"], "finished");
    assert_eq!(last["crawled"], 47);

    let db = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    assert!(
        db.is_file(),
        "stdout should be the database path, got {db:?}"
    );
    assert_matches_expected(&db, port, true);

    // Export through the CLI and read it back.
    let csv_path = dir.join("urls.csv");
    let status = cli()
        .args(["export"])
        .arg(&db)
        .args(["--report", "urls", "--format", "csv", "--out"])
        .arg(&csv_path)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));
    let mut rdr = csv::Reader::from_path(&csv_path).unwrap();
    let headers = rdr.headers().unwrap().clone();
    assert_eq!(&headers[0], "address");
    let records: Vec<csv::StringRecord> = rdr.records().map(|r| r.unwrap()).collect();
    assert_eq!(records.len(), 47);
    let latin = records
        .iter()
        .find(|r| r[0].ends_with("/encoding/latin1.html"))
        .unwrap();
    assert_eq!(&latin[10], "Räksmörgås");

    // Listing finds the crawl; resuming a finished crawl is refused with exit code 2.
    let listing = cli().args(["crawls", "--dir"]).arg(&dir).output().unwrap();
    assert!(String::from_utf8_lossy(&listing.stdout).contains("finished"));
    let again = cli().args(["resume"]).arg(&db).output().unwrap();
    assert_eq!(again.status.code(), Some(2));
}

#[test]
fn killed_crawl_resumes_to_the_same_result() {
    let port = start_site();
    let dir = temp_dir("kill");
    let mut child = cli()
        .args([
            "crawl",
            &format!("http://127.0.0.1:{port}/"),
            "--progress",
            "json",
            "--out",
        ])
        .arg(&dir)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut killed_at = None;
    for line in BufReader::new(stderr).lines() {
        let line = line.unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        let crawled = v["crawled"].as_u64().unwrap_or(0);
        if v["event"] == "progress" && crawled >= 12 {
            child.kill().unwrap(); // hard kill, like a crash or power loss
            killed_at = Some(crawled);
            break;
        }
        assert!(Instant::now() < deadline, "crawl did not progress");
    }
    let _ = child.wait();
    let killed_at = killed_at.expect("crawl finished before it could be killed");
    assert!(killed_at < 46, "kill happened mid-crawl");

    let db = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "sqlite"))
        .unwrap();
    {
        let store = Store::open(&db).unwrap();
        assert_eq!(
            store.crawl_info().unwrap().state,
            CrawlState::Running,
            "crash leaves state running"
        );
        let counts = store.counts().unwrap();
        assert!(
            counts.fetched > 0 && counts.queued > 0,
            "partial results saved: {counts:?}"
        );
    }

    let out = cli()
        .args(["resume"])
        .arg(&db)
        .args(["--progress", "none"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_matches_expected(&db, port, false);
}

#[test]
fn usage_errors_exit_with_code_1() {
    let out = cli().args(["crawl", "not a url"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let out = cli().args(["frobnicate"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let dir = temp_dir("badcfg");
    let cfg = dir.join("bad.json");
    std::fs::write(&cfg, r#"{"speed": {"concurrency": 0}}"#).unwrap();
    let out = cli()
        .args(["crawl", "http://127.0.0.1:9/", "--config"])
        .arg(&cfg)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("concurrency"));
}

#[test]
fn list_mode_requests_listed_urls_and_checks_their_links() {
    let port = start_site();
    let dir = temp_dir("list");
    let list = dir.join("urls.txt");
    std::fs::write(
        &list,
        format!("# test list\nhttp://127.0.0.1:{port}/blog/\nhttp://127.0.0.1:{port}/gone\nno-scheme.example/\n"),
    )
    .unwrap();
    let out = cli()
        .args(["list"])
        .arg(&list)
        .args(["--progress", "none", "--out"])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("skipped 1 line"));
    let db = PathBuf::from(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .last()
            .unwrap()
            .trim_start_matches("Database: "),
    );
    let store = Store::open(&db).unwrap();
    let rows = store.url_report().unwrap();
    let by_url: BTreeMap<_, _> = rows.iter().map(|r| (r.url.as_str(), r)).collect();
    let o = format!("http://127.0.0.1:{port}");
    assert_eq!(by_url[format!("{o}/blog/").as_str()].status, Some(200));
    assert_eq!(by_url[format!("{o}/gone").as_str()].status, Some(410));
    // Links on the listed page are status-checked but not parsed further.
    let post = by_url[format!("{o}/blog/post-1.html").as_str()];
    assert_eq!(post.status, Some(200));
    assert_eq!(
        post.title, None,
        "linked pages are checked, not parsed, in list mode"
    );
    assert!(!by_url.contains_key(format!("{o}/blog/post-2.html?x").as_str()));
    assert!(
        rows.len() <= 7,
        "only listed URLs and their direct links: {rows:#?}"
    );
}

#[test]
fn robots_option_turns_robots_txt_off() {
    let port = start_site();
    let dir = temp_dir("robots-ignore");
    let o = format!("http://127.0.0.1:{port}");
    let out = cli()
        .args(["crawl", &format!("{o}/"), "--robots", "ignore"])
        .args(["--progress", "none", "--out"])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let db = PathBuf::from(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .last()
            .unwrap()
            .trim_start_matches("Database: "),
    );
    let store = Store::open(&db).unwrap();
    let rows = store.url_report().unwrap();
    assert!(
        rows.iter().all(|r| r.outcome != "blocked_robots"),
        "nothing may be blocked with --robots ignore"
    );
    let by_url: BTreeMap<_, _> = rows.iter().map(|r| (r.url.as_str(), r)).collect();
    for path in ["/private/secret.html", "/no-crawl/page.html"] {
        let row = by_url[format!("{o}{path}").as_str()];
        assert_eq!(row.outcome, "ok", "{path}");
        assert_eq!(row.status, Some(200), "{path}");
    }

    // An unknown value is a usage error.
    let out = cli()
        .args(["crawl", &format!("{o}/"), "--robots", "off"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
}
