//! The settings window. It edits a copy, which replaces the real settings on Save.

use crate::app::{Action, App, Mode, NoticeAction, Tone};
use crate::dashboard::{SCOPES, robots_name, scope_help, scope_name};
use crate::findings::{kind_name, priority_name};
use crate::i18n::{Language, fill, tr};
use crate::prefs::{self, Assistant, Delimiter, FileType, Prefs, Theme};
use crate::segments::{self, Matcher, Segment};
use crate::views::{self, View};
use crate::{appearance, assistant, crawls, theme};
use eframe::egui::{self, Align, DragValue, Layout, Response, RichText, Ui, vec2};
use spidercraft_core::CrawlConfig;
use spidercraft_core::config::{
    BasicAuth, ContentConfig, CookieMode, RegexReplace, RobotsMode, Switch,
};
use spidercraft_core::rules::{self, Kind, Override, Priority};
use spidercraft_core::search::{MAX_SEARCHES, SearchPlace, SearchRule};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Scope,
    Robots,
    Speed,
    Limits,
    Filters,
    Rewrite,
    Identity,
    Login,
    Content,
    Searches,
    Segments,
    Checks,
    Thresholds,
    Words,
    Crawls,
    Appearance,
    Assistants,
    App,
}

impl Section {
    const ALL: [Section; 18] = [
        Section::Scope,
        Section::Robots,
        Section::Speed,
        Section::Limits,
        Section::Filters,
        Section::Rewrite,
        Section::Identity,
        Section::Login,
        Section::Content,
        Section::Searches,
        Section::Segments,
        Section::Checks,
        Section::Thresholds,
        Section::Words,
        Section::Crawls,
        Section::Appearance,
        Section::Assistants,
        Section::App,
    ];

    fn name(self) -> &'static str {
        match self {
            Section::Scope => tr("What to crawl"),
            Section::Robots => tr("robots.txt and nofollow"),
            Section::Speed => tr("Speed and retries"),
            Section::Limits => tr("Limits"),
            Section::Filters => tr("Include and exclude"),
            Section::Rewrite => tr("Rewrite addresses"),
            Section::Identity => tr("Browser name and headers"),
            Section::Login => tr("Login"),
            Section::Content => tr("Page content"),
            Section::Searches => tr("Words and phrases"),
            Section::Segments => tr("Segments"),
            Section::Checks => tr("Checks"),
            Section::Thresholds => tr("Limits for the checks"),
            Section::Words => tr("Word lists"),
            Section::Crawls => tr("Stored crawls"),
            Section::Appearance => tr("Appearance"),
            Section::Assistants => tr("AI assistants (MCP)"),
            Section::App => tr("Language and files"),
        }
    }
}

struct Login {
    host: String,
    user: String,
    password: String,
    /// Name of an environment variable with the password, set in a settings file.
    env: String,
}

pub struct Editor {
    /// The kind of the next crawl; set by the app when the window opens.
    pub mode: Mode,
    segments: Vec<Segment>,
    cfg: CrawlConfig,
    language: Language,
    theme: Theme,
    accent: Option<u16>,
    zoom: f32,
    pub assistant: Assistant,
    file_type: FileType,
    delimiter: Delimiter,
    file_pattern: String,
    section: Section,
    /// The group of sections that is open in the list to the left; at most one.
    open: [bool; GROUPS.len()],
    search: String,
    /// Lists as they are typed, one entry per line.
    include: String,
    exclude: String,
    remove: String,
    count_in: String,
    count_out: String,
    placeholders: String,
    anchors: String,
    not_found: String,
    tracking: String,
    headers: Vec<(String, String)>,
    logins: Vec<Login>,
    /// A row for a new word was just added and gets the focus.
    new_word: bool,
    /// Many words at once, one per line, while that field is open.
    many: Option<String>,
    /// The settings that were last looked over, and their first mistake.
    checked: Option<(CrawlConfig, Option<(Section, String)>)>,
}

fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

impl Editor {
    pub fn new(p: &Prefs, passwords: &BTreeMap<String, String>, section: Section) -> Editor {
        let mut e = Editor {
            mode: Mode::Site,
            segments: p.segments.clone(),
            cfg: CrawlConfig::default(),
            language: p.language,
            theme: p.theme,
            accent: p.accent,
            assistant: p.assistant.clone(),
            zoom: p.zoom,
            file_type: p.file_type,
            delimiter: p.delimiter,
            file_pattern: p.file_pattern.clone(),
            section,
            open: std::array::from_fn(|g| g == group_of(section)),
            search: String::new(),
            include: String::new(),
            exclude: String::new(),
            remove: String::new(),
            count_in: String::new(),
            count_out: String::new(),
            placeholders: String::new(),
            anchors: String::new(),
            not_found: String::new(),
            tracking: String::new(),
            headers: Vec::new(),
            logins: Vec::new(),
            new_word: false,
            many: None,
            checked: None,
        };
        e.replace(p.crawl.clone());
        for l in &mut e.logins {
            if let Some(p) = passwords.get(&l.host.to_ascii_lowercase()) {
                l.password = p.clone();
            }
        }
        e
    }

    /// The segments, without the ones left empty, such as the one shown before any is made.
    fn kept_segments(&self) -> Vec<Segment> {
        self.segments
            .iter()
            .filter(|s| s.is_filled())
            .cloned()
            .collect()
    }

    /// A segment with a pattern that can't be read, or without a name.
    fn segment_mistake(&self) -> Option<(Section, String)> {
        if let Some(i) = self.segments.iter().position(|s| {
            s.name.trim().is_empty() && (!s.contains.trim().is_empty() || s.has_rules())
        }) {
            let why = fill(
                tr("Segment {n} needs a name."),
                &[("n", &(i + 1).to_string())],
            );
            return Some((Section::Segments, why));
        }
        let (i, why) = Matcher::new(&self.segments).err()?;
        let name = self.segments[i].name.trim().to_string();
        Some((Section::Segments, format!("“{name}”: {why}")))
    }

    /// Go to this section.
    pub fn show(&mut self, section: Section) {
        self.section = section;
        self.open = std::array::from_fn(|g| g == group_of(section));
        self.search.clear();
    }

    /// Nothing has been changed, so closing the window loses nothing.
    fn unchanged(&self, app: &App, built: &CrawlConfig) -> bool {
        let p = &app.prefs;
        let passwords: BTreeMap<String, String> = self
            .logins
            .iter()
            .filter(|l| !l.password.is_empty())
            .map(|l| (l.host.trim().to_ascii_lowercase(), l.password.clone()))
            .collect();
        *built == p.crawl
            && self.mode == app.mode
            && self.kept_segments() == p.segments
            && self.language == p.language
            && self.theme == p.theme
            && self.accent == p.accent
            && self.zoom == p.zoom
            && self.assistant == p.assistant
            && self.file_type == p.file_type
            && self.delimiter == p.delimiter
            && self.file_pattern == p.file_pattern
            && passwords == app.passwords
    }

    /// The colours being chosen.
    pub fn colours(&self) -> (Theme, Option<u16>) {
        (self.theme, self.accent)
    }

    /// Edit these crawl settings instead, for example from a file.
    pub fn replace(&mut self, cfg: CrawlConfig) {
        self.include = cfg.include.join("\n");
        self.exclude = cfg.exclude.join("\n");
        self.remove = cfg.rewrite.remove_parameters.join("\n");
        self.count_in = cfg.content.include.join("\n");
        self.count_out = cfg.content.exclude.join("\n");
        self.placeholders = cfg.content.placeholder_phrases.join("\n");
        self.anchors = cfg.checks.non_descriptive_anchors.join("\n");
        self.not_found = cfg.checks.soft_404_phrases.join("\n");
        self.tracking = cfg.checks.tracking_parameters.join("\n");
        self.headers = cfg
            .request
            .headers
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        self.logins = cfg
            .request
            .basic_auth
            .iter()
            .map(|a| Login {
                host: a.host.clone(),
                user: a.username.clone(),
                password: String::new(),
                env: a.password_env.clone(),
            })
            .collect();
        self.cfg = cfg;
    }

    /// The settings as they would be saved.
    fn built(&self) -> CrawlConfig {
        let mut c = self.cfg.clone();
        c.include = lines(&self.include);
        c.exclude = lines(&self.exclude);
        c.rewrite.remove_parameters = lines(&self.remove);
        c.rewrite.regex_replace.retain(|r| !r.pattern.is_empty());
        c.content = ContentConfig {
            include: lines(&self.count_in),
            exclude: lines(&self.count_out),
            placeholder_phrases: lines(&self.placeholders),
            save_source: c.content.save_source,
        };
        c.searches.retain(|s| !s.find.trim().is_empty());
        c.checks.non_descriptive_anchors = lines(&self.anchors);
        c.checks.soft_404_phrases = lines(&self.not_found);
        c.checks.tracking_parameters = lines(&self.tracking);
        c.checks.overrides.retain(|_, o| *o != Override::default());
        c.request.headers = self
            .headers
            .iter()
            .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
            .filter(|(k, _)| !k.is_empty())
            .collect();
        c.request.basic_auth = self
            .logins
            .iter()
            .filter(|l| !l.host.trim().is_empty())
            .map(|l| BasicAuth {
                host: l.host.trim().to_string(),
                username: l.user.trim().to_string(),
                password_env: if l.password.is_empty() {
                    l.env.clone()
                } else {
                    String::new()
                },
            })
            .collect();
        c
    }

    /// The first mistake, and where it is.
    fn mistake(&self, c: &CrawlConfig) -> Option<(Section, String)> {
        let bad_pattern = |p: &String| {
            let why = regex::Regex::new(p).err()?.to_string();
            let why = why.lines().last().unwrap_or("").to_string();
            Some(fill(
                tr("“{pattern}” is not a valid regular expression: {reason}"),
                &[("pattern", p), ("reason", &why)],
            ))
        };
        if let Some(why) = c.include.iter().chain(&c.exclude).find_map(bad_pattern) {
            return Some((Section::Filters, why));
        }
        let patterns = c.rewrite.regex_replace.iter().map(|r| &r.pattern);
        if let Some(why) = patterns.into_iter().find_map(bad_pattern) {
            return Some((Section::Rewrite, why));
        }
        if c.request.user_agent.trim().is_empty() {
            return Some((Section::Identity, tr("The browser name is empty.").into()));
        }
        if c.robots.user_agent_token.trim().is_empty() {
            let why = tr("The name to look for in robots.txt is empty.");
            return Some((Section::Robots, why.into()));
        }
        for (k, v) in &c.request.headers {
            let one = CrawlConfig {
                request: spidercraft_core::config::RequestConfig {
                    headers: BTreeMap::from([(k.clone(), v.clone())]),
                    ..Default::default()
                },
                ..Default::default()
            };
            if one.validate().is_err() {
                let why = fill(tr("The header “{name}” can't be sent."), &[("name", k)]);
                return Some((Section::Identity, why));
            }
        }
        if let Err(e) = c.content.extract_options() {
            let why = fill(
                tr("A CSS selector can't be read: {reason}"),
                &[("reason", &format!("{:#}", e.root_cause()))],
            );
            return Some((Section::Content, why));
        }
        if c.searches.len() > MAX_SEARCHES {
            let why = fill(
                tr("At most {n} words and phrases are possible."),
                &[("n", &MAX_SEARCHES.to_string())],
            );
            return Some((Section::Searches, why));
        }
        for s in &c.searches {
            let name = s.shown_name();
            if s.place == SearchPlace::Part && s.selector.trim().is_empty() {
                let why = fill(
                    tr("“{name}”: write which part of the page to look in."),
                    &[("name", &name)],
                );
                return Some((Section::Searches, why));
            }
            if let Err(e) = s.check() {
                return Some((Section::Searches, format!("“{name}”: {e:#}")));
            }
        }
        if c.checks.validate().is_err() {
            let why = tr("A shortest length is larger than the longest one.");
            return Some((Section::Thresholds, why.into()));
        }
        c.validate().err().map(|e| (self.section, format!("{e:#}")))
    }

    /// The same, but only worked out when something has changed: many patterns take a while.
    fn looked_over(&mut self, c: &CrawlConfig) -> Option<(Section, String)> {
        if self.checked.as_ref().is_none_or(|(old, _)| old != c) {
            self.checked = Some((c.clone(), self.mistake(c)));
        }
        self.checked.as_ref().and_then(|(_, m)| m.clone())
    }
}

/// Lays out settings: name and explanation to the left, the control to the right. While
/// searching, only settings that match are shown.
struct Form<'a> {
    ui: &'a mut Ui,
    wanted: String,
    /// Printed before the section's first setting that is shown.
    title: Option<&'static str>,
    hits: usize,
    /// Inside a card: the rows are closer and the numbers wider.
    boxed: bool,
}

impl Form<'_> {
    /// Settings that belong together, in a card of their own with a name. While searching, the
    /// settings are listed without it.
    fn card(&mut self, name: &str, help: &str, add: impl FnOnce(&mut Form<'_>)) {
        if !self.wanted.is_empty() {
            add(self);
            return;
        }
        if let Some(title) = self.title.take() {
            self.ui.add_space(8.0);
            self.ui.label(theme::strong(title).size(16.0));
            self.ui.add_space(10.0);
        }
        let p = theme::palette(self.ui);
        let wanted = self.wanted.clone();
        let mut hits = 0;
        egui::Frame::new()
            .fill(p.sheet)
            .stroke(egui::Stroke::new(1.0, p.line))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(16, 14))
            .show(self.ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::strong(name).size(15.0));
                if !help.is_empty() {
                    let help = theme::muted(ui, help);
                    ui.label(help.small());
                }
                ui.add_space(6.0);
                let mut inner = Form {
                    ui,
                    wanted,
                    title: None,
                    hits: 0,
                    boxed: true,
                };
                add(&mut inner);
                hits = inner.hits;
            });
        self.hits += hits;
        self.ui.add_space(14.0);
    }

    fn wants(&mut self, name: &str, help: &str) -> bool {
        let hit = self.wanted.is_empty()
            || name.to_lowercase().contains(&self.wanted)
            || help.to_lowercase().contains(&self.wanted);
        if hit {
            self.hits += 1;
            if let Some(title) = self.title.take() {
                self.ui.add_space(8.0);
                self.ui.label(theme::strong(title).size(16.0));
                self.ui.add_space(4.0);
            }
        }
        hit
    }

    fn label(ui: &mut Ui, name: &str, help: &str) -> Response {
        let label = ui.label(name);
        if !help.is_empty() {
            let help = theme::muted(ui, help);
            ui.label(help.small());
        }
        label
    }

    /// A setting with a small control.
    fn row(&mut self, name: &str, help: &str, control: impl FnOnce(&mut Ui) -> Response) {
        if !self.wants(name, help) {
            return;
        }
        let boxed = self.boxed;
        self.ui.horizontal(|ui| {
            let width = ui.available_width();
            let room = if boxed { 300.0 } else { 240.0 };
            let label = ui
                .vertical(|ui| {
                    ui.set_width((width - room).max(160.0));
                    Form::label(ui, name, help)
                })
                .inner;
            if boxed {
                ui.spacing_mut().interact_size.x = 96.0;
            }
            control(ui).labelled_by(label.id);
        });
        if boxed {
            self.ui.add_space(10.0);
        } else {
            self.line();
        }
    }

    /// A setting that takes the whole width.
    fn block(&mut self, name: &str, help: &str, control: impl FnOnce(&mut Ui)) {
        if !self.wants(name, help) {
            return;
        }
        Form::label(self.ui, name, help);
        control(self.ui);
        self.line();
    }

    fn list(&mut self, name: &str, help: &str, text: &mut String) {
        self.block(name, help, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(name)
                .max_height(150.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(text)
                            .id_salt(name)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    )
                    .accessible_name(name);
                });
        });
    }

    /// A card that holds one control, with the card's name and help as its label. While
    /// searching, it is an ordinary setting.
    fn card_block(&mut self, name: &str, help: &str, control: impl FnOnce(&mut Ui)) {
        if !self.wanted.is_empty() {
            self.block(name, help, control);
            return;
        }
        self.card(name, help, |f| {
            f.hits += 1;
            control(f.ui);
            f.ui.add_space(4.0);
        });
    }

    /// A card with one list, typed one entry per line.
    fn list_card(&mut self, name: &str, help: &str, text: &mut String) {
        self.card_block(name, help, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(name)
                .max_height(150.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(text)
                            .id_salt(name)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    )
                    .accessible_name(name);
                });
        });
    }

    /// Room after a setting. No line: the space and the names set them apart.
    fn line(&mut self) {
        self.ui.add_space(14.0);
    }

    fn switch(&mut self, name: &str, help: &str, on: &mut bool) {
        if !self.wants(name, help) {
            return;
        }
        if self.boxed {
            toggle_row(self.ui, name, help, on);
            self.ui.add_space(8.0);
            return;
        }
        self.ui.checkbox(on, name);
        if !help.is_empty() {
            self.ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.vertical(|ui| {
                    let help = theme::muted(ui, help);
                    ui.label(help.small());
                });
            });
        }
        self.line();
    }

    fn number<N: egui::emath::Numeric>(
        &mut self,
        name: &str,
        help: &str,
        unit: &str,
        n: &mut N,
        range: std::ops::RangeInclusive<N>,
    ) {
        self.row(name, help, |ui| {
            ui.add(DragValue::new(n).range(range).suffix(unit_suffix(unit)))
        });
    }

    /// Two numbers, the least and the most, on one line.
    #[allow(clippy::too_many_arguments)]
    fn range<N: egui::emath::Numeric>(
        &mut self,
        name: &str,
        help: &str,
        unit: &str,
        low: &mut N,
        high: &mut N,
        range: std::ops::RangeInclusive<N>,
    ) {
        self.row(name, help, |ui| {
            ui.spacing_mut().interact_size.x = 64.0;
            let mut both = ui.add(DragValue::new(low).range(range.clone()));
            ui.label(tr("to"));
            both |= ui.add(DragValue::new(high).range(range));
            if !unit.is_empty() {
                ui.label(theme::muted(ui, unit));
            }
            both
        });
    }

    /// A limit that can be turned off.
    fn limit<N: egui::emath::Numeric>(
        &mut self,
        name: &str,
        help: &str,
        n: &mut Option<N>,
        start: N,
        range: std::ops::RangeInclusive<N>,
    ) {
        self.row(name, help, |ui| {
            let on = n.is_some();
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut choice = ui.add(egui::Button::selectable(!on, tr("No limit")));
            if choice.clicked() {
                *n = None;
            }
            let at_most = ui.add(egui::Button::selectable(on, tr("At most")));
            if at_most.clicked() && !on {
                *n = Some(start);
            }
            choice |= at_most;
            if let Some(n) = n {
                ui.add_space(8.0);
                choice |= ui.add(DragValue::new(n).range(range));
            }
            choice
        });
    }
}

fn unit_suffix(unit: &str) -> String {
    if unit.is_empty() {
        String::new()
    } else {
        format!(" {unit}")
    }
}

fn pick<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: &str,
    value: &mut T,
    all: &[T],
    name: impl Fn(T) -> &'static str,
) -> Response {
    egui::ComboBox::from_id_salt(id)
        .selected_text(name(*value))
        .width(200.0)
        .show_ui(ui, |ui| {
            for v in all {
                ui.selectable_value(value, *v, name(*v));
            }
        })
        .response
}

pub fn window(app: &mut App) {
    let Some(mut e) = app.settings.take() else {
        return;
    };
    let ctx = app.ctx.clone();
    let area = ctx.content_rect().size();
    let built = e.built();
    let mistake = e.looked_over(&built).or_else(|| e.segment_mistake());
    let before = e.section;
    let waiting = app.actions.len();
    let mut keep = true;
    let modal = theme::modal(&ctx, "settings").show(&ctx, |ui| {
        ui.set_width((area.x - 60.0).min(1080.0));
        ui.set_height((area.y - 80.0).min(620.0));
        ui.horizontal(|ui| {
            ui.heading(tr("Settings"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut e.search)
                        .id_salt("find-setting")
                        .hint_text(tr("Find a setting"))
                        .desired_width(220.0),
                )
                .accessible_name(tr("Find a setting"));
            });
        });
        ui.add_space(6.0);
        egui::Panel::bottom("settings-foot")
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 8)))
            .show(ui, |ui| {
                keep = foot(app, &mut e, &built, &mistake, ui);
            });
        egui::Panel::left("settings-list")
            .show_separator_line(false)
            .resizable(false)
            .exact_size(210.0)
            .frame(egui::Frame::new())
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| section_list(&mut e, &mistake, ui));
            });
        egui::CentralPanel::no_frame()
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 14,
                ..Default::default()
            }))
            .show(ui, |ui| {
                let wanted = e.search.trim().to_lowercase();
                if wanted.is_empty() && e.section == Section::Crawls {
                    crawls::list(app, ui);
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt((e.section as u8, wanted.is_empty()))
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        // Room between the cards and the scroll bar.
                        ui.set_max_width(ui.available_width() - 18.0);
                        let mut form = Form {
                            ui,
                            title: None,
                            hits: 0,
                            wanted,
                            boxed: false,
                        };
                        if form.wanted.is_empty() {
                            form.title = Some(e.section.name());
                            let s = e.section;
                            section(&mut form, &mut e, s, &mut app.actions);
                        } else {
                            for s in Section::ALL {
                                form.title = Some(s.name());
                                section(&mut form, &mut e, s, &mut app.actions);
                            }
                            if form.hits == 0 {
                                let text = tr("No setting with that name");
                                theme::empty(form.ui, text, "");
                            }
                        }
                    });
            });
    });
    if e.section == Section::Crawls && before != Section::Crawls {
        app.list_crawls();
    }
    // A crawl that is opened is shown at once, unless that would throw away changes.
    let opened = app.actions[waiting.min(app.actions.len())..]
        .iter()
        .any(|a| matches!(a, Action::Open(_) | Action::Continue(_)));
    if opened && e.unchanged(app, &built) {
        keep = false;
    }
    if keep && !modal.should_close() {
        app.settings = Some(e);
    }
}

pub fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Site => tr("Whole website"),
        Mode::List => tr("List of addresses"),
    }
}

/// The list to the left, in groups that open when their name is clicked.
const GROUPS: [&[Section]; 5] = [
    &[
        Section::Scope,
        Section::Robots,
        Section::Speed,
        Section::Limits,
        Section::Filters,
        Section::Rewrite,
    ],
    &[Section::Identity, Section::Login],
    &[Section::Content, Section::Searches, Section::Segments],
    &[Section::Checks, Section::Thresholds, Section::Words],
    &[
        Section::Crawls,
        Section::Appearance,
        Section::Assistants,
        Section::App,
    ],
];

fn group_name(group: usize) -> &'static str {
    match group {
        0 => tr("The crawl"),
        1 => tr("Asking the website"),
        2 => tr("Reading the pages"),
        3 => tr("Judging the pages"),
        _ => tr("General"),
    }
}

fn group_of(s: Section) -> usize {
    GROUPS.iter().position(|g| g.contains(&s)).unwrap_or(0)
}

/// The list of sections to the left.
fn section_list(e: &mut Editor, mistake: &Option<(Section, String)>, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 1.0;
    let wrong = |s: Section| mistake.as_ref().is_some_and(|(at, _)| *at == s);
    for (g, sections) in GROUPS.iter().enumerate() {
        let name = group_name(g);
        let open = e.open[g];
        let hidden_mistake = !open && sections.iter().any(|s| wrong(*s));
        if group_head(ui, g, name, open, hidden_mistake).clicked() {
            // One group is open at a time, so the list stays short. Opening one shows its first
            // section at once.
            e.open = [false; GROUPS.len()];
            e.open[g] = !open;
            if !open {
                e.section = sections[0];
                e.search.clear();
            }
        }
        if open {
            for &s in *sections {
                section_button(e, ui, s, 22.0, wrong(s));
            }
            ui.add_space(4.0);
        }
    }
}

/// A group's sign and name; the name of the open group is bold.
fn group_head(ui: &mut Ui, group: usize, name: &str, open: bool, mistake: bool) -> Response {
    let size = vec2(ui.available_width() - 8.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
    if ui.is_rect_visible(rect) {
        let p = theme::palette(ui);
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 4, p.sheet.lerp_to_gamma(p.tint, 0.7));
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                4,
                egui::Stroke::new(2.0, p.accent),
                egui::StrokeKind::Inside,
            );
        }
        let color = if open { p.title } else { p.text };
        group_sign(
            painter,
            egui::pos2(rect.left() + 13.0, rect.center().y),
            group,
            color,
        );
        let font = egui::TextStyle::Body.resolve(ui.style());
        let text = painter.layout_no_wrap(name.into(), font.clone(), color);
        let at = egui::pos2(rect.left() + 28.0, rect.center().y - text.size().y / 2.0);
        painter.galley(at, text.clone(), color);
        if open {
            // Twice, a hair apart: the open group's name is bold.
            painter.galley(at + vec2(0.4, 0.0), text, color);
        }
        if mistake {
            let at = egui::pos2(rect.right() - 10.0, rect.center().y);
            painter.text(at, egui::Align2::CENTER_CENTER, "!", font, p.bad);
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A small sign for each group of settings, drawn in `color` around `c`.
fn group_sign(painter: &egui::Painter, c: egui::Pos2, group: usize, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.4, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let line = |points: Vec<egui::Pos2>| {
        painter.add(egui::Shape::line(points, stroke));
    };
    match group {
        // The crawl: a globe.
        0 => {
            painter.circle_stroke(c, 6.5, stroke);
            painter.add(egui::Shape::ellipse_stroke(c, vec2(2.8, 6.5), stroke));
            line(vec![at(-6.5, 0.0), at(6.5, 0.0)]);
        }
        // Asking the website: a question going out and an answer coming back.
        1 => {
            line(vec![at(-6.5, -2.5), at(6.0, -2.5)]);
            line(vec![at(3.5, -5.0), at(6.0, -2.5), at(3.5, 0.0)]);
            line(vec![at(6.5, 2.5), at(-6.0, 2.5)]);
            line(vec![at(-3.5, 0.0), at(-6.0, 2.5), at(-3.5, 5.0)]);
        }
        // Reading the pages: a page with lines of text.
        2 => {
            line(vec![
                at(-5.0, -7.0),
                at(2.5, -7.0),
                at(5.0, -4.5),
                at(5.0, 7.0),
                at(-5.0, 7.0),
                at(-5.0, -7.0),
            ]);
            for y in [-2.5, 0.5, 3.5] {
                line(vec![at(-2.5, y), at(2.5, y)]);
            }
        }
        // Judging the pages: a tick in a ring.
        3 => {
            painter.circle_stroke(c, 6.5, stroke);
            line(vec![at(-3.2, 0.2), at(-0.8, 2.8), at(3.5, -2.6)]);
        }
        // General: three sliders.
        _ => {
            for (y, x) in [(-4.5, 2.0), (0.0, -2.5), (4.5, 1.0)] {
                line(vec![at(-6.5, y), at(6.5, y)]);
                painter.circle_filled(at(x, y), 2.0, color);
            }
        }
    }
}

fn section_button(e: &mut Editor, ui: &mut Ui, s: Section, indent: f32, mistake: bool) {
    let on = e.section == s && e.search.trim().is_empty();
    ui.horizontal(|ui| {
        ui.add_space(indent);
        let mut button = egui::Button::selectable(on, s.name())
            .min_size(vec2(ui.available_width() - 8.0, 26.0))
            .truncate()
            .right_text("");
        if mistake {
            let color = theme::palette(ui).bad;
            button = button.right_text(RichText::new("!").color(color));
        }
        if ui.add(button).accessible_name(s.name()).clicked() {
            e.section = s;
            e.search.clear();
        }
    });
}

/// The bottom row. Returns false when the window should close.
fn foot(
    app: &mut App,
    e: &mut Editor,
    built: &CrawlConfig,
    mistake: &Option<(Section, String)>,
    ui: &mut Ui,
) -> bool {
    let p = theme::palette(ui);
    let message = match mistake {
        Some((_, why)) => Some(RichText::new(why).color(p.bad)),
        None if app.running.is_some() => Some(theme::muted(
            ui,
            tr("The running crawl keeps its settings. Changes apply to the next one."),
        )),
        None => None,
    };
    let mut keep = true;
    // Larger buttons on the right, Save furthest right.
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().interact_size.y = 36.0;
        ui.spacing_mut().button_padding = vec2(18.0, 6.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        let size = egui::TextStyle::Button.resolve(ui.style()).size * 1.2;
        let ok = mistake.is_none();
        let (fill, color) = if ok {
            (p.accent, p.on_accent)
        } else {
            (p.line, p.muted)
        };
        let save_button = egui::Button::new(theme::strong(tr("Save")).size(size).color(color))
            .fill(fill)
            .stroke(egui::Stroke::NONE)
            .min_size(vec2(96.0, 36.0));
        if ui.add_enabled(ok, save_button).clicked() {
            save(app, e, built);
            keep = false;
        }
        let cancel = egui::Button::new(RichText::new(tr("Cancel")).size(size));
        if ui.add(cancel.min_size(vec2(96.0, 36.0))).clicked() {
            keep = false;
        }
        {
            let more =
                egui::containers::menu::MenuButton::new(RichText::new(tr("More")).size(size));
            more.ui(ui, |ui| {
                ui.spacing_mut().interact_size.y = 24.0;
                ui.spacing_mut().button_padding = vec2(4.0, 1.0);
                if ui.button(tr("Standard settings for crawling")).clicked() {
                    e.replace(CrawlConfig::default());
                }
                if ui.button(tr("Open a settings file…")).clicked() {
                    app.actions.push(Action::PickSettingsFile);
                }
                let file = egui::Button::new(tr("Save as a settings file…"));
                if ui
                    .add_enabled(mistake.is_none(), file)
                    .on_hover_text(tr("The same file works with the command line program"))
                    .clicked()
                {
                    app.actions
                        .push(Action::SaveSettingsFile(Box::new(built.clone())));
                }
            });
        }
        // On the same row, so that a message never moves the buttons.
        if let Some(text) = message {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(text).truncate());
            });
        }
    });
    keep
}

fn save(app: &mut App, e: &Editor, built: &CrawlConfig) {
    app.mode = e.mode;
    app.prefs.segments = e.kept_segments();
    let checks_changed = app.prefs.crawl.checks != built.checks;
    let words_changed = app.prefs.crawl.searches != built.searches;
    app.prefs.crawl = built.clone();
    app.prefs.language = e.language;
    app.prefs.theme = e.theme;
    app.prefs.accent = e.accent;
    app.prefs.assistant = e.assistant.clone();
    app.prefs.zoom = e.zoom;
    app.prefs.file_type = e.file_type;
    app.prefs.delimiter = e.delimiter;
    app.prefs.file_pattern = if e.file_pattern.trim().is_empty() {
        prefs::DEFAULT_PATTERN.into()
    } else {
        e.file_pattern.clone()
    };
    app.passwords = e
        .logins
        .iter()
        .filter(|l| !l.password.is_empty())
        .map(|l| (l.host.trim().to_ascii_lowercase(), l.password.clone()))
        .collect();
    app.save_prefs();
    if checks_changed && app.open.is_some() && !app.is_live() && app.checks_outdated() {
        app.notice(
            Tone::Info,
            tr("The findings on screen were made with the earlier check settings."),
        )
        .buttons
        .push((tr("Run checks again").into(), NoticeAction::RunChecks));
    }
    if words_changed && app.words_outdated() {
        if app.can_search_again() {
            app.notice(
                Tone::Info,
                tr("The words in the settings are not the ones looked for in this crawl."),
            )
            .buttons
            .push((
                tr("Search the saved pages").into(),
                NoticeAction::SearchAgain,
            ));
        } else {
            app.notice(
                Tone::Info,
                tr("The words in the settings are looked for in the next crawl. Press Start to crawl again."),
            );
        }
    }
}

fn section(f: &mut Form, e: &mut Editor, s: Section, actions: &mut Vec<Action>) {
    match s {
        Section::Scope => scope(f, e),
        Section::Robots => robots(f, e),
        Section::Speed => speed(f, e),
        Section::Limits => limits(f, e),
        Section::Filters => filters(f, e),
        Section::Rewrite => rewrite(f, e),
        Section::Identity => identity(f, e),
        Section::Login => login(f, e),
        Section::Content => content(f, e),
        Section::Searches => searches(f, e),
        Section::Segments => segments_section(f, e),
        Section::Checks => checks(f, e),
        Section::Thresholds => thresholds(f, e),
        Section::Words => words(f, e),
        // A list of its own, not settings to find.
        Section::Crawls => {}
        Section::Appearance => appearance_section(f, e),
        Section::Assistants => assistants(f, e, actions),
        Section::App => app_section(f, e),
    }
}

fn scope(f: &mut Form, e: &mut Editor) {
    let mode = &mut e.mode;
    let c = &mut e.cfg;
    f.card(
        tr("Where the crawl goes"),
        tr("Where it starts, and how far it may go from there."),
        |f| {
            f.row(
                tr("Kind of crawl"),
                tr("A whole website from its address, or only the addresses in a list."),
                |ui| pick(ui, "set-mode", mode, &[Mode::Site, Mode::List], mode_name),
            );
            // The help says what the choice that is made means.
            f.row(tr("Where to crawl"), scope_help(c.scope), |ui| {
                pick(ui, "set-scope", &mut c.scope, &SCOPES, scope_name)
            });
            f.switch(
                tr("Check external links"),
                tr("Ask other websites once if the address works. They are never crawled."),
                &mut c.check_external,
            );
        },
    );
    let d = &mut c.discovery;
    f.card(
        tr("Files the pages use"),
        tr("Crawl: ask for it, to see if it works. Save: list it, even if it isn't crawled."),
        |f| {
            kinds(
                f,
                tr("Files the pages use"),
                [
                    (tr("Images"), &mut d.images),
                    (tr("Style sheets"), &mut d.css),
                    (tr("Scripts"), &mut d.scripts),
                ],
            );
        },
    );
    f.card(
        tr("Other links between pages"),
        tr("Ordinary links are always followed. These are only followed if you want."),
        |f| {
            kinds(
                f,
                tr("Other links between pages"),
                [
                    (tr("Canonicals"), &mut d.canonicals),
                    (tr("Previous and next page"), &mut d.pagination),
                    (tr("Other languages (hreflang)"), &mut d.hreflang),
                    (
                        tr("Pages that send visitors on (meta refresh)"),
                        &mut d.meta_refresh,
                    ),
                    (tr("Pages within pages (iframe)"), &mut d.iframes),
                ],
            );
        },
    );
}

/// Kinds of addresses in a table, with a switch to crawl and one to save each.
fn kinds<const N: usize>(f: &mut Form, card: &str, rows: [(&str, &mut Switch); N]) {
    let names: Vec<&str> = rows.iter().map(|(name, _)| *name).collect();
    if !f.wants(&format!("{card} {}", names.join(" ")), "") {
        return;
    }
    let ui = &mut *f.ui;
    let p = theme::palette(ui);
    const COLUMN: f32 = 64.0;
    let columns = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui, usize)| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for column in [1, 0] {
                ui.allocate_ui_with_layout(
                    vec2(COLUMN, 24.0),
                    Layout::centered_and_justified(egui::Direction::TopDown),
                    |ui| add(ui, column),
                );
            }
        });
    };
    // The same room at the sides as the rows, so each name is right above its switches.
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(8, 0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                columns(ui, &mut |ui, column| {
                    let name = [tr("Crawl"), tr("Save")][column];
                    ui.label(theme::muted(ui, name).small());
                });
            });
        });
    let gap = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    for (i, (name, s)) in rows.into_iter().enumerate() {
        let shade = if i % 2 == 0 {
            p.sheet.lerp_to_gamma(p.line, 0.35)
        } else {
            egui::Color32::TRANSPARENT
        };
        egui::Frame::new()
            .fill(shade)
            .corner_radius(4)
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(name);
                    columns(ui, &mut |ui, column| {
                        if column == 0 {
                            let crawl = format!("{name}: {}", tr("Crawl"));
                            if toggle(ui, &mut s.crawl, &crawl).changed() && s.crawl {
                                s.store = true;
                            }
                        } else {
                            // What is crawled is always listed.
                            let save = format!("{name}: {}", tr("Save"));
                            ui.add_enabled_ui(!s.crawl, |ui| toggle(ui, &mut s.store, &save));
                        }
                    });
                });
            });
    }
    ui.spacing_mut().item_spacing.y = gap;
    ui.add_space(4.0);
}

/// A switch that slides between off and on.
fn toggle(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(36.0, 20.0), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, name));
    if ui.is_rect_visible(rect) {
        paint_toggle(
            ui,
            rect,
            *on,
            response.id,
            response.hovered(),
            response.has_focus(),
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn paint_toggle(ui: &Ui, rect: egui::Rect, on: bool, id: egui::Id, hot: bool, focus: bool) {
    let p = theme::palette(ui);
    let how_on = ui.ctx().animate_bool_responsive(id, on);
    let off = p.line.lerp_to_gamma(p.muted, 0.35);
    let mut track = off.lerp_to_gamma(p.accent, how_on);
    if !ui.is_enabled() {
        track = track.lerp_to_gamma(p.sheet, 0.55);
    } else if hot {
        track = track.lerp_to_gamma(p.text, 0.12);
    }
    let r = rect.height() / 2.0;
    let painter = ui.painter();
    painter.rect_filled(rect, r, track);
    if focus {
        painter.rect_stroke(
            rect.expand(2.0),
            r + 2.0,
            egui::Stroke::new(2.0, p.accent),
            egui::StrokeKind::Outside,
        );
    }
    let x = egui::lerp((rect.left() + r)..=(rect.right() - r), how_on);
    let knob = if ui.is_enabled() {
        egui::Color32::WHITE
    } else {
        egui::Color32::WHITE.gamma_multiply(0.7)
    };
    painter.circle_filled(egui::pos2(x, rect.center().y), r - 3.0, knob);
}

/// How far from the right the switch of a row starts: in line with the Save switches of the tables
/// (their row's room at the side, then half of a column, then half of a switch).
const SWITCH_FROM_RIGHT: f32 = 8.0 + 32.0 + 18.0;

/// A setting that is on or off: its name and help to the left, a switch to the right. All of
/// it can be clicked.
fn toggle_row(ui: &mut Ui, name: &str, help: &str, on: &mut bool) -> Response {
    let width = ui.available_width();
    let room = width - SWITCH_FROM_RIGHT - 24.0;
    let p = theme::palette(ui);
    let enabled = ui.is_enabled();
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let fade = |c: egui::Color32| if enabled { c } else { c.gamma_multiply(0.5) };
    let painter = ui.painter().clone();
    let title = painter.layout(name.into(), body, fade(p.text), room);
    let help = (!help.is_empty()).then(|| painter.layout(help.into(), small, fade(p.muted), room));
    let height = title.size().y + help.as_ref().map_or(0.0, |h| 3.0 + h.size().y);
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(width, height.max(22.0)), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, name));
    if ui.is_rect_visible(rect) {
        let top = rect.left_top();
        let title_height = title.size().y;
        painter.galley(top, title, p.text);
        if let Some(help) = help {
            painter.galley(top + vec2(0.0, title_height + 3.0), help, p.muted);
        }
        let switch = egui::Rect::from_min_size(
            egui::pos2(
                rect.right() - SWITCH_FROM_RIGHT,
                rect.top() + (title_height - 20.0).max(0.0) / 2.0,
            ),
            vec2(36.0, 20.0),
        );
        let hot = response.hovered();
        paint_toggle(ui, switch, *on, response.id, hot, response.has_focus());
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn robots(f: &mut Form, e: &mut Editor) {
    let c = &mut e.cfg;
    f.card(
        tr("What robots.txt decides"),
        tr("The file where a website says which addresses robots should leave alone."),
        |f| {
            let choices = [
                (
                    RobotsMode::Respect,
                    tr("Leaves out what the website asks robots to leave out, like search engines do."),
                ),
                (
                    RobotsMode::Ignore,
                    tr("The file isn't even read. Use this on your own websites, or with permission."),
                ),
                (
                    RobotsMode::Report,
                    tr("Crawls everything, and shows what search engines would not be allowed to read."),
                ),
            ];
            let names: Vec<&str> = choices.iter().map(|(m, _)| robots_name(*m)).collect();
            let helps: Vec<&str> = choices.iter().map(|(_, h)| *h).collect();
            if f.wants(&names.join(" "), &helps.join(" ")) {
                for (m, help) in choices {
                    if option_row(f.ui, robots_name(m), help, c.robots.mode == m).clicked() {
                        c.robots.mode = m;
                    }
                    f.ui.add_space(4.0);
                }
                f.ui.add_space(10.0);
            }
            f.row(
                tr("Name to look for in robots.txt"),
                tr("Use Googlebot, for example, to follow the same rules as Google."),
                |ui| ui.text_edit_singleline(&mut c.robots.user_agent_token),
            );
        },
    );
    f.card(
        tr("AI crawlers"),
        tr("Whether AI services such as ChatGPT, Claude and Perplexity can read the website."),
        |f| {
            f.switch(
                tr("Try the start page as each AI crawler"),
                tr("One request each at the start of the crawl, to see whether a firewall turns AI crawlers away. The requests carry the crawlers' names, so a firewall that checks where crawlers come from may take them for fake crawlers. Only for websites you look after."),
                &mut c.robots.try_ai_crawlers,
            );
        },
    );
    f.card(
        tr("Links marked nofollow"),
        tr("A page can ask robots not to follow some of its links."),
        |f| {
            f.switch(
                tr("Follow nofollow links within the website"),
                "",
                &mut c.follow_internal_nofollow,
            );
            f.switch(
                tr("Check nofollow links to other websites"),
                "",
                &mut c.follow_external_nofollow,
            );
        },
    );
}

/// One of a few choices: a row with a round mark, its name and its help. The chosen one is
/// coloured.
fn option_row(ui: &mut Ui, name: &str, help: &str, chosen: bool) -> Response {
    let p = theme::palette(ui);
    let width = ui.available_width();
    let room = width - 44.0 - 12.0;
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let painter = ui.painter().clone();
    let title = painter.layout(name.into(), body, p.text, room);
    let help = painter.layout(help.into(), small, p.muted, room);
    let height = 10.0 + title.size().y + 3.0 + help.size().y + 10.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), egui::Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, name));
    if ui.is_rect_visible(rect) {
        let hot = response.hovered();
        let (fill, edge) = if chosen {
            (p.sheet.lerp_to_gamma(p.accent, 0.10), p.accent)
        } else if hot {
            (p.sheet.lerp_to_gamma(p.tint, 0.7), p.line)
        } else {
            (p.sheet, p.line)
        };
        painter.rect(
            rect,
            8,
            fill,
            egui::Stroke::new(1.0, edge),
            egui::StrokeKind::Inside,
        );
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                8,
                egui::Stroke::new(2.0, p.accent),
                egui::StrokeKind::Inside,
            );
        }
        let mark = egui::pos2(rect.left() + 22.0, rect.top() + 10.0 + title.size().y / 2.0);
        if chosen {
            painter.circle_filled(mark, 8.0, p.accent);
            painter.circle_filled(mark, 3.5, p.on_accent);
        } else {
            painter.circle_stroke(mark, 7.5, egui::Stroke::new(1.5, p.muted));
        }
        let top = rect.left_top() + vec2(44.0, 10.0);
        let title_height = title.size().y;
        painter.galley(top, title, p.text);
        painter.galley(top + vec2(0.0, title_height + 3.0), help, p.muted);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn speed(f: &mut Form, e: &mut Editor) {
    let c = &mut e.cfg;
    f.card(
        tr("How fast"),
        tr("A faster crawl puts more load on the website."),
        |f| {
            f.number(
                tr("Requests at the same time"),
                tr("More is faster, but puts more load on the website."),
                "",
                &mut c.speed.concurrency,
                1..=200,
            );
            f.limit(
                tr("Requests per second"),
                tr("For each host."),
                &mut c.speed.max_requests_per_second,
                5.0,
                0.1..=1000.0,
            );
            f.switch(
                tr("Slow down when the website asks for it"),
                tr("The crawl slows down when the server is overloaded or answers “too many requests”, and speeds up again later."),
                &mut c.speed.auto_throttle,
            );
            f.number(
                tr("Longest wait the website can ask for"),
                "",
                tr("seconds"),
                &mut c.speed.max_retry_after_secs,
                0..=86_400,
            );
        },
    );
    f.card(
        tr("New tries"),
        tr("How many more times an address is asked for when it doesn't work the first time."),
        |f| {
            for (name, n) in [
                (
                    tr("New tries after a server error"),
                    &mut c.retries.server_error,
                ),
                (tr("New tries after no answer"), &mut c.retries.connection),
                (
                    tr("New tries after “too many requests”"),
                    &mut c.retries.rate_limited,
                ),
            ] {
                f.number(name, "", "", n, 0..=20);
            }
        },
    );
}

fn limits(f: &mut Form, e: &mut Editor) {
    let l = &mut e.cfg.limits;
    f.card(
        tr("When the crawl stops"),
        tr("Without a limit, the crawl goes on until it has found every address within its scope."),
        |f| {
            f.limit(
                tr("Number of addresses"),
                tr("The crawl ends when this many addresses have been requested."),
                &mut l.max_urls,
                1_000,
                1..=100_000_000,
            );
            f.limit(
                tr("Clicks from the start address"),
                tr("Pages further away than this are not crawled."),
                &mut l.max_depth,
                10,
                0..=10_000,
            );
        },
    );
    f.card(
        tr("Each address"),
        tr("How long to wait for an answer and how much of it to read."),
        |f| {
            f.number(
                tr("Wait for an answer"),
                tr("An address that takes longer counts as not answering."),
                tr("seconds"),
                &mut l.timeout_secs,
                1..=600,
            );
            f.number(
                tr("Redirects in a row"),
                tr("Longer chains are not followed to the end."),
                "",
                &mut l.max_redirects,
                0..=100,
            );
            let mut mb = l.max_page_bytes.div_ceil(1 << 20);
            f.number(
                tr("Read at most this much of each address"),
                tr("The rest of a larger file is left unread."),
                "MB",
                &mut mb,
                1..=1_024,
            );
            if mb != l.max_page_bytes.div_ceil(1 << 20) {
                l.max_page_bytes = mb << 20;
            }
            f.number(
                tr("Links per page"),
                tr("Links after these on a page are not followed."),
                "",
                &mut l.max_links_per_page,
                1..=1_000_000,
            );
            f.number(
                tr("Characters in an address"),
                tr("Longer addresses are left out."),
                "",
                &mut l.max_url_length,
                10..=100_000,
            );
        },
    );
}

fn filters(f: &mut Form, e: &mut Editor) {
    f.list_card(
        tr("Only crawl addresses that match"),
        tr("Regular expressions, one per line. Empty means everything. Example: /blog/"),
        &mut e.include,
    );
    f.list_card(
        tr("Leave out addresses that match"),
        tr("Regular expressions, one per line. Example: \\?sort="),
        &mut e.exclude,
    );
}

fn rewrite(f: &mut Form, e: &mut Editor) {
    f.card(
        tr("Tidy addresses"),
        tr("Parts of addresses that make the same page look like many."),
        |f| {
            f.list(
                tr("Remove these parameters"),
                tr("Names of query parameters, one per line. Example: sessionid"),
                &mut e.remove,
            );
            f.switch(
                tr("Keep what comes after #"),
                tr("Search engines ignore it, so it is normally removed."),
                &mut e.cfg.rewrite.keep_fragment,
            );
        },
    );
    f.card_block(
        tr("Find and replace"),
        tr("Applied to every address that is found, in this order. The left field is a regular expression."),
        |ui| {
            let list = &mut e.cfg.rewrite.regex_replace;
            if list.is_empty() {
                ui.label(theme::muted(ui, tr("Nothing is replaced.")).small());
                ui.add_space(4.0);
            }
            let mut remove = None;
            for (i, r) in list.iter_mut().enumerate() {
                pair_row(ui, |ui, width| {
                    ui.add(
                        egui::TextEdit::singleline(&mut r.pattern)
                            .hint_text(tr("Find"))
                            .desired_width(width),
                    )
                    .accessible_name(tr("Find"));
                    ui.label(theme::muted(ui, "→"));
                    ui.add(
                        egui::TextEdit::singleline(&mut r.replacement)
                            .hint_text(tr("Replace with"))
                            .desired_width(width),
                    )
                    .accessible_name(tr("Replace with"));
                    if remove_button(ui) {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                list.remove(i);
            }
            if ui.button(tr("Add a replacement")).clicked() {
                list.push(RegexReplace {
                    pattern: String::new(),
                    replacement: String::new(),
                });
            }
        },
    );
}

/// A row of fields that share the width, striped like the other lists in the settings.
fn pair_row(ui: &mut Ui, add: impl FnOnce(&mut Ui, f32)) {
    let p = theme::palette(ui);
    egui::Frame::new()
        .fill(p.sheet.lerp_to_gamma(p.line, 0.35))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                // Two fields, the sign between them and the remove button.
                let width = ((ui.available_width() - 28.0 - 40.0) / 2.0).max(80.0);
                add(ui, width);
            });
        });
    ui.add_space(6.0);
}

fn identity(f: &mut Form, e: &mut Editor) {
    let r = &mut e.cfg.request;
    f.card(
        tr("How SpiderCraft introduces itself"),
        tr("What the website is told about who is asking."),
        |f| {
            f.block(
                tr("Browser name (user agent)"),
                tr("What SpiderCraft calls itself when it asks for a page. Some websites answer differently depending on it."),
                |ui| {
                    ui.add(egui::TextEdit::singleline(&mut r.user_agent).desired_width(f32::INFINITY))
                        .accessible_name(tr("Browser name (user agent)"));
                },
            );
            f.row(tr("Cookies"), "", |ui| {
                let all = [
                    CookieMode::Session,
                    CookieMode::Persistent,
                    CookieMode::None,
                ];
                pick(ui, "cookies", &mut r.cookies, &all, |c| match c {
                    CookieMode::Session => tr("Only within a redirect"),
                    CookieMode::Persistent => tr("Keep during the crawl"),
                    CookieMode::None => tr("Never send cookies"),
                })
            });
        },
    );
    f.card_block(
        tr("Extra request headers"),
        tr("Sent with every request, also to other websites whose links are checked. They are saved with the crawl, so don't put passwords here."),
        |ui| {
            if e.headers.is_empty() {
                ui.label(theme::muted(ui, tr("No extra headers are sent.")).small());
                ui.add_space(4.0);
            }
            let mut remove = None;
            for (i, (name, value)) in e.headers.iter_mut().enumerate() {
                pair_row(ui, |ui, width| {
                    ui.add(
                        egui::TextEdit::singleline(name)
                            .hint_text(tr("Name"))
                            .desired_width(width),
                    )
                    .accessible_name(tr("Name"));
                    ui.label(theme::muted(ui, ":"));
                    ui.add(
                        egui::TextEdit::singleline(value)
                            .hint_text(tr("Value"))
                            .desired_width(width),
                    )
                    .accessible_name(tr("Value"));
                    if remove_button(ui) {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                e.headers.remove(i);
            }
            if ui.button(tr("Add a header")).clicked() {
                e.headers.push(Default::default());
            }
        },
    );
}

fn login(f: &mut Form, e: &mut Editor) {
    f.card_block(
        tr("Websites that ask for a name and password"),
        tr("For the browser's own login box, common on test websites (HTTP basic authentication). The password is kept in memory until SpiderCraft closes and is never saved."),
        |ui| {
            if e.logins.is_empty() {
                ui.label(theme::muted(ui, tr("No logins yet.")).small());
                ui.add_space(4.0);
            }
            let mut remove = None;
            for (i, l) in e.logins.iter_mut().enumerate() {
                pair_row(ui, |ui, width| {
                    // The host gets the half, the name and the password a quarter each.
                    let quarter = (width - ui.spacing().item_spacing.x) / 2.0;
                    ui.add(
                        egui::TextEdit::singleline(&mut l.host)
                            .hint_text(tr("Host, for example test.example.com"))
                            .desired_width(width),
                    )
                    .accessible_name(tr("Host, for example test.example.com"));
                    ui.add_space(8.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut l.user)
                            .hint_text(tr("User name"))
                            .desired_width(quarter),
                    )
                    .accessible_name(tr("User name"));
                    let hint = if l.env.is_empty() {
                        tr("Password").to_string()
                    } else {
                        format!("${}", l.env)
                    };
                    ui.add(
                        egui::TextEdit::singleline(&mut l.password)
                            .password(true)
                            .hint_text(hint)
                            .desired_width(quarter),
                    )
                    .accessible_name(tr("Password"));
                    if remove_button(ui) {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                e.logins.remove(i);
            }
            if ui.button(tr("Add a login")).clicked() {
                e.logins.push(Login {
                    host: String::new(),
                    user: String::new(),
                    password: String::new(),
                    env: String::new(),
                });
            }
        },
    );
}

fn content(f: &mut Form, e: &mut Editor) {
    f.card(
        tr("Saved pages"),
        tr("A copy of each page, kept with the crawl."),
        |f| {
            f.switch(
                tr("Save the source of pages"),
                tr("Makes it possible to read each page's HTML afterwards. The crawl takes more space."),
                &mut e.cfg.content.save_source,
            );
        },
    );
    f.card(
        tr("What counts as content"),
        tr("Used when words are counted and pages are compared, so that menus and footers don't make all pages look alike."),
        |f| {
            f.list(
                tr("Parts that count as content"),
                tr("CSS selectors, one per line, used when words are counted and pages compared. Empty means the whole page."),
                &mut e.count_in,
            );
            f.list(
                tr("Parts to leave out"),
                tr("CSS selectors, one per line. Menus and footers are the same on every page."),
                &mut e.count_out,
            );
        },
    );
    f.card(
        tr("Texts that should not be there"),
        tr("Pages with one of these are reported."),
        |f| {
            f.list(
                tr("Filler texts"),
                tr("Phrases that should never be published, one per line."),
                &mut e.placeholders,
            );
        },
    );
}

fn place_name(p: SearchPlace) -> &'static str {
    match p {
        SearchPlace::Text => tr("In all visible text"),
        SearchPlace::TextWithoutLinks => tr("In visible text, except links"),
        SearchPlace::Content => tr("In what counts as content"),
        SearchPlace::Part => tr("In a certain part"),
        SearchPlace::Source => tr("In the source (HTML)"),
    }
}

fn searches(f: &mut Form, e: &mut Editor) {
    f.block(
        tr("Look for these on every page"),
        tr("One row for each word or phrase. The results get their own view, with the text around each match, and can be exported."),
        |ui| {
            ui.add_space(6.0);
            let list = &mut e.cfg.searches;
            // An empty card from the start, so that nothing has to be added first. An empty
            // word is not kept when the settings are saved.
            if list.is_empty() && e.many.is_none() {
                list.push(SearchRule::default());
            }
            let mut remove = None;
            let last = list.len().wrapping_sub(1);
            for (i, s) in list.iter_mut().enumerate() {
                let focus = i == last && std::mem::take(&mut e.new_word);
                ui.push_id(i, |ui| one_search(ui, s, focus).then(|| remove = Some(i)));
            }
            if let Some(i) = remove {
                list.remove(i);
            }
            if let Some(text) = &mut e.many {
                let mut close = false;
                card(ui, None, |ui| {
                    caption(ui, tr("One word or phrase per line"));
                    egui::ScrollArea::vertical()
                        .id_salt("many")
                        .max_height(180.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(text)
                                    .id_salt("many")
                                    .desired_rows(6)
                                    .desired_width(f32::INFINITY),
                            )
                            .accessible_name(tr("One word or phrase per line"));
                        });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let new = lines(text);
                        if theme::primary(ui, !new.is_empty(), tr("Add these")).clicked() {
                            list.retain(|s| !s.find.trim().is_empty());
                            for find in new {
                                let known = list.iter().any(|s| s.find == find);
                                if !known {
                                    list.push(SearchRule {
                                        find,
                                        ..Default::default()
                                    });
                                }
                            }
                            close = true;
                        }
                        close |= ui.button(tr("Close")).clicked();
                    });
                });
                if close {
                    e.many = None;
                }
            }
            ui.horizontal(|ui| {
                let room = list.len() < MAX_SEARCHES;
                if theme::primary(ui, room, tr("Add a word or phrase")).clicked() {
                    list.push(SearchRule::default());
                    e.new_word = true;
                }
                let many = egui::Button::new(tr("Add many…"));
                if ui.add_enabled(room && e.many.is_none(), many).clicked() {
                    e.many = Some(String::new());
                }
                let count = fill(
                    tr("{n} of {most}"),
                    &[("n", &list.len().to_string()), ("most", &MAX_SEARCHES.to_string())],
                );
                ui.label(theme::muted(ui, count).small());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !list.is_empty() && ui.button(tr("Remove all")).clicked() {
                        list.clear();
                    }
                });
            });
        },
    );
}

fn segments_section(f: &mut Form, e: &mut Editor) {
    f.block(
        tr("Groups of addresses"),
        tr("Give pages of one kind, such as products or the blog, a name and a color. A segment holds the addresses that contain its text, or match its pattern; an address can be in several. They show as labels in every view and in exports, beside each finding, and in a view of their own."),
        |ui| {
            ui.add_space(6.0);
            let list = &mut e.segments;
            let room = list.len() < segments::MAX;
            let add = |list: &mut Vec<Segment>| {
                let hue = segments::HUES[list.len() % segments::HUES.len()];
                list.push(Segment {
                    hue,
                    ..Default::default()
                });
            };
            // An empty card from the start; it is not kept unless something is written in it.
            if list.is_empty() {
                add(list);
            }
            let mut remove = None;
            for (i, s) in list.iter_mut().enumerate() {
                ui.push_id(("segment", i), |ui| {
                    one_segment(ui, s).then(|| remove = Some(i))
                });
            }
            if let Some(i) = remove {
                list.remove(i);
            }
            ui.horizontal(|ui| {
                if theme::primary(ui, room, tr("Add a segment")).clicked() {
                    add(list);
                }
                let count = fill(
                    tr("{n} of {most}"),
                    &[("n", &list.len().to_string()), ("most", &segments::MAX.to_string())],
                );
                ui.label(theme::muted(ui, count).small());
            });
        },
    );
}

/// A small name above a field.
fn caption(ui: &mut Ui, text: &str) {
    let text = theme::muted(ui, text);
    ui.label(text.small());
}

/// A card that holds one word or one segment, with a stripe in a colour on its left side.
fn card<R>(ui: &mut Ui, stripe: Option<egui::Color32>, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = theme::palette(ui);
    let inner = egui::Frame::new()
        .fill(p.sheet)
        .stroke(egui::Stroke::new(1.0, p.line))
        .corner_radius(10)
        .inner_margin(egui::Margin {
            left: if stripe.is_some() { 20 } else { 14 },
            right: 12,
            top: 10,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    if let Some(color) = stripe {
        let r = inner.response.rect.shrink(1.0);
        let bar = egui::Rect::from_min_max(r.min, egui::pos2(r.left() + 6.0, r.bottom()));
        let corners = egui::CornerRadius {
            nw: 9,
            sw: 9,
            ne: 0,
            se: 0,
        };
        ui.painter().rect_filled(bar, corners, color);
    }
    ui.add_space(8.0);
    inner.inner
}

/// A drawn × that removes what it is beside.
pub(crate) fn remove_button(ui: &mut Ui) -> bool {
    let p = theme::palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr("Remove")));
    let hot = response.hovered() || response.has_focus();
    let painter = ui.painter();
    if hot {
        painter.rect_filled(rect, 6, p.tint);
    }
    let color = if hot { p.bad } else { p.muted };
    let (c, d, stroke) = (rect.center(), 5.0, egui::Stroke::new(1.8, color));
    painter.line_segment([c + vec2(-d, -d), c + vec2(d, d)], stroke);
    painter.line_segment([c + vec2(-d, d), c + vec2(d, -d)], stroke);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr("Remove"))
        .clicked()
}

/// The fields of one segment. Returns true if it should be removed.
fn one_segment(ui: &mut Ui, s: &mut Segment) -> bool {
    let mut remove = false;
    let color = segments::color(ui, s.hue);
    card(ui, Some(color), |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                caption(ui, tr("Name"));
                ui.add(
                    egui::TextEdit::singleline(&mut s.name)
                        .hint_text(tr("For example: Blog"))
                        .desired_width(200.0),
                )
                .accessible_name(tr("Name of the segment"));
            });
            ui.add_space(14.0);
            ui.vertical(|ui| {
                caption(ui, tr("Color"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    for (hue, name) in segments::hues() {
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::click());
                        let on = s.hue == hue;
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name)
                        });
                        let painter = ui.painter();
                        painter.circle_filled(rect.center(), 8.0, segments::color(ui, hue));
                        if on {
                            let ring = egui::Stroke::new(1.5, theme::palette(ui).text);
                            painter.circle_stroke(rect.center(), 10.5, ring);
                        }
                        if response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(name)
                            .clicked()
                        {
                            s.hue = hue;
                        }
                    }
                    any_colour(ui, &mut s.hue);
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                remove = remove_button(ui);
            });
        });
        ui.add_space(6.0);
        caption(ui, tr("Address contains"));
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 130.0).clamp(160.0, 460.0);
            let hint = if s.pattern {
                "/(shop|store)/"
            } else {
                "/products/"
            };
            let simple = !s.use_rules;
            ui.add_enabled(
                simple,
                egui::TextEdit::singleline(&mut s.contains)
                    .hint_text(hint)
                    .desired_width(width),
            )
            .accessible_name(tr("Address contains"));
            ui.add_enabled(simple, egui::Checkbox::new(&mut s.pattern, tr("Pattern")))
                .on_hover_text(tr("A regular expression, for example /(shop|store)/"));
            let rules = ui
                .checkbox(&mut s.use_rules, tr("Rules"))
                .on_hover_text(tr(
                    "Choose the addresses by what the crawl found about them: title, response code, words and more",
                ));
            if rules.changed() && s.use_rules && s.groups.is_empty() {
                // What was written so far becomes the first rule.
                let first = segments::Rule {
                    op: if s.pattern {
                        segments::Op::Matches
                    } else {
                        segments::Op::Contains
                    },
                    value: s.contains.trim().to_string(),
                    ..Default::default()
                };
                s.groups.push(vec![first]);
            }
            let name = s.name.trim();
            if !name.is_empty() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    segments::label(ui, name, color);
                    caption(ui, tr("Shown as"));
                });
            }
        });
        if s.use_rules {
            ui.add_space(8.0);
            caption(ui, tr("Rules"));
            crate::rule_editor::rules(ui, &mut s.groups);
        }
    });
    remove
}

/// A round button with every colour, which opens a strip to choose any colour from.
fn any_colour(ui: &mut Ui, hue: &mut u16) {
    let p = theme::palette(ui);
    let own = !segments::HUES.contains(hue);
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::click());
    let about = tr("Any other color");
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, own, about));
    let c = rect.center();
    // A wheel of hues, with the chosen colour in the middle when it is an own one.
    let mut wheel = egui::Mesh::default();
    let middle = if own {
        segments::color(ui, *hue)
    } else {
        p.sheet
    };
    wheel.colored_vertex(c, middle);
    for i in 0..=24u16 {
        let a = f32::from(i) / 24.0 * std::f32::consts::TAU;
        let color = segments::color(ui, (i * 15) % 360);
        wheel.colored_vertex(c + vec2(a.cos(), a.sin()) * 8.0, color);
        if i > 0 {
            wheel.add_triangle(0, u32::from(i), u32::from(i) + 1);
        }
    }
    ui.painter().add(wheel);
    if own {
        let ring = egui::Stroke::new(1.5, p.text);
        ui.painter().circle_stroke(c, 10.5, ring);
    }
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(about);
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.label(theme::muted(ui, about).small());
            let mut chosen = Some(*hue);
            appearance::hue_strip(ui, &mut chosen, ui.visuals().dark_mode);
            if let Some(h) = chosen {
                *hue = h;
            }
        });
}

/// The fields of one search. Returns true if it should be removed.
fn one_search(ui: &mut Ui, s: &mut SearchRule, focus: bool) -> bool {
    let mut remove = false;
    card(ui, None, |ui| {
        let width = ui.available_width();
        ui.horizontal(|ui| {
            let gap = ui.spacing().item_spacing.x;
            let name_width = 200.0;
            let find_width = (width - name_width - 28.0 - 2.0 * gap).max(160.0);
            ui.vertical(|ui| {
                ui.set_width(find_width);
                caption(ui, tr("Word or phrase"));
                let field = ui
                    .add(
                        egui::TextEdit::singleline(&mut s.find)
                            .id_salt("find")
                            .hint_text(tr("For example: free delivery"))
                            .desired_width(find_width),
                    )
                    .accessible_name(tr("Word or phrase"));
                if focus {
                    field.request_focus();
                }
            });
            ui.vertical(|ui| {
                ui.set_width(name_width);
                caption(ui, tr("Name in lists (optional)"));
                ui.add(
                    egui::TextEdit::singleline(&mut s.name)
                        .id_salt("name")
                        .hint_text(tr("The word itself"))
                        .desired_width(name_width),
                )
                .accessible_name(tr("Name in lists (optional)"));
            });
            remove = remove_button(ui);
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                caption(ui, tr("Which pages to list"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (missing, name) in
                        [(false, tr("Pages with it")), (true, tr("Pages without it"))]
                    {
                        if ui
                            .add(egui::Button::selectable(s.missing == missing, name))
                            .clicked()
                        {
                            s.missing = missing;
                        }
                    }
                });
            });
            ui.add_space(14.0);
            ui.vertical(|ui| {
                caption(ui, tr("Where to look"));
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("place")
                        .selected_text(place_name(s.place))
                        .width(200.0)
                        .show_ui(ui, |ui| {
                            for p in [
                                SearchPlace::Text,
                                SearchPlace::TextWithoutLinks,
                                SearchPlace::Content,
                                SearchPlace::Part,
                                SearchPlace::Source,
                            ] {
                                ui.selectable_value(&mut s.place, p, place_name(p));
                            }
                        })
                        .response
                        .accessible_name(tr("Where to look"));
                    if s.place == SearchPlace::Part {
                        ui.add(
                            egui::TextEdit::singleline(&mut s.selector)
                                .id_salt("part")
                                .hint_text(tr("CSS selector, for example main or .price"))
                                .desired_width(240.0),
                        )
                        .accessible_name(tr("CSS selector, for example main or .price"));
                    }
                });
            });
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut s.whole_words, tr("Whole words only"))
                .on_hover_text(tr("Looking for “art” then doesn't find “start”"));
            ui.add_space(8.0);
            ui.checkbox(&mut s.match_case, tr("Same capital letters"));
            ui.add_space(8.0);
            ui.checkbox(&mut s.pattern, tr("Regular expression"))
                .on_hover_text(tr("For people who know patterns. Example: \\d+ kr"));
        });
    });
    remove
}

fn checks(f: &mut Form, e: &mut Editor) {
    f.card(
        tr("How the checks judge"),
        "",
        |f| {
            f.switch(
                tr("Only judge pages that can be indexed"),
                tr("Titles, descriptions, headings and content don't matter on pages that search engines leave out."),
                &mut e.cfg.checks.only_indexable,
            );
        },
    );
    let mut seen = HashSet::new();
    for view in View::ALL {
        let Some(category) = view.checks().filter(|c| seen.insert(*c)) else {
            continue;
        };
        let group: Vec<_> = rules::CHECKS
            .iter()
            .filter(|c| c.category() == category)
            .filter(|c| {
                f.wanted.is_empty()
                    || views::check_name(c.id).to_lowercase().contains(&f.wanted)
                    || view.name().to_lowercase().contains(&f.wanted)
            })
            .collect();
        if group.is_empty() || !f.wants(&f.wanted.clone(), "") {
            continue;
        }
        let overrides = &mut e.cfg.checks.overrides;
        let is_on = |o: &BTreeMap<String, Override>, id: &str| {
            o.get(id).and_then(|o| o.enabled).unwrap_or(true)
        };
        let set_on = |o: &mut BTreeMap<String, Override>, id: &str, on: bool| {
            let mut x = o.get(id).cloned().unwrap_or_default();
            x.enabled = (!on).then_some(false);
            if x == Override::default() {
                o.remove(id);
            } else {
                o.insert(id.into(), x);
            }
        };
        let p = theme::palette(f.ui);
        egui::Frame::new()
            .fill(p.sheet)
            .stroke(egui::Stroke::new(1.0, p.line))
            .corner_radius(10)
            .inner_margin(egui::Margin {
                left: 14,
                right: 14,
                top: 12,
                bottom: 10,
            })
            .show(f.ui, |ui| {
                ui.set_width(ui.available_width());
                let on = group.iter().filter(|c| is_on(overrides, c.id)).count();
                ui.horizontal(|ui| {
                    ui.label(theme::strong(view.name()).size(15.0));
                    let count = fill(
                        tr("{n} of {most} on"),
                        &[("n", &on.to_string()), ("most", &group.len().to_string())],
                    );
                    ui.label(theme::muted(ui, count).small());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let all_off = egui::Button::new(tr("All off")).small();
                        if ui.add_enabled(on > 0, all_off).clicked() {
                            for c in &group {
                                set_on(overrides, c.id, false);
                            }
                        }
                        let all_on = egui::Button::new(tr("All on")).small();
                        if ui.add_enabled(on < group.len(), all_on).clicked() {
                            for c in &group {
                                set_on(overrides, c.id, true);
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, c) in group.iter().enumerate() {
                    let name = views::check_name(c.id);
                    let mut o = overrides.get(c.id).cloned().unwrap_or_default();
                    let before = o.clone();
                    let mut on = o.enabled.unwrap_or(true);
                    let mut kind = o.kind.unwrap_or(c.kind);
                    let mut priority = o.priority.unwrap_or(c.priority);
                    let shade = if i % 2 == 1 {
                        p.sheet.lerp_to_gamma(p.line, 0.35)
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let row = egui::Frame::new()
                        .fill(shade)
                        .corner_radius(4)
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut on, name);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.add_enabled_ui(on, |ui| {
                                        egui::ComboBox::from_id_salt(("priority", c.id))
                                            .selected_text(priority_name(priority.as_str()))
                                            .width(150.0)
                                            .show_ui(ui, |ui| {
                                                for p in [
                                                    Priority::High,
                                                    Priority::Medium,
                                                    Priority::Low,
                                                ] {
                                                    ui.selectable_value(
                                                        &mut priority,
                                                        p,
                                                        priority_name(p.as_str()),
                                                    );
                                                }
                                            })
                                            .response
                                            .accessible_name(format!("{name}: {}", tr("Priority")));
                                    });
                                    ui.add_enabled_ui(on, |ui| {
                                        let color = match kind {
                                            Kind::Issue => p.bad,
                                            Kind::Warning => p.notice,
                                            _ => p.accent,
                                        };
                                        let shown =
                                            RichText::new(kind_name(kind.as_str())).color(color);
                                        egui::ComboBox::from_id_salt(("kind", c.id))
                                            .selected_text(shown)
                                            .width(112.0)
                                            .show_ui(ui, |ui| {
                                                for k in
                                                    [Kind::Issue, Kind::Warning, Kind::Opportunity]
                                                {
                                                    ui.selectable_value(
                                                        &mut kind,
                                                        k,
                                                        kind_name(k.as_str()),
                                                    );
                                                }
                                            })
                                            .response
                                            .accessible_name(format!("{name}: {}", tr("Type")));
                                    });
                                });
                            });
                        });
                    // What the check looks for, in plain words, when the pointer rests on the row.
                    let what = views::check_what(c.id);
                    if !what.is_empty() {
                        row.response.on_hover_text(what);
                    }
                    o.enabled = (!on).then_some(false);
                    o.kind = (kind != c.kind).then_some(kind);
                    o.priority = (priority != c.priority).then_some(priority);
                    if o != before {
                        overrides.insert(c.id.into(), o);
                    }
                }
            });
        f.ui.add_space(12.0);
    }
}

fn thresholds(f: &mut Form, e: &mut Editor) {
    let t = &mut e.cfg.checks.thresholds;
    let (chars, px) = (tr("characters"), tr("pixels"));
    let most = 0..=1_000_000;
    f.card(
        tr("Titles"),
        tr("A title outside these limits is reported."),
        |f| {
            f.range(
                tr("Title length"),
                tr("The fewest and the most characters in a title."),
                chars,
                &mut t.title_min_chars,
                &mut t.title_max_chars,
                most.clone(),
            );
            f.range(
                tr("Title width"),
                tr("How wide the title is in search results, in pixels."),
                px,
                &mut t.title_min_px,
                &mut t.title_max_px,
                most.clone(),
            );
        },
    );
    f.card(
        tr("Descriptions"),
        tr("A description outside these limits is reported."),
        |f| {
            f.range(
                tr("Description length"),
                tr("The fewest and the most characters in a description."),
                chars,
                &mut t.description_min_chars,
                &mut t.description_max_chars,
                most.clone(),
            );
            f.range(
                tr("Description width"),
                tr("How wide the description is in search results, in pixels."),
                px,
                &mut t.description_min_px,
                &mut t.description_max_px,
                most.clone(),
            );
        },
    );
    f.card(tr("Text on the page"), "", |f| {
        f.number(
            tr("Longest heading"),
            "",
            chars,
            &mut t.heading_max_chars,
            most.clone(),
        );
        f.number(
            tr("Longest alternative text"),
            tr("The text that describes an image."),
            chars,
            &mut t.alt_max_chars,
            most.clone(),
        );
        f.number(
            tr("Fewest words on a page"),
            tr("Pages with fewer words are reported as thin."),
            "",
            &mut t.min_words,
            most.clone(),
        );
        f.number(
            tr("Most words on a page that looks like “not found”"),
            tr("A short page that says it found nothing, but answers 200."),
            "",
            &mut t.soft_404_max_words,
            most.clone(),
        );
    });
    f.card(tr("Addresses and links"), "", |f| {
        f.number(
            tr("Longest address"),
            "",
            chars,
            &mut t.url_max_chars,
            most.clone(),
        );
        f.number(
            tr("Most clicks from the start address"),
            tr("Pages further away are hard to find."),
            "",
            &mut t.max_depth,
            most.clone(),
        );
        f.number(
            tr("Most links within the website on a page"),
            "",
            "",
            &mut t.max_internal_links,
            most.clone(),
        );
        f.number(
            tr("Most links to other websites on a page"),
            "",
            "",
            &mut t.max_external_links,
            most.clone(),
        );
    });
    f.card(tr("File sizes"), tr("Larger files make pages slow."), |f| {
        for (name, bytes) in [
            (tr("Largest image"), &mut t.max_image_bytes),
            (tr("Largest page"), &mut t.max_document_bytes),
        ] {
            let before = bytes.div_ceil(1024);
            let mut kb = before;
            f.number(name, "", "kB", &mut kb, 1..=10_000_000);
            if kb != before {
                *bytes = kb * 1024;
            }
        }
    });
}

fn words(f: &mut Form, e: &mut Editor) {
    f.list_card(
        tr("Link texts that say nothing"),
        tr("Links with exactly these texts are reported, one per line."),
        &mut e.anchors,
    );
    f.list_card(
        tr("Texts on “not found” pages"),
        tr("A page with one of these that still answers as if it worked is reported."),
        &mut e.not_found,
    );
    f.list_card(
        tr("Tracking parameters"),
        tr("Names in addresses that only exist to follow visitors. A star matches any ending."),
        &mut e.tracking,
    );
}

fn appearance_section(f: &mut Form, e: &mut Editor) {
    f.card_block(
        tr("Light or dark"),
        tr("You see the change at once. Cancel takes it back."),
        |ui| appearance::themes(ui, &mut e.theme, e.accent),
    );
    f.card_block(
        tr("Accent color"),
        tr("For the main button, links, bars and what is selected. Colors with a meaning, such as red for errors, stay as they are."),
        |ui| appearance::accents(ui, &mut e.accent),
    );
    let mut percent = (e.zoom * 100.0).round() as u32;
    f.card(tr("Size"), "", |f| {
        f.number(
            tr("Size of text and buttons"),
            tr("Ctrl and plus or minus do the same."),
            "%",
            &mut percent,
            50..=300,
        );
    });
    e.zoom = percent as f32 / 100.0;
}

fn assistants(f: &mut Form, e: &mut Editor, actions: &mut Vec<Action>) {
    f.card(
        tr("Let an AI assistant use SpiderCraft"),
        tr("An assistant that speaks MCP, for example Claude, can crawl websites and read the results for you. It starts SpiderCraft by itself in the background, so this window doesn't have to be open. Its crawls show up under Crawls."),
        |f| {
            f.block(
                tr("Connect an assistant"),
                tr("Copy the text, paste it into the assistant's settings for MCP servers and restart the assistant. To disconnect it, remove the text there."),
                assistant::connect,
            );
        },
    );
    let c = &mut e.assistant;
    f.card(
        tr("What the assistant may do"),
        tr("It follows your crawl settings; these set its own limits."),
        |f| {
            f.block(
                tr("Folder for the assistant's files"),
                tr("The only folder where it can save exports. It never replaces a file, and it can't open any files."),
                |ui| {
                    ui.horizontal(|ui| {
                        if ui.button(tr("Choose…")).clicked() {
                            actions.push(Action::PickAssistantFolder);
                        }
                        let standard = egui::Button::new(tr("Standard folder"));
                        if ui.add_enabled(c.folder.is_some(), standard).clicked() {
                            c.folder = None;
                        }
                        let folder = assistant::folder(c).display().to_string();
                        let folder = theme::without_home(&folder);
                        ui.add(egui::Label::new(folder).truncate());
                    });
                },
            );
            f.number(
                tr("Most addresses in one crawl"),
                tr("A crawl the assistant starts ends here. Otherwise it follows your settings, also for robots.txt."),
                "",
                &mut c.max_addresses,
                1..=1_000_000,
            );
            f.number(
                tr("Longest reply"),
                tr("Longer replies are refused, and the assistant is asked to fetch fewer rows at a time."),
                "kB",
                &mut c.reply_kb,
                10..=5_000,
            );
        },
    );
    f.card_block(
        tr("What you share"),
        tr("What the assistant reads from a crawl is sent to the company behind it. Passwords and your own request headers are never given to it."),
        |_| {},
    );
}

/// A small picture of a language's flag, made once and kept.
fn flag(ctx: &egui::Context, l: Language) -> Option<egui::Image<'static>> {
    if l == Language::System {
        return None;
    }
    const W: usize = 40;
    const H: usize = 26;
    let id = egui::Id::unique(("flag", l as u8));
    let texture = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id));
    let texture = texture.unwrap_or_else(|| {
        let image = egui::ColorImage::new(
            [W, H],
            (0..W * H)
                .map(|i| flag_pixel(l, i % W, i / W, W, H))
                .collect(),
        );
        let t = ctx.load_texture("flag", image, egui::TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    Some(egui::Image::from_texture((texture.id(), vec2(20.0, 13.0))).corner_radius(2))
}

/// One pixel of a flag, from four points inside it so that curves and slanted lines are smooth.
fn flag_pixel(l: Language, x: usize, y: usize, w: usize, h: usize) -> egui::Color32 {
    let mut sum = [0u32; 4];
    for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
        let (u, v) = ((x as f32 + dx) / w as f32, (y as f32 + dy) / h as f32);
        let c = flag_colour(l, u, v);
        for (s, v) in sum.iter_mut().zip(c.to_array()) {
            *s += v as u32;
        }
    }
    let [r, g, b, a] = sum.map(|s| (s / 4) as u8);
    egui::Color32::from_rgba_premultiplied(r, g, b, a)
}

/// The colour of a flag at a point, with `u` and `v` from 0 to 1 across and down. The
/// flags are simplified to what can be seen at the size of a line of text.
fn flag_colour(l: Language, u: f32, v: f32) -> egui::Color32 {
    use egui::Color32;
    let rgb = Color32::from_rgb;
    // Distance from a point, with the flag drawn 3 by 2 so that circles stay round.
    let dist = |cx: f32, cy: f32| ((u - cx) * 1.5).hypot(v - cy);
    let stripes = |colours: &[Color32], t: f32| {
        colours[((t * colours.len() as f32) as usize).min(colours.len() - 1)]
    };
    match l {
        Language::System => Color32::TRANSPARENT,
        Language::German => stripes(&[rgb(0, 0, 0), rgb(221, 0, 0), rgb(255, 206, 0)], v),
        Language::French => stripes(&[rgb(0, 85, 164), Color32::WHITE, rgb(239, 65, 53)], u),
        Language::Spanish => {
            if (0.25..0.75).contains(&v) {
                rgb(255, 196, 0)
            } else {
                rgb(198, 11, 30)
            }
        }
        Language::English => {
            // The United States: thirteen stripes, and stars as dots on blue.
            if u < 0.4 && v < 7.0 / 13.0 {
                let (sx, sy) = (u / 0.4 * 6.0, v / (7.0 / 13.0) * 5.0);
                let (fx, fy) = (sx.fract() - 0.5, sy.fract() - 0.5);
                if fx.hypot(fy) < 0.22 {
                    Color32::WHITE
                } else {
                    rgb(10, 49, 97)
                }
            } else if ((v * 13.0) as usize).is_multiple_of(2) {
                rgb(179, 25, 66)
            } else {
                Color32::WHITE
            }
        }
        Language::Portuguese => {
            // Brazil: a yellow diamond on green, with a blue globe.
            let diamond = ((u - 0.5) / 0.42).abs() + ((v - 0.5) / 0.38).abs();
            if dist(0.5, 0.5) < 0.24 {
                rgb(0, 39, 118)
            } else if diamond < 1.0 {
                rgb(254, 223, 0)
            } else {
                rgb(0, 151, 57)
            }
        }
        Language::Swedish => {
            let (x, y) = (u * 16.0, v * 10.0);
            if (5.0..7.0).contains(&x) || (4.0..6.0).contains(&y) {
                rgb(254, 204, 2)
            } else {
                rgb(0, 106, 167)
            }
        }
        Language::Turkish => {
            // A white crescent and star on red.
            let crescent = dist(0.36, 0.5) < 0.25 && dist(0.42, 0.5) >= 0.2;
            let star = {
                let (x, y) = ((u - 0.6) * 1.5, v - 0.5);
                let r = x.hypot(y);
                let a = y.atan2(x) + std::f32::consts::FRAC_PI_2;
                let spike = ((a * 5.0 / std::f32::consts::TAU).fract() - 0.5).abs() * 2.0;
                r < 0.06 + 0.07 * spike
            };
            if crescent || star {
                Color32::WHITE
            } else {
                rgb(227, 10, 23)
            }
        }
        Language::Japanese => {
            if dist(0.5, 0.5) < 0.3 {
                rgb(188, 0, 45)
            } else {
                Color32::WHITE
            }
        }
        Language::Korean => {
            // The red and blue circle, and black bars in the corners for the trigrams.
            let (x, y) = ((u - 0.5) * 1.5, v - 0.5);
            let r = x.hypot(y);
            if r < 0.25 {
                // Red above, blue below, with the curve between them.
                let curve = if x < 0.0 {
                    ((x + 0.125).hypot(y) < 0.125) as i32
                } else {
                    -(((x - 0.125).hypot(y) < 0.125) as i32)
                };
                let red = (y < 0.0 && curve >= 0) || curve > 0;
                if red {
                    rgb(205, 46, 58)
                } else {
                    rgb(0, 71, 160)
                }
            } else {
                let corner = (u < 0.25 || u > 0.75) && (v < 0.3 || v > 0.7);
                let along = (u - 0.5).abs() * 1.5 + (v - 0.5).abs();
                if corner && (0.47..0.62).contains(&along) {
                    Color32::BLACK
                } else {
                    Color32::WHITE
                }
            }
        }
    }
}

fn app_section(f: &mut Form, e: &mut Editor) {
    f.card_block(
        tr("Language"),
        tr("The words in SpiderCraft. Crawled pages are shown as they are."),
        |ui| {
            let name = |l: Language| match l {
                Language::System => tr("Same as the computer"),
                l => l.native_name(),
            };
            // A language has its flag in front; the computer's own choice has none.
            let shown = |ui: &Ui, l: Language| -> egui::Atoms<'static> {
                use egui::IntoAtoms as _;
                match flag(ui.ctx(), l) {
                    Some(flag) => (flag, name(l)).into_atoms(),
                    None => name(l).into_atoms(),
                }
            };
            egui::ComboBox::from_id_salt("language")
                .selected_text(shown(ui, e.language))
                .width(220.0)
                .height(400.0)
                .show_ui(ui, |ui| {
                    for l in Language::SHOWN {
                        let pictured = shown(ui, l);
                        ui.selectable_value(&mut e.language, l, pictured)
                            .accessible_name(name(l));
                    }
                })
                .response
                .accessible_name(tr("Language"));
        },
    );
    f.card(
        tr("Exported files"),
        tr("How tables are saved when you export them."),
        |f| {
            f.row(
                tr("Kind of file for exports"),
                tr("Excel files keep numbers and letters right without any choices. CSV works in every program."),
                |ui| {
                    let all = [FileType::Excel, FileType::Csv];
                    pick(ui, "file-type", &mut e.file_type, &all, FileType::name)
                },
            );
            f.row(
                tr("Separator in CSV files"),
                tr("Where numbers are written with a decimal comma, Excel expects semicolons."),
                |ui| {
                    let all = [
                        Delimiter::ByLanguage,
                        Delimiter::Comma,
                        Delimiter::Semicolon,
                        Delimiter::Tab,
                    ];
                    pick(ui, "delimiter", &mut e.delimiter, &all, |d| match d {
                        Delimiter::ByLanguage => tr("Follows the language"),
                        Delimiter::Comma => tr("Comma"),
                        Delimiter::Semicolon => tr("Semicolon"),
                        Delimiter::Tab => tr("Tab"),
                    })
                },
            );
            f.row(
                tr("Names of exported files"),
                tr("{domain}, {report}, {date} and {time} are replaced."),
                |ui| ui.text_edit_singleline(&mut e.file_pattern),
            );
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_settings_stay_the_same_and_mistakes_are_found() {
        let mut p = Prefs::default();
        p.crawl.exclude = vec!["/x".into()];
        p.crawl.request.headers.insert("X-Test".into(), "1".into());
        p.crawl.request.basic_auth = vec![BasicAuth {
            host: "a.test".into(),
            username: "u".into(),
            password_env: "PW".into(),
        }];
        let passwords = BTreeMap::new();
        let new = || Editor::new(&p, &passwords, Section::Scope);
        assert_eq!(new().built(), p.crawl);
        assert_eq!(new().mistake(&p.crawl), None);

        type Change = fn(&mut Editor);
        let cases: [(Section, Change); 8] = [
            (Section::Filters, |e| e.include = "(".into()),
            (Section::Rewrite, |e| {
                e.cfg.rewrite.regex_replace.push(RegexReplace {
                    pattern: "[".into(),
                    replacement: String::new(),
                })
            }),
            (Section::Identity, |e| e.headers[0].0 = "bad name".into()),
            (Section::Robots, |e| {
                e.cfg.robots.user_agent_token = " ".into()
            }),
            (Section::Content, |e| e.count_in = "<<".into()),
            (Section::Searches, |e| {
                e.cfg.searches.push(SearchRule {
                    find: "(".into(),
                    pattern: true,
                    ..Default::default()
                })
            }),
            (Section::Searches, |e| {
                e.cfg.searches.push(SearchRule {
                    find: "x".into(),
                    place: SearchPlace::Part,
                    ..Default::default()
                })
            }),
            (Section::Thresholds, |e| {
                e.cfg.checks.thresholds.title_min_px = 9_999
            }),
        ];
        for (at, change) in cases {
            let mut e = new();
            change(&mut e);
            assert_eq!(e.mistake(&e.built()).map(|(s, _)| s), Some(at));
        }
        let mut e = new();
        e.cfg.searches.push(SearchRule::default());
        assert_eq!(e.built(), p.crawl, "an empty row is left out");

        // A typed password replaces the environment variable and is not part of the settings.
        let mut e = new();
        e.logins[0].password = "secret".into();
        let json = e.built().to_json_pretty();
        assert!(!json.contains("secret") && !json.contains("PW"));
    }
}
