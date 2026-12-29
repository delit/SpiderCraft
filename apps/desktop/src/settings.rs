//! The settings window. It edits a copy, which replaces the real settings on Save.

use crate::app::{Action, App, Mode, NoticeAction, Tone, start_url};
use crate::dashboard::{SCOPES, robots_name, scope_name};
use crate::findings::{kind_name, priority_name};
use crate::i18n::{Language, fill, tr};
use crate::phrases::Lists;
use crate::prefs::{self, Assistant, Delimiter, FileType, Prefs, Theme};
use crate::segments::{self, Matcher, Segment};
use crate::views::{self, View};
use crate::{appearance, assistant, crawls, theme};
use eframe::egui::{self, Align, DragValue, Layout, Response, RichText, Ui, vec2};
use spidercraft_core::config::{
    BasicAuth, ContentConfig, CookieMode, Limits, RegexReplace, RequestConfig, RobotsMode,
    ScopeMode, Switch,
};
use spidercraft_core::rules::{self, Kind, Override, Priority, Thresholds};
use spidercraft_core::search::{MAX_SEARCHES, SearchPlace, SearchRule};
use spidercraft_core::urls::UrlRules;
use spidercraft_core::{CrawlConfig, login};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Scope,
    Filters,
    Robots,
    Limits,
    Rewrite,
    Speed,
    JavaScript,
    Identity,
    Login,
    Content,
    Searches,
    Source,
    Checks,
    Thresholds,
    Words,
    Segments,
    Export,
    Crawls,
    Appearance,
    Assistants,
}

impl Section {
    /// In the order of the list to the left.
    const ALL: [Section; 20] = [
        Section::Scope,
        Section::Filters,
        Section::Robots,
        Section::Limits,
        Section::Rewrite,
        Section::Speed,
        Section::JavaScript,
        Section::Identity,
        Section::Login,
        Section::Content,
        Section::Searches,
        Section::Source,
        Section::Checks,
        Section::Thresholds,
        Section::Words,
        Section::Crawls,
        Section::Export,
        Section::Segments,
        Section::Appearance,
        Section::Assistants,
    ];

    fn name(self) -> &'static str {
        match self {
            Section::Scope => tr("Start and scope"),
            Section::Filters => tr("Include or skip addresses"),
            Section::Robots => tr("robots.txt and nofollow"),
            Section::Limits => tr("Crawl limits"),
            Section::Rewrite => tr("Clean up addresses"),
            Section::Speed => tr("Speed and retries"),
            Section::JavaScript => tr("Run JavaScript"),
            Section::Identity => tr("User agent, headers, cookies"),
            Section::Login => tr("Password-protected sites"),
            Section::Content => tr("What counts as content"),
            Section::Searches => tr("Find words and phrases"),
            Section::Source => tr("Save source code"),
            Section::Checks => tr("Choose checks"),
            Section::Thresholds => tr("Thresholds"),
            Section::Words => tr("Phrases and parameters"),
            Section::Segments => tr("Segments"),
            Section::Export => tr("Export"),
            Section::Crawls => tr("Saved crawls"),
            Section::Appearance => tr("Language and appearance"),
            Section::Assistants => tr("AI assistants (MCP)"),
        }
    }

    /// What else someone may look for: what the section was called before, and the words of the
    /// trade, which are the same in most languages.
    fn also(self) -> (Vec<&'static str>, &'static str) {
        match self {
            Section::Scope => (
                vec![tr("What to crawl")],
                "spider mode list external subdomain",
            ),
            Section::Filters => (vec![tr("Include and exclude")], "regex url filter"),
            Section::Robots => (vec![], "gptbot claudebot ai crawlers"),
            Section::Limits => (vec![tr("Limits")], "depth timeout max"),
            Section::Rewrite => (
                vec![tr("Rewrite addresses")],
                "url rewriting parameters regex",
            ),
            Section::Speed => (vec![], "threads rate limit throttle crawl-delay"),
            Section::JavaScript => (vec![], "rendering render chrome edge headless ajax"),
            Section::Identity => (
                vec![tr("Browser name and headers")],
                "user-agent http headers",
            ),
            Section::Login => (vec![tr("Login")], "authentication basic auth password"),
            Section::Content => (vec![tr("Page content")], "content area css selector"),
            Section::Searches => (vec![tr("Words and phrases")], "custom search extraction"),
            Section::Source => (vec![tr("Page content")], "html store"),
            Section::Checks => (vec![tr("Checks")], "issues audit"),
            Section::Thresholds => (vec![tr("Limits for the checks")], "pixel width length"),
            Section::Words => (
                vec![tr("Word lists")],
                "lorem ipsum soft 404 utm anchor text",
            ),
            Section::Segments => (vec![], "groups"),
            Section::Export => (vec![tr("Language and files")], "csv xlsx excel"),
            Section::Crawls => (vec![tr("Stored crawls")], "history open recent"),
            Section::Appearance => (vec![tr("Language and files")], "theme dark mode zoom"),
            Section::Assistants => (vec![], "claude chatgpt llm server"),
        }
    }

    /// True if a name of the section, new or old, has a word that begins like this.
    fn is_called(self, wanted: &str) -> bool {
        // Fewer letters would bring up nearly everything.
        if wanted.chars().count() < 3 {
            return false;
        }
        let (before, trade) = self.also();
        before.into_iter().chain([self.name(), trade]).any(|name| {
            let name = name.to_lowercase();
            name.match_indices(wanted).any(|(at, _)| {
                let last = name[..at].chars().next_back();
                // Japanese has no spaces between words.
                last.is_none_or(|c| !c.is_alphanumeric() || !c.is_ascii())
            })
        })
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
    /// The list of addresses to crawl; set by the app too.
    pub addresses: String,
    /// An address of the user's own to try the rules for addresses on.
    try_address: String,
    /// The numbers for the speed are chosen one by one.
    own_pace: bool,
    /// The user agent is written by hand.
    own_agent: bool,
    /// So are the limits, the parts of a page that count and the files to test.
    own_limits: bool,
    /// The same for the limits of the checks.
    own_thresholds: bool,
    own_content: bool,
    own_files: bool,
    connect: assistant::Connect,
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
            addresses: String::new(),
            try_address: String::new(),
            own_pace: false,
            own_agent: false,
            own_limits: false,
            own_thresholds: false,
            own_content: false,
            own_files: false,
            connect: assistant::Connect::Settings,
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
            if let Some(p) = passwords.get(&login::host_in(&l.host)) {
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
            && self.passwords() == app.passwords
    }

    /// The passwords that have been typed, per host.
    fn passwords(&self) -> BTreeMap<String, String> {
        self.logins
            .iter()
            .filter(|l| !l.password.is_empty())
            .map(|l| (login::host_in(&l.host), l.password.clone()))
            .collect()
    }

    /// The colours being chosen.
    pub fn colours(&self) -> (Theme, Option<u16>) {
        (self.theme, self.accent)
    }

    fn phrases(&mut self) -> Lists<'_> {
        Lists {
            links: &mut self.anchors,
            not_found: &mut self.not_found,
            filler: &mut self.placeholders,
        }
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
        self.own_limits = false;
        self.own_thresholds = false;
        // Words from before they had colours, or from a file without them.
        for (i, s) in self.cfg.searches.iter_mut().enumerate() {
            s.hue.get_or_insert(segments::nth_hue(i));
        }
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
            .filter(|l| !login::host_in(&l.host).is_empty())
            .map(|l| BasicAuth {
                host: login::host_in(&l.host),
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
    /// The section itself was looked for, so all of its settings are shown.
    whole: bool,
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
                    whole: false,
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

    /// Settings that few need, folded away. While searching they are listed with the others.
    fn folded(&mut self, name: &str, help: &str, add: impl FnOnce(&mut Form<'_>)) {
        if !self.wanted.is_empty() {
            add(self);
            return;
        }
        self.ui.add_space(6.0);
        egui::CollapsingHeader::new(name)
            .id_salt(("folded", name))
            .show_unindented(self.ui, |ui| {
                if !help.is_empty() {
                    ui.label(theme::muted(ui, help).small());
                }
                ui.add_space(6.0);
                add(&mut Form {
                    ui,
                    wanted: String::new(),
                    whole: false,
                    title: None,
                    hits: 0,
                    boxed: true,
                });
            });
        self.ui.add_space(4.0);
    }

    fn wants(&mut self, name: &str, help: &str) -> bool {
        let hit = self.whole
            || self.wanted.is_empty()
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

    /// The name of a setting, in the accent colour while the pointer is over its row.
    fn label(ui: &mut Ui, name: &str, help: &str, hot: bool) -> Response {
        let color = if hot {
            theme::palette(ui).accent
        } else {
            theme::palette(ui).text
        };
        let label = ui.label(RichText::new(name).color(color));
        if !help.is_empty() {
            let help = theme::muted(ui, help);
            ui.label(help.small());
        }
        label
    }

    /// A setting with a small control.
    fn row(&mut self, name: &str, help: &str, control: impl FnOnce(&mut Ui) -> Response) {
        self.signed_row(name, help, None, control);
    }

    /// A row that may have a small coloured sign in front. In a card, the control is laid out
    /// from the right.
    fn signed_row(
        &mut self,
        name: &str,
        help: &str,
        sign: Option<RowSign>,
        control: impl FnOnce(&mut Ui) -> Response,
    ) {
        if !self.wants(name, help) {
            return;
        }
        let boxed = self.boxed;
        let (id, hot) = row_under_pointer(self.ui, name);
        let row = self.ui.horizontal(|ui| {
            if let Some(RowSign::Limit(sign)) = sign {
                let (rect, _) = ui.allocate_exact_size(vec2(32.0, 32.0), egui::Sense::hover());
                limit_sign(ui.painter(), rect.center(), sign, &theme::palette(ui));
                ui.add_space(6.0);
            }
            if let Some(RowSign::Text(text, color)) = sign {
                let (rect, _) = ui.allocate_exact_size(vec2(48.0, 28.0), egui::Sense::hover());
                let back = theme::palette(ui).sheet.lerp_to_gamma(color, 0.2);
                ui.painter().rect_filled(rect, 8, back);
                let font = egui::TextStyle::Small.resolve(ui.style());
                let middle = egui::Align2::CENTER_CENTER;
                ui.painter().text(rect.center(), middle, text, font, color);
                ui.add_space(6.0);
            }
            let width = ui.available_width();
            let room = if boxed { 300.0 } else { 240.0 };
            let label = ui
                .vertical(|ui| {
                    ui.set_width((width - room).max(160.0));
                    Form::label(ui, name, help, hot)
                })
                .inner;
            if boxed {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(8.0);
                    ui.spacing_mut().interact_size = vec2(96.0, 30.0);
                    control(ui).labelled_by(label.id);
                });
            } else {
                control(ui).labelled_by(label.id);
            }
        });
        keep_row(self.ui, id, row.response.rect);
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
        let (id, hot) = row_under_pointer(self.ui, name);
        let row = self.ui.vertical(|ui| {
            Form::label(ui, name, help, hot);
            control(ui);
        });
        keep_row(self.ui, id, row.response.rect);
        self.line();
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

    /// A number that a check compares with, with a sign in front.
    fn threshold<N: egui::emath::Numeric>(
        &mut self,
        sign: LimitSign,
        name: &str,
        help: &str,
        unit: &str,
        n: &mut N,
    ) {
        self.signed_row(name, help, Some(RowSign::Limit(sign)), |ui| {
            let range = N::from_f64(0.0)..=N::from_f64(10_000_000.0);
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
            let from_right = ui.layout().prefer_right_to_left();
            if from_right && !unit.is_empty() {
                ui.label(theme::muted(ui, unit));
            }
            let (first, last) = if from_right { (high, low) } else { (low, high) };
            let mut both = ui.add(DragValue::new(first).range(range.clone()));
            ui.label(tr("to"));
            both |= ui.add(DragValue::new(last).range(range));
            if !from_right && !unit.is_empty() {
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
            let mut chosen = usize::from(n.is_some());
            let names = [tr("No limit"), tr("At most")];
            let mut choice = segmented(ui, name, &names, &mut chosen);
            match (chosen, n.is_some()) {
                (0, true) => *n = None,
                (1, false) => *n = Some(start),
                _ => {}
            }
            if let Some(n) = n {
                ui.add_space(8.0);
                choice |= ui.add(DragValue::new(n).range(range));
            }
            choice
        });
    }
}

/// Whether the pointer was over a row when it was last drawn, and where to keep its place.
fn row_under_pointer(ui: &Ui, name: &str) -> (egui::Id, bool) {
    let id = ui.scope_id().with(("row", name));
    let rect = ui.data(|d| d.get_temp::<egui::Rect>(id));
    (id, rect.is_some_and(|r| ui.rect_contains_pointer(r)))
}

fn keep_row(ui: &Ui, id: egui::Id, rect: egui::Rect) {
    let mut whole = rect;
    whole.max.x = ui.max_rect().right();
    ui.data_mut(|d| d.insert_temp(id, whole));
}

/// A few short choices beside each other in one frame; the chosen one is filled.
fn segmented(ui: &mut Ui, id: &str, names: &[&str], chosen: &mut usize) -> Response {
    let p = theme::palette(ui);
    const HEIGHT: f32 = 32.0;
    let font = egui::TextStyle::Small.resolve(ui.style());
    let painter = ui.painter().clone();
    let widest = names
        .iter()
        .map(|n| {
            painter
                .layout_no_wrap((*n).into(), font.clone(), p.text)
                .size()
                .x
        })
        .fold(52.0, f32::max);
    let column = widest + 24.0;
    let size = vec2(column * names.len() as f32, HEIGHT);
    let (rect, mut all) = ui.allocate_exact_size(size, egui::Sense::hover());
    let edge = egui::Stroke::new(1.0, p.line);
    painter.rect(rect, 7, p.panel, edge, egui::StrokeKind::Inside);
    for (i, name) in names.iter().enumerate() {
        let min = rect.min + vec2(i as f32 * column, 0.0);
        let area = egui::Rect::from_min_size(min, vec2(column, HEIGHT));
        let part = ui.interact(area, ui.scope_id().with((id, i)), egui::Sense::click());
        if part.clicked() {
            *chosen = i;
        }
        let on = *chosen == i;
        part.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, *name));
        let inner = area.shrink(3.0);
        if on {
            painter.rect_filled(inner, 5, p.tint);
        } else if part.hovered() {
            painter.rect_filled(inner, 5, p.line.gamma_multiply(0.6));
        }
        if part.has_focus() {
            let focus = egui::Stroke::new(2.0, p.accent);
            painter.rect_stroke(inner, 5, focus, egui::StrokeKind::Outside);
        }
        let color = if on {
            p.text
        } else if part.hovered() {
            p.accent
        } else {
            p.muted
        };
        let middle = egui::Align2::CENTER_CENTER;
        painter.text(area.center(), middle, *name, font.clone(), color);
        all |= part.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    all
}

/// A number with a button on each side that makes it one smaller or larger.
fn stepper<N: egui::emath::Numeric>(
    ui: &mut Ui,
    n: &mut N,
    range: std::ops::RangeInclusive<N>,
) -> Response {
    let (least, most) = (range.start().to_f64(), range.end().to_f64());
    ui.spacing_mut().item_spacing.x = 4.0;
    let step = |ui: &mut Ui, n: &mut N, by: f64| {
        let now = n.to_f64();
        let to = (now + by).clamp(least, most);
        let sign = if by > 0.0 { "+" } else { "−" };
        let button = egui::Button::new(sign).min_size(vec2(30.0, 30.0));
        if ui.add_enabled(to != now, button).clicked() {
            *n = N::from_f64(to);
        }
    };
    let from_right = ui.layout().prefer_right_to_left();
    let (first, last) = if from_right { (1.0, -1.0) } else { (-1.0, 1.0) };
    step(ui, n, first);
    ui.spacing_mut().interact_size.x = 56.0;
    let mut value = n.to_f64();
    let number = ui.add(
        DragValue::new(&mut value)
            .range(least..=most)
            .max_decimals(0)
            .speed(0.1),
    );
    if number.changed() {
        *n = N::from_f64(value.round());
    }
    step(ui, n, last);
    number
}

fn unit_suffix(unit: &str) -> String {
    if unit.is_empty() {
        String::new()
    } else {
        format!(" {unit}")
    }
}

/// A list to choose from, with a small picture in front of each choice.
fn pick_pictured<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: &str,
    value: &mut T,
    all: &[T],
    name: impl Fn(T) -> &'static str,
    picture: impl Fn(T) -> egui::Atom<'static>,
) -> Response {
    egui::ComboBox::from_id_salt(id)
        .selected_text((picture(*value), name(*value)))
        .width(200.0)
        .show_ui(ui, |ui| {
            for v in all {
                ui.selectable_value(value, *v, (picture(*v), name(*v)));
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
        ui.set_height((area.y - 80.0).min(760.0));
        ui.horizontal(|ui| {
            ui.heading(tr("Settings"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut e.search)
                        .id_salt("find-setting")
                        .hint_text(tr("Find a setting"))
                        .prefix(theme::search_sign())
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
            .exact_size(280.0)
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
                            whole: false,
                            boxed: false,
                        };
                        if form.wanted.is_empty() {
                            form.title = Some(e.section.name());
                            let s = e.section;
                            section(&mut form, &mut e, s, &mut app.actions);
                        } else {
                            for s in Section::ALL {
                                form.title = Some(s.name());
                                form.whole = s.is_called(&form.wanted);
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
const GROUPS: [&[Section]; 6] = [
    &[
        Section::Scope,
        Section::Filters,
        Section::Robots,
        Section::Limits,
        Section::Rewrite,
    ],
    &[
        Section::Speed,
        Section::JavaScript,
        Section::Identity,
        Section::Login,
    ],
    &[Section::Content, Section::Searches, Section::Source],
    &[Section::Checks, Section::Thresholds, Section::Words],
    &[Section::Crawls, Section::Export, Section::Segments],
    &[Section::Appearance, Section::Assistants],
];

/// They follow the work: choose pages, fetch them, read them, check them, use the results.
fn group_name(group: usize) -> &'static str {
    match group {
        0 => tr("Which pages"),
        1 => tr("Fetching pages"),
        2 => tr("Page content"),
        3 => tr("Checks"),
        4 => tr("Results"),
        _ => tr("App"),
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
                section_button(e, ui, s, 34.0, wrong(s));
            }
            ui.add_space(4.0);
        }
    }
}

/// A group's sign and name; the name of the open group is bold.
fn group_head(ui: &mut Ui, group: usize, name: &str, open: bool, mistake: bool) -> Response {
    let size = vec2(ui.available_width() - 8.0, 32.0);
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
        let color = if response.hovered() {
            p.accent
        } else if open {
            p.title
        } else {
            p.text
        };
        group_sign(
            painter,
            egui::pos2(rect.left() + 13.0, rect.center().y),
            group,
            color,
        );
        // A fifth larger than the sections below it.
        let mut font = egui::TextStyle::Body.resolve(ui.style());
        font.size *= 1.2;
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
        // Which pages: a globe.
        0 => {
            painter.circle_stroke(c, 6.5, stroke);
            painter.add(egui::Shape::ellipse_stroke(c, vec2(2.8, 6.5), stroke));
            line(vec![at(-6.5, 0.0), at(6.5, 0.0)]);
        }
        // Fetching pages: a question going out and an answer coming back.
        1 => {
            line(vec![at(-6.5, -2.5), at(6.0, -2.5)]);
            line(vec![at(3.5, -5.0), at(6.0, -2.5), at(3.5, 0.0)]);
            line(vec![at(6.5, 2.5), at(-6.0, 2.5)]);
            line(vec![at(-3.5, 0.0), at(-6.0, 2.5), at(-3.5, 5.0)]);
        }
        // Page content: a page with lines of text.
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
        // Checks: a tick in a ring.
        3 => {
            painter.circle_stroke(c, 6.5, stroke);
            line(vec![at(-3.2, 0.2), at(-0.8, 2.8), at(3.5, -2.6)]);
        }
        // Results: three bars on a line.
        4 => {
            for (x, top) in [(-4.0, 1.0), (0.0, -6.0), (4.0, -2.5)] {
                line(vec![at(x, 6.0), at(x, top)]);
            }
            line(vec![at(-7.0, 6.5), at(7.0, 6.5)]);
        }
        // The app: three sliders.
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
        let place =
            egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width() - 8.0, 26.0));
        let mut name = RichText::new(s.name());
        if ui.rect_contains_pointer(place) {
            name = name.color(theme::palette(ui).accent);
        }
        let mut button = egui::Button::selectable(on, name)
            .min_size(vec2(ui.available_width() - 8.0, 26.0))
            .truncate()
            .right_text("");
        if mistake {
            let color = theme::palette(ui).bad;
            button = button.right_text(RichText::new("!").color(color));
        }
        let response = ui.add(button).accessible_name(s.name());
        if theme::whole_on_hover(ui, response, s.name(), "").clicked() {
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
                    e.replace(crate::phrases::standard(e.language));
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
    if e.mode == Mode::List {
        app.addresses = e.addresses.clone();
    }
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
    app.passwords = e.passwords();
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
        Section::Scope => scope(f, e, actions),
        Section::Robots => robots(f, e),
        Section::Speed => speed(f, e),
        Section::Limits => limits(f, e),
        Section::Filters => filters(f, e),
        Section::Rewrite => rewrite(f, e),
        Section::Identity => identity(f, e),
        Section::Login => logins(f, e),
        Section::Content => content(f, e),
        Section::JavaScript => javascript(f, e),
        Section::Searches => searches(f, e),
        Section::Source => source(f, e),
        Section::Segments => segments_section(f, e),
        Section::Export => export(f, e),
        Section::Checks => checks(f, e),
        Section::Thresholds => thresholds(f, e),
        Section::Words => words(f, e),
        // A list of its own, not settings; a search leads to it.
        Section::Crawls => {
            let help = tr("Open, continue or delete the crawls on this computer.");
            f.row(tr("Saved crawls"), help, |ui| {
                let button = ui.button(tr("Open"));
                if button.clicked() {
                    e.show(Section::Crawls);
                }
                button
            });
        }
        Section::Appearance => appearance_section(f, e),
        Section::Assistants => assistants(f, e, actions),
    }
}

fn scope(f: &mut Form, e: &mut Editor, actions: &mut Vec<Action>) {
    let mode = &mut e.mode;
    let c = &mut e.cfg;
    f.card(tr("What do you want to crawl?"), "", |f| {
        let choices = [
            (
                Mode::Site,
                tr("Follows the links from the address you start at."),
            ),
            (
                Mode::List,
                tr("Only the addresses you paste or open from a file."),
            ),
        ]
        .map(|(m, help)| (m, mode_name(m), help));
        choice_cards(f, tr("Kind of crawl"), mode, &choices, mode_picture);
    });
    if *mode == Mode::List && f.wanted.is_empty() {
        f.card(
            tr("Your addresses"),
            tr("Paste or type one address per line, with http:// or https://, or open a file."),
            |f| {
                let ui = &mut *f.ui;
                ui.scope(|ui| {
                    theme::large_buttons(ui);
                    let file = crate::bar::menu_entry(crate::bar::MenuSign::Folder, tr("Open a file…"));
                    if ui
                        .add(file)
                        .on_hover_text(tr("A text file, a table with addresses in the first column, or an XML sitemap"))
                        .clicked()
                    {
                        actions.push(Action::PickAddressFile);
                    }
                });
                ui.add_space(4.0);
                let count = crate::bar::address_list(ui, &mut e.addresses, 5);
                if count > 0 {
                    let next = theme::muted(ui, tr("Save, then press Start at the top of the window to crawl them."));
                    ui.label(next.small());
                }
                ui.add_space(4.0);
            },
        );
    }
    // A list is always crawled as it is.
    if *mode == Mode::Site || !f.wanted.is_empty() {
        f.card(
            tr("How much of the website?"),
            tr("If you start at www.example.com/shop/, this is crawled:"),
            |f| {
                let choices = SCOPES.map(|s| {
                    let help = match s {
                        ScopeMode::Host => tr("Everything on www.example.com"),
                        ScopeMode::Folder => tr("Only what is below www.example.com/shop/"),
                        ScopeMode::AllSubdomains => {
                            tr("All of example.com, also blog.example.com and the like")
                        }
                        ScopeMode::SingleUrl => tr("Only that page. Its links are checked."),
                    };
                    (s, scope_name(s), help)
                });
                let about = tr("Where to crawl");
                choice_cards(f, about, &mut c.scope, &choices, scope_picture);
            },
        );
    }
    let d = &mut c.discovery;
    let now = (c.check_external, [d.images, d.css, d.scripts]);
    let before = [Tested::All, Tested::Pictures, Tested::Pages]
        .into_iter()
        .find(|t| !e.own_files && t.switches() == Some(now))
        .unwrap_or(Tested::Own);
    let mut tested = before;
    f.card(
        tr("Which links and files should be tested?"),
        tr("SpiderCraft asks whether each one works. More is slower, but finds more that is broken."),
        |f| {
            let choices = [
                (
                    Tested::All,
                    tr("Everything"),
                    tr("Links to other websites, images, style sheets and scripts. Finds the most."),
                ),
                (
                    Tested::Pictures,
                    tr("Links and images"),
                    tr("What visitors notice first when it is broken."),
                ),
                (
                    Tested::Pages,
                    tr("Only the website's own pages"),
                    tr("Fastest. The rest is listed, but not tested."),
                ),
                (
                    Tested::Own,
                    tr("My own"),
                    tr("Choose for each kind."),
                ),
            ];
            let about = tr("What to test");
            choice_cards(f, about, &mut tested, &choices, tested_picture);
            if tested != before {
                e.own_files = tested == Tested::Own;
                if let Some((external, [images, css, scripts])) = tested.switches() {
                    c.check_external = external;
                    (d.images, d.css, d.scripts) = (images, css, scripts);
                }
            }
            if tested == Tested::Own || !f.wanted.is_empty() {
                let names = [tr("Test"), tr("Only list"), tr("Skip")];
                if f.wanted.is_empty() {
                    f.ui.add_space(6.0);
                    f.ui.columns(3, |columns| {
                        for (ui, (name, help)) in columns.iter_mut().zip([
                            (names[0], tr("Ask whether it works.")),
                            (names[1], tr("Show it in the results without asking.")),
                            (names[2], tr("Leave it out of the results.")),
                        ]) {
                            ui.label(theme::strong(name));
                            ui.label(theme::muted(ui, help).small());
                        }
                    });
                    f.ui.add_space(6.0);
                }
                let name = tr("Links to other websites");
                let help = tr("Finds links that lead nowhere. Other websites are never crawled.");
                if f.wants(&format!("{name} {}", tr("Check external links")), help) {
                    // They are always listed, so there is nothing to skip.
                    let mut chosen = usize::from(!c.check_external);
                    let sign = Some(FileSign::Link);
                    kind_row(f.ui, sign, name, help, &names, 2, &mut chosen);
                    c.check_external = chosen == 0;
                }
                kinds(
                    f,
                    &names,
                    [
                        (
                            Some(FileSign::Image),
                            tr("Images"),
                            tr("Finds pictures that are missing or too heavy."),
                            &mut d.images,
                        ),
                        (
                            Some(FileSign::Style),
                            tr("Style sheets"),
                            tr("Files that decide how the pages look."),
                            &mut d.css,
                        ),
                        (
                            Some(FileSign::Script),
                            tr("Scripts"),
                            tr("Files that make things happen on the pages."),
                            &mut d.scripts,
                        ),
                    ],
                );
            }
            f.folded(
                tr("Special links between pages"),
                tr("Ordinary links are always followed. These are only followed if you want."),
                |f| {
                    kinds(
                        f,
                        &[tr("Crawl"), tr("Only list"), tr("Skip")],
                        [
                            (
                                None,
                                tr("Canonicals"),
                                tr("The address a page says is its original."),
                                &mut d.canonicals,
                            ),
                            (None, tr("Previous and next page"), "", &mut d.pagination),
                            (None, tr("Other languages (hreflang)"), "", &mut d.hreflang),
                            (
                                None,
                                tr("Pages that send visitors on (meta refresh)"),
                                "",
                                &mut d.meta_refresh,
                            ),
                            (None, tr("Pages within pages (iframe)"), "", &mut d.iframes),
                        ],
                    );
                },
            );
        },
    );
}

/// What is asked for besides the website's pages, as one choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tested {
    All,
    Pictures,
    Pages,
    Own,
}

impl Tested {
    /// Links to other websites, and images, style sheets and scripts.
    fn switches(self) -> Option<(bool, [Switch; 3])> {
        const NO: Switch = Switch::STORE_ONLY;
        match self {
            Tested::All => Some((true, [Switch::ON; 3])),
            Tested::Pictures => Some((true, [Switch::ON, NO, NO])),
            Tested::Pages => Some((false, [NO; 3])),
            Tested::Own => None,
        }
    }
}

/// A page and three files; those that are asked for are filled.
fn tested_picture(
    painter: &egui::Painter,
    c: egui::Pos2,
    tested: Tested,
    p: &theme::Palette,
    chosen: bool,
) {
    let filled = match tested {
        Tested::All => 4,
        Tested::Pictures => 2,
        Tested::Pages => 1,
        Tested::Own => return pace_picture(painter, c, Pace::Own, p, chosen),
    };
    let color = if chosen { p.accent } else { p.muted };
    for i in 0..4 {
        let at = c + vec2((i % 2) as f32 * 19.0 - 9.5, (i / 2) as f32 * 19.0 - 9.5);
        let square = egui::Rect::from_center_size(at, vec2(14.0, 14.0));
        if i < filled {
            painter.rect_filled(square, 3, color);
        } else {
            let faint = egui::Stroke::new(1.2, p.muted.gamma_multiply(0.6));
            painter.rect_stroke(square, 3, faint, egui::StrokeKind::Inside);
        }
    }
}

/// The small pictures in front of the kinds of files.
#[derive(Debug, Clone, Copy)]
enum FileSign {
    Link,
    Image,
    Style,
    Script,
}

fn file_sign(painter: &egui::Painter, c: egui::Pos2, sign: FileSign, p: &theme::Palette) {
    let tile = egui::Rect::from_center_size(c, vec2(32.0, 32.0));
    painter.rect_filled(tile, 8, p.tint);
    let stroke = egui::Stroke::new(1.6, p.accent);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let line = |points: &[egui::Pos2]| {
        painter.add(egui::Shape::line(points.to_vec(), stroke));
    };
    match sign {
        // An arrow out of a box.
        FileSign::Link => {
            line(&[
                at(-1.0, -6.0),
                at(-7.0, -6.0),
                at(-7.0, 7.0),
                at(6.0, 7.0),
                at(6.0, 1.0),
            ]);
            line(&[at(-1.0, 1.0), at(7.0, -7.0)]);
            line(&[at(2.0, -7.0), at(7.0, -7.0), at(7.0, -2.0)]);
        }
        // Hills and a sun.
        FileSign::Image => {
            let frame = egui::Rect::from_center_size(c, vec2(18.0, 15.0));
            painter.rect_stroke(frame, 3, stroke, egui::StrokeKind::Middle);
            line(&[
                at(-8.0, 5.0),
                at(-2.5, -1.0),
                at(1.5, 3.0),
                at(4.0, 0.5),
                at(8.0, 5.0),
            ]);
            painter.circle_filled(at(4.5, -3.5), 1.6, p.accent);
        }
        FileSign::Style | FileSign::Script => {
            let text = if matches!(sign, FileSign::Style) {
                "{ }"
            } else {
                "</>"
            };
            let font = egui::FontId::monospace(11.5);
            painter.text(c, egui::Align2::CENTER_CENTER, text, font, p.accent);
        }
    }
}

/// Choices as cards, two beside each other, each with a small picture, its name and its help.
fn choice_cards<T: PartialEq + Copy>(
    f: &mut Form,
    about: &str,
    value: &mut T,
    choices: &[(T, &str, &str)],
    picture: impl Fn(&egui::Painter, egui::Pos2, T, &theme::Palette, bool),
) {
    let words: Vec<&str> = choices.iter().flat_map(|c| [c.1, c.2]).collect();
    if !f.wants(&format!("{about} {}", words.join(" ")), "") {
        return;
    }
    let ui = &mut *f.ui;
    let p = theme::palette(ui);
    const GAP: f32 = 14.0;
    const TILE: f32 = 58.0;
    const TEXT: f32 = 16.0 + TILE + 16.0;
    // Room for the mark of the chosen one.
    const MARK: f32 = 40.0;
    let width = (ui.available_width() - GAP) / 2.0;
    let mut title = egui::TextStyle::Name("strong".into()).resolve(ui.style());
    title.size *= 1.1;
    let mut small = egui::TextStyle::Small.resolve(ui.style());
    small.size *= 1.05;
    let painter = ui.painter().clone();
    for pair in choices.chunks(2) {
        let texts: Vec<_> = pair
            .iter()
            .map(|(_, name, help)| {
                let room = width - TEXT - MARK;
                let name = painter.layout((*name).into(), title.clone(), p.title, room);
                let help = painter.layout((*help).into(), small.clone(), p.muted, room);
                (name, help)
            })
            .collect();
        // Both cards of a row are as high as the one with the most text.
        let height = texts
            .iter()
            .map(|(name, help)| name.size().y + 5.0 + help.size().y + 32.0)
            .fold(94.0, f32::max);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for ((v, name, _), (title, help)) in pair.iter().zip(texts) {
                let chosen = value == v;
                let (rect, response) =
                    ui.allocate_exact_size(vec2(width, height), egui::Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, *name)
                });
                if response.clicked() {
                    *value = *v;
                }
                let (fill, edge) = if chosen {
                    (p.sheet.lerp_to_gamma(p.accent, 0.12), p.accent)
                } else if response.hovered() {
                    let edge = p.line.lerp_to_gamma(p.accent, 0.6);
                    (p.sheet.lerp_to_gamma(p.tint, 0.45), edge)
                } else {
                    (p.sheet.lerp_to_gamma(p.line, 0.22), p.line)
                };
                let thick = if chosen {
                    1.2
                } else if response.has_focus() {
                    2.0
                } else {
                    1.0
                };
                let edge = if response.has_focus() { p.accent } else { edge };
                let stroke = egui::Stroke::new(thick, edge);
                painter.rect(rect, 14, fill, stroke, egui::StrokeKind::Inside);
                // The picture stands on a tile of its own.
                let middle = rect.left_center() + vec2(16.0 + TILE / 2.0, 0.0);
                let tile = egui::Rect::from_center_size(middle, vec2(TILE, TILE));
                let back = if chosen {
                    p.sheet.lerp_to_gamma(p.accent, 0.26)
                } else {
                    p.sheet.lerp_to_gamma(p.line, 0.75)
                };
                painter.rect_filled(tile, 12, back);
                let mark = rect.right_top() + vec2(-22.0, 22.0);
                if chosen {
                    painter.circle_filled(mark, 10.0, p.accent);
                    let tick = vec![
                        mark + vec2(-4.4, 0.2),
                        mark + vec2(-1.3, 3.3),
                        mark + vec2(4.6, -3.4),
                    ];
                    let stroke = egui::Stroke::new(2.0, p.on_accent);
                    painter.add(egui::Shape::line(tick, stroke));
                } else {
                    let ring = egui::Stroke::new(1.5, p.muted.gamma_multiply(0.6));
                    painter.circle_stroke(mark, 9.0, ring);
                }
                picture(&painter, middle, *v, &p, chosen);
                let high = title.size().y;
                let top = rect.left_center() + vec2(TEXT, -(high + 5.0 + help.size().y) / 2.0);
                if response.hovered() {
                    painter.galley_with_override_text_color(top, title, p.accent);
                } else {
                    painter.galley(top, title, p.title);
                }
                painter.galley(top + vec2(0.0, high + 5.0), help, p.muted);
                response.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
        });
        ui.add_space(GAP - ui.spacing().item_spacing.y);
    }
    ui.add_space(4.0);
}

/// A start page with the pages it leads to, or a list of addresses.
fn mode_picture(
    painter: &egui::Painter,
    c: egui::Pos2,
    mode: Mode,
    p: &theme::Palette,
    chosen: bool,
) {
    let color = if chosen { p.accent } else { p.muted };
    let stroke = egui::Stroke::new(1.6, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    match mode {
        Mode::Site => {
            for x in [-13.0, 0.0, 13.0] {
                painter.line_segment([at(0.0, -9.0), at(x, 9.0)], stroke);
                painter.circle_filled(at(x, 9.0), 4.0, color);
            }
            painter.circle_filled(at(0.0, -9.0), 5.5, color);
        }
        Mode::List => {
            for y in [-9.0, 0.0, 9.0] {
                painter.circle_filled(at(-12.0, y), 2.2, color);
                painter.line_segment([at(-6.0, y), at(14.0, y)], stroke);
            }
        }
    }
}

/// Two hosts of a website, each with its start page and the pages below. What the scope takes
/// in is filled.
fn scope_picture(
    painter: &egui::Painter,
    c: egui::Pos2,
    scope: ScopeMode,
    p: &theme::Palette,
    chosen: bool,
) {
    let color = if chosen { p.accent } else { p.muted };
    let faint = egui::Stroke::new(1.0, p.muted.gamma_multiply(0.6));
    for (host, x) in [-20.0, 4.0].into_iter().enumerate() {
        for row in 0..3 {
            let taken = match scope {
                ScopeMode::AllSubdomains => true,
                ScopeMode::Host => host == 0,
                ScopeMode::Folder => host == 0 && row > 0,
                ScopeMode::SingleUrl => host == 0 && row == 1,
            };
            // The pages below the start page are moved in a little.
            let inset = if row == 0 { 0.0 } else { 5.0 };
            let min = c + vec2(x + inset, -14.0 + row as f32 * 10.0);
            let bar = egui::Rect::from_min_size(min, vec2(18.0 - inset, 7.0));
            if taken {
                painter.rect_filled(bar, 2, color);
            } else {
                painter.rect_stroke(bar, 2, faint, egui::StrokeKind::Inside);
            }
        }
    }
}

/// Kinds of addresses, with one choice for each: ask for them, only list them, or neither.
fn kinds<const N: usize>(
    f: &mut Form,
    names: &[&str; 3],
    rows: [(Option<FileSign>, &str, &str, &mut Switch); N],
) {
    for (sign, name, help, s) in rows {
        if !f.wants(name, help) {
            continue;
        }
        let before = match (s.crawl, s.store) {
            (true, _) => 0,
            (false, true) => 1,
            (false, false) => 2,
        };
        let mut chosen = before;
        kind_row(f.ui, sign, name, help, names, 3, &mut chosen);
        if chosen != before {
            // What is crawled is always listed.
            s.crawl = chosen == 0;
            s.store = chosen < 2;
        }
    }
}

/// A name to the left, and the first `offered` of three choices beside each other to the right.
/// The choices stand in the same columns on every row.
fn kind_row(
    ui: &mut Ui,
    sign: Option<FileSign>,
    name: &str,
    help: &str,
    names: &[&str; 3],
    offered: usize,
    chosen: &mut usize,
) {
    let p = theme::palette(ui);
    const HEIGHT: f32 = 32.0;
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let painter = ui.painter().clone();
    let layout = |text: &str| painter.layout_no_wrap(text.into(), small.clone(), p.text);
    let column = names
        .iter()
        .map(|n| layout(n).size().x + 24.0)
        .fold(76.0, f32::max);
    let width = ui.available_width();
    let indent = if sign.is_some() { 44.0 } else { 0.0 };
    let room = width - 3.0 * column - 16.0 - indent;
    let title = painter.layout(name.into(), body, p.text, room);
    let help =
        (!help.is_empty()).then(|| painter.layout(help.into(), small.clone(), p.muted, room));
    let high = title.size().y + help.as_ref().map_or(0.0, |h| 2.0 + h.size().y);
    let size = vec2(width, high.max(HEIGHT) + 12.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    // A thin line between the rows.
    let line = egui::Stroke::new(1.0, p.line.gamma_multiply(0.6));
    painter.hline(rect.x_range(), rect.bottom(), line);
    if let Some(sign) = sign {
        file_sign(&painter, rect.left_center() + vec2(16.0, 0.0), sign, &p);
    }
    let top = rect.left_center() + vec2(indent, -high / 2.0);
    let title_height = title.size().y;
    if ui.rect_contains_pointer(rect) {
        painter.galley_with_override_text_color(top, title, p.accent);
    } else {
        painter.galley(top, title, p.text);
    }
    if let Some(help) = help {
        painter.galley(top + vec2(0.0, title_height + 2.0), help, p.muted);
    }
    let left = rect.right() - 3.0 * column;
    let cell = |i: usize, n: usize| {
        egui::Rect::from_min_size(
            egui::pos2(left + i as f32 * column, rect.center().y - HEIGHT / 2.0),
            vec2(n as f32 * column, HEIGHT),
        )
    };
    let edge = egui::Stroke::new(1.0, p.line);
    painter.rect(cell(0, offered), 7, p.panel, edge, egui::StrokeKind::Inside);
    for (i, choice) in names.iter().enumerate().take(offered) {
        let area = cell(i, 1);
        let id = ui.scope_id().with((name, i));
        let response = ui.interact(area, id, egui::Sense::click());
        if response.clicked() {
            *chosen = i;
        }
        let on = *chosen == i;
        let label = format!("{name}: {choice}");
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &label));
        let inner = area.shrink(3.0);
        if on {
            painter.rect_filled(inner, 5, p.tint);
        } else if response.hovered() {
            painter.rect_filled(inner, 5, p.line.gamma_multiply(0.6));
        }
        if response.has_focus() {
            let focus = egui::Stroke::new(2.0, p.accent);
            painter.rect_stroke(inner, 5, focus, egui::StrokeKind::Outside);
        }
        let color = if on { p.text } else { p.muted };
        let middle = egui::Align2::CENTER_CENTER;
        painter.text(area.center(), middle, *choice, small.clone(), color);
        response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
}

/// How large a switch is.
const SWITCH: egui::Vec2 = vec2(48.0, 27.0);

/// A switch that slides between off and on.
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
    painter.circle_filled(egui::pos2(x, rect.center().y), r - 3.5, knob);
}

/// How far from the right the switch of a row starts.
const SWITCH_FROM_RIGHT: f32 = SWITCH.x + 8.0;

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
        ui.allocate_exact_size(vec2(width, height.max(SWITCH.y)), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, name));
    if ui.is_rect_visible(rect) {
        // The texts and the switch stand in the middle of the row.
        let top = rect.left_center() - vec2(0.0, height / 2.0);
        let title_height = title.size().y;
        // The name lights up under the pointer.
        if enabled && response.hovered() {
            painter.galley_with_override_text_color(top, title, p.accent);
        } else {
            painter.galley(top, title, p.text);
        }
        if let Some(help) = help {
            painter.galley(top + vec2(0.0, title_height + 3.0), help, p.muted);
        }
        let switch = egui::Rect::from_min_size(
            egui::pos2(
                rect.right() - SWITCH_FROM_RIGHT,
                rect.center().y - SWITCH.y / 2.0,
            ),
            SWITCH,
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
        if hot {
            painter.galley_with_override_text_color(top, title, p.accent);
        } else {
            painter.galley(top, title, p.text);
        }
        painter.galley(top + vec2(0.0, title_height + 3.0), help, p.muted);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// How hard a crawl works the website, as one choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pace {
    Gentle,
    Normal,
    Fast,
    Own,
}

impl Pace {
    /// The requests at the same time and per second.
    fn numbers(self) -> Option<(usize, Option<f64>)> {
        match self {
            Pace::Gentle => Some((1, Some(2.0))),
            Pace::Normal => Some((5, None)),
            Pace::Fast => Some((20, None)),
            Pace::Own => None,
        }
    }
}

fn speed(f: &mut Form, e: &mut Editor) {
    let c = &mut e.cfg;
    let numbers = (c.speed.concurrency, c.speed.max_requests_per_second);
    let before = [Pace::Gentle, Pace::Normal, Pace::Fast]
        .into_iter()
        .find(|p| !e.own_pace && p.numbers() == Some(numbers))
        .unwrap_or(Pace::Own);
    let mut pace = before;
    f.card(
        tr("How fast?"),
        tr("A faster crawl puts more load on the website."),
        |f| {
            let choices = [
                (
                    Pace::Gentle,
                    tr("Gentle"),
                    tr("1 page at a time, at most 2 per second. For small or sensitive websites."),
                ),
                (
                    Pace::Normal,
                    tr("Normal"),
                    tr("5 pages at a time. Suits most websites."),
                ),
                (
                    Pace::Fast,
                    tr("Fast"),
                    tr("20 pages at a time. For websites you look after."),
                ),
                (Pace::Own, tr("My own"), tr("Choose the numbers yourself.")),
            ];
            choice_cards(f, tr("Speed"), &mut pace, &choices, pace_picture);
            if pace != before {
                e.own_pace = pace == Pace::Own;
                if let Some((at_once, per_second)) = pace.numbers() {
                    c.speed.concurrency = at_once;
                    c.speed.max_requests_per_second = per_second;
                }
            }
            if pace == Pace::Own || !f.wanted.is_empty() {
                f.ui.add_space(6.0);
                f.row(
                    tr("Requests at the same time"),
                    tr("More is faster, but puts more load on the website."),
                    |ui| stepper(ui, &mut c.speed.concurrency, 1..=200),
                );
                f.limit(
                    tr("Requests per second"),
                    tr("For each host."),
                    &mut c.speed.max_requests_per_second,
                    5.0,
                    0.1..=1000.0,
                );
            }
        },
    );
    f.card(
        tr("If the website can't keep up"),
        "",
        |f| {
            f.switch(
                tr("Slow down when the website asks for it"),
                tr("The crawl slows down when the server is overloaded or answers “too many requests”, and speeds up again later."),
                &mut c.speed.auto_throttle,
            );
            f.number(
                tr("Longest wait the website can ask for"),
                tr("A website can say how long to wait before the next try."),
                tr("seconds"),
                &mut c.speed.max_retry_after_secs,
                0..=86_400,
            );
        },
    );
    f.card(
        tr("If an address doesn't work"),
        tr("How many more times it is asked for. 0 means that it isn't tried again."),
        |f| {
            let p = theme::palette(f.ui);
            for (sign, color, name, help, n) in [
                (
                    "500",
                    p.bad,
                    tr("New tries after a server error"),
                    tr("Something went wrong on the website."),
                    &mut c.retries.server_error,
                ),
                (
                    "···",
                    p.muted,
                    tr("New tries after no answer"),
                    tr("It took too long, or the connection was lost."),
                    &mut c.retries.connection,
                ),
                (
                    "429",
                    p.notice,
                    tr("New tries after “too many requests”"),
                    tr("The website wants SpiderCraft to wait a while."),
                    &mut c.retries.rate_limited,
                ),
            ] {
                let sign = Some(RowSign::Text(sign, color));
                f.signed_row(name, help, sign, |ui| stepper(ui, n, 0..=20));
            }
        },
    );
}

/// A speedometer, or sliders for one's own numbers.
fn pace_picture(
    painter: &egui::Painter,
    c: egui::Pos2,
    pace: Pace,
    p: &theme::Palette,
    chosen: bool,
) {
    let color = if chosen { p.accent } else { p.muted };
    let turn = match pace {
        Pace::Gentle => 0.15,
        Pace::Normal => 0.5,
        Pace::Fast => 0.85,
        Pace::Own => {
            for (y, x) in [(-9.0, 5.0), (0.0, -6.0), (9.0, 2.0)] {
                let line = egui::Stroke::new(2.0, color.gamma_multiply(0.6));
                painter.line_segment([c + vec2(-15.0, y), c + vec2(15.0, y)], line);
                painter.circle_filled(c + vec2(x, y), 4.0, color);
            }
            return;
        }
    };
    let c = c + vec2(0.0, 6.0);
    let at = |t: f32, r: f32| {
        let a = std::f32::consts::PI * (1.0 + t);
        c + vec2(a.cos(), a.sin()) * r
    };
    let arc = |from: f32, to: f32| {
        (0..=20)
            .map(|i| at(egui::lerp(from..=to, i as f32 / 20.0), 17.0))
            .collect::<Vec<_>>()
    };
    let faint = egui::Stroke::new(4.0, color.gamma_multiply(0.35));
    painter.add(egui::Shape::line(arc(0.0, 1.0), faint));
    painter.add(egui::Shape::line(
        arc(0.0, turn),
        egui::Stroke::new(4.0, color),
    ));
    painter.line_segment([c, at(turn, 12.0)], egui::Stroke::new(2.2, color));
    painter.circle_filled(c, 3.2, color);
}

/// How much of a website is crawled at most, as one choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extent {
    All,
    Large,
    Quick,
    Own,
}

impl Extent {
    /// The most addresses.
    fn most(self) -> Option<Option<u64>> {
        match self {
            Extent::All => Some(None),
            Extent::Large => Some(Some(10_000)),
            Extent::Quick => Some(Some(500)),
            Extent::Own => None,
        }
    }
}

fn limits(f: &mut Form, e: &mut Editor) {
    let l = &mut e.cfg.limits;
    let before = [Extent::All, Extent::Large, Extent::Quick]
        .into_iter()
        .find(|x| !e.own_limits && l.max_depth.is_none() && x.most() == Some(l.max_urls))
        .unwrap_or(Extent::Own);
    let mut extent = before;
    f.card(
        tr("When should the crawl stop?"),
        tr("A crawl that reaches a limit can't tell what is on the rest of the website."),
        |f| {
            let choices = [
                (
                    Extent::All,
                    tr("When everything is found"),
                    tr("No limit. Suits most websites."),
                ),
                (
                    Extent::Large,
                    tr("After 10,000 addresses"),
                    tr("For very large websites."),
                ),
                (
                    Extent::Quick,
                    tr("After 500 addresses"),
                    tr("A quick look at a new website."),
                ),
                (
                    Extent::Own,
                    tr("My own"),
                    tr("Choose the numbers yourself."),
                ),
            ];
            let about = tr("When the crawl stops");
            choice_cards(f, about, &mut extent, &choices, extent_picture);
            if extent != before {
                e.own_limits = extent == Extent::Own;
                if let Some(most) = extent.most() {
                    l.max_urls = most;
                    l.max_depth = None;
                }
            }
            if extent == Extent::Own || !f.wanted.is_empty() {
                f.ui.add_space(6.0);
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
            }
        },
    );
    f.card(
        tr("If an address is slow or very large"),
        tr("The standard values suit nearly every website."),
        |f| {
            f.number(
                tr("Wait for an answer"),
                tr("An address that takes longer counts as not answering."),
                tr("seconds"),
                &mut l.timeout_secs,
                1..=600,
            );
            f.folded(tr("More limits"), "", |f| {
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
            });
            let standard = Limits {
                max_urls: l.max_urls,
                max_depth: l.max_depth,
                ..Limits::default()
            };
            if f.wanted.is_empty() && *l != standard {
                f.ui.scope(|ui| {
                    theme::large_buttons(ui);
                    if ui.button(tr("Standard values")).clicked() {
                        *l = standard;
                    }
                });
                f.ui.add_space(4.0);
            }
        },
    );
}

/// The pages of a website; as many as are crawled are filled.
fn extent_picture(
    painter: &egui::Painter,
    c: egui::Pos2,
    extent: Extent,
    p: &theme::Palette,
    chosen: bool,
) {
    let filled = match extent {
        Extent::All => 9,
        Extent::Large => 6,
        Extent::Quick => 2,
        Extent::Own => return pace_picture(painter, c, Pace::Own, p, chosen),
    };
    let color = if chosen { p.accent } else { p.muted };
    for i in 0..9 {
        let at = c + vec2((i % 3) as f32 * 13.0 - 13.0, (i / 3) as f32 * 13.0 - 13.0);
        let page = egui::Rect::from_center_size(at, vec2(9.0, 10.0));
        if i < filled {
            painter.rect_filled(page, 2, color);
        } else {
            let faint = egui::Stroke::new(1.0, p.muted.gamma_multiply(0.6));
            painter.rect_stroke(page, 2, faint, egui::StrokeKind::Inside);
        }
    }
}

fn filters(f: &mut Form, e: &mut Editor) {
    f.card_block(
        tr("Only crawl addresses that match"),
        tr("An address is crawled if any of the lines is found in it. Empty means everything."),
        |ui| {
            let choices = [
                (tr("Blog"), &["/blog/"][..]),
                (tr("Products"), &["/products/"][..]),
            ];
            quick_lines(ui, &mut e.include, &choices);
            lines_field(
                ui,
                tr("Only crawl addresses that match"),
                "/blog/",
                &mut e.include,
            );
        },
    );
    f.card_block(
        tr("Leave out addresses that match"),
        tr("An address is left out if any of the lines is found in it, even if it matches above."),
        |ui| {
            let choices = [
                (tr("Sorting and filters"), &["[?&](sort|order|filter)="][..]),
                (tr("Internal search"), &["/search", "[?&](q|s)="][..]),
                (tr("PDF files"), &["\\.pdf($|\\?)"][..]),
                (tr("Everything with a ?"), &["\\?"][..]),
            ];
            quick_lines(ui, &mut e.exclude, &choices);
            lines_field(
                ui,
                tr("Leave out addresses that match"),
                "/archive/",
                &mut e.exclude,
            );
        },
    );
    if !f.wanted.is_empty() {
        return;
    }
    let rules = UrlRules::from_config(&e.built());
    f.card(
        tr("What happens"),
        tr("Examples with the lines above. Write an address of your own to try it."),
        |f| {
            let ui = &mut *f.ui;
            try_field(ui, &mut e.try_address);
            let Ok(rules) = rules else {
                bad_rule(ui);
                return;
            };
            let samples = [
                "https://example.com/blog/summer",
                "https://example.com/products/shoes",
                "https://example.com/products/shoes?sort=price",
                "https://example.com/search?q=shoes",
                "https://example.com/files/prices.pdf",
            ];
            for (own, url) in examples(&e.try_address, &samples) {
                let allowed = rules
                    .normalise_discovered(url.clone())
                    .is_some_and(|u| rules.allowed(&u));
                verdict_row(ui, url.as_str(), allowed, own);
            }
            ui.add_space(4.0);
        },
    );
    f.card(tr("Good to know"), "", |f| {
        let p = theme::palette(f.ui);
        f.ui.columns(2, |columns| {
            points(
                &mut columns[0],
                tr("How to write"),
                p.accent,
                false,
                &[
                    tr("One line for each rule. Ordinary text such as /blog/ works as it is."),
                    tr("Write \\? for a question mark and \\. for a dot. The lines are regular expressions."),
                    tr("Capital and small letters are different."),
                ],
            );
            points(
                &mut columns[1],
                tr("What it means"),
                p.notice,
                false,
                &[
                    tr("The address you start at is always crawled."),
                    tr("The rules also count for images, files and links to other websites."),
                    tr("What is left out isn't listed in the results either."),
                ],
            );
        });
    });
}

/// Common rules to turn on and off with a click. Each stands for lines in the field below.
fn quick_lines(ui: &mut Ui, text: &mut String, choices: &[(&str, &[&str])]) {
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().interact_size.y = 30.0;
        ui.spacing_mut().button_padding = vec2(12.0, 4.0);
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let about = theme::muted(ui, tr("Common choices"));
        ui.label(about.small());
        for (name, wanted) in choices {
            let now = lines(text);
            let on = wanted.iter().all(|w| now.iter().any(|l| l == w));
            if chip(ui, name, on, &wanted.join("\n")) {
                let mut now = now;
                now.retain(|l| !wanted.contains(&l.as_str()));
                if !on {
                    now.extend(wanted.iter().map(|w| w.to_string()));
                }
                *text = now.join("\n");
            }
        }
    });
    ui.add_space(6.0);
}

/// A small round button that is on or off. Returns true when it is clicked.
fn chip(ui: &mut Ui, name: &str, on: bool, hint: &str) -> bool {
    chip_with(ui, None, name, on, hint)
}

/// The same, with a picture in front of the name.
fn chip_with(
    ui: &mut Ui,
    picture: Option<egui::Image<'static>>,
    name: &str,
    on: bool,
    hint: &str,
) -> bool {
    let p = theme::palette(ui);
    let (fill, edge) = if on {
        (p.tint, p.accent)
    } else {
        (p.sheet.lerp_to_gamma(p.line, 0.4), p.line)
    };
    let mut inside = egui::Atoms::new(chip_sign(on));
    if let Some(picture) = picture {
        inside.push_right(picture);
    }
    inside.push_right(name.to_string());
    let button = egui::Button::new(inside)
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, edge))
        .corner_radius(15);
    let mut response = ui.add(button);
    if !hint.is_empty() {
        response = response.on_hover_text(hint);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
    response.clicked()
}

/// A tick for a choice that is on, or a plus for one that can be added.
fn chip_sign(on: bool) -> egui::Atom<'static> {
    egui::Atom::paint(vec2(12.0, 12.0), move |ui, args| {
        let (c, color) = (args.rect.center(), args.fallback_text_color);
        let stroke = egui::Stroke::new(1.7, color);
        let painter = ui.painter();
        if on {
            let tick = vec![
                c + vec2(-4.4, 0.2),
                c + vec2(-1.4, 3.3),
                c + vec2(4.6, -3.4),
            ];
            painter.add(egui::Shape::line(tick, stroke));
        } else {
            painter.line_segment([c - vec2(4.0, 0.0), c + vec2(4.0, 0.0)], stroke);
            painter.line_segment([c - vec2(0.0, 4.0), c + vec2(0.0, 4.0)], stroke);
        }
    })
}

/// A field with one entry per line.
fn lines_field(ui: &mut Ui, name: &str, hint: &str, text: &mut String) {
    egui::ScrollArea::vertical()
        .id_salt(name)
        .max_height(150.0)
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(text)
                    .id_salt(name)
                    .font(egui::TextStyle::Monospace)
                    .hint_text(hint)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            )
            .accessible_name(name);
        });
}

/// A field for an address to try the rules on.
fn try_field(ui: &mut Ui, text: &mut String) {
    ui.add_space(2.0);
    ui.add(
        egui::TextEdit::singleline(text)
            .id_salt("try-address")
            .hint_text(tr("Try an address of your own"))
            .margin(egui::Margin::symmetric(12, 11))
            .desired_width(f32::INFINITY),
    )
    .accessible_name(tr("Try an address of your own"));
    ui.add_space(6.0);
}

fn bad_rule(ui: &mut Ui) {
    let color = theme::palette(ui).bad;
    ui.label(
        RichText::new(tr(
            "One of the rules can't be read, so nothing can be shown.",
        ))
        .color(color),
    );
}

/// The user's own address first, if it is one, then the samples.
fn examples(own: &str, samples: &[&str]) -> Vec<(bool, url::Url)> {
    let own = start_url(own).map(|u| (true, u));
    let samples = samples
        .iter()
        .filter_map(|s| Some((false, url::Url::parse(s).ok()?)));
    own.into_iter().chain(samples).collect()
}

/// One line of text that is cut at a width.
fn cut_line(ui: &Ui, text: &str, color: egui::Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.fonts_mut(|f| f.layout_job(job))
}

/// The ground of a row of examples: striped by the rows' places, and tinted for the user's own.
fn example_row(ui: &mut Ui, own: bool) -> egui::Rect {
    let p = theme::palette(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), egui::Sense::hover());
    let back = if own {
        p.tint
    } else {
        p.sheet.lerp_to_gamma(p.line, 0.35)
    };
    ui.painter()
        .rect_filled(rect.shrink2(vec2(0.0, 1.5)), 6, back);
    rect
}

/// An address with a tick if it is crawled, or crossed out if it is left out.
fn verdict_row(ui: &mut Ui, address: &str, allowed: bool, own: bool) {
    let p = theme::palette(ui);
    let gap = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
    let rect = example_row(ui, own);
    ui.spacing_mut().item_spacing.y = gap;
    let (word, color) = if allowed {
        (tr("Crawled"), p.good)
    } else {
        (tr("Left out"), p.bad)
    };
    let small = egui::TextStyle::Small.resolve(ui.style());
    let word_text = ui.painter().layout_no_wrap(word.into(), small, color);
    let room = rect.width() - 36.0 - word_text.size().x - 28.0;
    let text = cut_line(ui, address, if allowed { p.text } else { p.muted }, room);
    let painter = ui.painter();
    let c = rect.left_center() + vec2(18.0, 0.0);
    let stroke = egui::Stroke::new(2.0, color);
    if allowed {
        let tick = vec![
            c + vec2(-4.8, 0.2),
            c + vec2(-1.5, 3.5),
            c + vec2(5.0, -3.8),
        ];
        painter.add(egui::Shape::line(tick, stroke));
    } else {
        painter.line_segment([c + vec2(-4.0, -4.0), c + vec2(4.0, 4.0)], stroke);
        painter.line_segment([c + vec2(4.0, -4.0), c + vec2(-4.0, 4.0)], stroke);
    }
    let at = |g: &egui::Galley, x: f32| egui::pos2(x, rect.center().y - g.size().y / 2.0);
    let left = rect.left() + 36.0;
    let wide = text.size().x;
    painter.galley(at(&text, left), text, p.text);
    if !allowed {
        let line = egui::Stroke::new(1.0, p.muted);
        painter.hline(left..=left + wide, rect.center().y + 1.0, line);
    }
    let x = rect.right() - 12.0 - word_text.size().x;
    painter.galley(at(&word_text, x), word_text, color);
    let about = format!("{address}: {word}");
    let id = ui.scope_id().with(("example", address));
    ui.interact(rect, id, egui::Sense::hover())
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &about));
}

/// An address as it is found, and as it is after the clean-up.
fn change_row(ui: &mut Ui, before: &str, after: Option<&str>, own: bool) {
    let p = theme::palette(ui);
    let gap = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
    let rect = example_row(ui, own);
    ui.spacing_mut().item_spacing.y = gap;
    let shown = after.unwrap_or(tr("Left out"));
    let half = (rect.width() - 24.0 - 36.0) / 2.0;
    let changed = after != Some(before);
    let color = match (after, changed) {
        (None, _) => p.bad,
        (_, true) => p.good,
        _ => p.muted,
    };
    let from = cut_line(ui, before, p.muted, half);
    let to = cut_line(ui, shown, color, half);
    let painter = ui.painter();
    let at = |g: &egui::Galley, x: f32| egui::pos2(x, rect.center().y - g.size().y / 2.0);
    painter.galley(at(&from, rect.left() + 12.0), from, p.muted);
    let middle = rect.left() + 12.0 + half + 18.0;
    let arrow = egui::Stroke::new(1.6, color);
    let y = rect.center().y;
    let line = |a: (f32, f32), b: (f32, f32)| {
        let at = |q: (f32, f32)| egui::pos2(middle + q.0, y + q.1);
        painter.line_segment([at(a), at(b)], arrow);
    };
    line((-8.0, 0.0), (7.0, 0.0));
    line((3.0, -4.0), (7.0, 0.0));
    line((3.0, 4.0), (7.0, 0.0));
    painter.galley(at(&to, middle + 18.0), to, color);
    let about = format!("{before} → {shown}");
    let id = ui.scope_id().with(("change", before));
    let response = ui.interact(rect, id, egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &about));
    response.on_hover_text(format!("{before}\n→ {shown}"));
}

fn rewrite(f: &mut Form, e: &mut Editor) {
    let rules = UrlRules::from_config(&e.built());
    if f.wanted.is_empty() {
        f.card(
            tr("One page, one address"),
            tr("The same page is often linked with different endings. Cleaned up, it is crawled and counted once."),
            |f| {
                let ui = &mut *f.ui;
                try_field(ui, &mut e.try_address);
                let Ok(rules) = &rules else {
                    bad_rule(ui);
                    return;
                };
                let samples = [
                    "https://example.com/shoes",
                    "https://example.com/shoes#reviews",
                    "https://example.com/shoes?sessionid=a81f",
                    "https://example.com/shoes?utm_source=news",
                    "http://www.example.com/shoes",
                ];
                let mut left = HashSet::new();
                for (own, url) in examples(&e.try_address, &samples) {
                    let after = rules.normalise_discovered(url.clone());
                    change_row(ui, url.as_str(), after.as_ref().map(|u| u.as_str()), own);
                    if !own {
                        left.extend(after);
                    }
                }
                ui.add_space(4.0);
                let sum = fill(
                    tr("Different addresses in the examples: {before} before, {after} after"),
                    &[
                        ("before", &samples.len().to_string()),
                        ("after", &left.len().to_string()),
                    ],
                );
                ui.label(theme::muted(ui, sum).small());
                ui.add_space(4.0);
            },
        );
    }
    f.card(
        tr("Remove what doesn't change the page"),
        tr("Only remove what leads to the same page. Otherwise pages are missed."),
        |f| {
            f.block(
                tr("Remove these parameters"),
                tr("What comes after ? in an address, such as sessionid in ?sessionid=a81f. One name per line."),
                |ui| {
                    let choices = [
                        (
                            tr("Visitor sessions"),
                            &["sessionid", "PHPSESSID", "jsessionid", "sid"][..],
                        ),
                        (
                            tr("Campaign codes (utm)"),
                            &[
                                "utm_source",
                                "utm_medium",
                                "utm_campaign",
                                "utm_term",
                                "utm_content",
                            ][..],
                        ),
                        (tr("Ad clicks"), &["gclid", "fbclid", "msclkid"][..]),
                    ];
                    quick_lines(ui, &mut e.remove, &choices);
                    lines_field(ui, tr("Remove these parameters"), "sessionid", &mut e.remove);
                    let note = tr("Tracking codes that are removed here can't be found by the checks.");
                    ui.label(theme::muted(ui, note).small());
                },
            );
            f.switch(
                tr("Keep what comes after #"),
                tr("It usually leads to a place on the same page, and search engines ignore it. Turn on only if each # shows a page of its own."),
                &mut e.cfg.rewrite.keep_fragment,
            );
        },
    );
    f.card_block(
        tr("Find and replace"),
        tr("For special cases. Every address that is found is changed, in this order. The left field is a regular expression."),
        |ui| {
            let list = &mut e.cfg.rewrite.regex_replace;
            // The common ones are turned on and off like the choices above.
            let mut on = String::new();
            let common = [
                (tr("http to https"), "^http://", "https://"),
                (tr("Without www"), "^(https?://)www\\.", "$1"),
            ];
            for (_, find, _) in common {
                if list.iter().any(|r| r.pattern == find) {
                    on.push_str(find);
                    on.push('\n');
                }
            }
            quick_lines(ui, &mut on, &common.map(|(name, find, _)| (name, [find])).each_ref().map(|(name, find)| (*name, &find[..])));
            let on = lines(&on);
            for (_, find, by) in common {
                let had = list.iter().any(|r| r.pattern == find);
                let wanted = on.iter().any(|l| l == find);
                if had && !wanted {
                    list.retain(|r| r.pattern != find);
                } else if wanted && !had {
                    list.push(RegexReplace {
                        pattern: find.into(),
                        replacement: by.into(),
                    });
                }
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

/// Who the crawl says it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Agent {
    SpiderCraft,
    Google,
    Chrome,
    Own,
}

impl Agent {
    fn text(self) -> Option<String> {
        match self {
            Agent::SpiderCraft => Some(RequestConfig::default().user_agent),
            Agent::Google => Some(
                "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)".into(),
            ),
            Agent::Chrome => Some(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/150.0.0.0 Safari/537.36".into(),
            ),
            Agent::Own => None,
        }
    }
}

fn identity(f: &mut Form, e: &mut Editor) {
    let r = &mut e.cfg.request;
    let before = [Agent::SpiderCraft, Agent::Google, Agent::Chrome]
        .into_iter()
        .find(|a| !e.own_agent && a.text().as_ref() == Some(&r.user_agent))
        .unwrap_or(Agent::Own);
    let mut agent = before;
    f.card(
        tr("Who does SpiderCraft say it is?"),
        tr("Every request carries a name, the user agent. Some websites answer differently depending on it."),
        |f| {
            let choices = [
                (
                    Agent::SpiderCraft,
                    "SpiderCraft",
                    tr("Its own name. Suits most websites."),
                ),
                (
                    Agent::Google,
                    "Googlebot",
                    tr("See what Google is sent. Firewalls may block it. For websites you look after."),
                ),
                (
                    Agent::Chrome,
                    "Chrome",
                    tr("Like a visitor with an ordinary web browser."),
                ),
                (Agent::Own, tr("My own"), tr("Write the text yourself.")),
            ];
            choice_cards(f, tr("User agent"), &mut agent, &choices, agent_picture);
            if agent != before {
                e.own_agent = agent == Agent::Own;
                if let Some(text) = agent.text() {
                    r.user_agent = text;
                }
            }
            f.ui.add_space(6.0);
            f.block(
                tr("Browser name (user agent)"),
                tr("This is the text the website gets."),
                |ui| {
                    ui.add_space(2.0);
                    let field = egui::TextEdit::singleline(&mut r.user_agent)
                        .font(egui::TextStyle::Monospace)
                        .margin(egui::Margin::symmetric(10, 7))
                        .desired_width(f32::INFINITY);
                    let field = ui.add(field).accessible_name(tr("Browser name (user agent)"));
                    if field.changed() {
                        e.own_agent = true;
                    }
                },
            );
            if f.wanted.is_empty() {
                let note = tr("The name that robots.txt is read for is chosen under “robots.txt and nofollow”.");
                f.ui.label(theme::muted(f.ui, note).small());
                f.ui.add_space(4.0);
            }
        },
    );
    f.card(
        tr("Cookies"),
        tr("Small notes that websites ask a visitor to keep and send back."),
        |f| {
            let choices = [
                (
                    CookieMode::Session,
                    tr("Only within a redirect"),
                    tr("Each page is fetched as by a new visitor. Suits most websites."),
                ),
                (
                    CookieMode::Persistent,
                    tr("Keep during the crawl"),
                    tr("Like one visitor who goes from page to page."),
                ),
                (
                    CookieMode::None,
                    tr("Never send cookies"),
                    tr("Some websites then send the visitor round in circles."),
                ),
            ];
            let words: Vec<&str> = choices.iter().flat_map(|c| [c.1, c.2]).collect();
            if f.wants(&format!("{} {}", tr("Cookies"), words.join(" ")), "") {
                for (mode, name, help) in choices {
                    if option_row(f.ui, name, help, r.cookies == mode).clicked() {
                        r.cookies = mode;
                    }
                    f.ui.add_space(4.0);
                }
            }
        },
    );
    f.card_block(
        tr("Extra request headers"),
        tr("For special needs, such as asking for a certain language. Sent with every request, also to other websites whose links are checked."),
        |ui| {
            let p = theme::palette(ui);
            let mut remove = None;
            for (i, (name, value)) in e.headers.iter_mut().enumerate() {
                pair_row(ui, |ui, width| {
                    ui.add(
                        egui::TextEdit::singleline(name)
                            .hint_text("Accept-Language")
                            .desired_width(width),
                    )
                    .accessible_name(tr("Name"));
                    ui.label(theme::muted(ui, ":"));
                    ui.add(
                        egui::TextEdit::singleline(value)
                            .hint_text("sv-SE")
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
            if let Some((name, _)) = e.headers.iter().find(|(n, _)| is_secret_header(n)) {
                let text = fill(
                    tr("“{name}” looks like a login. It is saved as it is and sent to other websites too. Use Password-protected sites instead if you can."),
                    &[("name", name.trim())],
                );
                ui.label(RichText::new(text).color(p.bad).small());
                ui.add_space(4.0);
            }
            ui.horizontal(|ui| {
                theme::large_buttons(ui);
                if ui.button(tr("Add a header")).clicked() {
                    e.headers.push(Default::default());
                }
                ui.add_space(6.0);
                let note = tr("Headers are saved with the crawl, so don't put passwords here.");
                ui.label(RichText::new(note).color(p.notice).small());
            });
        },
    );
}

/// Headers that usually hold something secret.
fn is_secret_header(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "authorization",
        "cookie",
        "token",
        "secret",
        "password",
        "api-key",
        "apikey",
    ]
    .iter()
    .any(|s| name.contains(s))
}

/// A small robot, a magnifying glass, a browser window or a pen.
fn agent_picture(
    painter: &egui::Painter,
    c: egui::Pos2,
    agent: Agent,
    p: &theme::Palette,
    chosen: bool,
) {
    let color = if chosen { p.accent } else { p.muted };
    let stroke = egui::Stroke::new(2.0, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let inside = egui::StrokeKind::Inside;
    match agent {
        Agent::SpiderCraft => {
            let head = egui::Rect::from_two_pos(at(-14.0, -7.0), at(14.0, 13.0));
            painter.rect_stroke(head, 6, stroke, inside);
            painter.line_segment([at(0.0, -7.0), at(0.0, -13.0)], stroke);
            painter.circle_filled(at(0.0, -14.0), 2.6, color);
            for x in [-5.5, 5.5] {
                painter.circle_filled(at(x, 1.0), 2.6, color);
            }
            painter.line_segment([at(-4.5, 7.5), at(4.5, 7.5)], stroke);
        }
        Agent::Google => {
            painter.circle_stroke(at(-3.0, -3.0), 10.0, egui::Stroke::new(2.4, color));
            painter.line_segment(
                [at(4.5, 4.5), at(13.0, 13.0)],
                egui::Stroke::new(4.0, color),
            );
        }
        Agent::Chrome => {
            let window = egui::Rect::from_two_pos(at(-16.0, -12.0), at(16.0, 12.0));
            painter.rect_stroke(window, 4, stroke, inside);
            painter.line_segment([at(-16.0, -4.5), at(16.0, -4.5)], stroke);
            for x in [-11.5, -6.5, -1.5] {
                painter.circle_filled(at(x, -8.0), 1.5, color);
            }
        }
        Agent::Own => {
            // A pen over a line.
            let pen = vec![
                at(-9.0, 5.0),
                at(5.0, -13.0),
                at(11.0, -8.0),
                at(-3.0, 9.5),
                at(-10.0, 11.0),
            ];
            painter.add(egui::Shape::closed_line(pen, stroke));
            painter.line_segment([at(2.0, 13.0), at(14.0, 13.0)], stroke);
        }
    }
}

fn logins(f: &mut Form, e: &mut Editor) {
    f.card_block(
        tr("Websites that ask for a name and password"),
        tr("For websites where the browser shows a small box for a name and password before the page. Common on test websites (HTTP basic authentication)."),
        |ui| {
            ui.add_space(4.0);
            login_picture(ui, !e.logins.is_empty());
            ui.add_space(14.0);
            let mut remove = None;
            for (i, l) in e.logins.iter_mut().enumerate() {
                let p = theme::palette(ui);
                egui::Frame::new()
                    .fill(p.sheet.lerp_to_gamma(p.line, 0.3))
                    .stroke(egui::Stroke::new(1.0, p.line))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            // The host gets the half, the name and the password a quarter each.
                            let gap = ui.spacing().item_spacing.x;
                            let width = ui.available_width() - 40.0 - 3.0 * gap - 24.0;
                            let field = |ui: &mut Ui, name: &str, label: &str, part: f32, edit: egui::TextEdit<'_>| {
                                ui.vertical(|ui| {
                                    ui.set_width(width * part);
                                    caption(ui, name);
                                    ui.add(edit.desired_width(width * part - 16.0))
                                        .accessible_name(label);
                                });
                            };
                            let host = egui::TextEdit::singleline(&mut l.host).hint_text("test.example.com");
                            let label = tr("Host, for example test.example.com");
                            field(ui, tr("Website"), label, 0.46, host);
                            let user = egui::TextEdit::singleline(&mut l.user);
                            field(ui, tr("User name"), tr("User name"), 0.27, user);
                            let hint = if l.env.is_empty() {
                                String::new()
                            } else {
                                format!("${}", l.env)
                            };
                            let id = ui.scope_id().with(("password", i));
                            let word = egui::TextEdit::singleline(&mut l.password)
                                .id(id)
                                .password(true)
                                .hint_text(hint);
                            field(ui, tr("Password"), tr("Password"), 0.27, word);
                            // Undo would keep every version of the password.
                            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                                state.clear_undoer();
                                state.store(ui.ctx(), id);
                            }
                            if remove_button(ui) {
                                remove = Some(i);
                            }
                        });
                    });
                ui.add_space(8.0);
            }
            if let Some(i) = remove {
                e.logins.remove(i);
            }
            ui.scope(|ui| {
                theme::large_buttons(ui);
                let first = e.logins.is_empty();
                let add = if first {
                    theme::primary(ui, true, tr("Add a login"))
                } else {
                    ui.button(tr("Add a login"))
                };
                if add.clicked() {
                    e.logins.push(Login {
                        host: String::new(),
                        user: String::new(),
                        password: String::new(),
                        env: String::new(),
                    });
                }
            });
        },
    );
    if !f.wanted.is_empty() {
        return;
    }
    f.card(tr("Is my password safe?"), "", |f| {
        let p = theme::palette(f.ui);
        f.ui.columns(2, |columns| {
            points(
                &mut columns[0],
                tr("Your password"),
                p.good,
                true,
                &[
                    tr("is only kept in memory while SpiderCraft is open, never in a file, a crawl or an export"),
                    tr("is only sent to the website you write it for"),
                    tr("is never given to AI assistants, or to the hidden browser that runs JavaScript"),
                    tr("is never sent without encryption to a website you crawl with https://"),
                ],
            );
            points(
                &mut columns[1],
                tr("Good to know"),
                p.notice,
                false,
                &[
                    tr("Write the password again the next time you start SpiderCraft."),
                    tr("The website and the user name are saved, in the settings and in the crawl."),
                    tr("If you crawl with http://, the password travels without encryption."),
                    tr("Login forms on the page itself, and codes by text message or an app, don't work."),
                ],
            );
        });
    });
}

/// A locked page, the login that is sent, and the page that opens.
fn login_picture(ui: &mut Ui, on: bool) {
    let names = [
        tr("The website is locked"),
        tr("SpiderCraft sends your login"),
        tr("The pages can be crawled"),
    ];
    steps_picture(
        ui,
        "login-picture",
        on,
        names,
        |painter, n, inside, p, how_on| {
            let used = p.line.lerp_to_gamma(p.accent, how_on);
            let c = inside.center();
            let at = |x: f32, y: f32| c + vec2(x, y);
            match n {
                0 => {
                    let lock = egui::Rect::from_two_pos(at(-14.0, -3.0), at(14.0, 19.0));
                    painter.rect_filled(lock, 4, p.muted);
                    let bow: Vec<egui::Pos2> = (0..=16)
                        .map(|i| {
                            let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
                            at(9.0 * a.cos(), -8.0 + 9.0 * a.sin())
                        })
                        .collect();
                    let stroke = egui::Stroke::new(3.0, p.muted);
                    painter.line_segment([at(-9.0, -8.0), at(-9.0, -3.0)], stroke);
                    painter.line_segment([at(9.0, -8.0), at(9.0, -3.0)], stroke);
                    painter.add(egui::Shape::line(bow, stroke));
                    painter.circle_filled(at(0.0, 8.0), 3.0, p.panel);
                }
                1 => {
                    // A field with a name and one with dots.
                    let stroke = egui::Stroke::new(1.6, used);
                    for y in [-13.0, 13.0] {
                        let field = egui::Rect::from_center_size(at(0.0, y), vec2(96.0, 19.0));
                        painter.rect_stroke(field, 4, stroke, egui::StrokeKind::Inside);
                    }
                    let name = egui::Rect::from_two_pos(at(-40.0, -15.5), at(-6.0, -10.5));
                    painter.rect_filled(name, 2, used);
                    for i in 0..6 {
                        painter.circle_filled(at(-37.0 + 9.0 * i as f32, 13.0), 2.6, used);
                    }
                }
                _ => page_picture(painter, inside.shrink(11.0), p, how_on),
            }
        },
    );
}

/// Which parts of a page count as its content, as one choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Counted {
    NoMenus,
    Main,
    All,
    Own,
}

impl Counted {
    /// The parts that count, none being all, and those that are left out.
    fn parts(self) -> Option<(&'static [&'static str], &'static [&'static str])> {
        match self {
            Counted::NoMenus => Some((&[], &["nav", "footer"])),
            Counted::Main => Some((&["main"], &["nav", "footer"])),
            Counted::All => Some((&[], &[])),
            Counted::Own => None,
        }
    }
}

fn content(f: &mut Form, e: &mut Editor) {
    let now = (lines(&e.count_in), lines(&e.count_out));
    let before = [Counted::NoMenus, Counted::Main, Counted::All]
        .into_iter()
        .find(|c| {
            let same = |(a, b): (&[&str], &[&str])| now.0 == a && now.1 == b;
            !e.own_content && c.parts().is_some_and(same)
        })
        .unwrap_or(Counted::Own);
    let mut counted = before;
    f.card(
        tr("Which text on a page counts?"),
        tr("Menus and footers are the same on every page, and make pages look longer and more alike than they are."),
        |f| {
            let choices = [
                (
                    Counted::NoMenus,
                    tr("All but menus and footers"),
                    tr("Suits most websites."),
                ),
                (
                    Counted::Main,
                    tr("Only the main part"),
                    tr("What the page marks as <main>. Pages without it count as empty."),
                ),
                (
                    Counted::All,
                    tr("The whole page"),
                    tr("Everything a visitor can read, also menus."),
                ),
                (
                    Counted::Own,
                    tr("My own"),
                    tr("Choose the parts yourself."),
                ),
            ];
            let about = tr("What counts as content");
            choice_cards(f, about, &mut counted, &choices, counted_picture);
            if counted != before {
                e.own_content = counted == Counted::Own;
                if let Some((with, without)) = counted.parts() {
                    e.count_in = with.join("\n");
                    e.count_out = without.join("\n");
                }
            }
            if counted == Counted::Own || !f.wanted.is_empty() {
                f.ui.add_space(8.0);
                f.block(
                    tr("Parts to leave out"),
                    tr("Click the common ones, or write CSS selectors, one per line."),
                    |ui| {
                        quick_lines(
                            ui,
                            &mut e.count_out,
                            &[
                                (tr("Menus"), &["nav"]),
                                (tr("Footers"), &["footer"]),
                                (tr("Page headers"), &["header"]),
                                (tr("Side columns"), &["aside"]),
                                (tr("Forms"), &["form"]),
                            ],
                        );
                        lines_field(ui, tr("Parts to leave out"), ".cookie-banner", &mut e.count_out);
                    },
                );
                f.block(
                    tr("Parts that count as content"),
                    tr("Only needed if a certain part should count. Empty means the whole page."),
                    |ui| {
                        quick_lines(
                            ui,
                            &mut e.count_in,
                            &[
                                (tr("Main part"), &["main"]),
                                (tr("Articles"), &["article"]),
                            ],
                        );
                        lines_field(ui, tr("Parts that count as content"), ".article-text", &mut e.count_in);
                    },
                );
            }
        },
    );
    if !f.wanted.is_empty() {
        return;
    }
    f.card(tr("What is it used for?"), "", |f| {
        let p = theme::palette(f.ui);
        f.ui.columns(2, |columns| {
            points(
                &mut columns[0],
                tr("This text is used to"),
                p.good,
                true,
                &[
                    tr("count words and find pages with little text"),
                    tr("find pages that say almost the same thing"),
                ],
            );
            points(
                &mut columns[1],
                tr("Good to know"),
                p.notice,
                false,
                &[
                    tr("Titles, headings, links and images are always read from the whole page."),
                    tr("Changes count from the next crawl."),
                ],
            );
        });
    });
}

/// A page with a menu, text and a footer. What counts is filled.
fn counted_picture(
    painter: &egui::Painter,
    c: egui::Pos2,
    counted: Counted,
    p: &theme::Palette,
    chosen: bool,
) {
    let (menus, beside) = match counted {
        Counted::NoMenus => (false, true),
        Counted::Main => (false, false),
        Counted::All => (true, true),
        Counted::Own => return pace_picture(painter, c, Pace::Own, p, chosen),
    };
    let color = if chosen { p.accent } else { p.muted };
    let part = |x: f32, y: f32, w: f32, h: f32, counts: bool| {
        let r = egui::Rect::from_min_size(c + vec2(x, y), vec2(w, h));
        if counts {
            painter.rect_filled(r, 2, color);
        } else {
            let faint = egui::Stroke::new(1.0, p.muted.gamma_multiply(0.6));
            painter.rect_stroke(r, 2, faint, egui::StrokeKind::Inside);
        }
    };
    part(-16.0, -19.0, 32.0, 6.0, menus);
    part(-16.0, -10.0, 21.0, 20.0, true);
    part(8.0, -10.0, 8.0, 20.0, beside);
    part(-16.0, 13.0, 32.0, 6.0, menus);
}

fn source(f: &mut Form, e: &mut Editor) {
    f.card(
        tr("Saved pages"),
        "",
        |f| {
            f.switch(
                tr("Save the source of pages"),
                tr("Counts for crawls that you start from now on. Each crawl takes more space on the computer."),
                &mut e.cfg.content.save_source,
            );
            if f.wanted.is_empty() {
                f.ui.add_space(8.0);
                source_picture(f.ui, e.cfg.content.save_source);
                f.ui.add_space(10.0);
                let why = tr("SpiderCraft normally keeps only what it found on a page. With this on, a copy of the page's HTML is kept too.");
                f.ui.label(theme::muted(f.ui, why).small());
                f.ui.add_space(4.0);
            }
        },
    );
    if !f.wanted.is_empty() {
        return;
    }
    f.card(tr("Do I need it?"), "", |f| {
        let p = theme::palette(f.ui);
        f.ui.columns(2, |columns| {
            points(
                &mut columns[0],
                tr("Turn it on if you want to"),
                p.good,
                true,
                &[
                    tr("look for new words and phrases later, without crawling again"),
                    tr("read a page's HTML as it was at the time of the crawl"),
                    tr("search in the HTML, for example for a script or a tag"),
                ],
            );
            points(
                &mut columns[1],
                tr("Good to know"),
                p.notice,
                false,
                &[
                    tr("Click an address in the results and choose Source to read it."),
                    tr("All checks work without it."),
                    tr("If JavaScript is run, the page is saved as it is afterwards."),
                ],
            );
        });
    });
}

/// The page, the copy that is saved with the crawl, and reading it later.
fn source_picture(ui: &mut Ui, on: bool) {
    let names = [
        tr("The page is crawled"),
        tr("A copy is saved with the crawl"),
        tr("Read and search it later"),
    ];
    steps_picture(
        ui,
        "source-picture",
        on,
        names,
        |painter, n, inside, p, how_on| {
            let used = p.line.lerp_to_gamma(p.accent, how_on);
            let c = inside.center();
            let code = |r: egui::Rect, color: egui::Color32| {
                // Lines of HTML, moved in like code.
                for (i, (x, w)) in [
                    (0.0, 0.5),
                    (0.14, 0.7),
                    (0.28, 0.5),
                    (0.14, 0.42),
                    (0.0, 0.3),
                ]
                .into_iter()
                .enumerate()
                {
                    let min = r.min + vec2(x * r.width(), i as f32 * r.height() / 5.0);
                    let bar = egui::Rect::from_min_size(min, vec2(w * r.width(), 5.0));
                    painter.rect_filled(bar, 2, color);
                }
            };
            match n {
                0 => page_picture(painter, inside.shrink(11.0), p, 1.0),
                1 => {
                    // A sheet with HTML, and an arrow down onto a tray.
                    let sheet = egui::Rect::from_center_size(c - vec2(24.0, 0.0), vec2(48.0, 60.0));
                    let stroke = egui::Stroke::new(1.6, used);
                    painter.rect_stroke(sheet, 4, stroke, egui::StrokeKind::Inside);
                    painter.text(
                        sheet.center(),
                        egui::Align2::CENTER_CENTER,
                        "</>",
                        egui::FontId::monospace(15.0),
                        used,
                    );
                    let at = |x: f32, y: f32| c + vec2(32.0 + x, y);
                    let thick = egui::Stroke::new(2.2, used);
                    painter.line_segment([at(0.0, -17.0), at(0.0, 8.0)], thick);
                    painter.line_segment([at(-7.0, 1.0), at(0.0, 8.0)], thick);
                    painter.line_segment([at(7.0, 1.0), at(0.0, 8.0)], thick);
                    painter.line_segment([at(-13.0, 9.0), at(-13.0, 17.0)], thick);
                    painter.line_segment([at(-13.0, 17.0), at(13.0, 17.0)], thick);
                    painter.line_segment([at(13.0, 17.0), at(13.0, 9.0)], thick);
                }
                _ => {
                    let color = p.line.lerp_to_gamma(p.muted, how_on);
                    code(inside.shrink2(vec2(18.0, 14.0)), color);
                    // A magnifying glass over it.
                    let lens = c + vec2(28.0, 6.0);
                    painter.circle(lens, 14.0, p.panel, egui::Stroke::new(2.4, used));
                    let handle = egui::Stroke::new(4.0, used);
                    painter
                        .line_segment([lens + vec2(10.5, 10.5), lens + vec2(19.0, 19.0)], handle);
                }
            }
        },
    );
}

fn javascript(f: &mut Form, e: &mut Editor) {
    static FOUND: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();
    let found = *FOUND.get_or_init(|| spidercraft_core::browser::find().map(|p| browser_name(&p)));
    let j = &mut e.cfg.javascript;
    f.card(
        tr("Pages built by JavaScript"),
        "",
        |f| {
            f.switch(
                tr("Run the JavaScript of pages"),
                tr("Each page is opened in a hidden browser. The crawl gets much slower."),
                &mut j.run,
            );
            if f.wanted.is_empty() {
                let p = theme::palette(f.ui);
                let (color, text) = match found {
                    Some(name) => (
                        p.good,
                        fill(tr("Uses {browser} on this computer"), &[("browser", name)]),
                    ),
                    None => (
                        p.bad,
                        tr("No Edge or Chrome was found on this computer. Install one of them to run JavaScript.").to_string(),
                    ),
                };
                f.ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, color);
                    let color = if found.is_some() { p.muted } else { p.bad };
                    ui.label(RichText::new(text).color(color).small());
                });
                f.ui.add_space(14.0);
                script_picture(f.ui, j.run);
                f.ui.add_space(10.0);
                let why = tr("Some websites send a nearly empty page and let scripts fill in the text. With this on, SpiderCraft reads the finished page, as a visitor sees it.");
                f.ui.label(theme::muted(f.ui, why).small());
                f.ui.add_space(4.0);
            }
        },
    );
    if j.run {
        f.card(tr("How pages are opened"), "", |f| {
            f.switch(
                tr("Check links to other websites in the browser"),
                tr("Finds pages that answer OK but then show “not found”. Only links whose answer is an empty page that JavaScript fills in are opened. Addresses that robots.txt keeps out are not."),
                &mut j.check_external,
            );
            f.number(
                tr("Wait for a page at most"),
                tr("A page is read as soon as nothing more is loading, or when this time is over."),
                tr("seconds"),
                &mut j.wait_secs,
                1..=60,
            );
        });
    }
    if !f.wanted.is_empty() {
        return;
    }
    f.card(tr("Do I need it?"), "", |f| {
        let p = theme::palette(f.ui);
        f.ui.columns(2, |columns| {
            points(
                &mut columns[0],
                tr("Turn it on if"),
                p.good,
                true,
                &[
                    tr("titles, texts or links that you see on the website are missing in the crawl"),
                    tr("the website is made with React, Vue, Angular or something similar"),
                    tr("links lead to pages that only show “not found” after they have loaded"),
                ],
            );
            points(
                &mut columns[1],
                tr("Good to know"),
                p.notice,
                false,
                &[
                    tr("Most websites don't need it, and the crawl is much faster without."),
                    tr("The scripts run on this computer, in an empty browser profile that is deleted afterwards."),
                    tr("Common visitor statistics are blocked, so that the crawl isn't counted as visits."),
                ],
            );
        });
    });
}

/// What a browser is called, from its program file.
fn browser_name(program: &std::path::Path) -> &'static str {
    let file = program.file_stem().unwrap_or_default().to_string_lossy();
    let file = file.to_lowercase();
    if file.contains("edge") {
        "Microsoft Edge"
    } else if file.contains("brave") {
        "Brave"
    } else if file.contains("chromium") || program.to_string_lossy().contains("Chromium") {
        "Chromium"
    } else if file.contains("chrome") {
        "Google Chrome"
    } else {
        "Chromium"
    }
}

/// Short points under a heading, each with a tick or a dot in front.
fn points(ui: &mut Ui, title: &str, color: egui::Color32, ticks: bool, texts: &[&str]) {
    ui.label(theme::strong(title));
    ui.add_space(2.0);
    for text in texts {
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(14.0, 18.0), egui::Sense::hover());
            let c = rect.center();
            if ticks {
                let line = vec![
                    c + vec2(-4.5, 0.2),
                    c + vec2(-1.4, 3.4),
                    c + vec2(4.8, -3.6),
                ];
                let stroke = egui::Stroke::new(1.8, color);
                ui.painter().add(egui::Shape::line(line, stroke));
            } else {
                ui.painter().circle_filled(c, 2.6, color);
            }
            ui.add(egui::Label::new(theme::muted(ui, *text)).wrap());
        });
    }
}

/// The page as it is sent, the browser that runs its scripts, and what SpiderCraft reads.
fn script_picture(ui: &mut Ui, on: bool) {
    let names = [
        tr("What the website sends"),
        tr("A hidden browser runs the scripts"),
        tr("What SpiderCraft reads"),
    ];
    steps_picture(
        ui,
        "script-picture",
        on,
        names,
        |painter, n, inside, p, how_on| {
            let used = p.line.lerp_to_gamma(p.accent, how_on);
            let c = inside.center();
            match n {
                // Only a script, and a page without content.
                0 => {
                    let font = egui::FontId::monospace(15.0);
                    painter.text(c, egui::Align2::CENTER_CENTER, "<script>", font, p.muted);
                }
                // A sign for running something.
                1 => {
                    painter.circle_stroke(c, 22.0, egui::Stroke::new(2.0, used));
                    let play = vec![
                        c + vec2(-6.5, -10.0),
                        c + vec2(11.5, 0.0),
                        c + vec2(-6.5, 10.0),
                    ];
                    painter.add(egui::Shape::convex_polygon(play, used, egui::Stroke::NONE));
                }
                _ => page_picture(painter, inside.shrink(11.0), p, how_on),
            }
        },
    );
}

/// Three small windows with arrows between them that tell what a setting does. All but the
/// first are dim until it is turned on. `draw` fills window `n`, and gets how far on it is.
fn steps_picture(
    ui: &mut Ui,
    id: &str,
    on: bool,
    names: [&str; 3],
    draw: impl Fn(&egui::Painter, usize, egui::Rect, &theme::Palette, f32),
) {
    let p = theme::palette(ui);
    let how_on = ui.ctx().animate_bool_responsive(ui.scope_id().with(id), on);
    const GAP: f32 = 44.0;
    const HEIGHT: f32 = 104.0;
    let width = ((ui.available_width() - 2.0 * GAP) / 3.0).clamp(90.0, 210.0);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let captions = names.map(|name| {
        let mut job = egui::text::LayoutJob::simple(name.into(), small.clone(), p.text, width);
        job.halign = Align::Center;
        ui.fonts_mut(|f| f.layout_job(job))
    });
    let below = captions.iter().map(|c| c.size().y).fold(0.0, f32::max);
    let size = vec2(3.0 * width + 2.0 * GAP, HEIGHT + 8.0 + below);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let about = names.join(" → ");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &about));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    // The browser's part is dim until it is used.
    let used = p.line.lerp_to_gamma(p.accent, how_on);
    for (n, caption) in captions.into_iter().enumerate() {
        let left = rect.left() + n as f32 * (width + GAP);
        let window = egui::Rect::from_min_size(egui::pos2(left, rect.top()), vec2(width, HEIGHT));
        let edge = if n == 0 { p.muted } else { used };
        let stroke = egui::Stroke::new(1.4, edge);
        painter.rect(window, 7, p.panel, stroke, egui::StrokeKind::Inside);
        // The bar at the top of a browser window.
        let bar = window.top() + 16.0;
        painter.line_segment(
            [
                egui::pos2(window.left() + 1.0, bar),
                egui::pos2(window.right() - 1.0, bar),
            ],
            egui::Stroke::new(1.0, edge),
        );
        for dot in 0..3 {
            let x = window.left() + 10.0 + dot as f32 * 7.0;
            painter.circle_filled(egui::pos2(x, window.top() + 8.5), 2.0, edge);
        }
        let inside = egui::Rect::from_min_max(egui::pos2(window.left(), bar), window.max);
        draw(painter, n, inside, &p, how_on);
        painter.galley(
            egui::pos2(window.center().x, window.bottom() + 8.0),
            caption,
            p.text,
        );
        if n < 2 {
            let y = window.center().y;
            let (from, to) = (window.right() + 9.0, window.right() + GAP - 9.0);
            let arrow = egui::Stroke::new(2.0, used);
            let line = |a: egui::Pos2, b: egui::Pos2| painter.line_segment([a, b], arrow);
            line(egui::pos2(from, y), egui::pos2(to, y));
            line(egui::pos2(to - 6.0, y - 5.5), egui::pos2(to, y));
            line(egui::pos2(to - 6.0, y + 5.5), egui::pos2(to, y));
        }
    }
}

/// A page with a title, a picture, text and links; empty outlines when `how_on` is 0.
fn page_picture(painter: &egui::Painter, r: egui::Rect, p: &theme::Palette, how_on: f32) {
    let part = |x: f32, y: f32, w: f32, h: f32, color: egui::Color32| {
        let min = r.min + vec2(x * r.width(), y * r.height());
        let shape = egui::Rect::from_min_size(min, vec2(w * r.width(), h * r.height()));
        painter.rect_filled(shape, 2, color.gamma_multiply(how_on));
        let faint = p.line.gamma_multiply(1.0 - how_on);
        let outline = egui::Stroke::new(1.0, faint);
        painter.rect_stroke(shape, 2, outline, egui::StrokeKind::Inside);
    };
    part(0.0, 0.0, 0.72, 0.15, p.title);
    part(0.0, 0.28, 0.36, 0.72, p.good);
    for (y, w) in [(0.28, 0.56), (0.45, 0.50)] {
        part(0.44, y, w, 0.09, p.muted);
    }
    for (y, w) in [(0.68, 0.42), (0.87, 0.34)] {
        part(0.44, y, w, 0.10, p.accent);
    }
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
                list.push(new_search(list, String::new()));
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
                        theme::large_buttons(ui);
                        let new = lines(text);
                        if theme::primary(ui, !new.is_empty(), tr("Add these")).clicked() {
                            list.retain(|s| !s.find.trim().is_empty());
                            for find in new {
                                let known = list.iter().any(|s| s.find == find);
                                if !known {
                                    list.push(new_search(list, find));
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
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                theme::large_buttons(ui);
                let room = list.len() < MAX_SEARCHES;
                if theme::primary(ui, room, tr("Add a word or phrase")).clicked() {
                    list.push(new_search(list, String::new()));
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

/// A search in the colour that the others use the least.
fn new_search(others: &[SearchRule], find: String) -> SearchRule {
    let used = |hue: u16| others.iter().filter(|s| s.hue == Some(hue)).count();
    SearchRule {
        find,
        hue: segments::WORD_HUES.into_iter().min_by_key(|h| used(*h)),
        ..Default::default()
    }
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
                // The one that the others use the least.
                let used = |hue: u16| list.iter().filter(|s| s.hue == hue).count();
                let hue = segments::SEGMENT_HUES.into_iter().min_by_key(|h| used(*h));
                list.push(Segment {
                    hue: hue.unwrap_or(segments::SEGMENT_HUES[0]),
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
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                theme::large_buttons(ui);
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
                colours(ui, &mut s.hue);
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

/// The colours to choose from, as dots in a row.
fn colours(ui: &mut Ui, hue: &mut u16) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (h, name) in segments::hues() {
            let (rect, response) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::click());
            let on = *hue == h;
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name)
            });
            let painter = ui.painter();
            painter.circle_filled(rect.center(), 8.0, segments::color(ui, h));
            if on {
                let ring = egui::Stroke::new(1.5, theme::palette(ui).text);
                painter.circle_stroke(rect.center(), 10.5, ring);
            }
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(name)
                .clicked()
            {
                *hue = h;
            }
        }
        any_colour(ui, hue);
    });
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
    let mut hue = s.hue.unwrap_or(segments::nth_hue(0));
    let color = segments::color(ui, hue);
    card(ui, Some(color), |ui| {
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
        let mut colour = |ui: &mut Ui| {
            ui.vertical(|ui| {
                caption(ui, tr("Color"));
                colours(ui, &mut hue);
            });
        };
        let mut beside = false;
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
            // Beside the others where there is room, otherwise on a row of its own.
            let left = ui.max_rect().right() - ui.cursor().left();
            beside = left > 14.0 + 12.0 * 25.0;
            if beside {
                ui.add_space(14.0);
                colour(ui);
            }
        });
        if !beside {
            ui.add_space(6.0);
            colour(ui);
        }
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
    s.hue = Some(hue);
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
            let checks = &mut e.cfg.checks;
            let changed = !checks.only_indexable
                || checks.overrides.values().any(|o| *o != Override::default());
            f.row(
                tr("Go back to the default checks"),
                tr("Every check is on, with its usual type and priority."),
                |ui| {
                    let back = ui.add_enabled(changed, egui::Button::new(tr("Default")));
                    if back.clicked() {
                        checks.only_indexable = true;
                        checks.overrides.clear();
                    }
                    back
                },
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
                f.whole
                    || f.wanted.is_empty()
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
                                let line = egui::Rect::from_min_size(
                                    ui.max_rect().min,
                                    vec2(ui.available_width(), ui.spacing().interact_size.y),
                                );
                                let hot = ui.rect_contains_pointer(line);
                                let text = RichText::new(name);
                                ui.checkbox(&mut on, if hot { text.color(p.accent) } else { text });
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

/// How much the checks let through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Strictness {
    Standard,
    Strict,
    Relaxed,
    Own,
}

impl Strictness {
    /// The limits of a choice; none for one's own.
    fn limits(self) -> Option<Thresholds> {
        match self {
            Strictness::Standard => Some(Thresholds::default()),
            Strictness::Strict => Some(Thresholds {
                title_min_chars: 35,
                title_max_chars: 55,
                title_min_px: 250,
                title_max_px: 560,
                description_min_chars: 100,
                description_max_chars: 150,
                description_min_px: 550,
                description_max_px: 950,
                heading_max_chars: 70,
                url_max_chars: 90,
                min_words: 300,
                soft_404_max_words: 150,
                max_image_bytes: 200 * 1024,
                alt_max_chars: 100,
                max_depth: 3,
                max_internal_links: 300,
                max_external_links: 50,
                max_document_bytes: 1024 * 1024,
            }),
            Strictness::Relaxed => Some(Thresholds {
                title_min_chars: 15,
                title_max_chars: 70,
                title_min_px: 100,
                title_max_px: 680,
                description_min_chars: 50,
                description_max_chars: 180,
                description_min_px: 280,
                description_max_px: 1150,
                heading_max_chars: 150,
                url_max_chars: 200,
                min_words: 100,
                soft_404_max_words: 150,
                max_image_bytes: 1024 * 1024,
                alt_max_chars: 200,
                max_depth: 6,
                max_internal_links: 3000,
                max_external_links: 300,
                max_document_bytes: 5 * 1024 * 1024,
            }),
            Strictness::Own => None,
        }
    }
}

fn thresholds(f: &mut Form, e: &mut Editor) {
    let own = e.own_thresholds;
    let t = &mut e.cfg.checks.thresholds;
    let before = [
        Strictness::Standard,
        Strictness::Strict,
        Strictness::Relaxed,
    ]
    .into_iter()
    .find(|s| !own && s.limits().as_ref() == Some(&*t))
    .unwrap_or(Strictness::Own);
    let mut chosen = before;
    let about = tr("How strict should the checks be?");
    f.card(
        about,
        tr("Many checks compare with a number, such as how long a title may be. Outside it, you get a finding."),
        |f| {
            let choices = [
                (
                    Strictness::Standard,
                    tr("Standard"),
                    tr("Suits most websites."),
                ),
                (
                    Strictness::Strict,
                    tr("Strict"),
                    tr("Finds more, also small things."),
                ),
                (
                    Strictness::Relaxed,
                    tr("Relaxed"),
                    tr("Only what clearly stands out."),
                ),
                (
                    Strictness::Own,
                    tr("My own"),
                    tr("Change any number below."),
                ),
            ];
            choice_cards(f, about, &mut chosen, &choices, strictness_picture);
        },
    );
    if chosen != before {
        e.own_thresholds = chosen == Strictness::Own;
        if let Some(limits) = chosen.limits() {
            *t = limits;
        }
    }
    let (chars, px) = (tr("characters"), tr("pixels"));
    let most = 0..=1_000_000;
    f.card(
        tr("Titles"),
        tr("The heading of a search result. A long one is cut off, a short one says too little."),
        |f| {
            good_length(f);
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
        tr("The text below the heading in a search result."),
        |f| {
            good_length(f);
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
        f.threshold(
            LimitSign::Text("H1"),
            tr("Longest heading"),
            tr("A longer one is hard to take in."),
            chars,
            &mut t.heading_max_chars,
        );
        f.threshold(
            LimitSign::Image,
            tr("Longest alternative text"),
            tr("The text that describes an image."),
            chars,
            &mut t.alt_max_chars,
        );
        f.threshold(
            LimitSign::Lines,
            tr("Fewest words on a page"),
            tr("Pages with fewer words are reported as thin."),
            tr("words"),
            &mut t.min_words,
        );
        f.threshold(
            LimitSign::Text("404"),
            tr("Most words on a page that looks like “not found”"),
            tr("A short page that says it found nothing, but answers 200."),
            tr("words"),
            &mut t.soft_404_max_words,
        );
    });
    f.card(tr("Addresses and links"), "", |f| {
        f.threshold(
            LimitSign::Text("://"),
            tr("Longest address"),
            tr("Short addresses are easier to read and share."),
            chars,
            &mut t.url_max_chars,
        );
        f.threshold(
            LimitSign::Steps,
            tr("Most clicks from the start address"),
            tr("Pages further away are hard to find."),
            tr("clicks"),
            &mut t.max_depth,
        );
        f.threshold(
            LimitSign::Inside,
            tr("Most links within the website on a page"),
            tr("With too many, none of them stands out."),
            tr("links"),
            &mut t.max_internal_links,
        );
        f.threshold(
            LimitSign::Outside,
            tr("Most links to other websites on a page"),
            tr("Very many can look like spam."),
            tr("links"),
            &mut t.max_external_links,
        );
    });
    f.card(tr("File sizes"), tr("Larger files make pages slow."), |f| {
        for (sign, name, help, bytes) in [
            (
                LimitSign::Image,
                tr("Largest image"),
                tr("Heavy images often make a page slow."),
                &mut t.max_image_bytes,
            ),
            (
                LimitSign::Lines,
                tr("Largest page"),
                tr("Only the page's own HTML, without images and scripts."),
                &mut t.max_document_bytes,
            ),
        ] {
            let before = bytes.div_ceil(1024);
            let mut kb = before;
            f.threshold(sign, name, help, "kB", &mut kb);
            if kb != before {
                *bytes = kb.max(1) * 1024;
            }
        }
    });
}

fn strictness_picture(
    painter: &egui::Painter,
    c: egui::Pos2,
    strictness: Strictness,
    p: &theme::Palette,
    chosen: bool,
) {
    let pace = match strictness {
        Strictness::Relaxed => Pace::Gentle,
        Strictness::Standard => Pace::Normal,
        Strictness::Strict => Pace::Fast,
        Strictness::Own => Pace::Own,
    };
    pace_picture(painter, c, pace, p, chosen);
}

/// A bar that shows what the two numbers of a range stand for: too short, good and too long.
fn good_length(f: &mut Form) {
    if !f.wanted.is_empty() {
        return;
    }
    let ui = &mut *f.ui;
    let p = theme::palette(ui);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let size = vec2(ui.available_width(), 38.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let names = [tr("Too short"), tr("Good"), tr("Too long")];
    let about = names.join(" → ");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &about));
    let mut left = rect.left();
    for ((name, share), color) in names
        .iter()
        .zip([0.24, 0.52, 0.24])
        .zip([p.notice, p.good, p.notice])
    {
        let width = share * rect.width();
        let part = egui::Rect::from_min_size(
            egui::pos2(left + 1.5, rect.top() + 6.0),
            vec2(width - 3.0, 7.0),
        );
        ui.painter().rect_filled(part, 3, color);
        let below = egui::pos2(part.center().x, part.bottom() + 5.0);
        let middle = egui::Align2::CENTER_TOP;
        ui.painter()
            .text(below, middle, *name, small.clone(), p.muted);
        left += width;
    }
    ui.add_space(10.0);
}

/// What stands in front of a setting's name.
#[derive(Clone, Copy)]
enum RowSign<'a> {
    Text(&'a str, egui::Color32),
    Limit(LimitSign),
}

/// The small pictures in front of the limits of the checks.
#[derive(Clone, Copy)]
enum LimitSign {
    Text(&'static str),
    Image,
    Lines,
    Steps,
    Inside,
    Outside,
}

fn limit_sign(painter: &egui::Painter, c: egui::Pos2, sign: LimitSign, p: &theme::Palette) {
    match sign {
        LimitSign::Image => return file_sign(painter, c, FileSign::Image, p),
        LimitSign::Outside => return file_sign(painter, c, FileSign::Link, p),
        _ => {}
    }
    let tile = egui::Rect::from_center_size(c, vec2(32.0, 32.0));
    painter.rect_filled(tile, 8, p.tint);
    let stroke = egui::Stroke::new(1.6, p.accent);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let line = |points: &[egui::Pos2]| {
        painter.add(egui::Shape::line(points.to_vec(), stroke));
    };
    match sign {
        LimitSign::Text(text) => {
            let font = egui::FontId::proportional(12.5);
            painter.text(c, egui::Align2::CENTER_CENTER, text, font, p.accent);
        }
        LimitSign::Lines => {
            for (y, right) in [(-6.0, 8.0), (-2.0, 8.0), (2.0, 8.0), (6.0, 2.0)] {
                line(&[at(-8.0, y), at(right, y)]);
            }
        }
        // Pages after each other, each further from the start.
        LimitSign::Steps => {
            line(&[at(-8.0, -6.0), at(0.0, 0.0), at(8.0, 6.0)]);
            for i in [-1.0, 0.0, 1.0] {
                painter.circle_filled(at(8.0 * i, 6.0 * i), 2.8, p.accent);
            }
        }
        // An arrow into a box.
        LimitSign::Inside => {
            line(&[
                at(-1.0, -6.0),
                at(-7.0, -6.0),
                at(-7.0, 7.0),
                at(6.0, 7.0),
                at(6.0, 1.0),
            ]);
            line(&[at(7.0, -7.0), at(-1.0, 1.0)]);
            line(&[at(-1.0, -4.0), at(-1.0, 1.0), at(4.0, 1.0)]);
        }
        LimitSign::Image | LimitSign::Outside => {}
    }
}

fn words(f: &mut Form, e: &mut Editor) {
    f.card(
        tr("Texts that give a mistake away"),
        tr("Some texts show that something was forgotten on a page, such as a link that only says “Read more”. SpiderCraft looks for them and tells you which pages have them."),
        |f| {
            if f.wanted.is_empty() {
                f.ui.add_space(4.0);
                phrases_picture(f.ui);
                f.ui.add_space(4.0);
            }
        },
    );
    f.card_block(
        tr("Which languages is the website written in?"),
        tr("Click a language to add its common texts to the lists below. Click again to take them away. What you have written yourself is kept."),
        |ui| phrase_languages(ui, e),
    );
    f.list_card(
        tr("Link texts that say nothing"),
        tr("A link should tell where it leads. “Read more” doesn't, but “Read our price list” does. One text per line."),
        &mut e.anchors,
    );
    f.list_card(
        tr("Texts on “not found” pages"),
        tr("Some missing pages answer as if they worked, so search engines keep them. These texts reveal them. One text per line."),
        &mut e.not_found,
    );
    f.list_card(
        tr("Filler texts"),
        tr("Sample text that was left behind when the page was built. One text per line."),
        &mut e.placeholders,
    );
    f.list_card(
        tr("Tracking parameters"),
        tr("Names in addresses that only exist to follow visitors, the same in every language. A star matches any ending."),
        &mut e.tracking,
    );
}

/// A button for each language, SpiderCraft's own first.
fn phrase_languages(ui: &mut Ui, e: &mut Editor) {
    let own = e.language.resolve();
    let mut all: Vec<Language> = Language::SHOWN.to_vec();
    all.retain(|l| *l != Language::System);
    all.sort_by_key(|l| l.resolve() != own);
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().interact_size.y = 36.0;
        ui.spacing_mut().button_padding = vec2(14.0, 6.0);
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for l in all {
            let on = e.phrases().has(l.resolve());
            let picture = flag(ui.ctx(), l);
            if chip_with(ui, picture, l.native_name(), on, "") {
                e.phrases().choose(l.resolve(), !on);
            }
        }
    });
}

/// A link that says nothing, the list it is in, and the finding.
fn phrases_picture(ui: &mut Ui) {
    let names = [
        tr("A page has the text"),
        tr("It is in one of the lists"),
        tr("You see it among the findings"),
    ];
    let link = tr("Read more");
    let draw =
        |painter: &egui::Painter, n: usize, inside: egui::Rect, p: &theme::Palette, _: f32| {
            let c = inside.center();
            let bar = |x: f32, y: f32, w: f32, color: egui::Color32| {
                let r = egui::Rect::from_min_size(c + vec2(x, y), vec2(w, 5.0));
                painter.rect_filled(r, 2, color);
            };
            let font = egui::FontId::proportional(14.0);
            match n {
                0 => {
                    bar(-70.0, -26.0, 90.0, p.title);
                    bar(-70.0, -12.0, 140.0, p.muted);
                    let at = c + vec2(-70.0, 16.0);
                    let r = painter.text(at, egui::Align2::LEFT_CENTER, link, font, p.accent);
                    let line = egui::Stroke::new(1.0, p.accent);
                    painter.line_segment([r.left_bottom(), r.right_bottom()], line);
                }
                1 => {
                    let row = egui::Rect::from_center_size(c, vec2(150.0, 26.0));
                    painter.rect_filled(row, 5, p.tint);
                    painter.text(c, egui::Align2::CENTER_CENTER, link, font, p.accent);
                    bar(-40.0, -28.0, 80.0, p.line);
                    bar(-40.0, 23.0, 80.0, p.line);
                }
                _ => {
                    let sign = c + vec2(-52.0, 0.0);
                    painter.circle_filled(sign, 13.0, p.notice);
                    let mark = egui::Stroke::new(2.6, p.panel);
                    painter.line_segment([sign + vec2(0.0, -6.5), sign + vec2(0.0, 1.5)], mark);
                    painter.circle_filled(sign + vec2(0.0, 6.0), 1.7, p.panel);
                    bar(-28.0, -9.0, 92.0, p.title);
                    bar(-28.0, 4.0, 70.0, p.muted);
                }
            }
        };
    steps_picture(ui, "phrases-picture", true, names, draw);
}

fn appearance_section(f: &mut Form, e: &mut Editor) {
    language(f, e);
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
    let about = tr("Connect an assistant");
    f.card(
        tr("Let an AI assistant use SpiderCraft"),
        tr("Ask in your own words, and the assistant crawls the website and reads the results for you."),
        |f| {
            if f.wanted.is_empty() {
                f.ui.add_space(4.0);
                assistant_picture(f.ui);
                f.ui.add_space(4.0);
            }
        },
    );
    f.card(
        about,
        tr("This is done once. To disconnect it, remove SpiderCraft from the assistant's settings."),
        |f| {
            let choices = [
                (
                    assistant::Connect::Settings,
                    "Claude Desktop, Cursor …",
                    tr("Assistants with a settings file for MCP."),
                ),
                (
                    assistant::Connect::Command,
                    "Claude Code",
                    tr("One line in a terminal."),
                ),
            ];
            choice_cards(f, about, &mut e.connect, &choices, connect_picture);
            if f.wants(about, "mcp") {
                assistant::connect(f.ui, e.connect);
                f.ui.add_space(4.0);
            }
        },
    );
    let c = &mut e.assistant;
    f.card(
        tr("What the assistant may do"),
        tr("It follows your crawl settings, also for robots.txt. These are its own limits."),
        |f| {
            f.number(
                tr("Most addresses in one crawl"),
                tr("A crawl the assistant starts ends here."),
                "",
                &mut c.max_addresses,
                1..=1_000_000,
            );
            f.block(
                tr("Folder for the assistant's files"),
                tr("The only folder where it can save exports. It never replaces a file, and it can't open any files."),
                |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        theme::large_buttons(ui);
                        let choose = crate::bar::menu_entry(crate::bar::MenuSign::Folder, tr("Choose…"));
                        if ui.add(choose).clicked() {
                            actions.push(Action::PickAssistantFolder);
                        }
                        if c.folder.is_some() && ui.button(tr("Standard folder")).clicked() {
                            c.folder = None;
                        }
                        let folder = assistant::folder(c).display().to_string();
                        let folder = theme::without_home(&folder);
                        ui.add(egui::Label::new(theme::muted(ui, &folder)).truncate());
                    });
                },
            );
            f.folded(tr("More limits"), "", |f| {
                f.number(
                    tr("Longest reply"),
                    tr("Longer replies are refused, and the assistant is asked to fetch fewer rows at a time."),
                    "kB",
                    &mut c.reply_kb,
                    10..=5_000,
                );
            });
        },
    );
    if !f.wanted.is_empty() {
        return;
    }
    f.card(tr("What you share"), "", |f| {
        let p = theme::palette(f.ui);
        f.ui.columns(2, |columns| {
            points(
                &mut columns[0],
                tr("Never given to the assistant"),
                p.good,
                true,
                &[tr("passwords"), tr("your own request headers")],
            );
            points(
                &mut columns[1],
                tr("Good to know"),
                p.notice,
                false,
                &[
                    tr("What it reads from a crawl is sent to the company behind it."),
                    tr("This window doesn't have to be open. Its crawls show up under Saved crawls."),
                ],
            );
        });
    });
}

/// A question to the assistant, the crawl it starts, and the answer.
fn assistant_picture(ui: &mut Ui) {
    let names = [
        tr("You ask the assistant"),
        tr("It lets SpiderCraft crawl"),
        tr("You get an answer"),
    ];
    let draw =
        |painter: &egui::Painter, n: usize, inside: egui::Rect, p: &theme::Palette, _: f32| {
            let c = inside.center();
            let at = |x: f32, y: f32| c + vec2(x, y);
            let bubble = |r: egui::Rect, color: egui::Color32| {
                painter.rect_filled(r, 8, color);
            };
            let bar = |x: f32, y: f32, w: f32, color: egui::Color32| {
                let r = egui::Rect::from_min_size(at(x, y), vec2(w, 5.0));
                painter.rect_filled(r, 2, color);
            };
            match n {
                0 => {
                    bubble(egui::Rect::from_center_size(c, vec2(92.0, 40.0)), p.tint);
                    let font = egui::FontId::proportional(24.0);
                    painter.text(c, egui::Align2::CENTER_CENTER, "?", font, p.accent);
                }
                1 => {
                    let stroke = egui::Stroke::new(1.8, p.accent);
                    for (x, y) in [(-34.0, 18.0), (0.0, 18.0), (34.0, 18.0)] {
                        painter.line_segment([at(0.0, -16.0), at(x, y)], stroke);
                        painter.circle_filled(at(x, y), 6.0, p.accent);
                    }
                    painter.circle_filled(at(0.0, -16.0), 8.0, p.accent);
                }
                _ => {
                    bubble(egui::Rect::from_center_size(c, vec2(112.0, 54.0)), p.tint);
                    bar(-44.0, -16.0, 60.0, p.title);
                    bar(-44.0, -3.0, 86.0, p.muted);
                    bar(-44.0, 10.0, 72.0, p.muted);
                }
            }
        };
    steps_picture(ui, "assistant-picture", true, names, draw);
}

/// A text file, or a line in a terminal.
fn connect_picture(
    painter: &egui::Painter,
    c: egui::Pos2,
    how: assistant::Connect,
    p: &theme::Palette,
    chosen: bool,
) {
    let color = if chosen { p.accent } else { p.muted };
    let text = match how {
        assistant::Connect::Settings => "{ }",
        assistant::Connect::Command => ">_",
    };
    let frame = egui::Rect::from_center_size(c, vec2(38.0, 30.0));
    let stroke = egui::Stroke::new(1.8, color);
    painter.rect_stroke(frame, 5, stroke, egui::StrokeKind::Inside);
    let font = egui::FontId::monospace(14.0);
    painter.text(c, egui::Align2::CENTER_CENTER, text, font, color);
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
    Some(egui::Image::from_texture((texture.id(), vec2(24.0, 15.6))).corner_radius(2))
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

fn language(f: &mut Form, e: &mut Editor) {
    let before = e.language.resolve();
    language_field(f, e);
    let now = e.language.resolve();
    if now != before {
        e.phrases().follow(before, now);
    }
}

fn language_field(f: &mut Form, e: &mut Editor) {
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
            ui.add_space(4.0);
            ui.spacing_mut().interact_size.y = 42.0;
            ui.spacing_mut().button_padding = vec2(14.0, 8.0);
            egui::ComboBox::from_id_salt("language")
                .selected_text(shown(ui, e.language))
                .width(260.0)
                // All of them at once, without a scroll bar.
                .height(700.0)
                .show_ui(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 34.0;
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
}

fn export(f: &mut Form, e: &mut Editor) {
    f.card(tr("Kind of file for exports"), "", |f| {
        let choices = [
            (
                FileType::Excel,
                FileType::Excel.name(),
                tr("Numbers and letters come out right without any choices."),
            ),
            (
                FileType::Csv,
                FileType::Csv.name(),
                tr("Plain text that works in every program."),
            ),
        ];
        let about = tr("Kind of file for exports");
        choice_cards(
            f,
            about,
            &mut e.file_type,
            &choices,
            |painter, c, t, p, chosen| {
                let color = if chosen { p.accent } else { p.muted };
                crate::bar::paint_file(painter, c, t, color, 2.1);
            },
        );
        if e.file_type == FileType::Csv || !f.wanted.is_empty() {
            f.ui.add_space(6.0);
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
                    let name = |d| match d {
                        Delimiter::ByLanguage => tr("Follows the language"),
                        Delimiter::Comma => tr("Comma"),
                        Delimiter::Semicolon => tr("Semicolon"),
                        Delimiter::Tab => tr("Tab"),
                    };
                    let sign = |d| {
                        crate::bar::character_sign(match d {
                            Delimiter::ByLanguage => "A",
                            Delimiter::Comma => ",",
                            Delimiter::Semicolon => ";",
                            Delimiter::Tab => "→",
                        })
                    };
                    pick_pictured(ui, "delimiter", &mut e.delimiter, &all, name, sign)
                },
            );
        }
    });
    f.card(tr("Name of the file"), "", |f| {
        f.block(
            tr("Names of exported files"),
            tr("Click what the name should hold, or write it yourself."),
            |ui| {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().interact_size.y = 30.0;
                    ui.spacing_mut().button_padding = vec2(12.0, 4.0);
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for (name, part) in [
                        (tr("Website"), "{domain}"),
                        (tr("What it holds"), "{report}"),
                        (tr("Date"), "{date}"),
                        (tr("Time"), "{time}"),
                    ] {
                        let on = e.file_pattern.contains(part);
                        if chip(ui, name, on, part) {
                            let text = if on {
                                e.file_pattern.replace(part, "")
                            } else {
                                format!("{} {part}", e.file_pattern)
                            };
                            let words: Vec<&str> = text.split_whitespace().collect();
                            e.file_pattern = words.join(" ");
                        }
                    }
                });
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::singleline(&mut e.file_pattern)
                        .font(egui::TextStyle::Monospace)
                        .margin(egui::Margin::symmetric(10, 7))
                        .hint_text(prefs::DEFAULT_PATTERN)
                        .desired_width(f32::INFINITY),
                )
                .accessible_name(tr("Names of exported files"));
            },
        );
    });
    if f.wanted.is_empty() {
        f.card(tr("This is what you get"), "", |f| export_example(f.ui, e));
    }
}

/// The name of a file as it would be, and the first rows in it.
fn export_example(ui: &mut Ui, e: &Editor) {
    let p = theme::palette(ui);
    let pattern = if e.file_pattern.trim().is_empty() {
        prefs::DEFAULT_PATTERN
    } else {
        &e.file_pattern
    };
    let now = crate::i18n::local_now();
    let kind = e.file_type;
    let file = prefs::file_name(
        pattern,
        "example.com",
        tr("Internal"),
        &now,
        kind.extension(),
    );
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(20.0, 22.0), egui::Sense::hover());
        crate::bar::paint_file(ui.painter(), rect.center(), kind, p.text, 1.1);
        ui.add(egui::Label::new(theme::strong(file)).truncate());
    });
    ui.add_space(4.0);
    let rows = [
        [tr("Address"), tr("Title"), tr("Response code")],
        ["https://example.com/", "Example", "200"],
        ["https://example.com/about", "About us", "200"],
        ["https://example.com/old", "", "404"],
    ];
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), 4.0 * 28.0), egui::Sense::hover());
    let painter = ui.painter();
    let edge = egui::Stroke::new(1.0, p.line);
    painter.rect(rect, 8, p.panel, edge, egui::StrokeKind::Inside);
    let at_row = |i: usize| rect.top() + 28.0 * i as f32;
    let middle = egui::Align2::LEFT_CENTER;
    if kind == FileType::Csv {
        let sign = match e.delimiter.byte(e.language.resolve()) {
            b'\t' => "→",
            b';' => ";",
            _ => ",",
        };
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        for (i, row) in rows.iter().enumerate() {
            let mut job = egui::text::LayoutJob::default();
            for (n, cell) in row.iter().enumerate() {
                if n > 0 {
                    job.append(sign, 0.0, egui::TextFormat::simple(font.clone(), p.accent));
                }
                job.append(cell, 0.0, egui::TextFormat::simple(font.clone(), p.text));
            }
            let line = ui.fonts_mut(|f| f.layout_job(job));
            let y = at_row(i) + 14.0 - line.size().y / 2.0;
            painter.galley(egui::pos2(rect.left() + 14.0, y), line, p.text);
        }
        return;
    }
    let font = egui::TextStyle::Small.resolve(ui.style());
    let columns = [0.0, 0.46, 0.78].map(|x| rect.left() + x * rect.width());
    let head = egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), at_row(1)));
    let top = egui::CornerRadius {
        nw: 8,
        ne: 8,
        sw: 0,
        se: 0,
    };
    painter.rect_filled(head, top, p.panel.lerp_to_gamma(p.good, 0.25));
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            painter.hline(rect.x_range(), at_row(i), edge);
        }
        for (x, cell) in columns.iter().zip(row) {
            let at = egui::pos2(x + 12.0, at_row(i) + 14.0);
            painter.text(at, middle, *cell, font.clone(), p.text);
        }
    }
    for x in &columns[1..] {
        painter.vline(*x, rect.y_range(), edge);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_are_found_by_their_old_names_and_the_words_of_the_trade() {
        let found = |wanted: &str| -> Vec<Section> {
            let all = Section::ALL.into_iter();
            all.filter(|s| s.is_called(wanted)).collect()
        };
        assert_eq!(found("word lists"), [Section::Words]);
        assert_eq!(found("rendering"), [Section::JavaScript]);
        assert_eq!(found("user agent"), [Section::Identity]);
        assert_eq!(found("user-agent"), [Section::Identity]);
        assert_eq!(found("stored"), [Section::Crawls]);
        assert!(found("cr").is_empty(), "too short to mean a section");
        assert!(
            found("ipt").is_empty(),
            "words are found by their beginning"
        );
    }

    #[test]
    fn every_section_is_in_the_list_once() {
        let listed: Vec<Section> = GROUPS.concat();
        assert_eq!(listed, Section::ALL, "the search goes in the same order");
        for s in Section::ALL {
            let times = GROUPS.iter().filter(|g| g.contains(&s)).count();
            assert_eq!(times, 1, "{s:?}");
        }
    }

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
