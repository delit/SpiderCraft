//! End-to-end test of the SEO checks: crawl `/checks/` with the real program and compare every
//! check's findings with `testsite/expected/checks.json`, in both directions.

use serde_json::Value;
use spidercraft_core::rules::CHECKS;
use spidercraft_store::Store;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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
            spidercraft_testsite::serve(l, 10).await.expect("serve");
        });
    });
    rx.recv().expect("port")
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("spidercraft-checks-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_spidercraft-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn ok(args: &[&str]) -> String {
    let out = cli(args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn findings(db: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    Store::open(db)
        .unwrap()
        .for_each_finding(None, |f| {
            found.entry(f.check_id).or_default().insert(f.url);
            Ok(())
        })
        .unwrap();
    found
}

fn read_csv(path: &Path, delimiter: u8) -> (csv::StringRecord, Vec<csv::StringRecord>) {
    let mut r = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .from_path(path)
        .unwrap();
    let head = r.headers().unwrap().clone();
    (head, r.records().map(|r| r.unwrap()).collect())
}

#[test]
fn every_planted_fault_is_found_and_nothing_else() {
    let port = start_site();
    let dir = temp_dir("all");
    let dir_arg = dir.to_str().unwrap();
    let origin = format!("http://127.0.0.1:{port}");
    let out = ok(&[
        "crawl",
        &format!("{origin}/checks/"),
        "--progress",
        "none",
        "--out",
        dir_arg,
    ]);
    assert!(out.contains("kinds of findings"), "{out}");
    let db = out.lines().last().unwrap().trim_start_matches("Database: ");
    let store = Store::open(Path::new(db)).unwrap();

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testsite/expected/checks.json");
    let exp: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let full = |name: &str| {
        if name.starts_with("http://") {
            name.to_string()
        } else if let Some(rest) = name.strip_prefix("{origin}") {
            format!("{origin}{rest}")
        } else if let Some(rest) = name.strip_prefix("{external}") {
            format!("http://localhost:{port}{rest}")
        } else {
            format!("{origin}/checks/{name}")
        }
    };

    let report = store.url_report().unwrap();
    // The columns of the views of sharing tags, structured data and language versions.
    assert_eq!(store.read_social().unwrap(), Some(true));
    let pair = report
        .iter()
        .find(|r| r.url == full("hreflang-pair-a"))
        .unwrap();
    assert_eq!(pair.hreflangs.as_deref(), Some("en, sv"), "{pair:?}");
    assert!(
        pair.og_title
            .as_deref()
            .is_some_and(|t| t.ends_with(" sample")),
        "{pair:?}"
    );
    assert!(
        pair.og_image
            .as_deref()
            .is_some_and(|t| t.contains("logo.png"))
    );
    assert_eq!(pair.structured_types.as_deref(), Some("WebPage"));
    assert_eq!(pair.structured_formats.as_deref(), Some("json-ld"));
    assert_eq!(pair.structured_problems, None);
    let pages: BTreeSet<String> = report
        .iter()
        .filter(|r| r.word_count.is_some())
        .map(|r| r.url.clone())
        .collect();
    let found = findings(Path::new(db));
    let mut problems = Vec::new();
    for c in CHECKS {
        let want: BTreeSet<String> = match &exp["findings"][c.id] {
            Value::Array(a) => a.iter().map(|v| full(v.as_str().unwrap())).collect(),
            Value::String(s) if s == "every_page" => pages.clone(),
            other => panic!("{} has no expected result: {other}", c.id),
        };
        let got = found.get(c.id).cloned().unwrap_or_default();
        for m in want.difference(&got) {
            problems.push(format!("MISSED      {} on {m}", c.id));
        }
        for e in got.difference(&want) {
            problems.push(format!("FALSE ALARM {} on {e}", c.id));
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));

    for (name, reason) in exp["indexability"].as_object().unwrap() {
        let r = report
            .iter()
            .find(|r| r.url == full(name))
            .unwrap_or_else(|| panic!("{name} was not crawled"));
        assert_eq!(r.index_reason.as_deref(), reason.as_str(), "{name}");
        assert_eq!(r.indexable, Some(reason.is_null()), "{name}");
    }

    // Reading results without a spreadsheet, in both languages.
    let en = ok(&["issues", db]);
    assert!(en.contains("HIGH PRIORITY") && en.contains("[title.missing]"));
    let sv = ok(&["issues", db, "--check", "title.missing", "--lang", "sv"]);
    assert!(sv.contains("Sidtitel saknas") && sv.contains("/checks/title-empty"));
    assert_eq!(
        cli(&["issues", db, "--check", "nope"]).status.code(),
        Some(1)
    );

    // Every report opens and has the rows it should.
    let file = dir.join("report.csv");
    let file_arg = file.to_str().unwrap();
    let export = |extra: &[&str]| {
        let mut args = vec!["export", db, "--out", file_arg, "--report"];
        args.extend(extra);
        ok(&args);
        let delimiter = if extra.contains(&"semicolon") {
            b';'
        } else {
            b','
        };
        read_csv(&file, delimiter)
    };
    let (_, rows) = export(&["issues", "--check", "title.duplicate"]);
    assert_eq!(rows.len(), 4);
    let (head, rows) = export(&["summary", "--lang", "sv", "--delimiter", "semicolon"]);
    assert_eq!((&head[0], rows.len()), ("check", CHECKS.len()));
    assert!(rows.iter().any(|r| &r[1] == "Återvändsgränd"));
    assert!(
        std::fs::read(&file).unwrap().starts_with(b"\xef\xbb\xbf"),
        "Excel needs the UTF-8 marker"
    );
    let (_, rows) = export(&["broken-links"]);
    let missing = full("missing");
    assert!(rows.iter().any(|r| r[1] == missing && &r[2] == "404"));
    assert!(rows.iter().all(|r| !r[1].ends_with("/checks/pass")));
    let (_, rows) = export(&["redirect-chains"]);
    let chain = rows.iter().find(|r| r[0] == full("chain-a")).unwrap();
    assert_eq!((&chain[1], &chain[2], &chain[4]), ("3", "false", "200"));
    assert!(
        rows.iter()
            .any(|r| r[0] == full("loop-a") && &r[2] == "true")
    );
    let (_, rows) = export(&["links"]);
    assert!(rows.iter().any(|r| &r[10] == "nav") && rows.iter().any(|r| &r[4] == "image"));
    let (_, rows) = export(&["urls"]);
    assert_eq!(rows.len(), report.len());

    // Re-running with other settings changes only what they affect, without any requests.
    let cfg = dir.join("cfg.json");
    std::fs::write(
        &cfg,
        r#"{"checks": {"thresholds": {"min_words": 10},
            "overrides": {"title.missing": {"enabled": false}, "h1.missing": {"type": "warning", "priority": "low"}}}}"#,
    )
    .unwrap();
    ok(&["analyse", db, "--config", cfg.to_str().unwrap()]);
    let after = findings(Path::new(db));
    assert!(!after.contains_key("content.low_word_count") && !after.contains_key("title.missing"));
    assert_eq!(after["title.duplicate"], found["title.duplicate"]);
    let summary = Store::open(Path::new(db)).unwrap().check_summary().unwrap();
    let h1 = summary.iter().find(|c| c.check_id == "h1.missing").unwrap();
    assert_eq!((h1.kind.as_str(), h1.priority.as_str()), ("warning", "low"));
}

#[test]
fn limited_crawls_say_which_checks_could_not_be_trusted() {
    let port = start_site();
    let dir = temp_dir("limit");
    let out = ok(&[
        "crawl",
        &format!("http://127.0.0.1:{port}/checks/"),
        "--max-urls",
        "5",
        "--progress",
        "none",
        "--out",
        dir.to_str().unwrap(),
    ]);
    assert!(out.contains("Not run: canonical.unlinked"), "{out}");
}

#[test]
fn explains_checks() {
    assert_eq!(ok(&["checks"]).lines().count(), CHECKS.len());
    let one = ok(&["checks", "image.alt_empty", "--lang", "sv"]);
    assert!(one.contains("Så åtgärdar du det"));
    assert_eq!(cli(&["checks", "nope"]).status.code(), Some(1));
}

#[test]
fn a_firewall_that_turns_away_an_ai_crawler_is_found_when_asked_to_try() {
    let port = start_site();
    let dir = temp_dir("ai");
    let config = dir.join("ai.json");
    std::fs::write(&config, r#"{"robots": {"try_ai_crawlers": true}}"#).unwrap();
    let origin = format!("http://127.0.0.1:{port}");
    let out = ok(&[
        "crawl",
        &format!("{origin}/checks/"),
        "--config",
        config.to_str().unwrap(),
        "--max-urls",
        "5",
        "--progress",
        "none",
        "--out",
        dir.to_str().unwrap(),
    ]);
    let db = out.lines().last().unwrap().trim_start_matches("Database: ");
    let found = findings(Path::new(db));
    // The test site's firewall turns Claude-SearchBot away; robots.txt keeps GPTBot out, so it
    // is never tried.
    assert_eq!(
        found.get("ai.firewall_blocked"),
        Some(&BTreeSet::from([format!("{origin}/checks/")]))
    );
    let store = Store::open(Path::new(db)).unwrap();
    let tried: Vec<String> = store
        .bot_probes()
        .unwrap()
        .into_iter()
        .map(|p| p.bot)
        .collect();
    assert!(tried.contains(&"Claude-SearchBot".to_string()), "{tried:?}");
    assert!(!tried.contains(&"GPTBot".to_string()), "{tried:?}");
}
