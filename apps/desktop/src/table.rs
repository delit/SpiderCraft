//! The table of addresses in the middle of the window. Only the rows on screen are read and drawn,
//! so its size doesn't matter.

use crate::app::{Action, App};
use crate::export::{self, Has, Report, Whose};
use crate::i18n::{fill, number, tr};
use crate::prefs::Prefs;
use crate::reader::{Reader, Request, Search};
use crate::settings::Section;
use crate::theme;
use crate::views::{self, View};
use eframe::egui::{self, Align, Key, Layout, Modifiers, RichText, Sense, Ui, vec2};
use egui_extras::{Column, TableBuilder};
use spidercraft_store::{Class, Filter, Side, UrlCol, UrlQuery, UrlRow};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::time::Duration;

pub const ROW_HEIGHT: f32 = 22.0;
/// Rows read beyond those on screen, so that slow scrolling never shows gaps.
const MARGIN: usize = 40;
const MAX_CACHED: usize = 4_000;

/// What the table is asked to list.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    query: UrlQuery,
    search: Search,
}

pub struct Table {
    pub view: View,
    pub filter: Filter,
    sort: UrlCol,
    descending: bool,
    pub search: String,
    regex: bool,
    address_only: bool,
    pub focus_search: bool,
    /// Only addresses on this side.
    pub side: Side,

    pub ids: Vec<i64>,
    /// Raised with every request; answers to earlier ones are ignored.
    key: u64,
    asked: Option<Asked>,
    pub waiting: bool,
    /// Why the search can't be done, usually a mistake in a regular expression.
    problem: Option<String>,

    /// Rows read so far, with the round of reading they belong to. Rows of earlier rounds stay on
    /// screen until new ones arrive.
    rows: HashMap<i64, (u64, UrlRow)>,
    round: u64,
    rows_for: Filter,
    rows_waiting: bool,
    visible: Range<usize>,

    pub selected: HashSet<i64>,
    /// The row shown in the lower pane, and the other end of a range selection.
    pub cursor: Option<i64>,
    anchor: Option<i64>,
    scroll_to: Option<i64>,
    detail_wanted: bool,
}

impl Table {
    pub fn new() -> Table {
        Table {
            view: View::All,
            filter: Filter::None,
            sort: UrlCol::Depth,
            descending: false,
            search: String::new(),
            regex: false,
            address_only: false,
            focus_search: false,
            side: Side::Both,
            ids: Vec::new(),
            key: 0,
            asked: None,
            waiting: false,
            problem: None,
            rows: HashMap::new(),
            round: 0,
            rows_for: Filter::None,
            rows_waiting: false,
            visible: 0..0,
            selected: HashSet::new(),
            cursor: None,
            anchor: None,
            scroll_to: None,
            detail_wanted: false,
        }
    }

    /// Forget the crawl; used when another one is opened.
    pub fn reset(&mut self) {
        *self = Table {
            key: self.key + 1,
            ..Table::new()
        };
    }

    pub fn show(&mut self, view: View, filter: Filter) {
        if self.view != view {
            self.sort = UrlCol::Depth;
            self.descending = false;
        }
        self.view = view;
        self.filter = filter;
    }

    /// The check or search the view is filtered on; rows then come with what it found.
    pub fn about(&self) -> Filter {
        match &self.filter {
            f @ (Filter::Check(_) | Filter::Search(_)) => f.clone(),
            _ => Filter::None,
        }
    }

    /// Select an address. If the current view doesn't list it, all addresses are shown.
    pub fn go_to(&mut self, id: i64) {
        if !self.view.lists_addresses() || !self.ids.contains(&id) {
            self.show(View::All, Filter::None);
            self.search.clear();
        }
        self.select_only(id);
    }

    fn select_only(&mut self, id: i64) {
        self.selected = HashSet::from([id]);
        self.cursor = Some(id);
        self.anchor = Some(id);
        self.scroll_to = Some(id);
        self.detail_wanted = true;
    }

    /// Read the same list again, because the crawl has more to show.
    pub fn ask_again(&mut self) {
        self.asked = None;
    }

    fn wanted(&self) -> Asked {
        Asked {
            query: UrlQuery {
                base: self.view.base(),
                filter: self.filter.clone(),
                side: self.side,
                headed: self.view.headed(),
                sort: self.sort,
                descending: self.descending,
            },
            search: Search {
                text: self.search.trim().to_string(),
                regex: self.regex,
                columns: if self.address_only {
                    vec![UrlCol::Address]
                } else {
                    vec![]
                },
            },
        }
    }

    /// Ask the reader for what is missing.
    pub fn fetch(&mut self, reader: &Reader) {
        if std::mem::take(&mut self.detail_wanted)
            && let Some(id) = self.cursor
        {
            reader.send(Request::Detail(id));
        }
        if !self.view.lists_addresses() {
            return;
        }
        let wanted = self.wanted();
        if self.asked.as_ref() != Some(&wanted) {
            self.key += 1;
            reader.send(Request::Ids {
                key: self.key,
                query: wanted.query.clone(),
                search: Some(wanted.search.clone()),
            });
            self.asked = Some(wanted);
            self.waiting = true;
            // Asking for a list makes the reader drop unanswered requests for rows.
            self.rows_waiting = false;
            return;
        }
        if self.waiting || self.rows_waiting {
            return;
        }
        let from = self.visible.start.saturating_sub(MARGIN);
        let to = (self.visible.end + MARGIN).min(self.ids.len());
        let round = self.round;
        let missing: Vec<i64> = self.ids[from.min(to)..to]
            .iter()
            .filter(|id| self.rows.get(id).is_none_or(|(r, _)| *r < round))
            .copied()
            .collect();
        if missing.is_empty() {
            return;
        }
        self.rows_waiting = true;
        reader.send(Request::Rows {
            key: self.key,
            ids: missing,
            about: self.about(),
        });
    }

    pub fn take_ids(&mut self, key: u64, ids: Result<Vec<i64>, String>, _took: Duration) {
        if key != self.key {
            return;
        }
        self.waiting = false;
        match ids {
            Ok(ids) => {
                self.problem = None;
                self.ids = ids;
                if self.selected.len() > 1 {
                    // Rows that are no longer listed can't be seen, copied or exported.
                    self.selected = self.selection().into_iter().collect();
                }
            }
            Err(why) => {
                self.problem = Some(why);
                self.ids = Vec::new();
            }
        }
        self.round += 1;
        let about = self.about();
        if self.rows_for != about {
            // The detail of a finding belongs to one check or search only.
            self.rows.clear();
            self.rows_for = about;
        }
    }

    pub fn take_rows(&mut self, key: u64, rows: Vec<UrlRow>) {
        if key != self.key {
            return;
        }
        self.rows_waiting = false;
        if self.rows.len() > MAX_CACHED {
            let keep: HashSet<i64> = self.ids
                [self.visible.start.min(self.ids.len())..self.visible.end.min(self.ids.len())]
                .iter()
                .copied()
                .collect();
            self.rows.retain(|id, _| keep.contains(id));
        }
        for r in rows {
            self.rows.insert(r.id, (self.round, r));
        }
    }

    pub fn failed(&mut self) {
        self.waiting = false;
        self.rows_waiting = false;
    }

    /// Columns shown in the current view. The address is always first.
    pub fn columns(&self, prefs: &Prefs) -> Vec<UrlCol> {
        chosen_columns(prefs, self.view, &self.filter)
    }

    fn index_of(&self, id: Option<i64>) -> Option<usize> {
        let id = id?;
        self.ids.iter().position(|i| *i == id)
    }

    /// The selected rows, in the order they are listed.
    pub fn selection(&self) -> Vec<i64> {
        self.ids
            .iter()
            .filter(|id| self.selected.contains(id))
            .copied()
            .collect()
    }

    fn click(&mut self, index: usize, m: Modifiers) {
        let Some(&id) = self.ids.get(index) else {
            return;
        };
        if m.shift
            && let Some(from) = self.index_of(self.anchor)
        {
            let range = from.min(index)..=from.max(index);
            if !m.command {
                self.selected.clear();
            }
            self.selected.extend(&self.ids[range]);
        } else if m.command {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
            self.anchor = Some(id);
        } else {
            self.selected = HashSet::from([id]);
            self.anchor = Some(id);
        }
        self.cursor = Some(id);
        self.detail_wanted = true;
    }

    /// Keys that work when no text field has the focus.
    pub fn keys(&mut self, ctx: &egui::Context) -> Option<Action> {
        let page = self.visible.len().saturating_sub(2).max(1) as isize;
        let (mut step, mut to, mut all, mut copy, mut shift) = (0, None, false, false, false);
        ctx.input_mut(|i| {
            for (key, n) in [
                (Key::ArrowDown, 1),
                (Key::ArrowUp, -1),
                (Key::PageDown, page),
                (Key::PageUp, -page),
            ] {
                step += n * i.count_and_consume_key(Modifiers::NONE, key) as isize;
                let with_shift = i.count_and_consume_key(Modifiers::SHIFT, key) as isize;
                step += n * with_shift;
                shift |= with_shift > 0;
            }
            if i.consume_key(Modifiers::NONE, Key::Home) {
                to = Some(0);
            }
            if i.consume_key(Modifiers::NONE, Key::End) {
                to = Some(usize::MAX);
            }
            all = i.consume_key(Modifiers::COMMAND, Key::A);
            copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
        });
        if all {
            self.selected = self.ids.iter().copied().collect();
        }
        if (step != 0 || to.is_some()) && !self.ids.is_empty() {
            let last = self.ids.len() - 1;
            let next = match (to, self.index_of(self.cursor)) {
                (Some(t), _) => t.min(last),
                (None, Some(now)) => now.saturating_add_signed(step).min(last),
                (None, None) => 0,
            };
            let m = if shift {
                Modifiers::SHIFT
            } else {
                Modifiers::NONE
            };
            self.click(next, m);
            self.scroll_to = self.cursor;
        }
        (copy && !self.selected.is_empty()).then(|| Action::CopyRows(self.selection()))
    }
}

impl Default for Table {
    fn default() -> Self {
        Table::new()
    }
}

pub fn chosen_columns(prefs: &Prefs, view: View, filter: &Filter) -> Vec<UrlCol> {
    let Some(chosen) = prefs.columns.get(&view.columns_key(filter)) else {
        return view.columns_for(filter);
    };
    let mut out = vec![UrlCol::Address];
    out.extend(
        chosen
            .iter()
            .filter_map(|k| UrlCol::from_key(k))
            .filter(|c| *c != UrlCol::Address),
    );
    out
}

fn set_columns(prefs: &mut Prefs, view: View, filter: &Filter, columns: Vec<UrlCol>) {
    let key = view.columns_key(filter);
    if columns == view.columns_for(filter) {
        prefs.columns.remove(&key);
    } else {
        let keys = columns.iter().map(|c| c.key().to_string()).collect();
        prefs.columns.insert(key, keys);
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let frame = egui::Frame::new().fill(theme::palette(ui).sheet);
    egui::CentralPanel::no_frame().frame(frame).show(ui, |ui| {
        egui::Panel::top("table-tools")
            .frame(
                egui::Frame::new()
                    .fill(theme::palette(ui).sheet)
                    .inner_margin(8),
            )
            .show_separator_line(false)
            .show(ui, |ui| {
                tools(app, ui);
                if app.table.view == View::Words {
                    words_note(app, ui);
                }
                social_note(app, ui);
            });
        egui::Panel::bottom("table-foot")
            .frame(
                egui::Frame::new()
                    .fill(theme::palette(ui).sheet)
                    .inner_margin(egui::Margin::symmetric(8, 3)),
            )
            .show(ui, |ui| footer(app, ui));
        if let Some(why) = &app.table.problem {
            let hint = why.lines().last().unwrap_or(why).to_string();
            theme::empty(ui, tr("The search can't be read"), &hint);
        } else if app.table.view == View::Words && !Has::of(app).words {
            no_words(app, ui);
        } else if app.table.view == View::JavaScript && !ran_javascript(app) {
            no_javascript(app, ui);
        } else if app.table.ids.is_empty() && !app.table.waiting {
            let (title, hint) = if !app.table.search.trim().is_empty() {
                (tr("No address matches the search"), "")
            } else if app.is_live() {
                (
                    tr("Nothing here yet"),
                    tr("Addresses show up as they are crawled."),
                )
            } else {
                (tr("Nothing here"), "")
            };
            theme::empty(ui, title, hint);
        } else {
            rows(app, ui);
        }
    });
}

fn ran_javascript(app: &App) -> bool {
    let config = app.open.as_ref().and_then(|o| o.config());
    config.is_some_and(|c| c.javascript.run)
}

/// The view for JavaScript in a crawl that didn't run any.
fn no_javascript(app: &mut App, ui: &mut Ui) {
    theme::empty(
        ui,
        tr("This crawl didn't run JavaScript"),
        tr(
            "Turn it on in the settings and crawl again, to see which texts, titles and links only appear after JavaScript.",
        ),
    );
    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        if ui.button(tr("JavaScript settings…")).clicked() {
            app.actions.push(Action::OpenSettings(Section::JavaScript));
        }
    });
}

/// The view for words in a crawl that didn't look for any.
fn no_words(app: &mut App, ui: &mut Ui) {
    let hint = if app.prefs.crawl.searches.is_empty() {
        tr(
            "Write the words or phrases to look for in the settings. They are then looked for on every page that is crawled.",
        )
    } else {
        ""
    };
    theme::empty(
        ui,
        tr("This crawl didn't look for any words or phrases"),
        hint,
    );
    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        if ui.button(tr("Choose words and phrases…")).clicked() {
            app.actions.push(Action::OpenSettings(Section::Searches));
        }
    });
}

/// What the views of facts for other services are for, and when the crawl is too old to have them.
fn social_note(app: &App, ui: &mut Ui) {
    let about = match app.table.view {
        View::Sharing => tr(
            "How each page looks when it is shared on social media: the Open Graph title, description and picture. The filters on the left list the pages that lack them.",
        ),
        View::Structured => tr(
            "The machine-readable descriptions on each page, which search engines use for richer results. The filters on the left list the pages without them or with mistakes.",
        ),
        View::Hreflang => tr(
            "The language versions each page names. The filters on the left list the pages where they don't add up.",
        ),
        _ => return,
    };
    ui.label(theme::muted(ui, about));
    let old = app
        .open
        .as_ref()
        .is_some_and(|o| o.snapshot.read_social == Some(false));
    if old {
        let p = theme::palette(ui);
        ui.horizontal_wrapped(|ui| {
            theme::dot(ui, p.notice);
            ui.label(tr(
                "This crawl was made before SpiderCraft read these facts, so the columns are empty and nothing is counted. Crawl the website again to see them.",
            ));
        });
    }
}

/// Says when the settings look for something else than the crawl on screen did.
fn words_note(app: &mut App, ui: &mut Ui) {
    if !app.words_outdated() {
        return;
    }
    let p = theme::palette(ui);
    ui.horizontal(|ui| {
        theme::dot(ui, p.notice);
        if app.can_search_again() {
            ui.label(tr("The words in the settings are not the ones looked for here."));
            if ui
                .add_enabled(!app.searching, egui::Button::new(tr("Search the saved pages")))
                .on_hover_text(tr(
                    "Looks through the saved source of every page, without asking the website again",
                ))
                .clicked()
            {
                app.actions.push(Action::SearchAgain);
            }
            if app.searching {
                ui.spinner();
            }
        } else {
            ui.label(tr(
                "The words in the settings are looked for in the next crawl. Press Start to crawl again.",
            ));
        }
    });
}

fn tools(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(theme::strong(app.table.view.name()).size(16.0));
        if app.table.filter != Filter::None {
            let searches = app
                .open
                .as_ref()
                .map_or(&[][..], |o| &o.snapshot.overview.searches);
            let name = views::filter_name(&app.table.filter, searches, &app.segments);
            if ui
                .button(format!("{name}  ×"))
                .on_hover_text(tr("Show the whole view again"))
                .clicked()
            {
                app.table.filter = Filter::None;
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(
                    !app.exporting && !app.table.ids.is_empty(),
                    egui::Button::new((crate::bar::export_sign(), tr("Export view…"))),
                )
                .on_hover_text(tr("Save this table as a file for spreadsheets (Ctrl+E)"))
                .clicked()
            {
                app.actions.push(Action::Export(Report::View));
            }
            column_menu(app, ui);
            ui.toggle_value(&mut app.table.regex, ".*")
                .on_hover_text(tr("Search with a regular expression"));
            ui.toggle_value(&mut app.table.address_only, tr("Address only"))
                .on_hover_text(tr(
                    "Search only in the addresses, not in titles and other texts",
                ));
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut app.table.search)
                        .id_salt("search")
                        .hint_text(tr("Search in this view"))
                        .prefix(theme::search_sign())
                        .desired_width(ui.available_width().clamp(80.0, 240.0)),
                )
                .accessible_name(tr("Search in this view"));
            if std::mem::take(&mut app.table.focus_search) {
                field.request_focus();
            }
            if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                app.table.search.clear();
            }
        });
    });
}

fn column_menu(app: &mut App, ui: &mut Ui) {
    let view = app.table.view;
    let filter = &app.table.filter;
    let prefs = &mut app.prefs;
    let button = egui::containers::menu::MenuButton::new(tr("Columns")).config(
        egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
    );
    button.ui(ui, |ui| {
        let mut columns = chosen_columns(prefs, view, filter);
        let before = columns.clone();
        if ui
            .add_enabled(
                columns != view.columns_for(filter),
                egui::Button::new(tr("Standard columns")),
            )
            .clicked()
        {
            columns = view.columns_for(filter);
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height(420.0)
            .show(ui, |ui| {
                for c in UrlCol::ALL {
                    let mut on = columns.contains(&c);
                    let fixed = c == UrlCol::Address;
                    if ui
                        .add_enabled(!fixed, egui::Checkbox::new(&mut on, views::column_name(c)))
                        .changed()
                    {
                        if on {
                            columns.push(c);
                        } else {
                            columns.retain(|x| *x != c);
                        }
                    }
                }
            });
        if columns != before {
            set_columns(prefs, view, filter, columns);
        }
    });
}

fn footer(app: &App, ui: &mut Ui) {
    let t = &app.table;
    let total = app
        .open
        .as_ref()
        .map_or(0, |o| o.snapshot.overview.count(|_| true));
    let text = fill(
        tr("{shown} shown of {total} crawled addresses"),
        &[
            ("shown", &number(t.ids.len() as u64)),
            ("total", &number(total)),
        ],
    );
    ui.horizontal(|ui| {
        let text = theme::muted(ui, text);
        ui.label(text);
        let selected = t.selected.len();
        if selected > 1 {
            let text = fill(tr("{n} selected"), &[("n", &number(selected as u64))]);
            ui.label(text);
        }
        if t.waiting {
            ui.add(egui::Spinner::new().size(12.0));
        }
    });
}

/// The colour of a response code.
pub fn code_color(ui: &Ui, outcome: &str, status: Option<u16>) -> egui::Color32 {
    let class = match (outcome, status.unwrap_or(0)) {
        ("blocked_robots", _) => Class::Blocked,
        ("ok", 500..) => Class::ServerError,
        ("ok", 400..) => Class::ClientError,
        ("ok", 300..) => Class::Redirect,
        ("ok", _) => Class::Ok,
        _ => Class::NoResponse,
    };
    theme::class_color(&theme::palette(ui), class)
}

fn rows(app: &mut App, ui: &mut Ui) {
    let has = Has::of(app);
    let hues = if has.words {
        app.word_hues()
    } else {
        Vec::new()
    };
    let App {
        table: t,
        prefs,
        actions,
        exporting,
        segments: segs,
        detail_state,
        ..
    } = app;
    let picture = &mut detail_state.picture;
    // The picture whose address the pointer is on, for its preview.
    let mut hovered: Option<String> = None;
    let columns = t.columns(prefs);
    let segmented = !segs.is_empty();
    let about = t.about();
    let filtered = about != Filter::None;
    // Widths belong to a set of columns.
    let salt = (t.view.key(), filtered, segmented, columns.clone());
    let muted = theme::palette(ui).muted;
    let scroll_to = t
        .scroll_to
        .take_if(|id| t.ids.contains(id))
        .and_then(|id| t.ids.iter().position(|i| *i == id));
    let mut clicked = None;
    let mut secondary = None;
    let mut header = None;
    let mut seen: Option<Range<usize>> = None;

    egui::ScrollArea::horizontal()
        .id_salt("table-across")
        .auto_shrink(false)
        .show(ui, |ui| {
            let height = ui.available_height();
            let mut builder = TableBuilder::new(ui)
                .id_salt(salt)
                .striped(true)
                .sense(Sense::click())
                .cell_layout(Layout::left_to_right(Align::Center))
                .auto_shrink(false)
                .max_scroll_height(height)
                .animate_scrolling(false);
            let sized = |c: UrlCol| {
                Column::initial(views::column_width(c))
                    .resizable(true)
                    .clip(true)
                    .at_least(44.0)
            };
            for (i, c) in columns.iter().enumerate() {
                builder = builder.column(sized(*c));
                if i == 0 && filtered {
                    builder = builder.column(
                        Column::initial(260.0)
                            .resizable(true)
                            .clip(true)
                            .at_least(60.0),
                    );
                }
                if i == 0 && segmented {
                    builder = builder.column(
                        Column::initial(150.0)
                            .resizable(true)
                            .clip(true)
                            .at_least(44.0),
                    );
                }
            }
            if let Some(row) = scroll_to {
                builder = builder.scroll_to_row(row, None);
            }
            builder
                .header(26.0, |mut row| {
                    for (i, c) in columns.iter().enumerate() {
                        row.col(|ui| {
                            if let Some(h) = head(ui, *c, i, columns.len(), t.sort, t.descending) {
                                header = Some((*c, h));
                            }
                        });
                        if i == 0 && filtered {
                            row.col(|ui| {
                                theme::line(ui, theme::strong(tr("What was found")));
                            });
                        }
                        if i == 0 && segmented {
                            row.col(|ui| {
                                theme::line(ui, theme::strong(tr("Segments")));
                            });
                        }
                    }
                })
                .body(|body| {
                    body.rows(ROW_HEIGHT, t.ids.len(), |mut row| {
                        let index = row.index();
                        let id = t.ids[index];
                        seen = Some(match seen.take() {
                            Some(r) => r.start.min(index)..r.end.max(index + 1),
                            None => index..index + 1,
                        });
                        row.set_selected(t.selected.contains(&id));
                        let data = t.rows.get(&id).map(|(_, r)| r);
                        for (i, c) in columns.iter().enumerate() {
                            let (_, response) = row.col(|ui| match data {
                                Some(r) if *c == UrlCol::Searches => {
                                    crate::segments::words(ui, &hues, &r.found);
                                }
                                Some(r) => cell(ui, *c, r),
                                None if i == 0 => {
                                    theme::line(ui, RichText::new("…").color(muted));
                                }
                                None => {}
                            });
                            // A picture's address shows the picture; it is fetched only then.
                            if i == 0
                                && let Some(r) = data
                                && crate::picture::is_picture(
                                    &r.row.url,
                                    r.row.content_type.as_deref(),
                                )
                            {
                                let shown = &*picture;
                                response.on_hover_ui(|ui| {
                                    hovered = Some(r.row.url.clone());
                                    crate::picture::tooltip(ui, shown, &r.row.url);
                                });
                            } else if *c == UrlCol::Searches
                                && let Some(r) = data
                                && r.found.len() > 1
                            {
                                // The labels may not all fit.
                                response.on_hover_text(views::shown(*c, r).to_string());
                            }
                            if i == 0 && filtered {
                                row.col(|ui| {
                                    if let Some(r) = data {
                                        let text = views::finding_text(r, &about);
                                        theme::line(ui, views::shorten(&text));
                                    }
                                });
                            }
                            if i == 0 && segmented {
                                row.col(|ui| {
                                    if let Some(r) = data {
                                        let mask = segs.of(&r.row);
                                        crate::segments::labels(ui, segs, mask);
                                    }
                                });
                            }
                        }
                        let response = row.response();
                        if response.clicked() {
                            clicked = Some(index);
                        }
                        if response.secondary_clicked() {
                            secondary = Some(index);
                        }
                        response.context_menu(|ui| {
                            let address = data.map(|r| r.row.url.clone()).unwrap_or_default();
                            row_menu(ui, t, &address, *exporting, has, actions);
                            if let Some(r) = data
                                && crate::picture::is_picture(
                                    &r.row.url,
                                    r.row.content_type.as_deref(),
                                )
                            {
                                picture_menu(ui, &r.row, picture, actions);
                            }
                        });
                    });
                });
        });

    if hovered.is_some() {
        picture.wanted = hovered;
    }
    t.visible = seen.unwrap_or(0..0);
    if let Some(index) = clicked {
        let m = ui.input(|i| i.modifiers);
        t.click(index, m);
    }
    if let Some(index) = secondary
        && !t.selected.contains(&t.ids[index])
    {
        t.click(index, Modifiers::NONE);
    }
    if let Some((c, what)) = header {
        match what {
            Head::Sort(descending) => {
                t.sort = c;
                t.descending = descending;
            }
            Head::Move(by) => {
                let mut columns = columns;
                if let Some(i) = columns.iter().position(|x| *x == c) {
                    let to = i.saturating_add_signed(by).clamp(1, columns.len() - 1);
                    columns.swap(i, to);
                }
                set_columns(prefs, t.view, &t.filter, columns);
            }
            Head::Hide => {
                let columns = columns.into_iter().filter(|x| *x != c).collect();
                set_columns(prefs, t.view, &t.filter, columns);
            }
        }
    }
}

enum Head {
    /// Sort, descending or not.
    Sort(bool),
    Move(isize),
    Hide,
}

fn head(
    ui: &mut Ui,
    c: UrlCol,
    index: usize,
    count: usize,
    sort: UrlCol,
    descending: bool,
) -> Option<Head> {
    let mut out = None;
    let name = views::column_name(c);
    let sorted = sort == c;
    // Where a click would sort: the other way round, or numbers from the top.
    let next = if sorted {
        !descending
    } else {
        c.is_number() && c != UrlCol::Depth
    };
    let label = match (sorted, descending) {
        (true, false) => format!("{name} ▲"),
        (true, true) => format!("{name} ▼"),
        _ => name.to_string(),
    };
    // The whole cell is the button, not only the name.
    let rect = ui.max_rect();
    let response = ui
        .interact(rect, ui.scope_id().with(("head", c.key())), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if ui.is_rect_visible(rect) {
        let p = theme::palette(ui);
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, 3, p.sheet.lerp_to_gamma(p.tint, 0.6));
        }
        // The arrow of the order shown; on hover, the order a click gives.
        let arrow = if response.hovered() {
            Some((next, if sorted { p.title } else { p.muted }))
        } else {
            sorted.then_some((descending, p.title))
        };
        let room = if arrow.is_some() { 16.0 } else { 0.0 };
        // Painted, not a label: the cell already tells screen readers its name.
        let galley = egui::WidgetText::from(theme::strong(name)).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (rect.width() - room).max(0.0),
            egui::TextStyle::Body,
        );
        let at = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
        ui.painter()
            .galley(at, galley, ui.visuals().strong_text_color());
        if let Some((down, color)) = arrow {
            let at = egui::pos2(rect.right() - 9.0, rect.center().y);
            let (tip, side) = if down { (4.0, -3.0) } else { (-4.0, 3.0) };
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    at + vec2(-4.0, side),
                    at + vec2(4.0, side),
                    at + vec2(0.0, tip),
                ],
                color,
                egui::Stroke::NONE,
            ));
        }
    }
    let response = response.on_hover_text(tr("Click to sort. Right-click for more."));
    if response.clicked() {
        out = Some(Head::Sort(next));
    }
    response.context_menu(|ui| {
        if ui.button(tr("Sort ascending")).clicked() {
            out = Some(Head::Sort(false));
        }
        if ui.button(tr("Sort descending")).clicked() {
            out = Some(Head::Sort(true));
        }
        if index > 0 {
            ui.separator();
            let left = egui::Button::new(tr("Move left"));
            if ui.add_enabled(index > 1, left).clicked() {
                out = Some(Head::Move(-1));
            }
            let right = egui::Button::new(tr("Move right"));
            if ui.add_enabled(index + 1 < count, right).clicked() {
                out = Some(Head::Move(1));
            }
            if ui.button(tr("Hide column")).clicked() {
                out = Some(Head::Hide);
            }
        }
    });
    out
}

fn cell(ui: &mut Ui, c: UrlCol, r: &UrlRow) {
    let text = views::shown(c, r);
    if text.is_empty() {
        return;
    }
    let text = match c {
        UrlCol::Status => RichText::new(text).color(code_color(ui, &r.row.outcome, r.row.status)),
        _ => RichText::new(text),
    };
    if c.is_number() && c != UrlCol::Indexable {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            theme::line(ui, text);
        });
    } else {
        theme::line(ui, text);
    }
}

/// What is known about a picture, and saving it.
fn picture_menu(
    ui: &mut Ui,
    r: &spidercraft_store::UrlReportRow,
    picture: &crate::picture::Hover,
    actions: &mut Vec<Action>,
) {
    use crate::bar::{MenuSign, menu_entry};
    ui.separator();
    let mut facts = Vec::new();
    if let Some(kind) = r.content_type.as_deref().filter(|k| !k.is_empty()) {
        let kind = kind.split(';').next().unwrap_or(kind).trim();
        facts.push(fill(tr("Kind: {kind}"), &[("kind", kind)]));
    }
    if let Some((width, height)) = picture.size_of(&r.url) {
        facts.push(fill(
            tr("{width} × {height} pixels"),
            &[
                ("width", &width.to_string()),
                ("height", &height.to_string()),
            ],
        ));
    }
    // An error page's size is not the picture's.
    if let Some(size) = r.size.filter(|_| r.status.is_some_and(|c| c < 300)) {
        facts.push(fill(
            tr("File size: {size}"),
            &[("size", &crate::i18n::size(size))],
        ));
    }
    for fact in facts {
        ui.label(theme::muted(ui, fact));
    }
    ui.separator();
    let save = menu_entry(MenuSign::Download, tr("Download the picture…"));
    if ui.add(save).clicked() {
        actions.push(Action::DownloadPicture(r.url.clone()));
    }
}

fn row_menu(
    ui: &mut Ui,
    t: &Table,
    address: &str,
    exporting: bool,
    has: Has,
    actions: &mut Vec<Action>,
) {
    use crate::bar::{MenuSign, menu_entry, menu_sign};
    if ui
        .add(menu_entry(MenuSign::Copy, tr("Copy address")))
        .clicked()
    {
        ui.copy_text(address.to_string());
    }
    let rows = t.selected.len().max(1) as u64;
    let copy = if rows > 1 {
        fill(tr("Copy {n} rows"), &[("n", &number(rows))])
    } else {
        tr("Copy row").to_string()
    };
    if ui.add(menu_entry(MenuSign::Rows, &copy)).clicked() {
        actions.push(Action::CopyRows(t.selection()));
    }
    if rows > 1 {
        let save = fill(tr("Export {n} rows…"), &[("n", &number(rows))]);
        if ui
            .add_enabled(!exporting, menu_entry(MenuSign::Export, &save))
            .clicked()
        {
            actions.push(Action::Export(Report::Selection));
        }
    }
    ui.add_enabled_ui(!exporting, |ui| {
        ui.menu_button((menu_sign(MenuSign::Export), tr("Export more")), |ui| {
            export::parts_menu(ui, Whose::Selected, has, actions);
        });
    });
    ui.separator();
    if ui
        .add(menu_entry(MenuSign::Browser, tr("Open in the web browser")))
        .clicked()
    {
        actions.push(Action::Browse(address.to_string()));
    }
}
