//! A hidden browser that runs the JavaScript of pages: Edge or Chrome as already installed on
//! the computer, started without a window and with an empty profile of its own that is deleted
//! afterwards. It is steered over the DevTools protocol on a local socket.
//!
//! The page itself is not requested again: the browser is handed the answer the crawl already
//! has. What the page then asks for (scripts, data) goes through a [`Gate`], so that robots.txt
//! and the speed limits hold there too. Pictures are answered with an empty one; fonts, video,
//! frames and visitor statistics are not loaded at all.

use crate::fetch;
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::process::{Child, Command};
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::{Message, protocol::WebSocketConfig};
use url::Url;

/// Pages open at the same time, however many addresses are requested at once: each takes a lot
/// more memory and processor time than a request.
const MAX_TABS: usize = 4;
/// A page is ready when nothing has been loading for this long.
const QUIET: Duration = Duration::from_millis(500);
/// How long the browser may take to start.
const START: Duration = Duration::from_secs(30);
/// Environment variable naming the browser's program file.
pub const BROWSER_ENV: &str = "SPIDERCRAFT_BROWSER";
/// Start of the names of the temporary profile folders.
const PROFILE: &str = "spidercraft-browser-";
/// Loads of the same address a page may ask for itself, as some do after setting a cookie.
const MAX_RELOADS: u32 = 2;

/// Hosts that only count visitors. A crawl must not show up in a website's statistics.
const STATISTICS: &[&str] = &[
    "google-analytics.com",
    "analytics.google.com",
    "stats.g.doubleclick.net",
    "googleadservices.com",
    "connect.facebook.net",
    "bat.bing.com",
    "clarity.ms",
    "hotjar.com",
    "hotjar.io",
    "matomo.cloud",
    "plausible.io",
    "static.cloudflareinsights.com",
    "px.ads.linkedin.com",
    "snap.licdn.com",
    "analytics.tiktok.com",
];

fn is_statistics(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("");
    STATISTICS
        .iter()
        .any(|s| host == *s || host.strip_suffix(s).is_some_and(|h| h.ends_with('.')))
}

/// What the crawl says about something a page wants to load.
pub enum Answer {
    /// Load it, with these headers added.
    Allow(Vec<(String, String)>),
    /// Needs a login. It is asked for with this client and the browser only gets the answer:
    /// other programs on the computer may listen to what the browser is told.
    Login {
        client: reqwest::Client,
        user: String,
        password: String,
    },
    Block,
}

pub type Gate = Arc<dyn Fn(Url) -> Pin<Box<dyn Future<Output = Answer> + Send>> + Send + Sync>;

/// One page to run.
pub struct Job<'a> {
    pub url: &'a Url,
    /// The answer the server gave, body decoded.
    pub status: u16,
    pub headers: &'a [(String, String)],
    pub body: &'a [u8],
    /// Go along when the page leads to another address, instead of only noting where to.
    pub follow: bool,
    /// The longest wait for the page to be ready.
    pub wait: Duration,
    /// Longer pages are not read.
    pub max_bytes: u64,
}

/// A page after its JavaScript has run.
#[derive(Debug, Clone)]
pub struct Rendered {
    pub html: String,
    /// The address in the address bar at the end.
    pub url: String,
    /// Status of the last page the browser itself loaded, when following.
    pub status: Option<u16>,
    /// Where the page wanted to go, when not following.
    pub goes_to: Option<Url>,
    /// Something was still loading when the wait was over.
    pub cut_short: bool,
}

/// The browser to use: the one named in [`BROWSER_ENV`], else Edge or Chrome where they are
/// normally installed.
pub fn find() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(BROWSER_ENV).filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    candidates().into_iter().find(|p| p.is_file())
}

#[cfg(windows)]
fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for program in [
        r"Microsoft\Edge\Application\msedge.exe",
        r"Google\Chrome\Application\chrome.exe",
        r"Chromium\Application\chrome.exe",
        r"BraveSoftware\Brave-Browser\Application\brave.exe",
    ] {
        for root in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Some(root) = std::env::var_os(root) {
                out.push(Path::new(&root).join(program));
            }
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn candidates() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(Path::new(&home).join("Applications"));
    }
    let mut out = Vec::new();
    for name in [
        "Google Chrome",
        "Microsoft Edge",
        "Chromium",
        "Brave Browser",
    ] {
        for root in &roots {
            out.push(root.join(format!("{name}.app/Contents/MacOS/{name}")));
        }
    }
    out
}

#[cfg(not(any(windows, target_os = "macos")))]
fn candidates() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
    let mut out = Vec::new();
    for name in [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "microsoft-edge",
        "microsoft-edge-stable",
        "brave-browser",
    ] {
        out.extend(folders.iter().map(|f| f.join(name)));
    }
    out
}

type Reply = Result<Value, String>;

/// The connection to the browser.
struct Conn {
    out: mpsc::UnboundedSender<String>,
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, oneshot::Sender<Reply>>>,
    /// Where the events of each open page go.
    pages: Mutex<HashMap<String, mpsc::UnboundedSender<Value>>>,
    gone: AtomicBool,
}

impl Conn {
    /// Send a command without waiting for its answer.
    fn send(&self, session: Option<&str>, method: &str, params: Value) -> oneshot::Receiver<Reply> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.waiting.lock().expect("waiting").insert(id, tx);
        let mut msg = json!({"id": id, "method": method, "params": params});
        if let Some(s) = session {
            msg["sessionId"] = s.into();
        }
        if self.gone.load(Ordering::Acquire) || self.out.send(msg.to_string()).is_err() {
            // Dropping the sender tells the receiver.
            self.waiting.lock().expect("waiting").remove(&id);
        }
        rx
    }

    async fn call(&self, session: Option<&str>, method: &str, params: Value) -> Result<Value> {
        let rx = self.send(session, method, params);
        match tokio::time::timeout(Duration::from_secs(15), rx).await {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err(e))) => bail!("{method}: {e}"),
            Ok(Err(_)) => bail!("the browser closed"),
            Err(_) => bail!("{method}: no answer from the browser"),
        }
    }

    fn receive(&self, text: &str) {
        let Ok(mut msg) = serde_json::from_str::<Value>(text) else {
            return;
        };
        if let Some(id) = msg["id"].as_u64() {
            if let Some(tx) = self.waiting.lock().expect("waiting").remove(&id) {
                let reply = match msg.get("error") {
                    Some(e) => Err(e["message"].as_str().unwrap_or("error").to_string()),
                    None => Ok(msg["result"].take()),
                };
                let _ = tx.send(reply);
            }
        } else if let Some(page) = msg["sessionId"].as_str()
            && let Some(tx) = self.pages.lock().expect("pages").get(page)
        {
            let _ = tx.send(msg);
        }
    }

    fn close(&self) {
        self.gone.store(true, Ordering::Release);
        self.waiting.lock().expect("waiting").clear();
        self.pages.lock().expect("pages").clear();
    }
}

struct Browser {
    conn: Arc<Conn>,
    child: Mutex<Option<Child>>,
    profile: PathBuf,
    agent: String,
}

impl Browser {
    async fn start(program: &Path, agent: &str) -> Result<Browser> {
        sweep();
        let profile = std::env::temp_dir().join(format!("{PROFILE}{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&profile)
            .with_context(|| format!("creating folder {}", profile.display()))?;
        let mut data = std::ffi::OsString::from("--user-data-dir=");
        data.push(&profile);
        let child = Command::new(program)
            .args([
                "--headless=new",
                "--remote-debugging-port=0",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-networking",
                "--disable-background-timer-throttling",
                "--disable-backgrounding-occluded-windows",
                "--disable-renderer-backgrounding",
                "--disable-component-update",
                "--disable-default-apps",
                "--disable-extensions",
                "--disable-sync",
                "--disable-gpu",
                "--disable-breakpad",
                "--metrics-recording-only",
                "--mute-audio",
                "--password-store=basic",
                "--use-mock-keychain",
            ])
            .arg(data)
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn();
        let child = match child {
            Ok(c) => c,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&profile);
                return Err(e).with_context(|| format!("starting {}", program.display()));
            }
        };
        let (out, mut outgoing) = mpsc::unbounded_channel::<String>();
        let mut browser = Browser {
            conn: Arc::new(Conn {
                out,
                next: AtomicU64::new(1),
                waiting: Mutex::default(),
                pages: Mutex::default(),
                gone: AtomicBool::new(false),
            }),
            child: Mutex::new(Some(child)),
            profile,
            agent: agent.to_string(),
        };
        // From here on, dropping `browser` ends the program and removes its folder.
        let address = browser.address().await?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(512 << 20))
            .max_frame_size(Some(512 << 20));
        let (socket, _) = tokio_tungstenite::connect_async_with_config(address, Some(config), true)
            .await
            .context("connecting to the browser")?;
        let (mut write, mut read) = socket.split();
        tokio::spawn(async move {
            while let Some(text) = outgoing.recv().await {
                if write.send(Message::text(text)).await.is_err() {
                    break;
                }
            }
        });
        let conn = browser.conn.clone();
        tokio::spawn(async move {
            while let Some(Ok(msg)) = read.next().await {
                if let Message::Text(t) = msg {
                    conn.receive(t.as_str());
                }
            }
            conn.close();
        });
        browser
            .conn
            .call(
                None,
                "Browser.setDownloadBehavior",
                json!({"behavior": "deny"}),
            )
            .await?;
        if browser.agent == crate::config::RequestConfig::default().user_agent {
            // As search engines do: the crawler's name inside a browser's, since some pages show
            // nothing but "your browser is too old" to a name they don't know.
            let v = browser
                .conn
                .call(None, "Browser.getVersion", json!({}))
                .await?;
            let product = v["product"].as_str().unwrap_or("");
            let major = product
                .split_once('/')
                .and_then(|(_, v)| v.split('.').next())
                .unwrap_or("140");
            browser.agent = format!(
                "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; SpiderCraft/{}) \
                 Chrome/{major}.0.0.0 Safari/537.36",
                env!("CARGO_PKG_VERSION")
            );
        }
        Ok(browser)
    }

    /// The address of the socket, which the browser writes to a file when it is ready.
    async fn address(&self) -> Result<String> {
        let file = self.profile.join("DevToolsActivePort");
        let started = Instant::now();
        let mut ended = None;
        loop {
            if let Ok(text) = std::fs::read_to_string(&file)
                && let Some((port, path)) = text.trim().split_once('\n')
            {
                return Ok(format!("ws://127.0.0.1:{}{}", port.trim(), path.trim()));
            }
            let status = match self.child.lock().expect("child").as_mut() {
                Some(c) => c.try_wait().ok().flatten(),
                None => None,
            };
            if let Some(status) = status {
                let since = *ended.get_or_insert_with(Instant::now);
                if since.elapsed() > Duration::from_secs(1) {
                    bail!("the browser ended at once ({status})");
                }
            }
            if started.elapsed() > START {
                bail!("the browser did not start");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn stop(&self) {
        let child = self.child.lock().expect("child").take();
        if let Some(mut child) = child {
            drop(self.conn.send(None, "Browser.close", json!({})));
            if tokio::time::timeout(Duration::from_secs(3), child.wait())
                .await
                .is_err()
            {
                let _ = child.kill().await;
            }
        }
        self.conn.close();
        // Waited for, as the program may end right after the crawl. It lets go of its files a
        // moment after it has ended.
        for _ in 0..40 {
            if std::fs::remove_dir_all(&self.profile).is_ok() || !self.profile.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    async fn render(&self, job: &Job<'_>, gate: &Gate) -> Result<Rendered> {
        let conn = &self.conn;
        let made = conn
            .call(None, "Target.createTarget", json!({"url": "about:blank"}))
            .await?;
        let target = made["targetId"]
            .as_str()
            .context("no page was opened")?
            .to_string();
        // Closes the page however this ends, also when the crawl is stopped in the middle.
        let _tab = Tab {
            conn: conn.clone(),
            target: target.clone(),
        };
        let attached = conn
            .call(
                None,
                "Target.attachToTarget",
                json!({"targetId": target, "flatten": true}),
            )
            .await?;
        let session = attached["sessionId"]
            .as_str()
            .context("no page was opened")?
            .to_string();
        let (tx, mut events) = mpsc::unbounded_channel();
        conn.pages
            .lock()
            .expect("pages")
            .insert(session.clone(), tx);
        let _heard = Heard {
            conn: conn.clone(),
            session: session.clone(),
        };
        let s = Some(session.as_str());
        let language = "en-US,en";
        for (method, params) in [
            ("Page.enable", json!({})),
            ("Network.enable", json!({})),
            ("Network.setBypassServiceWorker", json!({"bypass": true})),
            (
                "Emulation.setUserAgentOverride",
                json!({"userAgent": self.agent, "acceptLanguage": language}),
            ),
            (
                // A tall window, so that what loads when it is scrolled to is loaded too.
                "Emulation.setDeviceMetricsOverride",
                json!({"width": 1366, "height": 8000, "deviceScaleFactor": 1, "mobile": false}),
            ),
            (
                "Fetch.enable",
                json!({"patterns": [{"urlPattern": "*", "requestStage": "Request"}]}),
            ),
        ] {
            conn.call(s, method, params).await?;
        }

        let mut run = Run {
            job,
            gate,
            conn: conn.clone(),
            session: &session,
            frame: &target,
            answered: 0,
            loading: HashSet::new(),
            loaded: false,
            quiet_since: Instant::now(),
            goes_to: None,
            status: None,
        };
        let mut navigated = conn.send(s, "Page.navigate", json!({"url": job.url.as_str()}));
        let mut navigating = true;
        let until = Instant::now() + job.wait;
        let mut cut_short = false;
        loop {
            let now = Instant::now();
            // Where the page wants to go is all there is to know when that isn't followed.
            if run.goes_to.is_some() || run.ready(now) {
                break;
            }
            if now >= until {
                cut_short = true;
                break;
            }
            let wake = if run.loaded && run.loading.is_empty() {
                until.min(run.quiet_since + QUIET)
            } else {
                until
            };
            tokio::select! {
                e = events.recv() => match e {
                    Some(e) => run.event(&e)?,
                    None => bail!("the browser closed"),
                },
                r = &mut navigated, if navigating => {
                    navigating = false;
                    match r {
                        Ok(Ok(v)) => {
                            if let Some(e) = v["errorText"].as_str()
                                && run.goes_to.is_none()
                                && run.answered == 0
                            {
                                bail!("the page could not be opened: {e}");
                            }
                        }
                        Ok(Err(e)) => bail!("the page could not be opened: {e}"),
                        Err(_) => bail!("the browser closed"),
                    }
                }
                _ = tokio::time::sleep_until(wake) => {}
            }
        }
        // Requests that are still held would otherwise stop the page from being read.
        let read = conn.call(
            s,
            "Runtime.evaluate",
            json!({
                "returnByValue": true,
                "expression": format!(
                    "(() => {{ const h = document.documentElement ? document.documentElement.outerHTML : ''; \
                     return {{url: location.href, long: h.length > {}, \
                     html: h.length > {} ? '' : (document.doctype ? '<!DOCTYPE html>' : '') + h}}; }})()",
                    job.max_bytes, job.max_bytes
                ),
            }),
        );
        let read = read.await.map_err(|e| {
            if cut_short {
                anyhow!("the page's JavaScript did not finish")
            } else {
                e
            }
        })?;
        let v = &read["result"]["value"];
        if v["long"].as_bool() == Some(true) {
            bail!("the finished page is too large");
        }
        let html = v["html"]
            .as_str()
            .context("the finished page could not be read")?;
        Ok(Rendered {
            html: html.to_string(),
            url: v["url"].as_str().unwrap_or_default().to_string(),
            status: run.status,
            goes_to: run.goes_to,
            cut_short,
        })
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        if let Some(child) = self.child.lock().expect("child").as_mut() {
            let _ = child.start_kill();
            remove(self.profile.clone());
        }
    }
}

/// Delete a profile folder. The browser lets go of its files a moment after it has ended.
fn remove(profile: PathBuf) {
    std::thread::spawn(move || {
        for _ in 0..40 {
            if std::fs::remove_dir_all(&profile).is_ok() || !profile.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    });
}

/// Delete profile folders left behind when the app was ended by force, days ago.
fn sweep() {
    let Ok(folder) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in folder.flatten() {
        let old = || {
            let age = entry.metadata().ok()?.modified().ok()?.elapsed().ok()?;
            Some(age > Duration::from_secs(3 * 24 * 3600))
        };
        if entry.file_name().to_string_lossy().starts_with(PROFILE) && old() == Some(true) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

struct Tab {
    conn: Arc<Conn>,
    target: String,
}

impl Drop for Tab {
    fn drop(&mut self) {
        let params = json!({"targetId": self.target});
        drop(self.conn.send(None, "Target.closeTarget", params));
    }
}

struct Heard {
    conn: Arc<Conn>,
    session: String,
}

impl Drop for Heard {
    fn drop(&mut self) {
        if let Ok(mut pages) = self.conn.pages.lock() {
            pages.remove(&self.session);
        }
    }
}

/// A page while its JavaScript runs.
struct Run<'a> {
    job: &'a Job<'a>,
    gate: &'a Gate,
    conn: Arc<Conn>,
    session: &'a str,
    /// The page's own frame, as opposed to frames inside it.
    frame: &'a str,
    /// Times the page itself was asked for.
    answered: u32,
    loading: HashSet<String>,
    loaded: bool,
    quiet_since: Instant,
    goes_to: Option<Url>,
    status: Option<u16>,
}

impl Run<'_> {
    fn ready(&self, now: Instant) -> bool {
        self.loaded && self.loading.is_empty() && now >= self.quiet_since + QUIET
    }

    fn tell(&self, method: &str, params: Value) {
        drop(self.conn.send(Some(self.session), method, params));
    }

    fn event(&mut self, e: &Value) -> Result<()> {
        let p = &e["params"];
        let request = || p["requestId"].as_str().unwrap_or_default().to_string();
        match e["method"].as_str().unwrap_or_default() {
            "Network.requestWillBeSent" => {
                // An open stream of news never ends, so it isn't waited for.
                if p["type"] != "EventSource" {
                    self.loading.insert(request());
                }
            }
            "Network.loadingFinished" | "Network.loadingFailed" => {
                if self.loading.remove(&request()) {
                    self.quiet_since = Instant::now();
                }
            }
            "Network.responseReceived" if p["type"] == "Document" && p["frameId"] == self.frame => {
                self.status = p["response"]["status"]
                    .as_u64()
                    .and_then(|s| u16::try_from(s).ok());
            }
            "Page.loadEventFired" => {
                self.loaded = true;
                self.quiet_since = Instant::now();
            }
            // Leading on inside the page, as apps do, often shows something new.
            "Page.navigatedWithinDocument" => self.quiet_since = Instant::now(),
            "Page.javascriptDialogOpening" => {
                self.tell("Page.handleJavaScriptDialog", json!({"accept": false}));
            }
            "Inspector.targetCrashed" => bail!("the page crashed"),
            "Fetch.requestPaused" => self.asked(p),
            _ => {}
        }
        Ok(())
    }

    /// The page wants to load something.
    fn asked(&mut self, p: &Value) {
        let id = p["requestId"].clone();
        let refuse_as = |run: &Self, why: &str| {
            run.tell(
                "Fetch.failRequest",
                json!({"requestId": id, "errorReason": why}),
            );
        };
        let refuse = |run: &Self| refuse_as(run, "BlockedByClient");
        // Called off rather than blocked: the page then stays instead of an error page.
        let stay = |run: &Self| refuse_as(run, "Aborted");
        let Some(url) = p["request"]["url"]
            .as_str()
            .and_then(|u| Url::parse(u).ok())
        else {
            return refuse(self);
        };
        let own = p["frameId"] == self.frame;
        let kind = p["resourceType"].as_str().unwrap_or_default();
        let get = p["request"]["method"] == "GET";
        if kind == "Document" && own {
            self.answered += 1;
            if self.answered == 1 {
                return self.tell("Fetch.fulfillRequest", self.first_answer(&id));
            }
            let same = without_fragment(&url) == without_fragment(self.job.url);
            if !get || !matches!(url.scheme(), "http" | "https") {
                return stay(self);
            }
            if !(same || self.job.follow) {
                self.goes_to = Some(url);
                return stay(self);
            }
            if self.answered > 1 + MAX_RELOADS + if self.job.follow { 5 } else { 0 } {
                return stay(self);
            }
            self.loaded = false;
        } else if !own
            || matches!(
                kind,
                "Media" | "Font" | "Ping" | "CSPViolationReport" | "Prefetch"
            )
        {
            return refuse(self);
        } else if kind == "Image" {
            // An empty picture rather than an error, which pages may react to.
            return self.tell(
                "Fetch.fulfillRequest",
                json!({
                    "requestId": id,
                    "responseCode": 200,
                    "responseHeaders": [{"name": "Content-Type", "value": "image/gif"}],
                    "body": "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7",
                }),
            );
        } else if !matches!(url.scheme(), "http" | "https") {
            return self.tell("Fetch.continueRequest", json!({"requestId": id}));
        } else if is_statistics(&url) {
            return refuse(self);
        }
        let request = p["request"].clone();
        let (conn, session) = (self.conn.clone(), self.session.to_string());
        let asking = (self.gate)(url.clone());
        let max_bytes = self.job.max_bytes;
        tokio::spawn(async move {
            let (method, params) = match asking.await {
                Answer::Block => (
                    "Fetch.failRequest",
                    json!({"requestId": id, "errorReason": "BlockedByClient"}),
                ),
                Answer::Login {
                    client,
                    user,
                    password,
                } => {
                    let req = same_request(&conn, &session, &client, &url, &request).await;
                    match fetch::send(req.basic_auth(user, Some(password)), max_bytes).await {
                        Ok(f) => (
                            "Fetch.fulfillRequest",
                            answer(&id, f.status, &f.headers, &f.body),
                        ),
                        Err(_) => (
                            "Fetch.failRequest",
                            json!({"requestId": id, "errorReason": "ConnectionFailed"}),
                        ),
                    }
                }
                Answer::Allow(extra) if extra.is_empty() => {
                    ("Fetch.continueRequest", json!({"requestId": id}))
                }
                Answer::Allow(extra) => {
                    let mut all: Vec<Value> = request["headers"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .filter(|(k, _)| !extra.iter().any(|(e, _)| e.eq_ignore_ascii_case(k)))
                        .map(|(k, v)| json!({"name": k, "value": v}))
                        .collect();
                    all.extend(extra.iter().map(|(k, v)| json!({"name": k, "value": v})));
                    (
                        "Fetch.continueRequest",
                        json!({"requestId": id, "headers": all}),
                    )
                }
            };
            drop(conn.send(Some(&session), method, params));
        });
    }

    /// The answer the crawl already has.
    fn first_answer(&self, id: &Value) -> Value {
        answer(id, self.job.status, self.job.headers, self.job.body)
    }
}

/// An answer for the browser to use instead of asking itself.
fn answer(id: &Value, status: u16, headers: &[(String, String)], body: &[u8]) -> Value {
    // The body is unpacked and whole, so what described its packing no longer holds.
    const PACKING: [&str; 5] = [
        "content-encoding",
        "content-length",
        "transfer-encoding",
        "connection",
        "refresh",
    ];
    let headers: Vec<Value> = headers
        .iter()
        .filter(|(n, _)| !PACKING.iter().any(|p| n.eq_ignore_ascii_case(p)))
        .map(|(n, v)| json!({"name": n, "value": v}))
        .collect();
    json!({
        "requestId": id,
        "responseCode": status,
        "responseHeaders": headers,
        "body": BASE64.encode(body),
    })
}

/// What the page asked for, with its cookies, as a request of our own.
async fn same_request(
    conn: &Conn,
    session: &str,
    client: &reqwest::Client,
    url: &Url,
    request: &Value,
) -> reqwest::RequestBuilder {
    // Set by the client itself, or held back by the browser.
    const OWN: [&str; 6] = [
        "accept-encoding",
        "authorization",
        "connection",
        "content-length",
        "cookie",
        "host",
    ];
    let method = request["method"]
        .as_str()
        .and_then(|m| m.parse().ok())
        .unwrap_or(reqwest::Method::GET);
    let mut req = client.request(method, url.clone());
    for (k, v) in request["headers"].as_object().into_iter().flatten() {
        if let Some(v) = v.as_str()
            && !OWN.iter().any(|o| k.eq_ignore_ascii_case(o))
        {
            req = req.header(k, v);
        }
    }
    let cookies = conn
        .call(
            Some(session),
            "Network.getCookies",
            json!({"urls": [url.as_str()]}),
        )
        .await
        .unwrap_or_default();
    let cookies: Vec<String> = cookies["cookies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| Some(format!("{}={}", c["name"].as_str()?, c["value"].as_str()?)))
        .collect();
    if !cookies.is_empty() {
        req = req.header(reqwest::header::COOKIE, cookies.join("; "));
    }
    let parts = request["postDataEntries"].as_array();
    let body: Vec<u8> = match parts {
        Some(parts) => parts
            .iter()
            .filter_map(|p| BASE64.decode(p["bytes"].as_str()?).ok())
            .flatten()
            .collect(),
        None => request["postData"].as_str().unwrap_or("").into(),
    };
    if body.is_empty() {
        return req;
    }
    req.body(body)
}

fn without_fragment(u: &Url) -> &str {
    u.as_str().split('#').next().unwrap_or_default()
}

/// The browser of one crawl. It is started again if it ends by itself, a few times at most.
pub struct Renderer {
    program: PathBuf,
    agent: String,
    now: tokio::sync::Mutex<(Option<Arc<Browser>>, u32)>,
    tabs: Semaphore,
}

impl Renderer {
    const STARTS: u32 = 5;

    /// Start the browser. An error says why JavaScript can't be run on this computer.
    pub async fn start(agent: &str) -> Result<Renderer> {
        let Some(program) = find() else {
            bail!(
                "running JavaScript needs Microsoft Edge, Google Chrome or Chromium, and none was \
                 found; install one, or give its program file in the environment variable {BROWSER_ENV}"
            );
        };
        let r = Renderer {
            program,
            agent: agent.to_string(),
            now: tokio::sync::Mutex::new((None, 0)),
            tabs: Semaphore::new(MAX_TABS),
        };
        r.browser()
            .await
            .context("the browser that runs JavaScript could not be started")?;
        Ok(r)
    }

    async fn browser(&self) -> Result<Arc<Browser>> {
        let mut now = self.now.lock().await;
        if let Some(b) = now
            .0
            .as_ref()
            .filter(|b| !b.conn.gone.load(Ordering::Acquire))
        {
            return Ok(b.clone());
        }
        now.0 = None;
        if now.1 >= Renderer::STARTS {
            bail!("the browser keeps closing");
        }
        now.1 += 1;
        let b = Arc::new(Browser::start(&self.program, &self.agent).await?);
        now.0 = Some(b.clone());
        Ok(b)
    }

    /// Run a page's JavaScript and read the page as it then is.
    pub async fn render(&self, job: &Job<'_>, gate: &Gate) -> Result<Rendered> {
        let _turn = self.tabs.acquire().await?;
        // Waiting and reading have limits of their own; this one is for a browser that hangs.
        let most = job.wait + Duration::from_secs(40);
        let mut last = anyhow!("the browser closed");
        for _ in 0..2 {
            let browser = self.browser().await?;
            match tokio::time::timeout(most, browser.render(job, gate)).await {
                Ok(Ok(page)) => return Ok(page),
                Ok(Err(e)) => last = e,
                Err(_) => bail!("the page's JavaScript did not finish"),
            }
            if !browser.conn.gone.load(Ordering::Acquire) {
                break;
            }
        }
        Err(last)
    }

    /// End the browser and delete its folder.
    pub async fn stop(&self) {
        if let Some(b) = self.now.lock().await.0.take() {
            b.stop().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statistics_hosts_are_known_with_their_subdomains() {
        let is = |u: &str| is_statistics(&Url::parse(u).unwrap());
        assert!(is("https://www.google-analytics.com/g/collect"));
        assert!(is("https://region1.google-analytics.com/g/collect"));
        assert!(is("https://clarity.ms/tag"));
        assert!(!is("https://notclarity.ms/tag"));
        assert!(!is("https://www.googletagmanager.com/gtm.js"));
        assert!(!is("https://a.test/google-analytics.com"));
    }
}
