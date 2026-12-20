//! End-to-end test of searching for words and phrases, and of Excel files.

use calamine::{Data, Reader, Xlsx, open_workbook};
use spidercraft_core::CrawlConfig;
use spidercraft_core::search::{SearchPlace, SearchRule, search_again};
use spidercraft_store::Store;
use std::collections::BTreeMap;
use std::path::Path;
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

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_spidercraft-cli"))
        .args(args)
        .output()
        .unwrap()
}

fn ok(args: &[&str]) -> String {
    let out = cli(args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn table(text: &str) -> Vec<Vec<String>> {
    csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(text.trim_start_matches('\u{feff}').as_bytes())
        .records()
        .map(|r| r.unwrap().iter().map(str::to_string).collect())
        .collect()
}

#[test]
fn finds_words_on_every_page_and_exports_them() {
    let port = start_site();
    let dir = std::env::temp_dir().join(format!("spidercraft-words-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rule = |find: &str| SearchRule {
        find: find.into(),
        ..Default::default()
    };
    let mut cfg = CrawlConfig::default();
    cfg.content.save_source = true;
    cfg.searches = vec![
        SearchRule {
            name: "No home link".into(),
            missing: true,
            place: SearchPlace::Part,
            selector: "nav a".into(),
            ..rule("Home")
        },
        SearchRule {
            place: SearchPlace::TextWithoutLinks,
            ..rule("home")
        },
        SearchRule {
            pattern: true,
            place: SearchPlace::Source,
            ..rule("<h1>.*?</h1>")
        },
    ];
    let cfg_file = dir.join("cfg.json");
    std::fs::write(&cfg_file, cfg.to_json_pretty()).unwrap();
    let origin = format!("http://127.0.0.1:{port}");
    let out = ok(&[
        "crawl",
        &format!("{origin}/"),
        "--config",
        cfg_file.to_str().unwrap(),
        "--find",
        "who we are",
        "--progress",
        "none",
        "--out",
        dir.to_str().unwrap(),
    ]);
    let db = out.lines().last().unwrap().trim_start_matches("Database: ");
    let store = Store::open(Path::new(db)).unwrap();

    // What should be found, worked out from the saved pages without the search code.
    let pages: Vec<(i64, String, bool)> = store.searched_pages().unwrap();
    assert!(pages.len() > 10 && pages.iter().all(|p| p.2));
    let mut want: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    for (id, url, _) in &pages {
        let html = store.source_of(*id).unwrap().unwrap();
        let home = html.contains("<nav><a href=\"/\">Home</a></nav>").into();
        let about = html.contains("<p>Who we are.</p>").into();
        want.insert(url.clone(), [home, 0, html.matches("<h1>").count(), about]);
    }
    let counts = table(&ok(&["export", db, "--report", "word-counts"]));
    assert_eq!(
        counts[0],
        [
            "address",
            "No home link",
            "home",
            "<h1>.*?</h1>",
            "who we are"
        ]
    );
    let got: BTreeMap<String, [usize; 4]> = counts[1..]
        .iter()
        .map(|r| {
            let n = |i: usize| r[i].parse().unwrap();
            (r[0].clone(), [n(1), n(2), n(3), n(4)])
        })
        .collect();
    assert_eq!(got, want);

    let words = table(&ok(&["export", db, "--report", "words"]));
    let about: Vec<_> = words.iter().filter(|r| r[0] == "who we are").collect();
    assert_eq!(about.len(), 1);
    assert_eq!(
        about[0][1..5],
        [&format!("{origin}/about/"), "found", "1", "Who we are"]
    );
    assert!(about[0][5].contains("About us Who we are."), "{about:?}");
    let lacking = words.iter().filter(|r| r[2] == "missing").count();
    assert_eq!(lacking, want.values().filter(|w| w[0] == 0).count());
    assert!(lacking > 0);

    // The Excel file has the same cells.
    let file = dir.join("words.xlsx");
    let file_arg = file.to_str().unwrap();
    ok(&[
        "export", db, "--report", "words", "--format", "excel", "--out", file_arg,
    ]);
    let mut book: Xlsx<_> = open_workbook(&file).unwrap();
    let sheet = book.worksheet_range("words").unwrap();
    let read: Vec<Vec<String>> = sheet
        .rows()
        .map(|r| r.iter().map(Data::to_string).collect())
        .collect();
    assert_eq!(read, words);
    let no_file = cli(&["export", db, "--report", "words", "--format", "excel"]);
    assert_eq!(no_file.status.code(), Some(4));

    // Other words, in the saved pages.
    drop(store);
    let rules = [rule("write to us")];
    assert_eq!(
        search_again(Path::new(db), &rules).unwrap() as usize,
        pages.len()
    );
    let words = table(&ok(&["export", db, "--report", "words"]));
    let on: Vec<_> = words[1..].iter().map(|r| r[1].clone()).collect();
    let contact = format!("{origin}/contact.html");
    assert_eq!(on, [contact.clone(), contact + "?utm_source=newsletter"]);

    // Without the source there is nothing to search again, and the crawl stays as it was.
    let plain = dir.join("plain");
    let out = ok(&[
        "crawl",
        &format!("{origin}/"),
        "--progress",
        "none",
        "--out",
        plain.to_str().unwrap(),
    ]);
    let db = out.lines().last().unwrap().trim_start_matches("Database: ");
    let why = search_again(Path::new(db), &rules).unwrap_err().to_string();
    assert!(why.contains("was not saved"), "{why}");
    assert!(
        Store::open(Path::new(db))
            .unwrap()
            .search_counts()
            .unwrap()
            .0
            .is_empty()
    );
    let none = cli(&["export", db, "--report", "words"]);
    assert_eq!(none.status.code(), Some(4));
    let _ = std::fs::remove_dir_all(&dir);
}
