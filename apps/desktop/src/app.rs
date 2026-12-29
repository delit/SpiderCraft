//! The window's state and what happens in it. The other modules draw one part each and ask for
//! changes by pushing an [`Action`]; everything slow happens in the background and comes back
//! as an [`Event`].

use crate::i18n::{self, fill, number, tr};
use crate::prefs::{FileType, Prefs, Theme};
use crate::reader::{self, CrawlEntry, Detail, Reader, Reply, Request, Snapshot};
use crate::segments::{self, Matcher, Segment};
use crate::settings::{Editor, Section};
use crate::table::Table;
use crate::views::View;
use crate::{
    bar, crawls, dashboard, detail, export, findings, sidebar, sitemap, table, theme, visual,
};
use anyhow::{Context as _, Result};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, Ui};
use spidercraft_core::config::BasicAuth;
use spidercraft_core::{
    CrawlConfig, CrawlHandle, CrawlInput, Crawler, Progress, RunState, Summary, files, login,
    rules, search,
};
use spidercraft_store::{CrawlState, Filter, Side, SiteMap, Store};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use url::Url;

/// Where the app keeps its files.
pub struct Paths {
    pub crawls: PathBuf,
    pub prefs: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Site,
    List,
}

/// Something the user asked for.
pub enum Action {
    Start,
    Pause,
    Resume,
    Stop,
    /// Take up a stored crawl where it ended.
    Continue(PathBuf),
    Open(PathBuf),
    /// Open the crawl that is running.
    ShowRunning,
    Delete(Vec<PathBuf>),
    Show(View, Filter),
    /// Select an address wherever it is listed.
    GoTo(String),
    /// Copy these rows of the view.
    CopyRows(Vec<i64>),
    Browse(String),
    /// Ask where to save a picture and save it there.
    DownloadPicture(String),
    RunChecks,
    /// Look for the words in the settings in the saved pages of the crawl on screen.
    SearchAgain,
    OpenSettings(Section),
    OpenCrawls,
    Export(export::Report),
    Reveal(PathBuf),
    /// Open a table that was exported in its usual program.
    OpenFile(PathBuf),
    PickAddressFile,
    PickSettingsFile,
    /// Choose where AI assistants may save files.
    PickAssistantFolder,
    SaveSettingsFile(Box<CrawlConfig>),
    Quit,
}

/// Something that finished in the background.
pub enum Event {
    Started(Result<(CrawlHandle, PathBuf), String>),
    Ended(Result<Box<Summary>, String>),
    Checked(PathBuf, Result<(), String>),
    Searched(PathBuf, Result<u64, String>),
    Crawls(Result<Vec<CrawlEntry>, String>),
    /// How many crawls could not be deleted, and why the first one could not.
    Deleted(Result<(), (usize, String)>),
    /// A file dialog was closed without a choice.
    Cancelled,
    Exported(Result<export::Saved, String>),
    AddressFile(Result<String, String>),
    SettingsFile(Result<Box<CrawlConfig>, String>),
    SettingsSaved(Result<PathBuf, String>),
    AssistantFolder(PathBuf),
    Changes(Result<crate::changes::Found, String>),
    /// The figures of the crawl before the open one, for the summary.
    Trend(std::path::PathBuf, Option<Box<crate::insights::Before>>),
    /// A picture to show while the pointer is over its address.
    Picture(crate::picture::Loaded),
    PictureSaved(Result<PathBuf, String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Good,
    Problem,
}

/// A message above the results.
pub struct Notice {
    pub tone: Tone,
    pub text: String,
    pub buttons: Vec<(String, NoticeAction)>,
    /// Goes away by itself at this time.
    pub until: Option<Instant>,
}

#[derive(Clone)]
pub enum NoticeAction {
    Reveal(PathBuf),
    OpenFile(PathBuf),
    RunChecks,
    SearchAgain,
    Login,
}

pub struct Running {
    pub handle: CrawlHandle,
    pub path: PathBuf,
    /// Stop has been asked for.
    pub stopping: bool,
}

/// The crawl on screen.
pub struct OpenCrawl {
    pub path: PathBuf,
    pub snapshot: Snapshot,
    pub counts: [BTreeMap<String, u64>; 3],
    pub detail: Option<Box<Detail>>,
    pub source: detail::SourceText,
    refresh: Refresh,
    /// The website's own addresses and links, read when a picture or the sitemap needs them.
    pub site_map: Option<Arc<SiteMap>>,
    /// What the addresses were when they were last asked for, and when.
    map_of: Option<String>,
    map_at: Option<Instant>,
    /// The checks were run again because some were missing.
    rechecked: bool,
}

impl OpenCrawl {
    /// The site's name, for titles and file names.
    pub fn domain(&self) -> String {
        domain(&self.snapshot.info.start)
    }
    pub fn config(&self) -> Option<CrawlConfig> {
        CrawlConfig::from_json(&self.snapshot.info.config_json).ok()
    }
}

pub fn domain(address: &str) -> String {
    match Url::parse(address) {
        Ok(u) => match (u.host_str(), u.port()) {
            (Some(h), Some(p)) => format!("{h}:{p}"),
            (Some(h), None) => h.trim_start_matches("www.").to_string(),
            _ => address.to_string(),
        },
        Err(_) => address.to_string(),
    }
}

/// When results on screen were last read, to pace reading while a crawl adds more.
struct Refresh {
    at: Instant,
    took: Duration,
    waiting: bool,
    crawled: u64,
    checks: u64,
}

impl Refresh {
    fn new() -> Refresh {
        Refresh {
            at: Instant::now(),
            took: Duration::ZERO,
            waiting: false,
            crawled: 0,
            checks: 0,
        }
    }
    fn due(&self, p: &Progress) -> bool {
        let wait = (self.took * 5).max(Duration::from_millis(500));
        !self.waiting
            && self.at.elapsed() >= wait
            && (p.crawled != self.crawled || p.checks_done != self.checks)
    }
}

/// Runs work outside the interface thread.
pub struct Jobs {
    runtime: tokio::runtime::Runtime,
    tx: Sender<Event>,
    ctx: egui::Context,
}

impl Jobs {
    fn report(&self) -> impl Fn(Event) + Send + 'static {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        move |e| {
            let _ = tx.send(e);
            ctx.request_repaint();
        }
    }

    pub fn run(&self, work: impl FnOnce() -> Event + Send + 'static) {
        let report = self.report();
        self.runtime.spawn_blocking(move || report(work()));
    }

    /// Work that waits for the network.
    pub fn fetch(&self, work: impl Future<Output = Event> + Send + 'static) {
        let report = self.report();
        self.runtime.spawn(async move { report(work.await) });
    }

    /// Wait for a file dialog, and then work with the chosen file. Nothing happens if the dialog
    /// is cancelled.
    pub fn with_file(
        &self,
        dialog: impl Future<Output = Option<rfd::FileHandle>> + Send + 'static,
        work: impl FnOnce(PathBuf) -> Event + Send + 'static,
    ) {
        let report = self.report();
        self.runtime.spawn(async move {
            match dialog.await {
                Some(file) => {
                    let path = file.path().to_path_buf();
                    let _ = tokio::task::spawn_blocking(move || report(work(path))).await;
                }
                None => report(Event::Cancelled),
            }
        });
    }

    fn crawl(&self, make: impl FnOnce() -> Result<Crawler> + Send + 'static) {
        let report = self.report();
        self.runtime.spawn(async move {
            let made = tokio::task::spawn_blocking(make).await;
            let crawler = match made {
                Ok(Ok(c)) => c,
                Ok(Err(e)) => return report(Event::Started(Err(format!("{e:#}")))),
                Err(e) => return report(Event::Started(Err(e.to_string()))),
            };
            report(Event::Started(Ok((
                crawler.handle(),
                crawler.db_path().to_path_buf(),
            ))));
            let ended = match tokio::spawn(crawler.run()).await {
                Ok(Ok(summary)) => Ok(Box::new(summary)),
                Ok(Err(e)) => Err(format!("{e:#}")),
                Err(e) => Err(e.to_string()),
            };
            report(Event::Ended(ended));
        });
    }
}

pub struct App {
    pub ctx: egui::Context,
    pub paths: Paths,
    pub prefs: Prefs,
    saved: Prefs,
    save_at: Option<Instant>,
    look: Option<(Theme, Option<u16>, u32)>,
    pub jobs: Jobs,
    events: Receiver<Event>,
    pub reader: Reader,
    pub actions: Vec<Action>,
    pub notices: Vec<Notice>,

    pub mode: Mode,
    /// The segments in use, and the settings they were made from.
    pub segments: Arc<Matcher>,
    segments_from: Option<Vec<Segment>>,
    pub address: String,
    pub focus_address: bool,
    /// The list of addresses as typed, and whether its window is open.
    pub addresses: String,
    pub addresses_open: bool,
    /// Passwords for this session, per host. Never saved.
    pub passwords: BTreeMap<String, String>,

    /// Between Start and the first answer from the engine.
    pub starting: bool,
    pub running: Option<Running>,
    pub checking: bool,
    /// The checks run by themselves, on a crawl checked before some checks existed: no notice
    /// tells of it unless it fails.
    quiet_checks: bool,
    pub searching: bool,
    pub exporting: bool,
    opening: Option<PathBuf>,
    pub open: Option<OpenCrawl>,
    pub table: Table,
    pub side: findings::State,
    pub detail_state: detail::State,
    pub visual: visual::State,
    pub sitemap: sitemap::State,
    pub changes: crate::changes::State,
    pub trend: crate::insights::Trend,

    pub settings: Option<Editor>,
    pub crawls: crawls::State,
    ask_before_closing: bool,
    close_when_stopped: bool,
    closing: bool,
}

/// The first host that is sent a password that could be read on the way, if any is.
fn sends_open_login(cfg: &CrawlConfig, input: &CrawlInput) -> Option<String> {
    let roots = match input {
        CrawlInput::Spider(url) => std::slice::from_ref(url),
        CrawlInput::List(urls) => urls,
    };
    let known = cfg.request.basic_auth.iter().map(|a| login::Login {
        host: a.host.to_ascii_lowercase(),
        user: String::new(),
        password: String::new(),
    });
    let logins = login::Logins::new(known.collect(), roots);
    let open = roots.iter().filter(|u| login::is_open(u));
    open.filter_map(|u| logins.for_url(u))
        .map(|l| l.host.clone())
        .next()
}

/// The address to start from. Without http:// or https://, https is assumed.
pub fn start_url(text: &str) -> Option<Url> {
    let text = text.trim();
    let url = if text.contains("://") {
        Url::parse(text).ok()?
    } else {
        let local = ["localhost", "127.0.0.1"]
            .iter()
            .any(|h| text.strip_prefix(h).is_some_and(|r| !r.starts_with('.')));
        let scheme = if local { "http" } else { "https" };
        Url::parse(&format!("{scheme}://{text}")).ok()?
    };
    let host = url.host_str()?;
    let real = host.contains('.') || host.contains(':') || host == "localhost";
    (matches!(url.scheme(), "http" | "https") && real && !text.contains(' ')).then_some(url)
}

impl App {
    pub fn new(ctx: &egui::Context, paths: Paths) -> Result<App> {
        theme::install(ctx);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .context("starting the background threads")?;
        let (tx, events) = channel();
        let (prefs, problem) = Prefs::load(&paths.prefs);
        let mut app = App {
            jobs: Jobs {
                runtime,
                tx,
                ctx: ctx.clone(),
            },
            events,
            reader: Reader::spawn(ctx.clone()),
            ctx: ctx.clone(),
            paths,
            saved: prefs.clone(),
            address: prefs.recent.first().cloned().unwrap_or_default(),
            prefs,
            save_at: None,
            look: None,
            actions: Vec::new(),
            notices: Vec::new(),
            mode: Mode::Site,
            segments: Arc::new(Matcher::default()),
            segments_from: None,
            focus_address: true,
            addresses: String::new(),
            addresses_open: false,
            passwords: BTreeMap::new(),
            starting: false,
            running: None,
            checking: false,
            quiet_checks: false,
            searching: false,
            exporting: false,
            opening: None,
            open: None,
            table: Table::new(),
            side: findings::State::default(),
            detail_state: detail::State::default(),
            visual: visual::State::default(),
            sitemap: sitemap::State::default(),
            changes: crate::changes::State::default(),
            trend: crate::insights::Trend::default(),
            settings: None,
            crawls: crawls::State::default(),
            ask_before_closing: false,
            close_when_stopped: false,
            closing: false,
        };
        i18n::set_current(app.prefs.language.resolve());
        if let Some(p) = problem {
            app.problem(fill(
                tr(
                    "Your settings could not be read, so the standard settings are used. The old file is kept beside them. ({reason})",
                ),
                &[("reason", &p)],
            ));
        }
        app.list_crawls();
        Ok(app)
    }

    pub fn notice(&mut self, tone: Tone, text: impl Into<String>) -> &mut Notice {
        let text = text.into();
        self.notices.retain(|n| n.text != text);
        if self.notices.len() >= 4 {
            self.notices.remove(0);
        }
        self.notices.push(Notice {
            tone,
            text,
            buttons: Vec::new(),
            until: (tone == Tone::Good).then(|| Instant::now() + Duration::from_secs(12)),
        });
        self.notices.last_mut().expect("just added")
    }

    pub fn problem(&mut self, text: impl Into<String>) {
        self.notice(Tone::Problem, text);
    }

    fn failed(&mut self, what: &str, why: &str) {
        self.problem(format!("{what} {why}"));
    }

    pub fn list_crawls(&mut self) {
        let dir = self.paths.crawls.clone();
        self.jobs
            .run(move || Event::Crawls(reader::list_crawls(&dir).map_err(|e| format!("{e:#}"))));
    }

    /// Ask for the website's addresses and links when they are missing or old. While a crawl
    /// runs, at most every few seconds.
    pub fn want_site_map(&mut self) {
        let live = self.is_live();
        let Some(open) = &mut self.open else { return };
        let s = &open.snapshot;
        let now = format!(
            "{}/{:?}/{:?}",
            s.overview.count(|_| true),
            s.audit.as_ref().map(|a| &a.ran_at),
            s.info.state
        );
        if open.map_of.as_deref() == Some(now.as_str()) {
            return;
        }
        let recent = open
            .map_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(4));
        if live && recent && open.site_map.is_some() {
            self.ctx.request_repaint_after(Duration::from_secs(4));
            return;
        }
        open.map_of = Some(now);
        open.map_at = Some(Instant::now());
        self.reader.send(Request::SiteMap);
    }

    /// The crawl on screen is the one that is running.
    pub fn is_live(&self) -> bool {
        match (&self.running, &self.open) {
            (Some(r), Some(o)) => r.path == o.path,
            _ => false,
        }
    }

    pub fn is_running(&self, path: &Path) -> bool {
        self.running.as_ref().is_some_and(|r| r.path == path)
    }

    /// A window lies over the results, so keys don't belong to the table.
    fn covered(&self) -> bool {
        self.settings.is_some()
            || self.addresses_open
            || self.ask_before_closing
            || self.crawls.confirm.is_some()
    }

    pub fn show(&mut self, ui: &mut Ui) {
        i18n::set_current(self.prefs.language.resolve());
        self.look();
        self.keep_segments();
        self.poll();
        self.keys();
        self.close_requests();

        // The first page has its own address field and nothing above it.
        let first_page = self.open.is_none() && self.running.is_none() && !self.starting;
        if !first_page {
            bar::top(self, ui);
        }
        bar::notices(self, ui);
        bar::status(self, ui);
        if self.open.is_some() {
            sidebar::show(self, ui);
            findings::show(self, ui);
            if self.table.view == View::Summary {
                dashboard::show(self, ui);
            } else if self.table.view == View::Changes {
                crate::changes::show(self, ui);
            } else if self.table.view == View::Ai && self.table.view.is_overview(&self.table.filter)
            {
                crate::ai_view::show(self, ui);
            } else {
                detail::show(self, ui);
                table::show(self, ui);
            }
        } else {
            crawls::welcome(self, ui, first_page);
        }
        // The picture under the pointer, in whichever place drew it this frame.
        let wanted = self.detail_state.picture.wanted.take();
        crate::picture::want(self, wanted);

        bar::addresses_window(self);
        crate::settings::window(self);
        crawls::confirm(self);
        visual::window(self);
        self.closing_window();

        for a in std::mem::take(&mut self.actions) {
            self.act(a);
        }
        self.keep_prefs();
        if self.running.is_some() || self.starting || self.checking || self.searching {
            self.ctx.request_repaint_after(Duration::from_millis(250));
        }
        if let Some(next) = self.notices.iter().filter_map(|n| n.until).min() {
            self.ctx
                .request_repaint_after(next.saturating_duration_since(Instant::now()));
        }
    }

    fn look(&mut self) {
        // Colours are shown while they are being chosen, before they are saved.
        let (theme, accent) = match &self.settings {
            Some(e) => e.colours(),
            None => (self.prefs.theme, self.prefs.accent),
        };
        let look = (theme, accent, (self.prefs.zoom * 100.0) as u32);
        if self.look != Some(look) {
            self.look = Some(look);
            theme::set_accent(&self.ctx, accent);
            self.ctx.set_theme(match look.0 {
                Theme::System => egui::ThemePreference::System,
                Theme::Light => egui::ThemePreference::Light,
                Theme::Dark => egui::ThemePreference::Dark,
            });
            self.ctx.set_zoom_factor(self.prefs.zoom);
        } else {
            // Ctrl and plus or minus change it without going through the settings.
            let zoom = self.ctx.zoom_factor();
            if (zoom - self.prefs.zoom).abs() > 0.001 {
                self.prefs.zoom = zoom.clamp(0.5, 3.0);
                self.look = Some((look.0, look.1, (self.prefs.zoom * 100.0) as u32));
            }
        }
    }

    /// New segments are counted and shown at once.
    fn keep_segments(&mut self) {
        if self.segments_from.as_ref() == Some(&self.prefs.segments) {
            return;
        }
        self.segments_from = Some(self.prefs.segments.clone());
        // Mistakes are shown in the settings, which only save segments without them.
        self.segments = Arc::new(Matcher::new(&self.prefs.segments).unwrap_or_default());
        self.reader.send(Request::Segments(self.segments.clone()));
        self.refresh();
    }

    /// Save the choices shortly after the last change.
    fn keep_prefs(&mut self) {
        if self.prefs == self.saved {
            self.save_at = None;
            return;
        }
        let wait = Duration::from_millis(800);
        let at = *self.save_at.get_or_insert_with(|| Instant::now() + wait);
        if Instant::now() >= at {
            self.save_prefs();
        } else {
            self.ctx.request_repaint_after(wait);
        }
    }

    pub fn save_prefs(&mut self) {
        self.save_at = None;
        self.saved = self.prefs.clone();
        if let Err(e) = self.prefs.save(&self.paths.prefs) {
            self.failed(tr("Your settings could not be saved."), &format!("{e:#}"));
        }
    }

    fn keys(&mut self) {
        let pressed = |key| {
            let shortcut = KeyboardShortcut::new(Modifiers::COMMAND, key);
            self.ctx.input_mut(|i| i.consume_shortcut(&shortcut))
        };
        let (l, f, e, o, comma) = (
            pressed(Key::L),
            pressed(Key::F),
            pressed(Key::E),
            pressed(Key::O),
            pressed(Key::Comma),
        );
        if self.covered() {
            return;
        }
        if l {
            self.mode = Mode::Site;
            self.focus_address = true;
        }
        if f && self.open.is_some() {
            if !self.table.view.lists_addresses() {
                self.actions.push(Action::Show(View::All, Filter::None));
            }
            self.table.focus_search = true;
        }
        if e && self.open.is_some() && self.table.view.lists_addresses() {
            self.actions.push(Action::Export(export::Report::View));
        } else if e && self.table.view == View::Changes && crate::changes::diff(self).is_some() {
            self.actions.push(Action::Export(export::Report::Changes));
        }
        if o {
            self.actions.push(Action::OpenCrawls);
        }
        if comma {
            self.actions.push(Action::OpenSettings(Section::Scope));
        }
        if self.open.is_some()
            && self.table.view.lists_addresses()
            && !self.ctx.egui_wants_keyboard_input()
            && let Some(a) = self.table.keys(&self.ctx)
        {
            self.actions.push(a);
        }
    }

    fn close_requests(&mut self) {
        if self.closing || !self.ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.running.is_some() || self.starting {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.ask_before_closing = true;
        } else if self.prefs != self.saved {
            self.save_prefs();
        }
    }

    fn closing_window(&mut self) {
        if !self.ask_before_closing {
            return;
        }
        let ctx = self.ctx.clone();
        let modal = theme::modal(&ctx, "closing").show(&ctx, |ui| {
            ui.set_max_width(400.0);
            ui.heading(tr("A crawl is running"));
            ui.label(tr(
                "Everything found so far is saved. You can continue the crawl the next time you open SpiderCraft.",
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if self.close_when_stopped {
                    ui.spinner();
                    ui.label(tr("Stopping and saving…"));
                } else {
                    if theme::primary(ui, true, tr("Stop and close")).clicked() {
                        self.close_when_stopped = true;
                        self.actions.push(Action::Stop);
                    }
                    if ui.button(tr("Keep crawling")).clicked() {
                        self.ask_before_closing = false;
                    }
                }
            });
        });
        if modal.should_close() && !self.close_when_stopped {
            self.ask_before_closing = false;
        }
        if self.close_when_stopped && self.running.is_none() && !self.starting {
            self.closing = true;
            if self.prefs != self.saved {
                self.save_prefs();
            }
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn poll(&mut self) {
        while let Some(reply) = self.reader.next_reply() {
            self.read(reply);
        }
        while let Ok(event) = self.events.try_recv() {
            self.event(event);
        }
        let now = Instant::now();
        self.notices.retain(|n| n.until.is_none_or(|t| t > now));
        if self.is_live()
            && let (Some(r), Some(o)) = (&self.running, &self.open)
        {
            let p = r.handle.progress();
            if p.state != RunState::Starting && o.refresh.due(&p) {
                self.refresh();
            }
        }
        if self.open.is_some() {
            self.table.side = self.prefs.side();
            self.table.fetch(&self.reader);
        }
    }

    /// Read everything on screen again.
    pub fn refresh(&mut self) {
        let progress = self.running.as_ref().map(|r| r.handle.progress());
        let Some(open) = &mut self.open else { return };
        open.refresh.waiting = true;
        open.refresh.at = Instant::now();
        if let Some(p) = progress {
            open.refresh.crawled = p.crawled;
            open.refresh.checks = p.checks_done;
        }
        self.reader.send(Request::Overview);
        self.table.ask_again();
        if let Some(id) = self.table.cursor {
            self.reader.send(Request::Detail(id));
        }
    }

    fn read(&mut self, reply: Reply) {
        match reply {
            Reply::NotOpened(why) => {
                self.opening = None;
                self.failed(tr("The crawl could not be opened."), &why);
            }
            Reply::Overview(snapshot) => {
                let missing = snapshot.audit.is_some()
                    && spidercraft_core::rules::CHECKS
                        .iter()
                        .any(|c| !snapshot.checks.iter().any(|r| r.check_id == c.id));
                let counts = [Side::Both, Side::Internal, Side::External].map(|side| {
                    let levels = snapshot.levels.iter().map(|(key, all, own)| {
                        (crate::views::level_count_key(key), side.pick(*all, *own))
                    });
                    snapshot
                        .checks
                        .iter()
                        .map(|c| (c.check_id.clone(), c.urls_on(side)))
                        .filter(|(_, n)| *n > 0)
                        .chain(levels)
                        .collect()
                });
                if let Some(path) = self.opening.take() {
                    // The field says what is on screen, unless another crawl is running.
                    let idle = self.running.is_none() && !self.starting;
                    if idle && snapshot.info.mode != "list" {
                        self.mode = Mode::Site;
                        self.address = snapshot.info.start.clone();
                    }
                    self.table.reset();
                    self.side.forget();
                    self.open = Some(OpenCrawl {
                        path,
                        snapshot: *snapshot,
                        counts,
                        detail: None,
                        source: detail::SourceText::default(),
                        refresh: Refresh::new(),
                        site_map: None,
                        map_of: None,
                        map_at: None,
                        rechecked: false,
                    });
                    self.table.show(View::Summary, Filter::None);
                    self.title();
                } else if let Some(open) = &mut self.open {
                    open.snapshot = *snapshot;
                    open.counts = counts;
                    open.refresh.took = open.refresh.at.elapsed();
                    open.refresh.waiting = false;
                }
                // Checked before some checks existed: check again, from what was stored.
                let free = missing && !self.is_live() && !self.checking;
                let again = self
                    .open
                    .as_mut()
                    .is_some_and(|o| free && !std::mem::replace(&mut o.rechecked, true));
                if again {
                    self.run_checks();
                    self.quiet_checks = self.checking;
                }
            }
            Reply::Ids { key, ids, took } => self.table.take_ids(key, ids, took),
            Reply::Rows { key, rows } => self.table.take_rows(key, rows),
            Reply::Detail(detail) => {
                if let Some(open) = &mut self.open
                    && detail.as_ref().map(|d| d.row.id) == self.table.cursor
                {
                    open.source = detail::SourceText::new(detail.as_deref());
                    open.detail = detail;
                }
            }
            Reply::Found(_, Some(id)) => self.table.go_to(id),
            Reply::Found(url, None) => self.problem(fill(
                tr("{address} is not part of this crawl."),
                &[("address", &url)],
            )),
            Reply::Copied(text) => self.ctx.copy_text(text),
            Reply::SiteMap(map) => {
                if let Some(open) = &mut self.open {
                    open.site_map = Some(map);
                }
            }
            Reply::Failed(why) => {
                if let Some(o) = &mut self.open {
                    o.refresh.waiting = false;
                }
                self.table.failed();
                self.failed(tr("The crawl could not be read."), &why);
            }
        }
    }

    fn title(&self) {
        let title = match &self.open {
            Some(o) => format!("{} – SpiderCraft", o.domain()),
            None => "SpiderCraft".into(),
        };
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Title(title));
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Started(Ok((handle, path))) => {
                self.starting = false;
                if self.close_when_stopped {
                    handle.stop();
                }
                self.running = Some(Running {
                    handle,
                    path: path.clone(),
                    stopping: self.close_when_stopped,
                });
                self.open_crawl(path);
                self.list_crawls();
            }
            Event::Started(Err(why)) => {
                self.starting = false;
                self.failed(tr("The crawl could not start."), &why);
            }
            Event::Ended(result) => {
                let live = self.is_live();
                self.running = None;
                match result {
                    Ok(s) => self.summarise(&s),
                    Err(why) => {
                        let login = why.contains("password") || why.contains("basic_auth");
                        let n = self.notice(
                            Tone::Problem,
                            format!("{} {why}", tr("The crawl ended with an error.")),
                        );
                        if login {
                            n.buttons
                                .push((tr("Enter password").into(), NoticeAction::Login));
                        }
                    }
                }
                if live {
                    self.refresh();
                }
                self.list_crawls();
            }
            Event::Checked(path, result) => {
                self.checking = false;
                let quiet = std::mem::take(&mut self.quiet_checks);
                match result {
                    Ok(()) if quiet => {}
                    Ok(()) => {
                        self.notice(Tone::Good, tr("The checks have been run again."));
                    }
                    Err(why) => self.failed(tr("The checks could not be run."), &why),
                }
                if self.open.as_ref().is_some_and(|o| o.path == path) {
                    self.refresh();
                }
            }
            Event::Searched(path, result) => {
                self.searching = false;
                match result {
                    Ok(pages) => {
                        let text = fill(
                            tr("Looked through {n} saved pages."),
                            &[("n", &number(pages))],
                        );
                        self.notice(Tone::Good, text);
                    }
                    Err(why) => self.failed(tr("The pages could not be searched."), &why),
                }
                if self.open.as_ref().is_some_and(|o| o.path == path) {
                    // The filter counts the searches, which may be others now.
                    if matches!(self.table.filter, Filter::Search(_)) {
                        self.table.show(View::Words, Filter::None);
                    }
                    self.refresh();
                }
            }
            Event::Crawls(Ok(list)) => self.crawls.list = Some(list),
            Event::Changes(found) => crate::changes::take(self, found),
            Event::Trend(path, before) => crate::insights::take(self, path, before),
            Event::Picture(loaded) => crate::picture::take(self, loaded),
            Event::Crawls(Err(why)) => {
                self.failed(tr("The stored crawls could not be listed."), &why);
            }
            Event::Deleted(result) => {
                match result {
                    Ok(()) => {}
                    Err((1, why)) => self.failed(tr("The crawl could not be deleted."), &why),
                    Err((n, why)) => {
                        let text = tr("{n} crawls could not be deleted.");
                        self.failed(&fill(text, &[("n", &number(n as u64))]), &why);
                    }
                }
                self.list_crawls();
            }
            Event::Cancelled => self.exporting = false,
            Event::Exported(Ok(export::Saved { path, rows })) => {
                self.exporting = false;
                self.prefs.last_folder = path.parent().map(Path::to_path_buf);
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let text = match rows {
                    Some(rows) => fill(
                        tr("Saved {rows} rows in {file}."),
                        &[("rows", &number(rows)), ("file", &name)],
                    ),
                    None => fill(tr("Saved {file}."), &[("file", &name)]),
                };
                let mut buttons = Vec::new();
                if let Some(t) = rows.and(FileType::of(&path)) {
                    self.prefs.file_type = t;
                    buttons.push((
                        tr("Open the file").into(),
                        NoticeAction::OpenFile(path.clone()),
                    ));
                }
                buttons.push((tr("Show in folder").into(), NoticeAction::Reveal(path)));
                let n = self.notice(Tone::Good, text);
                n.buttons = buttons;
                n.until = Some(Instant::now() + Duration::from_secs(60));
            }
            Event::Exported(Err(why)) => {
                self.exporting = false;
                self.failed(tr("The export failed."), &why);
            }
            Event::AddressFile(Ok(text)) => match &mut self.settings {
                // Opened from the settings: kept when they are saved.
                Some(e) => e.addresses = text,
                None => self.addresses = text,
            },
            Event::AddressFile(Err(why)) | Event::SettingsFile(Err(why)) => {
                self.failed(tr("The file could not be used."), &why);
            }
            Event::SettingsFile(Ok(cfg)) => {
                if let Some(s) = &mut self.settings {
                    s.replace(*cfg);
                }
            }
            Event::AssistantFolder(path) => {
                if let Some(s) = &mut self.settings {
                    s.assistant.folder = Some(path);
                }
            }
            Event::SettingsSaved(Ok(path)) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let text = fill(
                    tr("The crawl settings were saved in {file}."),
                    &[("file", &name)],
                );
                self.notice(Tone::Good, text)
                    .buttons
                    .push((tr("Show in folder").into(), NoticeAction::Reveal(path)));
            }
            Event::SettingsSaved(Err(why)) => {
                self.failed(tr("The file could not be saved."), &why);
            }
            Event::PictureSaved(Ok(path)) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let text = fill(tr("The picture was saved as {file}."), &[("file", &name)]);
                self.notice(Tone::Good, text)
                    .buttons
                    .push((tr("Show in folder").into(), NoticeAction::Reveal(path)));
            }
            Event::PictureSaved(Err(why)) => {
                self.failed(tr("The picture could not be saved."), &why);
            }
        }
    }

    /// Tell what the numbers on screen don't say.
    fn summarise(&mut self, s: &Summary) {
        if let Some(m) = &s.start_moved {
            let text = if m.followed {
                tr("The start address redirects to {address}, so that address was crawled.")
            } else {
                tr(
                    "The start address redirects to {address}, which is another website. To crawl it, start with that address.",
                )
            };
            self.notice(Tone::Info, fill(text, &[("address", &m.to)]));
        }
        if s.limit_reached {
            self.notice(
                Tone::Info,
                tr(
                    "The crawl stopped at the highest number of addresses set in the settings, so the site may have more.",
                ),
            );
        }
        match &s.audit {
            Err(why) => self.failed(
                tr("The crawl is saved, but the checks could not be run."),
                why,
            ),
            Ok(a) if s.state == CrawlState::Finished => {
                let text = fill(
                    tr("Finished: {addresses} addresses, {findings} kinds of findings."),
                    &[
                        ("addresses", &number(s.crawled)),
                        ("findings", &number(a.found.len() as u64)),
                    ],
                );
                self.notice(Tone::Good, text);
            }
            Ok(_) => {}
        }
    }

    pub fn open_crawl(&mut self, path: PathBuf) {
        self.reader.open(&path);
        self.opening = Some(path);
    }

    /// Addresses in the list window, and the lines that aren't addresses.
    pub fn listed(&self) -> Result<(Vec<Url>, Vec<String>)> {
        files::parse_url_list(&self.addresses)
    }

    fn start(&mut self) {
        if self.running.is_some() || self.starting {
            return;
        }
        let mut logins = Vec::new();
        let input = match self.mode {
            Mode::Site => {
                let Some(mut url) = start_url(&self.address) else {
                    self.problem(tr("Write the website's address, for example example.com."));
                    self.focus_address = true;
                    return;
                };
                // A password in the address becomes a login, and isn't shown or saved.
                logins.extend(login::take_from(&mut url));
                self.address = url.to_string();
                self.prefs.remember(&self.address.clone());
                CrawlInput::Spider(url)
            }
            Mode::List => match self.listed() {
                Ok((mut urls, _)) if !urls.is_empty() => {
                    logins.extend(urls.iter_mut().filter_map(login::take_from));
                    CrawlInput::List(urls)
                }
                _ => {
                    self.addresses_open = true;
                    return;
                }
            },
        };
        if !logins.is_empty() {
            for l in logins {
                let known = &mut self.prefs.crawl.request.basic_auth;
                known.retain(|a| !a.host.eq_ignore_ascii_case(&l.host));
                known.push(BasicAuth {
                    host: l.host.clone(),
                    username: l.user,
                    password_env: String::new(),
                });
                self.passwords.insert(l.host, l.password);
            }
            self.save_prefs();
        }
        let cfg = self.prefs.crawl.clone();
        if self.missing_password(&cfg) {
            return;
        }
        let open_login = sends_open_login(&cfg, &input);
        let path = files::new_crawl_path(&self.paths.crawls);
        let passwords = self.passwords.clone();
        self.starting = true;
        self.notices.clear();
        if let Some(host) = open_login {
            let text = fill(
                tr(
                    "The password for {host} is sent without encryption, since the address starts with http://. Use https:// if the website has it.",
                ),
                &[("host", &host)],
            );
            self.notice(Tone::Problem, text);
        }
        self.jobs.crawl(move || {
            Ok(Crawler::create(input, cfg, &path)?
                .with_live_checks()
                .with_passwords(passwords))
        });
    }

    /// Ask for a password before starting, instead of failing after.
    fn missing_password(&mut self, cfg: &CrawlConfig) -> bool {
        let missing = cfg.request.basic_auth.iter().find(|a| {
            a.password_env.is_empty() && !self.passwords.contains_key(&a.host.to_ascii_lowercase())
        });
        let Some(login) = missing else { return false };
        let text = fill(
            tr("Enter the password for {host}. It is only kept until SpiderCraft closes."),
            &[("host", &login.host)],
        );
        self.notice(Tone::Info, text)
            .buttons
            .push((tr("Enter password").into(), NoticeAction::Login));
        true
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Start => self.start(),
            Action::Pause => {
                if let Some(r) = &self.running {
                    r.handle.pause();
                }
            }
            Action::Resume => {
                if let Some(r) = &self.running {
                    r.handle.resume();
                }
            }
            Action::Stop => {
                if let Some(r) = &mut self.running {
                    r.stopping = true;
                    r.handle.stop();
                }
            }
            Action::Continue(path) => {
                if self.running.is_some() || self.starting {
                    self.problem(tr("Stop the running crawl first."));
                    return;
                }
                let passwords = self.passwords.clone();
                self.starting = true;
                self.notices.clear();
                self.jobs.crawl(move || {
                    Ok(Crawler::resume(&path)?
                        .with_live_checks()
                        .with_passwords(passwords))
                });
            }
            Action::Open(path) => self.open_crawl(path),
            Action::ShowRunning => {
                if let Some(path) = self.running.as_ref().map(|r| r.path.clone()) {
                    self.open_crawl(path);
                }
            }
            Action::Delete(paths) => {
                if self.open.as_ref().is_some_and(|o| paths.contains(&o.path)) {
                    self.open = None;
                    self.reader.close();
                    self.title();
                }
                self.jobs.run(move || {
                    let mut left = paths;
                    let mut why = String::new();
                    // The reader may need a moment to let go of a file.
                    for attempt in 0..=20 {
                        if attempt > 0 {
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        why.clear();
                        left.retain(|path| match files::delete_crawl(path) {
                            Err(e) if path.exists() => {
                                if why.is_empty() {
                                    why = format!("{e:#}");
                                }
                                true
                            }
                            _ => false,
                        });
                        if left.is_empty() {
                            break;
                        }
                    }
                    Event::Deleted(if left.is_empty() {
                        Ok(())
                    } else {
                        Err((left.len(), why))
                    })
                });
            }
            Action::Show(view, filter) => {
                if let Filter::Check(id) = &filter {
                    self.side.check = Some(id.clone());
                }
                // A WCAG level is explained like a check, with the checks it holds.
                if let Filter::Checks { key, .. } = &filter
                    && rules::Wcag::ALL.iter().any(|w| w.key() == key)
                {
                    self.side.check = Some(format!("{}{key}", crate::findings::LEVEL));
                }
                self.table.show(view, filter);
            }
            Action::GoTo(url) => self.reader.send(Request::Find(url)),
            Action::CopyRows(ids) => self.reader.send(Request::Copy {
                ids,
                about: self.table.about(),
                columns: self.table.columns(&self.prefs),
                lang: i18n::current(),
            }),
            Action::DownloadPicture(url) => {
                if Url::parse(&url).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
                    crate::picture::download(self, url);
                }
            }
            Action::Browse(url) => {
                // Crawled text decides this address, so only web addresses are ever opened.
                if Url::parse(&url).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
                    self.ctx.open_url(egui::OpenUrl::new_tab(url));
                }
            }
            Action::RunChecks => self.run_checks(),
            Action::SearchAgain => self.search_again(),
            Action::OpenSettings(section) => {
                if self.settings.is_none() {
                    let mut e = Editor::new(&self.prefs, &self.passwords, section);
                    e.mode = self.mode;
                    e.addresses = self.addresses.clone();
                    self.settings = Some(e);
                }
            }
            Action::OpenCrawls => {
                match &mut self.settings {
                    Some(e) => e.show(Section::Crawls),
                    None => {
                        let mut e = Editor::new(&self.prefs, &self.passwords, Section::Crawls);
                        e.mode = self.mode;
                        e.addresses = self.addresses.clone();
                        self.settings = Some(e);
                    }
                }
                self.list_crawls();
            }
            Action::Export(report) => export::start(self, report),
            Action::Reveal(path) => reveal(&path),
            Action::OpenFile(path) => open_table(&path),
            Action::PickAddressFile => {
                let dialog = rfd::AsyncFileDialog::new()
                    .add_filter(tr("Text, table or sitemap"), &["txt", "csv", "tsv", "xml"])
                    .add_filter(tr("All files"), &["*"])
                    .pick_file();
                self.jobs.with_file(dialog, |path| {
                    Event::AddressFile(read_address_file(&path).map_err(|e| format!("{e:#}")))
                });
            }
            Action::PickSettingsFile => {
                let dialog = rfd::AsyncFileDialog::new()
                    .add_filter("JSON", &["json"])
                    .pick_file();
                self.jobs.with_file(dialog, |path| {
                    Event::SettingsFile(
                        CrawlConfig::load(&path)
                            .map(Box::new)
                            .map_err(|e| format!("{e:#}")),
                    )
                });
            }
            Action::PickAssistantFolder => {
                let dialog = rfd::AsyncFileDialog::new().pick_folder();
                self.jobs.with_file(dialog, Event::AssistantFolder);
            }
            Action::SaveSettingsFile(cfg) => {
                let dialog = rfd::AsyncFileDialog::new()
                    .add_filter("JSON", &["json"])
                    .set_file_name("spidercraft-settings.json")
                    .save_file();
                self.jobs.with_file(dialog, move |path| {
                    Event::SettingsSaved(
                        std::fs::write(&path, cfg.to_json_pretty())
                            .map(|()| path)
                            .map_err(|e| e.to_string()),
                    )
                });
            }
            Action::Quit => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    /// Run the checks on the crawl on screen again, with the current check settings.
    fn run_checks(&mut self) {
        let Some(open) = &self.open else { return };
        if self.is_live() || self.checking || self.searching {
            return;
        }
        let agent = open.config().unwrap_or_default().robots.user_agent_token;
        let (path, checks) = (open.path.clone(), self.prefs.crawl.checks.clone());
        self.checking = true;
        self.jobs.run(move || {
            let result = files::CrawlLock::take(&path)
                .and_then(|_lock| rules::analyse(&path, &checks, &agent));
            Event::Checked(path, result.map(|_| ()).map_err(|e| format!("{e:#}")))
        });
    }

    /// True if the settings look for something else than the crawl on screen did.
    pub fn words_outdated(&self) -> bool {
        let wanted = &self.prefs.crawl.searches;
        let made = self.open.as_ref().map(|o| &o.snapshot.searches);
        !wanted.is_empty() && !self.is_live() && made.is_some_and(|m| m != wanted)
    }

    /// The colours of the words the crawl on screen looked for, in their order. A colour that was
    /// changed in the settings since then counts at once.
    pub fn word_hues(&self) -> Vec<u16> {
        let Some(open) = &self.open else {
            return Vec::new();
        };
        let now = &self.prefs.crawl.searches;
        let made = open.snapshot.searches.iter().enumerate();
        made.map(|(i, s)| {
            let same = now.iter().find(|n| *n == s);
            let hue = same.and_then(|n| n.hue).or(s.hue);
            hue.unwrap_or(segments::nth_hue(i))
        })
        .collect()
    }

    /// True if every page of the crawl on screen was saved, and can be searched without the site.
    pub fn can_search_again(&self) -> bool {
        self.open.as_ref().is_some_and(|o| o.snapshot.source_saved) && !self.is_live()
    }

    fn search_again(&mut self) {
        let Some(open) = &self.open else { return };
        if !self.can_search_again() || self.searching || self.checking {
            return;
        }
        let (path, rules) = (open.path.clone(), self.prefs.crawl.searches.clone());
        self.searching = true;
        self.jobs.run(move || {
            let result = search::search_again(&path, &rules);
            Event::Searched(path, result.map_err(|e| format!("{e:#}")))
        });
    }

    /// True if the checks on screen were run with other settings than the current ones.
    pub fn checks_outdated(&self) -> bool {
        let Some(audit) = self.open.as_ref().and_then(|o| o.snapshot.audit.as_ref()) else {
            return false;
        };
        serde_json::from_str::<rules::CheckConfig>(&audit.checks_json)
            .is_ok_and(|used| used != self.prefs.crawl.checks)
    }
}

fn read_address_file(path: &Path) -> Result<String> {
    const MAX: u64 = 50 * 1024 * 1024;
    let size = std::fs::metadata(path)?.len();
    anyhow::ensure!(size <= MAX, "{} MB", size / 1_000_000);
    let bytes = std::fs::read(path)?;
    // Lists saved by older programs aren't always UTF-8; addresses survive this.
    let text = String::from_utf8_lossy(&bytes);
    let (urls, rejected) = files::parse_url_list(&text)?;
    let mut lines: Vec<&str> = urls.iter().map(Url::as_str).collect();
    lines.extend(rejected.iter().map(String::as_str));
    Ok(lines.join("\n"))
}

/// Show a file in the computer's file manager.
fn reveal(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer wants the quotes around the path only, which the normal quoting can't do.
        // A file name can't contain a quote itself.
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open")
        .arg(path.parent().unwrap_or(path))
        .spawn();
}

/// Open an exported table in the program the computer uses for it. Other files are never opened.
fn open_table(path: &Path) {
    if FileType::of(path).is_none() || !path.is_file() {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer.exe")
            .raw_arg(format!("\"{}\"", path.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = std::process::Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    })
    .arg(path)
    .spawn();
}

/// True if a file is a crawl database, for opening one given on the command line.
pub fn is_crawl(path: &Path) -> bool {
    Store::peek(path).is_ok()
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completes_addresses() {
        let url = |t: &str| start_url(t).map(String::from);
        for (typed, meant) in [
            (" example.com ", Some("https://example.com/")),
            ("example.com/shop", Some("https://example.com/shop")),
            ("http://example.com", Some("http://example.com/")),
            ("localhost:8080", Some("http://localhost:8080/")),
            ("127.0.0.1:8080/x", Some("http://127.0.0.1:8080/x")),
            ("example", None),
            ("two words.com", None),
            ("", None),
            ("ftp://example.com", None),
            ("file:///c:/x", None),
        ] {
            assert_eq!(url(typed).as_deref(), meant, "{typed}");
        }
        assert_eq!(domain("https://www.a.test/x"), "a.test");
        assert_eq!(domain("http://127.0.0.1:81/"), "127.0.0.1:81");
    }
}
