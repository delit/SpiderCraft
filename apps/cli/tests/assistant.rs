//! End-to-end test of the server for AI assistants: the real program, talked to over its standard
//! input and output as an assistant would, crawling the local test site.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

fn start_site(pages: u64) -> u16 {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(l.local_addr().unwrap().port()).unwrap();
            spidercraft_testsite::serve(l, pages).await.unwrap();
        });
    });
    rx.recv().unwrap()
}

struct Assistant {
    program: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    folder: PathBuf,
    last: u64,
}

impl Assistant {
    fn new(name: &str, more: &[&str]) -> Assistant {
        let folder =
            std::env::temp_dir().join(format!("spidercraft-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Assistant::again(folder, more)
    }

    fn again(folder: PathBuf, more: &[&str]) -> Assistant {
        let mut program = Command::new(env!("CARGO_BIN_EXE_spidercraft-cli"))
            .arg("mcp")
            .args(["--dir", folder.join("crawls").to_str().unwrap()])
            .args(["--folder", folder.join("files").to_str().unwrap()])
            .args(more)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Assistant {
            input: program.stdin.take(),
            output: BufReader::new(program.stdout.take().unwrap()),
            program,
            folder,
            last: 0,
        }
    }

    fn write(&mut self, line: &str) {
        let input = self.input.as_mut().unwrap();
        writeln!(input, "{line}").unwrap();
        input.flush().unwrap();
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"))
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.last += 1;
        let id = self.last;
        self.write(
            &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string(),
        );
        let answer = self.read();
        assert_eq!(
            (&answer["jsonrpc"], &answer["id"]),
            (&json!("2.0"), &json!(id))
        );
        answer
    }

    fn tool(&mut self, name: &str, arguments: Value) -> Result<Value, String> {
        let answer = self.ask("tools/call", json!({"name": name, "arguments": arguments}));
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().unwrap();
        if result["isError"] == true {
            Err(text.to_string())
        } else {
            Ok(serde_json::from_str(text).unwrap())
        }
    }

    #[track_caller]
    fn ok(&mut self, name: &str, arguments: Value) -> Value {
        self.tool(name, arguments).unwrap()
    }

    #[track_caller]
    fn refused(&mut self, name: &str, arguments: Value, why: &str) {
        let e = self.tool(name, arguments).unwrap_err();
        assert!(e.contains(why), "{e}");
    }

    /// Close the connection, as an assistant does when it quits.
    fn close(mut self) -> PathBuf {
        drop(self.input.take());
        assert!(self.program.wait().unwrap().success());
        self.folder.clone()
    }
}

fn files(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn an_assistant_crawls_reads_and_exports() {
    let origin = format!("http://127.0.0.1:{}", start_site(10));
    let mut a = Assistant::new("all", &[]);

    let hello = a.ask(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}),
    );
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(hello["result"]["serverInfo"]["name"], "spidercraft");
    a.write(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    let newer = a.ask("initialize", json!({"protocolVersion": "2099-01-01"}));
    assert_eq!(newer["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(a.ask("ping", json!({}))["result"], json!({}));
    let tools = a.ask("tools/list", json!({}));
    let tools = tools["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 10);
    assert!(tools.iter().all(|t| t["inputSchema"]["type"] == "object"
        && t["description"].as_str().is_some_and(|d| d.len() > 30)));

    // Mistakes get an answer and don't end the conversation.
    assert_eq!(a.ask("resources/list", json!({}))["error"]["code"], -32601);
    let unknown = a.ask("tools/call", json!({"name": "delete_everything"}));
    assert_eq!(unknown["error"]["code"], -32602);
    a.write("this is not JSON");
    assert_eq!(a.read()["error"]["code"], -32700);
    a.refused("crawl_summary", json!({}), "no stored crawls yet");
    a.refused("start_crawl", json!({}), "either address or addresses");
    a.refused(
        "start_crawl",
        json!({"address": "file:///c:/secret"}),
        "not a web address",
    );
    a.refused("start_crawl", json!({"adress": "x.test"}), "unknown field");

    let started = a.ok(
        "start_crawl",
        json!({"address": format!("{origin}/"), "words": ["who we are"]}),
    );
    assert_eq!(started["stops_after_addresses"], 1_000);
    assert_eq!(started["robots_txt"], "respect");
    let id = started["crawl"].clone();
    let status = a.ok("crawl_status", json!({"crawl": id, "wait_seconds": 50}));
    assert_eq!(status["state"], "finished");
    assert_eq!(
        status["requested_addresses"], 47,
        "the same as the command line"
    );

    let s = a.ok("crawl_summary", json!({}));
    assert_eq!((&s["crawl"], &s["requested_addresses"]), (&id, &json!(47)));
    assert!(s["answered"]["blocked_by_robots_txt"].as_u64().unwrap() > 0);
    assert_eq!(s["words_looked_for"][0]["word"], "who we are");
    assert_eq!(s["words_looked_for"][0]["pages"], 1);
    assert_eq!(s["most_important_findings"][0]["priority"], "high");

    let all = a.ok("crawl_findings", json!({"limit": 1000}));
    assert_eq!(all["total"], s["kinds_of_findings"]);
    for f in all["findings"].as_array().unwrap() {
        let one = a.ok(
            "crawl_findings",
            json!({"check": f["check"], "limit": 1000}),
        );
        assert!(one["how_to_fix_it"].as_str().unwrap().len() > 10);
        let mut on: Vec<_> = one["found_on"].as_array().unwrap().iter().collect();
        assert_eq!(one["total"], on.len());
        on.dedup_by_key(|f| f["address"].clone());
        assert!(on.len() as u64 >= f["addresses"].as_u64().unwrap());
    }

    // Lists can be filtered, and read in parts.
    let errors = a.ok("list_addresses", json!({"answered": "client_error"}));
    assert_eq!(errors["total"], s["answered"]["client_error"]);
    let mut seen = Vec::new();
    for offset in [0, 20, 40] {
        let part = a.ok(
            "list_addresses",
            json!({"fields": ["address"], "limit": 20, "offset": offset}),
        );
        assert_eq!(part["total"], 47);
        seen.extend(part["addresses"].as_array().unwrap().iter().cloned());
    }
    seen.dedup();
    assert_eq!(seen.len(), 47);
    let about = json!({"total": 1, "address": format!("{origin}/about/")});
    for filter in [
        json!({"word": "who we are"}),
        json!({"contains": "/ABOUT/"}),
    ] {
        let found = a.ok("list_addresses", filter);
        assert_eq!(found["total"], about["total"]);
        assert_eq!(found["addresses"][0]["address"], about["address"]);
        assert!(found["about_the_texts"].as_str().unwrap().contains("never"));
    }
    a.refused(
        "list_addresses",
        json!({"word": "who we are", "indexable": true}),
        "only one of",
    );
    let d = a.ok(
        "address_details",
        json!({"address": about["address"], "include_source": true}),
    );
    assert_eq!(d["address"]["status_code"], 200);
    assert!(d["links_in"]["total"].as_u64().unwrap() > 0);
    assert_eq!(d["words_looked_for"][0]["times"], 1);
    assert!(d["source"].as_str().unwrap().starts_with("not saved"));

    // Exports land in the one folder, and never on top of each other.
    let first = a.ok(
        "export_report",
        json!({"report": "urls", "file_name": "../../up.xlsx"}),
    );
    assert_eq!(first["rows"], 47);
    a.ok(
        "export_report",
        json!({"report": "urls", "file_name": "../../up.xlsx"}),
    );
    a.ok("export_report", json!({"report": "issues", "format": "csv", "check": "title.missing", "file_name": "titles"}));
    let names = files(&a.folder.join("files"));
    assert_eq!(names, ["-..-up (2).xlsx", "-..-up.xlsx", "titles.csv"]);
    assert_eq!(a.ok("list_crawls", json!({}))["total"], 1);

    let folder = a.close();
    // The next time, the crawl is still there; replies are kept as short as the user wants.
    let mut a = Assistant::again(folder, &["--max-reply", "3000"]);
    a.refused("list_addresses", json!({}), "user allows 3000");
    assert_eq!(
        a.ok("list_addresses", json!({"limit": 5, "fields": ["address"]}))["total"],
        47
    );
    let folder = a.close();
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn crawls_stop_at_the_limit_and_can_be_stopped_and_continued() {
    let origin = format!("http://127.0.0.1:{}", start_site(3_000));
    let mut a = Assistant::new("stop", &["--max-addresses", "2000"]);
    let address = format!("{origin}/gen/");
    a.ok(
        "start_crawl",
        json!({"address": address, "max_addresses": 30}),
    );
    let s = a.ok("crawl_status", json!({"wait_seconds": 50}));
    assert_eq!(
        (
            &s["state"],
            &s["reached_the_limit"],
            &s["requested_addresses"]
        ),
        (&json!("finished"), &json!(true), &json!(30))
    );

    let big = a.ok(
        "start_crawl",
        json!({"address": address, "max_addresses": 9_999_999}),
    );
    assert_eq!(
        big["stops_after_addresses"], 2_000,
        "never above the user's limit"
    );
    a.refused("start_crawl", json!({"address": address}), "still running");
    // A long wait doesn't hold up the rest.
    a.write(
        &json!({"jsonrpc": "2.0", "id": "wait", "method": "tools/call", "params":
        {"name": "crawl_status", "arguments": {"wait_seconds": 50}}})
        .to_string(),
    );
    assert_eq!(a.ask("ping", json!({}))["result"], json!({}));
    assert_eq!(a.ok("stop_crawl", json!({}))["state"], "stopping");
    let waited = a.read();
    assert_eq!(waited["id"], "wait");
    let text = waited["result"]["content"][0]["text"].as_str().unwrap();
    let state: Value = serde_json::from_str(text).unwrap();
    assert_eq!(state["state"], "stopped");
    a.refused(
        "stop_crawl",
        json!({}),
        "no crawl started by this assistant",
    );

    // Hanging up in the middle of a crawl saves it, and the next time it can go on.
    a.ok("continue_crawl", json!({"crawl": big["crawl"]}));
    let folder = a.close();
    let mut a = Assistant::again(folder, &["--max-addresses", "2000"]);
    let s = a.ok("crawl_status", json!({"crawl": big["crawl"]}));
    assert_eq!(s["state"], "stopped");
    let before = s["requested_addresses"].as_u64().unwrap();
    assert!(before < 2_000, "{before}");
    a.ok("continue_crawl", json!({"crawl": big["crawl"]}));
    let s = a.ok("crawl_status", json!({"wait_seconds": 50}));
    assert_eq!(
        (&s["state"], &s["requested_addresses"]),
        (&json!("finished"), &json!(2_000))
    );
    let folder = a.close();
    std::fs::remove_dir_all(folder).unwrap();
}
