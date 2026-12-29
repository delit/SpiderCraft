//! The crawl engine: scheduling, workers, robots.txt, retries, pause/resume/stop and
//! continuous saving.
//!
//! One scheduler task owns all crawl state (seen URLs, queue, counters). Worker tasks fetch
//! and parse one URL each and send the result back. All writes go to a dedicated writer
//! thread that commits them in batches, so the database always holds a consistent crawl that
//! can be resumed.

use crate::browser::{Answer, Gate, Job, Rendered, Renderer};
use crate::config::{BasicAuth, CookieMode, CrawlConfig, RobotsMode, ScopeMode, Switch};
use crate::fetch::{self, FailKind, FetchFailure, Fetched, RequestExtras};
use crate::files::CrawlLock;
use crate::login::{self, Login, Logins};
use crate::robots::{MAX_ROBOTS_BYTES, Robots, Verdict};
use crate::search;
use crate::sitemaps;
use crate::throttle::{Throttle, parse_retry_after};
use crate::urls::{Scope, UrlRules};
use anyhow::{Context, Result, anyhow, bail};
use spidercraft_parse::{
    self as parse, ExtractOptions, FoundLink, LinkKind, PageFacts, RenderFacts,
};
use spidercraft_rules::AuditSummary;
use spidercraft_store::{
    BotProbe, CrawlInfo, CrawlState, LinkRow, PageRow, ResponseRow, ResumeState, SiteFile,
    SitemapFile, Store, WriteOp, now_rfc3339,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{OnceCell, watch};
use tokio::task::JoinSet;
use tokio::time::Instant;
use url::Url;

/// What to crawl.
#[derive(Debug, Clone)]
pub enum CrawlInput {
    /// Follow links from one start URL.
    Spider(Url),
    /// Request exactly these URLs; their links are checked but not followed.
    List(Vec<Url>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Run,
    Pause,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RunState {
    #[default]
    Starting,
    Running,
    Paused,
    /// Crawling is over; the checks are running.
    Analysing,
    Finished,
    Stopped,
}

impl RunState {
    pub fn as_str(self) -> &'static str {
        match self {
            RunState::Analysing => "analysing",
            RunState::Starting => "starting",
            RunState::Running => "running",
            RunState::Paused => "paused",
            RunState::Finished => "finished",
            RunState::Stopped => "stopped",
        }
    }
}

/// Live progress, published several times a second.
#[derive(Debug, Clone, Default)]
pub struct Progress {
    pub state: RunState,
    /// URLs with a stored result (including earlier sessions of a resumed crawl).
    pub crawled: u64,
    /// URLs known (stored), whether or not they will be requested.
    pub discovered: u64,
    /// URLs waiting to be requested (queued, delayed for retry, or in flight).
    pub remaining: u64,
    pub in_flight: u64,
    /// URLs per second since this session started.
    pub avg_rate: f64,
    /// URLs per second over the last 5 seconds.
    pub current_rate: f64,
    /// A host is being slowed down because it pushed back.
    pub throttled: bool,
    pub elapsed_secs: f64,
    pub limit_reached: bool,
    /// How many times the checks have finished; a change means there are new findings to read.
    pub checks_done: u64,
}

/// Control and observe a running crawl. Cheap to clone.
#[derive(Clone)]
pub struct CrawlHandle {
    ctrl: Arc<watch::Sender<Control>>,
    progress: watch::Receiver<Progress>,
}

impl CrawlHandle {
    pub fn pause(&self) {
        let _ = self.ctrl.send(Control::Pause);
    }
    pub fn resume(&self) {
        let _ = self.ctrl.send(Control::Run);
    }
    pub fn stop(&self) {
        let _ = self.ctrl.send(Control::Stop);
    }
    pub fn progress(&self) -> Progress {
        self.progress.borrow().clone()
    }
    pub fn subscribe(&self) -> watch::Receiver<Progress> {
        self.progress.clone()
    }
}

#[derive(Debug, Clone)]
pub struct Summary {
    pub uuid: String,
    pub db_path: PathBuf,
    pub state: CrawlState,
    pub crawled: u64,
    pub discovered: u64,
    pub limit_reached: bool,
    /// Set when the start URL redirects to another host.
    pub start_moved: Option<StartMoved>,
    /// Crawl time, without the checks.
    pub elapsed: Duration,
    /// What the checks found. An error here doesn't affect the stored crawl.
    pub audit: Result<AuditSummary, String>,
}

/// Where a start URL that redirects to another host leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartMoved {
    pub to: String,
    /// The address belongs to the crawl. False for another site, which is never crawled.
    pub followed: bool,
}

#[derive(Debug, Clone)]
struct Item {
    id: i64,
    url: Url,
    depth: u32,
    /// Attempts already made.
    attempts: u32,
    redirect_hops: u32,
    #[allow(dead_code)] // kept for the GUI detail view (phase 3)
    internal: bool,
    crawlable: bool,
    /// Cookies carried from a redirect (session cookie mode).
    cookie: Option<String>,
}

struct PageInfo {
    facts: PageFacts,
    meta_robots: Vec<String>,
    x_robots: Vec<String>,
    canonical: Option<String>,
    nofollow_page: bool,
    charset: String,
    /// The HTML, when the crawl is set to save it.
    source: Option<String>,
    hits: Vec<parse::SearchHits>,
    /// The whole page was searched, not only the part that was read.
    searched: bool,
}

/// Longer pages are cut off when their source is saved.
pub(crate) const MAX_SOURCE_BYTES: usize = 5 * 1024 * 1024;

struct Outcome {
    response: ResponseRow,
    headers: Vec<(String, String)>,
    page: Option<PageInfo>,
    links: Vec<FoundLink>,
    redirect: Option<(Url, &'static str)>,
    set_cookie: Option<String>,
}

enum Work {
    Retry { item: Item, after: Duration },
    Done { item: Item, outcome: Box<Outcome> },
}

enum RobotsState {
    /// The rules, and the sitemaps the file names.
    Ready(Robots, Vec<String>),
    Unreachable(FetchFailure),
}

/// One sitemap file the crawl tried to read at its start.
struct SitemapRead {
    url: Url,
    answer: Option<Fetched>,
    listed: Vec<String>,
    note: Option<String>,
}

struct Shared {
    cfg: CrawlConfig,
    extract: ExtractOptions,
    client: reqwest::Client,
    robots_client: reqwest::Client,
    robots: Mutex<HashMap<String, Arc<OnceCell<Arc<RobotsState>>>>>,
    throttle: Throttle,
    auth: Logins,
    /// Runs the JavaScript of pages, when that is turned on.
    browser: Option<Renderer>,
}

/// A crawl ready to run. Create with [`Crawler::create`] or [`Crawler::resume`], take a
/// [`CrawlHandle`], then `run().await`.
pub struct Crawler {
    db_path: PathBuf,
    store: Store,
    info: CrawlInfo,
    cfg: CrawlConfig,
    roots: Vec<Url>,
    found_via: &'static str,
    resume: Option<ResumeState>,
    ctrl_tx: Arc<watch::Sender<Control>>,
    ctrl_rx: watch::Receiver<Control>,
    progress_tx: watch::Sender<Progress>,
    progress_rx: watch::Receiver<Progress>,
    live_checks: bool,
    /// Passwords given by the user for this session, per lower-case host.
    passwords: HashMap<String, String>,
    lock: CrawlLock,
}

impl Crawler {
    /// Start a new crawl, written to a new database at `db_path`.
    pub fn create(input: CrawlInput, mut cfg: CrawlConfig, db_path: &Path) -> Result<Crawler> {
        cfg.validate()?;
        let (mode, mut roots, found_via) = match input {
            CrawlInput::Spider(u) => ("spider", vec![u], "start"),
            CrawlInput::List(list) => {
                if list.is_empty() {
                    bail!("the URL list is empty");
                }
                // List mode requests the listed URLs only; their links are status-checked.
                cfg.scope = ScopeMode::SingleUrl;
                ("list", list, "list")
            }
        };
        for u in &roots {
            if !matches!(u.scheme(), "http" | "https") {
                bail!("only http and https URLs can be crawled: {u}");
            }
        }
        // A password written in an address must not be saved with it.
        let mut passwords = HashMap::new();
        for l in roots.iter_mut().filter_map(login::take_from) {
            let known = &mut cfg.request.basic_auth;
            known.retain(|a| !a.host.eq_ignore_ascii_case(&l.host));
            known.push(BasicAuth {
                host: l.host.clone(),
                username: l.user,
                password_env: String::new(),
            });
            passwords.insert(l.host, l.password);
        }
        let info = CrawlInfo {
            uuid: uuid::Uuid::new_v4().to_string(),
            mode: mode.into(),
            start: roots[0].to_string(),
            started_at: now_rfc3339(),
            finished_at: None,
            state: CrawlState::Running,
            stop_reason: None,
            config_json: cfg.to_json_pretty(),
            app_version: env!("CARGO_PKG_VERSION").into(),
        };
        let mut store = Store::create(db_path, &info)?;
        store.set_searches(&search::rows(&cfg.searches))?;
        let lock = CrawlLock::take(db_path)?;
        let mut crawler =
            Crawler::assemble(db_path, store, info, cfg, roots, found_via, None, lock);
        crawler.passwords = passwords;
        Ok(crawler)
    }

    /// Continue a stopped, paused or crashed crawl.
    pub fn resume(db_path: &Path) -> Result<Crawler> {
        let store = Store::open(db_path)?;
        let lock = CrawlLock::take(db_path)?;
        let info = store.crawl_info()?;
        if info.state == CrawlState::Finished {
            bail!("this crawl has already finished; start a new crawl instead");
        }
        let cfg = CrawlConfig::from_json(&info.config_json)
            .context("the crawl's stored configuration is invalid")?;
        let roots = store
            .start_urls()?
            .iter()
            .map(|s| Url::parse(s).with_context(|| format!("stored start URL {s}")))
            .collect::<Result<Vec<_>>>()?;
        if roots.is_empty() {
            bail!("the crawl has no start URL");
        }
        let found_via = if info.mode == "list" { "list" } else { "start" };
        let resume = store.load_resume()?;
        Ok(Crawler::assemble(
            db_path,
            store,
            info,
            cfg,
            roots,
            found_via,
            Some(resume),
            lock,
        ))
    }

    /// Also run the checks now and then while crawling, so findings show up early. What needs
    /// the whole site is only final once the crawl is done.
    pub fn with_live_checks(mut self) -> Crawler {
        self.live_checks = true;
        self
    }

    /// Passwords for the hosts in `request.basic_auth`, used instead of the environment
    /// variables. They are kept in memory only.
    pub fn with_passwords(mut self, per_host: impl IntoIterator<Item = (String, String)>) -> Self {
        for (host, password) in per_host {
            // One written in the start address is newer.
            self.passwords
                .entry(host.to_ascii_lowercase())
                .or_insert(password);
        }
        self
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble(
        db_path: &Path,
        store: Store,
        info: CrawlInfo,
        cfg: CrawlConfig,
        roots: Vec<Url>,
        found_via: &'static str,
        resume: Option<ResumeState>,
        lock: CrawlLock,
    ) -> Crawler {
        let (ctrl_tx, ctrl_rx) = watch::channel(Control::Run);
        let (progress_tx, progress_rx) = watch::channel(Progress::default());
        Crawler {
            db_path: db_path.to_path_buf(),
            store,
            info,
            cfg,
            roots,
            found_via,
            resume,
            ctrl_tx: Arc::new(ctrl_tx),
            ctrl_rx,
            progress_tx,
            progress_rx,
            live_checks: false,
            passwords: HashMap::new(),
            lock,
        }
    }

    pub fn handle(&self) -> CrawlHandle {
        CrawlHandle {
            ctrl: self.ctrl_tx.clone(),
            progress: self.progress_rx.clone(),
        }
    }

    pub fn uuid(&self) -> &str {
        &self.info.uuid
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn config(&self) -> &CrawlConfig {
        &self.cfg
    }

    /// Run until finished or stopped. Results are saved as they arrive.
    pub async fn run(self) -> Result<Summary> {
        let Crawler {
            db_path,
            store,
            info,
            cfg,
            roots,
            found_via,
            resume,
            ctrl_tx: _ctrl_keepalive,
            mut ctrl_rx,
            progress_tx,
            progress_rx: _,
            live_checks,
            passwords,
            lock: _held_until_the_end,
        } = self;

        // First, so that a computer without a browser says so before anything is requested.
        let browser = match cfg.javascript.run {
            true => Some(Renderer::start(&cfg.request.user_agent).await?),
            false => None,
        };
        let state_store = Store::open(&db_path)?;
        state_store.set_state(CrawlState::Running, None)?;

        let mut auth = Vec::new();
        for a in &cfg.request.basic_auth {
            let host = a.host.to_ascii_lowercase();
            let pass = match passwords.get(&host) {
                Some(p) => p.clone(),
                None if a.password_env.is_empty() => {
                    bail!("the password for {} has not been entered", a.host)
                }
                None => std::env::var(&a.password_env).map_err(|_| {
                    anyhow!(
                        "basic_auth for {}: environment variable {} is not set",
                        a.host,
                        a.password_env
                    )
                })?,
            };
            auth.push(Login {
                host,
                user: a.username.clone(),
                password: pass,
            });
        }
        let shared = Arc::new(Shared {
            client: fetch::build_client(&cfg)?,
            robots_client: fetch::build_robots_client(&cfg)?,
            robots: Mutex::new(HashMap::new()),
            throttle: Throttle::new(cfg.speed.max_requests_per_second, cfg.speed.auto_throttle),
            auth: Logins::new(auth, &roots),
            extract: cfg.extract_options()?,
            cfg: cfg.clone(),
            browser,
        });

        let mut sched = Scheduler::new(cfg.clone(), &roots)?;
        let mut writer = Writer::spawn(store);
        let mut ops = Vec::new();
        match resume {
            Some(r) => sched.load(r),
            None => {
                for root in &roots {
                    let url = sched.rules.normalise_input(root.clone());
                    sched.add_root(url, found_via, &mut ops);
                }
            }
        }
        writer.send(std::mem::take(&mut ops))?;
        // The sitemaps are read once, when the crawl first runs; a resumed crawl has them.
        let mut sitemaps_from = (info.mode == "spider" && state_store.sitemap_files()?.is_empty())
            .then(|| sched.rules.normalise_input(roots[0].clone()));
        // So are robots.txt and llms.txt for the AI checks, with the answers to AI crawlers.
        let mut ai_from = (info.mode == "spider" && state_store.site_files()?.is_empty())
            .then(|| sched.rules.normalise_input(roots[0].clone()));
        let mut ai_task: Option<tokio::task::JoinHandle<Vec<WriteOp>>> = None;

        let started = Instant::now();
        let mut recent: VecDeque<Instant> = VecDeque::new();
        let mut done_this_session = 0u64;
        let mut in_flight: JoinSet<Work> = JoinSet::new();
        let mut delayed: Vec<(Instant, Item)> = Vec::new();
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        let mut run_state = RunState::Running;
        let mut final_state = CrawlState::Finished;
        let mut stop_reason: Option<String> = None;
        let run_checks = || {
            let (db, checks) = (db_path.clone(), cfg.checks.clone());
            let agent = cfg.robots.user_agent_token.clone();
            tokio::task::spawn_blocking(move || spidercraft_rules::analyse(&db, &checks, &agent))
        };
        let mut live = LiveChecks::new(live_checks, sched.done_total);

        loop {
            let control = *ctrl_rx.borrow_and_update();
            match control {
                Control::Stop => {
                    final_state = CrawlState::Stopped;
                    stop_reason = Some("stopped by user".into());
                    break;
                }
                Control::Pause if run_state != RunState::Paused => {
                    run_state = RunState::Paused;
                    state_store.set_state(CrawlState::Paused, None)?;
                }
                Control::Run if run_state == RunState::Paused => {
                    run_state = RunState::Running;
                    state_store.set_state(CrawlState::Running, None)?;
                }
                _ => {}
            }

            let now = Instant::now();
            let mut i = 0;
            while i < delayed.len() {
                if delayed[i].0 <= now {
                    let (_, item) = delayed.swap_remove(i);
                    sched.queue.push_front(item);
                } else {
                    i += 1;
                }
            }

            if run_state == RunState::Running
                && let Some(start) = sitemaps_from.take()
            {
                for read in shared.read_sitemaps(&start).await {
                    sched.add_sitemap(read, &mut ops);
                }
                writer.send(std::mem::take(&mut ops))?;
            }
            // Read beside the crawl, so that a slow website doesn't hold it up.
            if run_state == RunState::Running
                && let Some(start) = ai_from.take()
            {
                let sh = shared.clone();
                ai_task = Some(tokio::spawn(async move { sh.read_for_ai(&start).await }));
            }
            if ai_task.as_ref().is_some_and(|t| t.is_finished())
                && let Some(task) = ai_task.take()
                && let Ok(read) = task.await
            {
                writer.send(read)?;
            }
            if run_state == RunState::Running {
                while in_flight.len() < cfg.speed.concurrency {
                    let Some(item) = sched.queue.pop_front() else {
                        break;
                    };
                    let sh = shared.clone();
                    in_flight.spawn(work(sh, item));
                }
            }

            if in_flight.is_empty()
                && sched.queue.is_empty()
                && delayed.is_empty()
                && ai_task.is_none()
            {
                break;
            }

            let next_delay = delayed.iter().map(|(t, _)| *t).min();
            tokio::select! {
                res = in_flight.join_next(), if !in_flight.is_empty() => {
                    let work = match res {
                        Some(Ok(w)) => w,
                        Some(Err(e)) => return Err(anyhow!("crawl worker failed: {e}")),
                        None => continue,
                    };
                    match work {
                        Work::Retry { mut item, after } => {
                            item.attempts += 1;
                            ops.push(WriteOp::Frontier {
                                url_id: item.id,
                                state: "queued".into(),
                                attempts: item.attempts,
                                redirect_hops: item.redirect_hops,
                            });
                            delayed.push((Instant::now() + after, item));
                        }
                        Work::Done { item, outcome } => {
                            sched.complete(item, *outcome, &mut ops);
                            done_this_session += 1;
                            recent.push_back(Instant::now());
                        }
                    }
                    writer.send(std::mem::take(&mut ops))?;
                }
                changed = ctrl_rx.changed() => {
                    if changed.is_err() {
                        // All handles dropped: keep running with the last instruction.
                    }
                }
                _ = tick.tick() => {}
                _ = async {
                    match next_delay {
                        Some(t) => tokio::time::sleep_until(t).await,
                        None => std::future::pending::<()>().await,
                    }
                } => {}
            }

            live.poll(sched.done_total, &run_checks);

            let now = Instant::now();
            while recent
                .front()
                .is_some_and(|t| now - *t > Duration::from_secs(5))
            {
                recent.pop_front();
            }
            let elapsed = (now - started).as_secs_f64();
            let window = elapsed.clamp(0.001, 5.0);
            let _ = progress_tx.send(Progress {
                state: run_state,
                crawled: sched.done_total,
                discovered: sched.seen.len() as u64,
                remaining: (sched.queue.len() + delayed.len() + in_flight.len()) as u64,
                in_flight: in_flight.len() as u64,
                avg_rate: done_this_session as f64 / elapsed.max(0.001),
                current_rate: recent.len() as f64 / window,
                throttled: shared.throttle.is_throttled(),
                elapsed_secs: elapsed,
                limit_reached: sched.limit_reached,
                checks_done: live.done,
            });
        }

        // Abandon in-flight work on stop; those URLs stay queued in the database. What was read
        // for AI services is read again when the crawl goes on.
        in_flight.abort_all();
        if let Some(b) = &shared.browser {
            b.stop().await;
        }
        if let Some(task) = ai_task.take() {
            task.abort();
        }
        writer.send(std::mem::take(&mut ops))?;
        let store = writer.close().await?;
        drop(store);
        if final_state == CrawlState::Finished && sched.limit_reached {
            stop_reason = Some("URL limit reached".into());
        }
        state_store.set_state(final_state, stop_reason.as_deref())?;
        let elapsed = started.elapsed();

        progress_tx.send_modify(|p| {
            p.state = RunState::Analysing;
            p.remaining = 0;
            p.in_flight = 0;
        });
        // A live run still going has older data and must not overwrite the final one.
        if let Some((_, running)) = live.running.take() {
            let _ = running.await;
        }
        let audit = run_checks()
            .await
            .map_err(|e| format!("the checks ended unexpectedly: {e}"))
            .and_then(|r| r.map_err(|e| format!("{e:#}")));
        let summary = Summary {
            audit,
            uuid: info.uuid,
            db_path,
            state: final_state,
            crawled: sched.done_total,
            discovered: sched.seen.len() as u64,
            limit_reached: sched.limit_reached,
            start_moved: sched.start_moved.filter(|_| info.mode != "list"),
            elapsed,
        };
        let _ = progress_tx.send(Progress {
            state: if final_state == CrawlState::Finished {
                RunState::Finished
            } else {
                RunState::Stopped
            },
            crawled: summary.crawled,
            discovered: summary.discovered,
            remaining: 0,
            in_flight: 0,
            avg_rate: done_this_session as f64 / elapsed.as_secs_f64().max(0.001),
            current_rate: 0.0,
            throttled: false,
            elapsed_secs: elapsed.as_secs_f64(),
            limit_reached: summary.limit_reached,
            checks_done: live.done + 1,
        });
        Ok(summary)
    }
}

type CheckTask = tokio::task::JoinHandle<Result<AuditSummary>>;

/// Runs the checks during a crawl, spaced so that they take only a small part of the time.
struct LiveChecks {
    enabled: bool,
    running: Option<(Instant, CheckTask)>,
    next: Instant,
    /// URLs done when the checks last started.
    seen: u64,
    /// Finished runs.
    done: u64,
}

impl LiveChecks {
    const PAUSE: Duration = Duration::from_secs(3);
    /// Wait this many times longer than the last run took.
    const SPACING: u32 = 12;

    fn new(enabled: bool, seen: u64) -> LiveChecks {
        LiveChecks {
            enabled,
            running: None,
            next: Instant::now() + LiveChecks::PAUSE,
            seen,
            done: 0,
        }
    }

    fn poll(&mut self, urls_done: u64, start: &impl Fn() -> CheckTask) {
        if !self.enabled {
            return;
        }
        let now = Instant::now();
        if let Some((started, _)) = self.running.take_if(|(_, task)| task.is_finished()) {
            // An error would come back in the final run, where it is reported.
            self.done += 1;
            self.next = now + ((now - started) * LiveChecks::SPACING).max(LiveChecks::PAUSE);
        }
        if self.running.is_none() && now >= self.next && urls_done > self.seen {
            self.seen = urls_done;
            self.running = Some((now, start()));
        }
    }
}

/// Scheduler state: everything that decides *what* gets crawled.
struct Scheduler {
    cfg: CrawlConfig,
    rules: UrlRules,
    scope: Scope,
    seen: HashMap<String, i64>,
    enqueued: HashSet<i64>,
    queue: VecDeque<Item>,
    next_id: i64,
    done_total: u64,
    limit_reached: bool,
    start_host: Option<String>,
    start_moved: Option<StartMoved>,
}

impl Scheduler {
    fn new(cfg: CrawlConfig, roots: &[Url]) -> Result<Scheduler> {
        Ok(Scheduler {
            rules: UrlRules::from_config(&cfg)?,
            scope: Scope::new(cfg.scope, roots),
            cfg,
            seen: HashMap::new(),
            enqueued: HashSet::new(),
            queue: VecDeque::new(),
            next_id: 1,
            done_total: 0,
            limit_reached: false,
            start_host: roots.first().map(host_label),
            start_moved: None,
        })
    }

    /// The start URL (or a redirect from it) redirects to `url`.
    fn start_redirect(&mut self, url: &Url) {
        self.scope.follow_start_redirect(url);
        self.start_moved =
            (self.start_host.as_ref() != Some(&host_label(url))).then(|| StartMoved {
                to: url.to_string(),
                followed: self.scope.is_crawlable(url),
            });
    }

    fn load(&mut self, r: ResumeState) {
        for url in r.start_redirects.iter().filter_map(|u| Url::parse(u).ok()) {
            self.start_redirect(&url);
        }
        for (id, url) in r.known {
            self.next_id = self.next_id.max(id + 1);
            self.seen.insert(url, id);
        }
        self.enqueued.extend(r.enqueued);
        self.done_total = r.done;
        for f in r.queued {
            let Ok(url) = Url::parse(&f.url) else {
                continue;
            };
            self.queue.push_back(Item {
                id: f.url_id,
                url,
                depth: f.depth,
                attempts: f.attempts,
                redirect_hops: f.redirect_hops,
                internal: f.is_internal,
                crawlable: f.crawlable,
                cookie: None,
            });
        }
    }

    /// Return the id for `url`, creating a `NewUrl` write if it is new.
    fn intern(
        &mut self,
        url: &Url,
        depth: u32,
        found_via: &str,
        from: Option<i64>,
        ops: &mut Vec<WriteOp>,
    ) -> i64 {
        if let Some(id) = self.seen.get(url.as_str()) {
            return *id;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.seen.insert(url.to_string(), id);
        ops.push(WriteOp::NewUrl {
            id,
            url: url.to_string(),
            is_internal: self.scope.is_internal(url),
            crawlable: self.scope.is_crawlable(url),
            depth,
            found_via: found_via.into(),
            found_from: from,
            enqueue: false,
        });
        id
    }

    fn add_root(&mut self, url: Url, found_via: &str, ops: &mut Vec<WriteOp>) {
        let id = self.intern(&url, 0, found_via, None, ops);
        if self.enqueued.insert(id) {
            ops.push(WriteOp::Enqueue {
                url_id: id,
                depth: 0,
                redirect_hops: 0,
            });
            self.queue.push_back(Item {
                id,
                internal: self.scope.is_internal(&url),
                crawlable: self.scope.is_crawlable(&url),
                url,
                depth: 0,
                attempts: 0,
                redirect_hops: 0,
                cookie: None,
            });
        }
    }

    /// Note a sitemap that was read: the file itself, when it answered, becomes one of the
    /// crawl's addresses, and what it lists is kept to compare with what links lead to.
    fn add_sitemap(&mut self, read: SitemapRead, ops: &mut Vec<WriteOp>) {
        let SitemapRead {
            url,
            answer,
            listed,
            note,
        } = read;
        let mut url_id = None;
        if let Some(f) = answer.as_ref().filter(|f| (200..300).contains(&f.status)) {
            let id = self.intern(&url, 0, "sitemap", None, ops);
            if self.enqueued.insert(id) {
                self.done_total += 1;
                // Through the queue's table, so that a resumed crawl counts it as done.
                ops.push(WriteOp::Enqueue {
                    url_id: id,
                    depth: 0,
                    redirect_hops: 0,
                });
                ops.push(WriteOp::Response(ResponseRow {
                    url_id: id,
                    outcome: "ok".into(),
                    status: Some(f.status),
                    reason: f.reason.clone(),
                    content_type: f.header("content-type").map(str::to_string),
                    size: Some(f.body.len() as u64),
                    transferred: f.transferred,
                    truncated: f.truncated,
                    response_ms: Some(f.elapsed_ms),
                    http_version: Some(f.http_version.clone()),
                    last_modified: f.header("last-modified").map(str::to_string),
                    content_hash: (!f.body.is_empty())
                        .then(|| blake3::hash(&f.body).to_hex().to_string()),
                    attempts: 1,
                    ..Default::default()
                }));
                ops.push(WriteOp::Headers {
                    url_id: id,
                    headers: f.headers.clone(),
                });
            }
            url_id = Some(id);
        }
        // Compared as links are: the same clean-up, and only what this crawl may reach.
        let mut seen = HashSet::new();
        let listed: Vec<String> = listed
            .iter()
            .filter_map(|l| url.join(l).ok())
            .filter_map(|u| self.rules.normalise_discovered(u))
            .filter(|u| self.scope.is_crawlable(u))
            .map(|u| u.to_string())
            .filter(|u| seen.insert(u.clone()))
            .collect();
        ops.push(WriteOp::Sitemap {
            file: SitemapFile {
                url: url.to_string(),
                url_id,
                status: answer.as_ref().map(|f| f.status),
                listed: listed.len() as u64,
                note,
            },
            listed,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn try_enqueue(
        &mut self,
        id: i64,
        url: &Url,
        depth: u32,
        redirect_hops: u32,
        cookie: Option<String>,
        ops: &mut Vec<WriteOp>,
    ) {
        if self.enqueued.contains(&id) {
            return;
        }
        let internal = self.scope.is_internal(url);
        let crawlable = self.scope.is_crawlable(url);
        let eligible = if crawlable {
            self.cfg.limits.max_depth.is_none_or(|m| depth <= m)
        } else if internal {
            true // inside the site but outside scope: status check only
        } else {
            self.cfg.check_external
        };
        if !eligible {
            return;
        }
        if let Some(max) = self.cfg.limits.max_urls
            && self.enqueued.len() as u64 >= max
        {
            self.limit_reached = true;
            return;
        }
        self.enqueued.insert(id);
        ops.push(WriteOp::Enqueue {
            url_id: id,
            depth,
            redirect_hops,
        });
        self.queue.push_back(Item {
            id,
            url: url.clone(),
            depth,
            attempts: 0,
            redirect_hops,
            internal,
            crawlable,
            cookie,
        });
    }

    fn switch_for(&self, kind: LinkKind) -> Switch {
        let d = &self.cfg.discovery;
        match kind {
            LinkKind::Hyperlink => Switch {
                store: true,
                crawl: true,
            },
            LinkKind::Image => d.images,
            LinkKind::Css => d.css,
            LinkKind::Script => d.scripts,
            LinkKind::Canonical => d.canonicals,
            LinkKind::Pagination => d.pagination,
            LinkKind::Hreflang => d.hreflang,
            LinkKind::MetaRefresh => d.meta_refresh,
            LinkKind::Iframe => d.iframes,
        }
    }

    fn complete(&mut self, item: Item, outcome: Outcome, ops: &mut Vec<WriteOp>) {
        let Outcome {
            mut response,
            headers,
            page,
            links,
            redirect,
            set_cookie,
        } = outcome;
        let redirect = redirect.and_then(|(target, kind)| {
            let url = self.rules.normalise_discovered(target)?;
            Some((url, kind))
        });
        // A redirect adds one to both numbers and a link only to the depth, so they are equal
        // only for the start URL and what it redirects to. Done before the page's links are
        // sorted into internal and external.
        if let Some((url, _)) = &redirect
            && item.depth == item.redirect_hops
        {
            self.start_redirect(url);
        }
        response.url_id = item.id;
        response.attempts = item.attempts + 1;
        ops.push(WriteOp::Response(response));
        if !headers.is_empty() {
            ops.push(WriteOp::Headers {
                url_id: item.id,
                headers,
            });
        }
        self.done_total += 1;
        let page_nofollow = page.as_ref().is_some_and(|p| p.nofollow_page);
        if let Some(p) = page {
            let f = &p.facts;
            let title = f.titles.first().map(|t| t.text.clone());
            let description = f.descriptions.first().map(|d| d.text.clone());
            ops.push(WriteOp::Page(PageRow {
                url_id: item.id,
                title_px: title
                    .as_deref()
                    .map(|t| parse::text_width_px(t, parse::TITLE_FONT_PX)),
                title,
                title_count: f.titles.len() as u32,
                description_px: description
                    .as_deref()
                    .map(|d| parse::text_width_px(d, parse::DESCRIPTION_FONT_PX)),
                description,
                h1: f.first_heading(1).map(str::to_string),
                h2: f.first_heading(2).map(str::to_string),
                h3: f.first_heading(3).map(str::to_string),
                h4: f.first_heading(4).map(str::to_string),
                word_count: f.word_count,
                facts_json: serde_json::to_string(f).expect("page facts serialise"),
                meta_robots: (!p.meta_robots.is_empty()).then(|| p.meta_robots.join(" | ")),
                x_robots: (!p.x_robots.is_empty()).then(|| p.x_robots.join(" | ")),
                canonical: p.canonical,
                nofollow_page: p.nofollow_page,
                charset: Some(p.charset),
                searched: p.searched,
            }));
            if !p.hits.is_empty() {
                ops.push(WriteOp::Found {
                    url_id: item.id,
                    hits: search::found(p.hits),
                });
            }
            if let Some(html) = p.source {
                ops.push(WriteOp::Source {
                    url_id: item.id,
                    html,
                });
            }
        }

        for link in links.into_iter().take(self.cfg.limits.max_links_per_page) {
            let switch = self.switch_for(link.kind);
            if !switch.store {
                continue;
            }
            let Some(raw_url) = link.url.clone() else {
                continue;
            };
            let Some(url) = self.rules.normalise_discovered(raw_url) else {
                continue;
            };
            if !self.rules.allowed(&url) {
                continue;
            }
            let internal = self.scope.is_internal(&url);
            let follow = if link.kind == LinkKind::Hyperlink {
                (!link.nofollow_rel && !page_nofollow)
                    || (internal && self.cfg.follow_internal_nofollow)
                    || (!internal && self.cfg.follow_external_nofollow)
            } else {
                true
            };
            let id = self.intern(&url, item.depth + 1, link.kind.as_str(), Some(item.id), ops);
            if switch.crawl && follow {
                self.try_enqueue(id, &url, item.depth + 1, 0, None, ops);
            }
            ops.push(WriteOp::Link(LinkRow {
                source_id: item.id,
                target_id: id,
                kind: link.kind.as_str().into(),
                anchor: link.anchor,
                alt: link.alt,
                rel: link.rel,
                target_attr: link.target,
                follow,
                raw_href: link.raw,
                position: Some(link.position.into()),
                label: link.label,
            }));
        }

        if let Some((url, kind)) = redirect {
            let id = self.intern(&url, item.depth + 1, "redirect", Some(item.id), ops);
            ops.push(WriteOp::Link(LinkRow {
                source_id: item.id,
                target_id: id,
                kind: kind.into(),
                follow: true,
                raw_href: url.to_string(),
                ..Default::default()
            }));
            let hops = item.redirect_hops + 1;
            if hops <= self.cfg.limits.max_redirects && self.rules.allowed(&url) {
                let cookie = match self.cfg.request.cookies {
                    CookieMode::Session => set_cookie,
                    _ => None,
                };
                self.try_enqueue(id, &url, item.depth + 1, hops, cookie, ops);
            }
        }
    }
}

fn host_label(url: &Url) -> String {
    match url.port() {
        Some(p) => format!("{}:{p}", url.host_str().unwrap_or("")),
        None => url.host_str().unwrap_or("").to_string(),
    }
}

fn path_and_query(url: &Url) -> String {
    match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_string(),
    }
}

fn backoff(attempts: u32) -> Duration {
    Duration::from_millis(500u64.saturating_mul(1 << attempts.min(6)))
}

impl Shared {
    async fn robots_for(&self, url: &Url) -> Arc<RobotsState> {
        let origin = url.origin().ascii_serialization();
        let cell = self
            .robots
            .lock()
            .expect("robots lock")
            .entry(origin)
            .or_default()
            .clone();
        cell.get_or_init(|| self.fetch_robots(url)).await.clone()
    }

    async fn fetch_robots(&self, url: &Url) -> Arc<RobotsState> {
        let mut r = url.clone();
        r.set_path("/robots.txt");
        r.set_query(None);
        r.set_fragment(None);
        let fetched = fetch::fetch(
            &self.robots_client,
            &r,
            MAX_ROBOTS_BYTES as u64,
            RequestExtras {
                cookie: None,
                basic_auth: None,
            },
        )
        .await;
        let state = match fetched {
            Ok(f) if (200..300).contains(&f.status) => {
                let text = String::from_utf8_lossy(&f.body);
                RobotsState::Ready(
                    Robots::parse(&text, &self.cfg.robots.user_agent_token),
                    sitemaps::named_in_robots(&text),
                )
            }
            Ok(f) if (400..500).contains(&f.status) => {
                RobotsState::Ready(Robots::AllowAll, Vec::new())
            }
            Ok(f) => RobotsState::Ready(
                Robots::DisallowAll {
                    reason: format!("robots.txt answered {}; treated as disallow all", f.status),
                },
                Vec::new(),
            ),
            Err(e) => RobotsState::Unreachable(e),
        };
        Arc::new(state)
    }

    /// Read the sitemaps robots.txt names, or `/sitemap.xml` when it names none, and the
    /// sitemaps an index lists. Only reads; what they list is not crawled.
    async fn read_sitemaps(&self, start: &Url) -> Vec<SitemapRead> {
        let mut queue: VecDeque<Url> = VecDeque::new();
        if self.cfg.robots.mode != RobotsMode::Ignore
            && let RobotsState::Ready(_, named) = &*self.robots_for(start).await
        {
            queue.extend(named.iter().filter_map(|n| start.join(n).ok()));
        }
        if queue.is_empty() {
            let mut guess = start.clone();
            guess.set_path("/sitemap.xml");
            guess.set_query(None);
            guess.set_fragment(None);
            queue.push_back(guess);
        }
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        while let Some(url) = queue.pop_front() {
            if out.len() >= sitemaps::MAX_FILES {
                break;
            }
            if !matches!(url.scheme(), "http" | "https") || !seen.insert(url.clone()) {
                continue;
            }
            self.throttle.wait_turn(&host_label(&url)).await;
            let fetched = fetch::fetch(
                &self.robots_client,
                &url,
                self.cfg.limits.max_page_bytes,
                RequestExtras {
                    cookie: None,
                    basic_auth: self.auth_for(&url),
                },
            )
            .await;
            let mut read = SitemapRead {
                url,
                answer: None,
                listed: Vec::new(),
                note: None,
            };
            match fetched {
                Err(e) => read.note = Some(format!("{}: {}", e.kind.as_str(), e.detail)),
                Ok(f) => {
                    if !(200..300).contains(&f.status) {
                        read.note = Some(format!("answered {}", f.status));
                    } else if f.body.starts_with(&[0x1f, 0x8b]) {
                        read.note = Some("compressed sitemaps are not read yet".into());
                    } else {
                        match sitemaps::read(&String::from_utf8_lossy(&f.body)) {
                            sitemaps::Sitemap::Urls(list) => read.listed = list,
                            sitemaps::Sitemap::Index(children) => {
                                queue.extend(children.iter().filter_map(|c| read.url.join(c).ok()))
                            }
                            sitemaps::Sitemap::Other => {
                                read.note = Some("not a sitemap".into());
                            }
                        }
                    }
                    read.answer = Some(f);
                }
            }
            out.push(read);
        }
        out
    }

    /// Read robots.txt (unless it is to be ignored) and llms.txt as they are, and, when that is
    /// turned on, ask for the start page as a web browser and as each AI crawler that robots.txt
    /// lets read it. Only reads; nothing is crawled.
    async fn read_for_ai(&self, start: &Url) -> Vec<WriteOp> {
        use spidercraft_rules::ai;
        let mut ops = Vec::new();
        let mut robots = None;
        for (kind, path) in [("robots", "/robots.txt"), ("llms", "/llms.txt")] {
            // "Ignore" promises that robots.txt isn't even read.
            if kind == "robots" && self.cfg.robots.mode == RobotsMode::Ignore {
                continue;
            }
            let mut url = start.clone();
            url.set_path(path);
            url.set_query(None);
            url.set_fragment(None);
            self.throttle.wait_turn(&host_label(&url)).await;
            let fetched = fetch::fetch(
                &self.robots_client,
                &url,
                MAX_ROBOTS_BYTES as u64,
                RequestExtras {
                    cookie: None,
                    basic_auth: self.auth_for(&url),
                },
            )
            .await;
            let file = match fetched {
                Ok(f) => {
                    let ok = (200..300).contains(&f.status);
                    SiteFile {
                        url: url.to_string(),
                        kind: kind.into(),
                        status: Some(f.status),
                        body: ok.then(|| String::from_utf8_lossy(&f.body).into_owned()),
                        content_type: f.header("content-type").map(str::to_string),
                        note: f.truncated.then(|| "only the start was read".into()),
                    }
                }
                Err(e) => SiteFile {
                    url: url.to_string(),
                    kind: kind.into(),
                    note: Some(format!("{}: {}", e.kind.as_str(), e.detail)),
                    ..Default::default()
                },
            };
            if kind == "robots" {
                robots = Some(ai::RobotsRules::of(&file));
            }
            ops.push(WriteOp::SiteFile(file));
        }
        if !self.cfg.robots.try_ai_crawlers {
            return ops;
        }
        let path = ai::path_and_query(start);
        let mut agents = vec![(ai::BROWSER, ai::BROWSER_AGENT)];
        agents.extend(ai::BOTS.iter().enumerate().filter_map(|(i, b)| {
            // A crawler robots.txt keeps out is not asked for as; its answer would say nothing.
            let allowed = robots
                .as_ref()
                .is_none_or(|r| !r.access(i, &path).blocked());
            Some((b.token, b.user_agent.filter(|_| allowed)?))
        }));
        for (name, agent) in agents {
            let Ok(client) = fetch::build_agent_client(&self.cfg, agent) else {
                continue;
            };
            self.throttle.wait_turn(&host_label(start)).await;
            let fetched = fetch::fetch(
                &client,
                start,
                self.cfg.limits.max_page_bytes,
                RequestExtras {
                    cookie: None,
                    basic_auth: self.auth_for(start),
                },
            )
            .await;
            let mut probe = BotProbe {
                bot: name.into(),
                url: start.to_string(),
                ..Default::default()
            };
            match fetched {
                Ok(f) => {
                    probe.status = Some(f.status);
                    probe.bytes = Some(f.body.len() as u64);
                    probe.challenge = ai::is_challenge(&f.body);
                }
                Err(e) => probe.note = Some(format!("{}: {}", e.kind.as_str(), e.detail)),
            }
            // When a browser gets nothing either, the crawlers' answers would say nothing.
            let failed = probe.status.is_none_or(|s| s >= 400);
            ops.push(WriteOp::BotProbe(probe));
            if name == ai::BROWSER && failed {
                break;
            }
        }
        ops
    }

    fn auth_for(&self, url: &Url) -> Option<(&str, &str)> {
        let l = self.auth.for_url(url)?;
        Some((l.user.as_str(), l.password.as_str()))
    }
}

fn no_response(kind: &str, detail: String) -> Outcome {
    Outcome {
        response: ResponseRow {
            outcome: kind.into(),
            outcome_detail: Some(detail),
            ..Default::default()
        },
        headers: Vec::new(),
        page: None,
        links: Vec::new(),
        redirect: None,
        set_cookie: None,
    }
}

/// Fetch and (if in scope) parse one URL.
async fn work(sh: Arc<Shared>, item: Item) -> Work {
    let mut robots_note = None;
    if sh.cfg.robots.mode != RobotsMode::Ignore {
        match &*sh.robots_for(&item.url).await {
            RobotsState::Unreachable(f) => {
                return Work::Done {
                    outcome: Box::new(no_response(
                        f.kind.as_str(),
                        format!("robots.txt: {}", f.detail),
                    )),
                    item,
                };
            }
            RobotsState::Ready(robots, _) => {
                if let Verdict::Blocked { line_no, line } = robots.check(&path_and_query(&item.url))
                {
                    let detail = if line_no > 0 {
                        format!("robots.txt line {line_no}: {line}")
                    } else {
                        line
                    };
                    if sh.cfg.robots.mode == RobotsMode::Respect {
                        return Work::Done {
                            outcome: Box::new(no_response("blocked_robots", detail)),
                            item,
                        };
                    }
                    robots_note = Some(format!("would be blocked by {detail}"));
                }
            }
        }
    }

    let host = host_label(&item.url);
    sh.throttle.wait_turn(&host).await;
    let fetched = fetch::fetch(
        &sh.client,
        &item.url,
        sh.cfg.limits.max_page_bytes,
        RequestExtras {
            cookie: item.cookie.as_deref(),
            basic_auth: sh.auth_for(&item.url),
        },
    )
    .await;

    let f = match fetched {
        Err(fail) => {
            if fail.kind.is_pushback() {
                sh.throttle.on_pushback(&host, None);
            }
            let retryable = fail.kind != FailKind::Dns;
            if retryable && item.attempts < sh.cfg.retries.connection {
                let after = backoff(item.attempts);
                return Work::Retry { item, after };
            }
            return Work::Done {
                outcome: Box::new(no_response(fail.kind.as_str(), fail.detail)),
                item,
            };
        }
        Ok(f) => f,
    };

    let cap = Duration::from_secs(sh.cfg.speed.max_retry_after_secs);
    if f.status == 429 || f.status == 503 {
        let retry_after = f
            .header("retry-after")
            .and_then(|v| parse_retry_after(v, cap));
        sh.throttle.on_pushback(&host, retry_after);
        if item.attempts < sh.cfg.retries.rate_limited {
            let after = retry_after.unwrap_or_else(|| backoff(item.attempts));
            return Work::Retry { item, after };
        }
    } else if f.status >= 500 {
        if item.attempts < sh.cfg.retries.server_error {
            let after = backoff(item.attempts);
            return Work::Retry { item, after };
        }
    } else {
        sh.throttle.on_success(&host);
    }

    let ran = run_javascript(&sh, &item, &f).await;
    let mut outcome = build_outcome(&sh, &item, f, ran);
    if let Some(note) = robots_note {
        outcome.response.outcome_detail = Some(match outcome.response.outcome_detail.take() {
            Some(d) => format!("{note}; {d}"),
            None => note,
        });
    }
    Work::Done {
        item,
        outcome: Box::new(outcome),
    }
}

fn x_robots_values(headers: &[(String, String)], token: &str) -> Vec<String> {
    headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("x-robots-tag"))
        .map(|(_, v)| parse::parse_x_robots(v))
        // A bot-specific header applies only if it names us.
        .filter(|(agent, _)| agent.as_ref().is_none_or(|a| a.eq_ignore_ascii_case(token)))
        .map(|(_, directives)| directives)
        .collect()
}

/// The answer is HTML. A picture or PDF wrongly labelled as HTML is not.
fn is_html_answer(f: &Fetched) -> bool {
    (200..300).contains(&f.status)
        && parse::is_html(f.header("content-type"))
        && parse::sniff_type(&f.body).is_none_or(|t| t == "text/html")
}

/// Open a page in the browser, if that is turned on and the page is worth it: every page that is
/// read, and pages that are only checked when they are empty until scripts fill them in.
async fn run_javascript(
    sh: &Arc<Shared>,
    item: &Item,
    f: &Fetched,
) -> Option<Result<Rendered, String>> {
    let browser = sh.browser.as_ref().filter(|_| is_html_answer(f))?;
    if !item.crawlable {
        if !sh.cfg.javascript.check_external || !has_scripts(&f.body) {
            return None;
        }
        let (text, _) = parse::decode_body(&f.body, f.header("content-type"));
        let sent = parse::parse_html(&text, &item.url, &sh.extract);
        if sent.too_deep || sent.facts.word_count >= EMPTY_PAGE_WORDS {
            return None;
        }
    }
    let job = Job {
        url: &item.url,
        status: f.status,
        headers: &f.headers,
        body: &f.body,
        follow: !item.crawlable,
        wait: Duration::from_secs(sh.cfg.javascript.wait_secs),
        max_bytes: sh.cfg.limits.max_page_bytes,
    };
    let gate = gate(sh.clone(), host_label(&item.url));
    Some(
        browser
            .render(&job, &gate)
            .await
            .map_err(|e| format!("{e:#}")),
    )
}

/// Pages on other websites with fewer words than this, and scripts, are opened in the browser.
const EMPTY_PAGE_WORDS: u32 = 50;

fn has_scripts(body: &[u8]) -> bool {
    body.windows(7).any(|w| w.eq_ignore_ascii_case(b"<script"))
}

/// What a page may load: what robots.txt allows, at the speed the host is crawled.
fn gate(sh: Arc<Shared>, page_host: String) -> Gate {
    Arc::new(move |url: Url| {
        let (sh, page_host) = (sh.clone(), page_host.clone());
        Box::pin(async move {
            if sh.cfg.robots.mode == RobotsMode::Respect {
                let allowed = match &*sh.robots_for(&url).await {
                    RobotsState::Unreachable(_) => false,
                    RobotsState::Ready(robots, _) => {
                        !matches!(robots.check(&path_and_query(&url)), Verdict::Blocked { .. })
                    }
                };
                if !allowed {
                    return Answer::Block;
                }
            }
            let host = host_label(&url);
            sh.throttle.wait_turn(&host).await;
            let mut extra = Vec::new();
            // The website's own headers and login are for the website only.
            if host == page_host {
                extra.extend(
                    sh.cfg
                        .request
                        .headers
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone())),
                );
                // Fetched here instead, so that the browser never gets the password.
                if let Some((user, password)) = sh.auth_for(&url) {
                    return Answer::Login {
                        client: sh.client.clone(),
                        user: user.into(),
                        password: password.into(),
                    };
                }
            }
            Answer::Allow(extra)
        })
    })
}

/// What shows that a page that answered OK is a "not found" page, if anything does: the address
/// it ends at, its title or H1, or the text of a short page.
fn not_found(sh: &Shared, url: &Url, page: &PageFacts) -> Option<String> {
    const PLACES: [&str; 12] = [
        "404",
        "error404",
        "error-404",
        "404-error",
        "404-not-found",
        "not-found",
        "not_found",
        "notfound",
        "page-not-found",
        "pagenotfound",
        "sidan-finns-inte",
        "sidan-hittades-inte",
    ];
    let title = page.titles.first().map(|t| t.text.as_str());
    let named = |t: Option<&str>| t.filter(|t| !t.is_empty()).map(|t| format!("“{t}”"));
    let last = url
        .path_segments()
        .and_then(|mut s| s.rfind(|s| !s.is_empty()))
        .unwrap_or("")
        .to_ascii_lowercase();
    let last = last.split('.').next().unwrap_or("");
    if PLACES.contains(&last) {
        return Some(match named(title) {
            Some(t) => format!("{url} {t}"),
            None => url.to_string(),
        });
    }
    let plain = parse::fold;
    let says = |text: &str| {
        let text = plain(text);
        // "404 – …", but not "4040" or "Peugeot 404".
        let number = text
            .strip_prefix("404")
            .is_some_and(|r| !r.trim_start().starts_with(char::is_alphanumeric));
        number
            || sh
                .cfg
                .checks
                .soft_404_phrases
                .iter()
                .any(|p| text.contains(&plain(p)))
    };
    let short = page.word_count <= sh.cfg.checks.thresholds.soft_404_max_words;
    [
        title,
        page.first_heading(1),
        page.short_text.as_deref().filter(|_| short),
    ]
    .into_iter()
    .flatten()
    .find(|t| says(t))
    .map(|t| {
        let t: String = t.chars().take(120).collect();
        format!("{url} “{t}”")
    })
}

fn build_outcome(
    sh: &Shared,
    item: &Item,
    f: Fetched,
    ran: Option<Result<Rendered, String>>,
) -> Outcome {
    let content_type = f.header("content-type").map(str::to_string);
    let mut redirect = None;
    if (300..400).contains(&f.status)
        && let Some(loc) = f.header("location")
        && let Ok(u) = item.url.join(loc.trim())
    {
        redirect = Some((u, "redirect"));
    }
    if redirect.is_none()
        && let Some(target) = f.header("refresh").and_then(parse::parse_refresh)
        && let Ok(u) = item.url.join(&target)
        && u != item.url
    {
        redirect = Some((u, "http_refresh"));
    }
    let set_cookie = {
        let cookies: Vec<String> = f
            .headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case("set-cookie"))
            .filter_map(|(_, v)| v.split(';').next().map(|c| c.trim().to_string()))
            .filter(|c| c.contains('='))
            .collect();
        (!cookies.is_empty()).then(|| cookies.join("; "))
    };

    let mut page = None;
    let mut links = Vec::new();
    let mut note = None;
    let sniffed = parse::sniff_type(&f.body);
    let is_html = is_html_answer(&f);
    let mut content_hash = (!f.body.is_empty()).then(|| blake3::hash(&f.body).to_hex().to_string());
    let mut gone = None;
    if is_html && !item.crawlable && redirect.is_none() {
        let read = |html: &str, url: &Url| {
            let page = parse::parse_html(html, url, &sh.extract);
            not_found(sh, url, &page.facts)
        };
        gone = match &ran {
            Some(Ok(page)) => {
                let end = Url::parse(&page.url).unwrap_or_else(|_| item.url.clone());
                match page.status {
                    Some(s) if s >= 400 => Some(format!("{end} ({s})")),
                    _ => read(&page.html, &end),
                }
            }
            _ => {
                let (text, _) = parse::decode_body(&f.body, content_type.as_deref());
                read(&text, &item.url)
            }
        };
        if let Some(Err(why)) = &ran {
            note = Some(format!("JavaScript: {why}"));
        }
    }
    let mut source = None;
    let mut goes_to = None;
    let parsed = (is_html && item.crawlable).then(|| {
        let (mut text, charset) = parse::decode_body(&f.body, content_type.as_deref());
        let mut parsed = parse::parse_html(&text, &item.url, &sh.extract);
        match ran {
            None => {}
            Some(Err(why)) => {
                note = Some(format!("JavaScript: {why}"));
                parsed.facts.rendered = Some(RenderFacts::failed(why));
            }
            Some(Ok(page)) => {
                let mut done = parse::parse_html(&page.html, &item.url, &sh.extract);
                if !parsed.too_deep && !done.too_deep {
                    let facts = RenderFacts::compare(&item.url, &parsed, &done);
                    done.facts.rendered = Some(facts);
                    // A browser mends the structure of the HTML, and what AI crawlers get is what
                    // the server sent: both are judged from that.
                    done.facts.structure = parsed.facts.structure.clone();
                    done.facts.app_shell = parsed.facts.app_shell.clone();
                    parsed = done;
                    // Pages of an app are all sent as the same HTML; what differs is the result.
                    content_hash = Some(blake3::hash(page.html.as_bytes()).to_hex().to_string());
                    text = page.html;
                }
                goes_to = page.goes_to;
            }
        }
        if sh.cfg.content.save_source {
            text.truncate(text.floor_char_boundary(MAX_SOURCE_BYTES));
            source = Some(text);
        }
        (parsed, charset.to_string())
    });
    if redirect.is_none()
        && let Some(to) = goes_to
        && parsed
            .as_ref()
            .is_none_or(|(p, _)| p.links.iter().all(|l| l.kind != LinkKind::MetaRefresh))
    {
        redirect = Some((to, "js_redirect"));
    }
    if parsed.as_ref().is_some_and(|(p, _)| p.too_deep) {
        note = Some(format!(
            "not analysed: elements are nested more than {} levels deep",
            parse::MAX_NESTING
        ));
    }
    if let Some((mut parsed, charset)) = parsed.filter(|(p, _)| !p.too_deep) {
        let x_robots = x_robots_values(&f.headers, &sh.cfg.robots.user_agent_token);
        let nofollow_page = parsed.meta_nofollow()
            || x_robots
                .iter()
                .any(|v| parse::directives_contain_nofollow(v));
        let mut canonical = parsed.canonicals.first().cloned();
        for (name, value) in &f.headers {
            if name.eq_ignore_ascii_case("link") {
                for (target, rel) in parse::parse_link_header(value) {
                    let kind = match rel.as_str() {
                        "canonical" => LinkKind::Canonical,
                        "next" | "prev" | "previous" => LinkKind::Pagination,
                        _ => continue,
                    };
                    if kind == LinkKind::Canonical {
                        canonical.get_or_insert_with(|| target.clone());
                        parsed.facts.canonicals.push(parse::CanonicalFact {
                            url: item.url.join(&target).ok().map(|u| u.to_string()),
                            raw: target.clone(),
                            in_head: false,
                            http: true,
                        });
                    }
                    links.push(FoundLink {
                        kind,
                        url: item.url.join(&target).ok(),
                        raw: target,
                        anchor: None,
                        alt: None,
                        label: None,
                        rel: Some(rel),
                        target: None,
                        nofollow_rel: false,
                        position: "http",
                    });
                }
            }
        }
        if redirect.is_none()
            && let Some(r) = parsed
                .links
                .iter()
                .find(|l| l.kind == LinkKind::MetaRefresh)
                .and_then(|l| l.url.clone())
            && r != item.url
        {
            redirect = Some((r, "meta_refresh"));
        }
        links.extend(parsed.links);
        page = Some(PageInfo {
            facts: parsed.facts,
            meta_robots: parsed.meta_robots,
            x_robots,
            canonical,
            nofollow_page,
            charset,
            source,
            hits: parsed.hits,
            searched: !f.truncated,
        });
    }
    // The meta refresh target is recorded as a redirect, not as an ordinary link too.
    if redirect.as_ref().is_some_and(|(_, k)| *k == "meta_refresh") {
        links.retain(|l| l.kind != LinkKind::MetaRefresh);
    }

    let response = ResponseRow {
        url_id: item.id,
        outcome: "ok".into(),
        outcome_detail: note,
        sniffed_type: sniffed.map(str::to_string),
        status: Some(f.status),
        reason: f.reason.clone(),
        content_type,
        size: Some(f.body.len() as u64),
        transferred: f.transferred,
        truncated: f.truncated,
        response_ms: Some(f.elapsed_ms),
        http_version: Some(f.http_version.clone()),
        last_modified: f.header("last-modified").map(str::to_string),
        redirect_to: redirect.as_ref().map(|(u, _)| u.to_string()),
        redirect_kind: redirect.as_ref().map(|(_, k)| (*k).to_string()),
        content_hash,
        attempts: item.attempts + 1,
        not_found: gone,
    };
    Outcome {
        response,
        headers: f.headers,
        page,
        links,
        redirect,
        set_cookie,
    }
}

enum WMsg {
    Ops(Vec<WriteOp>),
    Flush(std::sync::mpsc::Sender<Result<(), String>>),
}

/// Dedicated database writer thread with batched transactions.
struct Writer {
    tx: Option<std::sync::mpsc::Sender<WMsg>>,
    join: Option<std::thread::JoinHandle<Result<Store>>>,
}

impl Writer {
    const BATCH: usize = 2_000;
    const MAX_WAIT: Duration = Duration::from_millis(250);

    fn spawn(mut store: Store) -> Writer {
        let (tx, rx) = std::sync::mpsc::channel::<WMsg>();
        let join = std::thread::Builder::new()
            .name("spidercraft-writer".into())
            .spawn(move || -> Result<Store> {
                let mut pending: Vec<WriteOp> = Vec::new();
                // Counted from the first unsaved result, so that a steady stream is saved too.
                let mut save_at = std::time::Instant::now();
                let mut error: Option<String> = None;
                let mut flush = |pending: &mut Vec<WriteOp>, error: &mut Option<String>| {
                    if error.is_none()
                        && !pending.is_empty()
                        && let Err(e) = store.apply(pending)
                    {
                        *error = Some(format!("{e:#}"));
                    }
                    pending.clear();
                };
                loop {
                    let msg = if pending.is_empty() {
                        rx.recv().ok()
                    } else {
                        match rx.recv_timeout(
                            save_at.saturating_duration_since(std::time::Instant::now()),
                        ) {
                            Ok(m) => Some(m),
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                                flush(&mut pending, &mut error);
                                continue;
                            }
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => None,
                        }
                    };
                    match msg {
                        Some(WMsg::Ops(ops)) => {
                            if pending.is_empty() {
                                save_at = std::time::Instant::now() + Writer::MAX_WAIT;
                            }
                            pending.extend(ops);
                            if pending.len() >= Writer::BATCH
                                || std::time::Instant::now() >= save_at
                            {
                                flush(&mut pending, &mut error);
                            }
                        }
                        Some(WMsg::Flush(ack)) => {
                            flush(&mut pending, &mut error);
                            let _ = ack.send(match &error {
                                Some(e) => Err(e.clone()),
                                None => Ok(()),
                            });
                        }
                        None => {
                            flush(&mut pending, &mut error);
                            break;
                        }
                    }
                }
                drop(flush);
                match error {
                    Some(e) => Err(anyhow!("saving crawl data failed: {e}")),
                    None => Ok(store),
                }
            })
            .expect("spawn writer thread");
        Writer {
            tx: Some(tx),
            join: Some(join),
        }
    }

    fn send(&mut self, ops: Vec<WriteOp>) -> Result<()> {
        if ops.is_empty() {
            return Ok(());
        }
        self.tx
            .as_ref()
            .ok_or_else(|| anyhow!("writer closed"))?
            .send(WMsg::Ops(ops))
            .map_err(|_| anyhow!("the database writer stopped unexpectedly"))
    }

    /// Flush everything, stop the thread and return the store.
    async fn close(&mut self) -> Result<Store> {
        if let Some(tx) = self.tx.take() {
            let (ack_tx, ack_rx) = std::sync::mpsc::channel();
            let _ = tx.send(WMsg::Flush(ack_tx));
            drop(tx);
            let ack = tokio::task::spawn_blocking(move || ack_rx.recv()).await?;
            if let Ok(Err(e)) = ack {
                bail!("saving crawl data failed: {e}");
            }
        }
        let join = self
            .join
            .take()
            .ok_or_else(|| anyhow!("writer already closed"))?;
        tokio::task::spawn_blocking(move || join.join())
            .await?
            .map_err(|_| anyhow!("database writer panicked"))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    fn link(url: &str) -> FoundLink {
        FoundLink {
            kind: LinkKind::Hyperlink,
            raw: url.into(),
            url: Some(u(url)),
            anchor: Some("x".into()),
            alt: None,
            label: None,
            rel: None,
            target: None,
            nofollow_rel: false,
            position: "content",
        }
    }

    /// Complete the next queued URL.
    fn answer(
        s: &mut Scheduler,
        ops: &mut Vec<WriteOp>,
        redirect: Option<&str>,
        links: Vec<FoundLink>,
    ) {
        let item = s.queue.pop_front().expect("a queued URL");
        let mut outcome = no_response("ok", String::new());
        outcome.redirect = redirect.map(|r| (u(r), "redirect"));
        outcome.links = links;
        s.complete(item, outcome, ops);
    }

    fn started(start: &str) -> (Scheduler, Vec<WriteOp>) {
        let cfg = CrawlConfig {
            check_external: false,
            ..Default::default()
        };
        let mut s = Scheduler::new(cfg, &[u(start)]).unwrap();
        let mut ops = Vec::new();
        s.add_root(u(start), "start", &mut ops);
        (s, ops)
    }

    #[test]
    fn a_steady_stream_of_results_is_saved_as_it_comes() {
        let path =
            std::env::temp_dir().join(format!("spidercraft-writer-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let info = CrawlInfo {
            uuid: "w".into(),
            mode: "spider".into(),
            start: "http://a.test/".into(),
            started_at: now_rfc3339(),
            finished_at: None,
            state: CrawlState::Running,
            stop_reason: None,
            config_json: "{}".into(),
            app_version: "0".into(),
        };
        let mut writer = Writer::spawn(Store::create(&path, &info).unwrap());
        let reader = Store::open(&path).unwrap();
        // Closer together than the longest wait, as in any quick crawl.
        for id in 1..=100 {
            let op = WriteOp::NewUrl {
                id,
                url: format!("http://a.test/{id}"),
                is_internal: true,
                crawlable: true,
                depth: 0,
                found_via: "start".into(),
                found_from: None,
                enqueue: true,
            };
            writer
                .tx
                .as_ref()
                .unwrap()
                .send(WMsg::Ops(vec![op]))
                .unwrap();
            std::thread::sleep(Duration::from_millis(15));
        }
        // A crash now would lose the last moments only.
        let saved = reader.counts().unwrap().known;
        assert!(saved >= 40, "{saved} of 100 saved");
        drop(writer.tx.take());
        writer.join.take().unwrap().join().unwrap().unwrap();
        assert_eq!(reader.counts().unwrap().known, 100);
        drop(reader);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_start_url_redirecting_to_the_same_site_is_followed() {
        let (mut s, mut ops) = started("http://www.site.test/");
        answer(&mut s, &mut ops, Some("https://www.site.test/"), vec![]);
        assert_eq!(s.start_moved, None, "http to https is the same host");
        answer(&mut s, &mut ops, Some("https://site.test/"), vec![]);
        let moved = StartMoved {
            to: "https://site.test/".into(),
            followed: true,
        };
        assert_eq!(s.start_moved, Some(moved.clone()));

        // Stopped here and resumed from the database, the crawl goes on in the same way.
        let path = std::env::temp_dir().join(format!(
            "spidercraft-start-moved-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let info = CrawlInfo {
            uuid: "t".into(),
            mode: "spider".into(),
            start: "http://www.site.test/".into(),
            started_at: now_rfc3339(),
            finished_at: None,
            state: CrawlState::Stopped,
            stop_reason: None,
            config_json: "{}".into(),
            app_version: "0".into(),
        };
        let mut store = Store::create(&path, &info).unwrap();
        store.apply(&ops).unwrap();
        let mut resumed = started("http://www.site.test/").0;
        resumed.queue.clear();
        resumed.load(store.load_resume().unwrap());
        drop(store);
        let _ = std::fs::remove_file(&path);
        assert_eq!(resumed.start_moved, Some(moved));

        for mut s in [s, resumed] {
            let links = vec![link("https://site.test/a"), link("https://shop.site.test/")];
            answer(&mut s, &mut Vec::new(), None, links);
            let queued: Vec<_> = s
                .queue
                .iter()
                .map(|i| (i.url.as_str(), i.crawlable))
                .collect();
            assert_eq!(queued, [("https://site.test/a", true)]);
        }
    }

    #[test]
    fn other_redirects_do_not_widen_the_crawl() {
        // The start URL leads to another site: not crawled, but the summary can say why.
        let (mut s, mut ops) = started("https://site.test/");
        answer(&mut s, &mut ops, Some("https://other.test/"), vec![]);
        assert!(s.queue.is_empty());
        assert!(!s.start_moved.unwrap().followed);

        // A page further in redirects to a subdomain.
        let (mut s, mut ops) = started("https://site.test/");
        answer(&mut s, &mut ops, None, vec![link("https://site.test/shop")]);
        answer(&mut s, &mut ops, Some("https://shop.site.test/"), vec![]);
        assert!(s.queue.is_empty());
        assert_eq!(s.start_moved, None);
    }
}
