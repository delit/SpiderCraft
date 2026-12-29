//! The lower pane: everything about the selected address.

use crate::app::{Action, App};
use crate::export::{Has, Part, Report, Whose};
use crate::fold::{self, Toward};
use crate::i18n::{self, fill, number, tr};
use crate::reader::{Detail, MAX_LINKS};
use crate::settings::Section;
use crate::table::{ROW_HEIGHT, code_color};
use crate::theme;
use crate::views::{self, View};
use eframe::egui::text::LayoutJob;
use eframe::egui::{self, Align, Color32, FontId, FontSelection, Layout, RichText, Ui, vec2};
use egui_extras::{Column, TableBuilder};
use spidercraft_core::rules;
use spidercraft_parse::{DESCRIPTION_FONT_PX, TITLE_FONT_PX, text_width_px};
use spidercraft_store::{Filter, Leave, LinkReportRow, PageHits, UrlCol};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Overview,
    Findings,
    LinksIn,
    LinksOut,
    Images,
    Preview,
    Words,
    Headers,
    Source,
}

impl Tab {
    const ALL: [Tab; 9] = [
        Tab::Overview,
        Tab::Findings,
        Tab::LinksIn,
        Tab::LinksOut,
        Tab::Images,
        Tab::Words,
        Tab::Preview,
        Tab::Headers,
        Tab::Source,
    ];

    fn key(self) -> &'static str {
        match self {
            Tab::Overview => "overview",
            Tab::Findings => "findings",
            Tab::LinksIn => "links_in",
            Tab::LinksOut => "links_out",
            Tab::Images => "images",
            Tab::Words => "words",
            Tab::Preview => "preview",
            Tab::Headers => "headers",
            Tab::Source => "source",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Tab::Overview => tr("Overview"),
            Tab::Findings => tr("Findings"),
            Tab::LinksIn => tr("Inlinks"),
            Tab::LinksOut => tr("Outlinks"),
            Tab::Images => tr("Images"),
            Tab::Words => tr("Words and phrases"),
            Tab::Preview => tr("Search preview"),
            Tab::Headers => tr("Response headers"),
            Tab::Source => tr("Source"),
        }
    }

    fn count(self, d: &Detail, state: &State) -> Option<u64> {
        Some(match self {
            Tab::Findings => d.findings.len() as u64,
            Tab::LinksIn => state.shown(&d.links_in, &d.kinds_in, Side::In),
            Tab::LinksOut => state.shown(&d.links_out, &d.kinds_out, Side::Out),
            Tab::Images => d.images.1,
            Tab::Words if !d.words.is_empty() => {
                let hits = |(_, h): &(_, Option<PageHits>)| h.as_ref().map_or(0, |h| h.hits.into());
                d.words.iter().map(hits).sum()
            }
            _ => return None,
        })
    }

    /// What its Export button saves.
    fn part(self) -> Option<Part> {
        match self {
            Tab::Findings => Some(Part::Findings),
            Tab::LinksIn => Some(Part::LinksIn),
            Tab::LinksOut => Some(Part::LinksOut),
            Tab::Images => Some(Part::Images),
            Tab::Headers => Some(Part::Headers),
            Tab::Words => Some(Part::Words),
            Tab::Overview | Tab::Preview | Tab::Source => None,
        }
    }
}

#[derive(Default)]
pub struct State {
    pub tab: Tab,
    /// Only links whose target failed.
    broken_only: bool,
    /// Links in and out left out by where they sit on the page and their kind. Kept while other
    /// addresses are chosen.
    pub leave: Leave,
    source_search: String,
    /// The preview of the image under the pointer.
    pub picture: crate::picture::Hover,
}

impl State {
    /// How many links the tab shows with what is left out: counted among the links read when
    /// all of them were, else from the numbers of each kind and place.
    fn shown(
        &self,
        (rows, total): &(Vec<LinkReportRow>, u64),
        kinds: &[(String, Option<String>, u64)],
        side: Side,
    ) -> u64 {
        if *total == rows.len() as u64 {
            rows.iter().filter(|l| self.shows(l, side)).count() as u64
        } else {
            kinds
                .iter()
                .filter(|(kind, place, _)| self.leave.keeps_link(kind, place.as_deref()))
                .map(|(_, _, n)| n)
                .sum()
        }
    }

    fn shows(&self, l: &LinkReportRow, side: Side) -> bool {
        let leave = side == Side::Images || self.leave.keeps(l);
        leave && (side == Side::In || !self.broken_only || broken(l))
    }
}

/// The page's source, cut into lines short enough to draw.
#[derive(Default)]
pub struct SourceText {
    /// Line number, for the first piece of each line, and where the piece is in the text.
    lines: Vec<(Option<u32>, Range<usize>)>,
}

impl SourceText {
    pub fn new(d: Option<&Detail>) -> SourceText {
        const WIDEST: usize = 400;
        let mut lines = Vec::new();
        let text = d.and_then(|d| d.source.as_deref()).unwrap_or("");
        let mut start = 0;
        for (i, line) in text.split_inclusive('\n').enumerate() {
            let shown = line.trim_end_matches(['\n', '\r']);
            let mut number = Some(i as u32 + 1);
            let mut from = 0;
            loop {
                let mut to = (from + WIDEST).min(shown.len());
                while !shown.is_char_boundary(to) {
                    to += 1;
                }
                lines.push((number.take(), start + from..start + to));
                from = to;
                if from >= shown.len() {
                    break;
                }
            }
            start += line.len();
        }
        SourceText { lines }
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let mut open = app.prefs.show_details;
    let mut flip = false;
    let hidden = fold::strip(egui::Panel::bottom("detail-hidden"), ui, true);
    let shown = egui::Panel::bottom("detail")
        .resizable(true)
        .default_size(250.0)
        .size_range(110.0..=700.0);
    egui::Panel::show_switched(ui, &mut open, hidden, shown, |ui, expanded| {
        if !expanded {
            flip = fold::show_again(ui, Toward::Up, tr("Show the details"));
            return;
        }
        // Otherwise the panel shrinks to its content.
        ui.set_min_height(ui.available_height());
        flip = tabs(app, ui);
        ui.separator();
        let has = Has::of(app);
        let hues = if has.words {
            app.word_hues()
        } else {
            Vec::new()
        };
        let mut hovered = None;
        let App {
            open,
            detail_state,
            actions,
            table,
            exporting,
            ..
        } = app;
        let Some(open) = open else { return };
        let Some(d) = &open.detail else {
            let text = if table.cursor.is_some() {
                ""
            } else {
                tr("Select an address to see everything about it")
            };
            theme::empty(ui, text, "");
            return;
        };
        if let Some(part) = detail_state.tab.part() {
            let selected = table.selected.len();
            let bar = Bar {
                part,
                selected,
                exporting: *exporting,
                has,
            };
            tools(ui, d, bar, detail_state, actions);
        }
        match detail_state.tab {
            Tab::Overview => overview(ui, d, actions),
            Tab::Findings => findings(ui, d, actions),
            Tab::LinksIn => links(ui, &d.links_in, Side::In, detail_state, actions, &mut None),
            Tab::LinksOut => links(
                ui,
                &d.links_out,
                Side::Out,
                detail_state,
                actions,
                &mut None,
            ),
            Tab::Images => {
                let state = &*detail_state;
                links(ui, &d.images, Side::Images, state, actions, &mut hovered);
            }
            Tab::Words => words(ui, d, &hues, has, actions),
            Tab::Preview => preview(ui, d),
            Tab::Headers => headers(ui, d),
            Tab::Source => source(ui, d, &open.source, *exporting, detail_state, actions),
        }
        if hovered.is_some() {
            app.detail_state.picture.wanted = hovered;
        }
    });
    app.prefs.show_details = open != flip;
}

struct Bar {
    part: Part,
    /// Number of selected rows in the table above.
    selected: usize,
    exporting: bool,
    has: Has,
}

/// The links shown in a tab.
fn links_in_tab(d: &Detail, part: Part) -> Option<&(Vec<LinkReportRow>, u64)> {
    match part {
        Part::LinksIn => Some(&d.links_in),
        Part::LinksOut => Some(&d.links_out),
        Part::Images => Some(&d.images),
        _ => None,
    }
}

/// The row above the content of a tab: what to show to the left, and Export to the right.
fn tools(ui: &mut Ui, d: &Detail, bar: Bar, state: &mut State, actions: &mut Vec<Action>) {
    let Bar {
        part,
        selected,
        exporting,
        has,
    } = bar;
    let links = links_in_tab(d, part);
    let choice = matches!(part, Part::LinksOut | Part::Images);
    let leave = if matches!(part, Part::LinksIn | Part::LinksOut) {
        state.leave
    } else {
        Leave::default()
    };
    let report = |whose, broken_only| Report::Of {
        part,
        whose,
        broken_only: choice && broken_only,
        leave,
    };
    let side = match part {
        Part::LinksIn => Side::In,
        Part::Images => Side::Images,
        _ => Side::Out,
    };
    let something = match part {
        Part::Findings => !d.findings.is_empty(),
        Part::Headers => !d.headers.is_empty(),
        Part::Words => !d.row.found.is_empty() || d.words.iter().any(|(_, found)| found.is_some()),
        _ => links.is_some_and(|(rows, total)| {
            // Links beyond those read may be broken too.
            *total > rows.len() as u64 || rows.iter().any(|l| state.shows(l, side))
        }),
    };
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_enabled_ui(!exporting, |ui| {
                let hint = tr("Save this list as a file for Excel and other spreadsheets");
                if selected > 1 {
                    ui.menu_button((crate::bar::export_sign(), tr("Export…")), |ui| {
                        let this = egui::Button::new(tr("This address"));
                        if ui.add_enabled(something, this).clicked() {
                            actions.push(Action::Export(report(Whose::This, state.broken_only)));
                        }
                        let all = fill(
                            tr("The {n} selected addresses"),
                            &[("n", &number(selected as u64))],
                        );
                        let r = report(Whose::Selected, state.broken_only);
                        if ui.add_enabled(has.can(r), egui::Button::new(all)).clicked() {
                            actions.push(Action::Export(r));
                        }
                    })
                    .response
                    .on_hover_text(hint);
                } else if ui
                    .add_enabled(
                        something,
                        egui::Button::new((crate::bar::export_sign(), tr("Export…"))),
                    )
                    .on_hover_text(hint)
                    .clicked()
                {
                    actions.push(Action::Export(report(Whose::This, state.broken_only)));
                }
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if choice {
                    ui.checkbox(&mut state.broken_only, tr("Only broken"));
                }
                if matches!(part, Part::LinksIn | Part::LinksOut) {
                    leave_menu(ui, "detail-leave", &mut state.leave);
                }
                if let Some((rows, total)) = links
                    && *total > rows.len() as u64
                {
                    let text = fill(
                        tr("The first {n} of {total} are shown. Export saves all of them."),
                        &[("n", &number(MAX_LINKS as u64)), ("total", &number(*total))],
                    );
                    theme::line(ui, theme::muted(ui, text));
                }
                if part == Part::Words && ui.link(tr("Choose words and phrases…")).clicked() {
                    actions.push(Action::OpenSettings(Section::Searches));
                }
            });
        });
    });
}

/// The row of tabs. Returns true when the pane is to be hidden.
fn tabs(app: &mut App, ui: &mut Ui) -> bool {
    ui.add_space(4.0);
    let mut hide = false;
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        hide = fold::button(ui, Toward::Down, tr("Hide the details")).clicked();
        let wrapped = Layout::left_to_right(Align::Min).with_main_wrap(true);
        ui.with_layout(wrapped, |ui| tab_buttons(app, ui));
    });
    hide
}

fn tab_buttons(app: &mut App, ui: &mut Ui) {
    {
        let detail = app.open.as_ref().and_then(|o| o.detail.as_ref());
        for t in Tab::ALL {
            if app.prefs.hidden_details.contains(t.key()) {
                continue;
            }
            let text = match detail.and_then(|d| t.count(d, &app.detail_state)) {
                Some(n) => format!("{} ({})", t.name(), number(n)),
                None => t.name().to_string(),
            };
            ui.selectable_value(&mut app.detail_state.tab, t, text);
        }
        let menu = egui::containers::menu::MenuButton::new(theme::list_sign()).config(
            egui::containers::menu::MenuConfig::new()
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
        );
        let (response, _) = menu.ui(ui, |ui| {
            for t in Tab::ALL {
                let mut on = !app.prefs.hidden_details.contains(t.key());
                if ui
                    .add_enabled(
                        t != app.detail_state.tab,
                        egui::Checkbox::new(&mut on, t.name()),
                    )
                    .changed()
                {
                    if on {
                        app.prefs.hidden_details.remove(t.key());
                    } else {
                        app.prefs.hidden_details.insert(t.key().into());
                    }
                }
            }
        });
        response
            .accessible_name(tr("Choose tabs"))
            .on_hover_text(tr("Choose tabs"));
    }
}

fn overview(ui: &mut Ui, d: &Detail, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        if ui.button(tr("Copy address")).clicked() {
            ui.copy_text(d.row.row.url.clone());
        }
        if ui.button(tr("Open in the web browser")).clicked() {
            actions.push(Action::Browse(d.row.row.url.clone()));
        }
    });
    egui::ScrollArea::vertical()
        .id_salt("overview")
        .auto_shrink(false)
        .show(ui, |ui| {
            egui::Grid::new("facts")
                .num_columns(2)
                .striped(true)
                .spacing(vec2(16.0, 4.0))
                .show(ui, |ui| {
                    for c in UrlCol::ALL {
                        let value = views::shown(c, &d.row);
                        if value.is_empty() {
                            continue;
                        }
                        let name = theme::muted(ui, views::column_name(c));
                        ui.label(name);
                        ui.add(egui::Label::new(value).wrap());
                        ui.end_row();
                    }
                });
        });
}

fn findings(ui: &mut Ui, d: &Detail, actions: &mut Vec<Action>) {
    if d.findings.is_empty() {
        theme::empty(ui, tr("The checks found nothing on this address."), "");
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("findings")
        .auto_shrink(false)
        .show(ui, |ui| {
            let mut last = "";
            for (id, detail) in &d.findings {
                if last != id {
                    // Room between one finding and the next, more than within one.
                    ui.add_space(if last.is_empty() { 6.0 } else { 16.0 });
                    last = id;
                    let name = theme::strong(views::check_name(id));
                    if ui
                        .link(name)
                        .on_hover_text(tr("Show every address with this finding"))
                        .clicked()
                    {
                        actions.push(Action::Show(View::of_check(id), Filter::Check(id.clone())));
                    }
                    if let Some(t) = rules::text(id, i18n::current()) {
                        let what = theme::muted(ui, &t.what);
                        ui.label(what);
                    }
                }
                if let Some(detail) = detail {
                    ui.label(views::shorten(detail));
                }
            }
        });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    In,
    Out,
    Images,
}

pub fn kind_name(kind: &str) -> &str {
    match kind {
        "hyperlink" => tr("Link"),
        "image" => tr("Image"),
        "css" => tr("Style sheet"),
        "script" => tr("Script"),
        "canonical" => tr("Canonical"),
        "pagination" => tr("Pagination"),
        "hreflang" => "hreflang",
        "iframe" => tr("Frame"),
        "redirect" => tr("Redirect"),
        "meta_refresh" | "http_refresh" => tr("Refresh"),
        "js_redirect" => tr("Redirect by JavaScript"),
        other => other,
    }
}

/// A button that opens a list of places on a page and kinds of links, each with a box; the ticked
/// ones are left out. The list stays open while boxes are ticked, so several can be chosen.
pub(crate) fn leave_menu(ui: &mut Ui, id: &str, leave: &mut Leave) -> egui::Response {
    let n = leave.count();
    let text = if n == 0 {
        tr("Leave out").to_string()
    } else {
        fill(tr("Leave out ({n})"), &[("n", &n.to_string())])
    };
    let button = ui
        .add(egui::Button::new(&text).selected(n > 0))
        .accessible_name(&text)
        .on_hover_text(tr(
            "Leave out links by where they are on the page or by their kind",
        ));
    egui::Popup::menu(&button)
        .id(egui::Id::unique(id))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let heading = |ui: &mut Ui, text: &str| {
                ui.label(theme::strong(text).small());
            };
            // Place and kind side by side, so the list is not long.
            // A line between the two that is only as tall as they are.
            let mut line_x = 0.0;
            let row = ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_min_width(130.0);
                    heading(ui, tr("Place"));
                    for (i, place) in Leave::PLACES.iter().enumerate() {
                        let mut on = leave.leaves_place(i);
                        if ui.checkbox(&mut on, position_name(place)).changed() {
                            leave.set_place(i, on);
                        }
                    }
                });
                line_x = ui.cursor().left() + 2.0;
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.set_min_width(130.0);
                    heading(ui, tr("Kind"));
                    for (i, kind) in Leave::KINDS.iter().enumerate() {
                        let mut on = leave.leaves_kind(i);
                        let name = if *kind == "refresh" {
                            tr("Refresh")
                        } else {
                            kind_name(kind)
                        };
                        if ui.checkbox(&mut on, name).changed() {
                            leave.set_kind(i, on);
                        }
                    }
                });
            });
            let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
            ui.painter()
                .vline(line_x, row.response.rect.y_range(), stroke);
            ui.separator();
            if ui
                .add_enabled(leave.count() > 0, egui::Button::new(tr("Show all links")))
                .clicked()
            {
                *leave = Leave::default();
            }
        });
    button
}

pub fn position_name(position: &str) -> &str {
    match position {
        "head" => tr("Page head"),
        "header" => tr("Header"),
        "nav" => tr("Menu"),
        "content" => tr("Content"),
        "aside" => tr("Side column"),
        "footer" => tr("Footer"),
        "http" => tr("Response header"),
        other => other,
    }
}

/// What a right click on a link offers: copy, open in the web browser, or show in the list, for
/// the page the link is on and for the address it points to. The one in the tab comes first.
fn link_menu(ui: &mut Ui, l: &LinkReportRow, side: Side, actions: &mut Vec<Action>) {
    use crate::bar::{MenuSign, menu_entry};
    let page = (
        &l.source,
        tr("Copy the page it is on"),
        tr("Open the page it is on in the web browser"),
        tr("Show the page it is on"),
    );
    let target = (
        &l.target,
        tr("Copy the address it points to"),
        tr("Open the address it points to in the web browser"),
        tr("Show the address it points to"),
    );
    let both = if side == Side::In {
        [page, target]
    } else {
        [target, page]
    };
    for (i, (url, copy, open, show)) in both.into_iter().enumerate() {
        if i > 0 {
            ui.separator();
        }
        if ui.add(menu_entry(MenuSign::Copy, copy)).clicked() {
            ui.copy_text(url.clone());
        }
        if ui.add(menu_entry(MenuSign::Browser, open)).clicked() {
            actions.push(Action::Browse(url.clone()));
        }
        if ui.add(menu_entry(MenuSign::Show, show)).clicked() {
            actions.push(Action::GoTo(url.clone()));
        }
        if i == 0 && side == Side::Images {
            let save = menu_entry(MenuSign::Download, tr("Download the picture…"));
            if ui.add(save).clicked() {
                actions.push(Action::DownloadPicture(url.clone()));
            }
        }
    }
}

fn broken(l: &LinkReportRow) -> bool {
    match l.target_outcome.as_deref() {
        Some("ok") => l.target_status.is_some_and(|s| s >= 400),
        Some("blocked_robots") | None => false,
        Some(_) => true,
    }
}

fn links(
    ui: &mut Ui,
    (rows, total): &(Vec<LinkReportRow>, u64),
    side: Side,
    state: &State,
    actions: &mut Vec<Action>,
    // The image address whose preview is shown.
    hovered: &mut Option<String>,
) {
    if *total == 0 {
        let text = match side {
            Side::In => tr("No links to this address were found."),
            Side::Out => tr("No links were found on this address."),
            Side::Images => tr("No images were found on this address."),
        };
        theme::empty(ui, text, "");
        return;
    }
    let more = *total > rows.len() as u64;
    let rows: Vec<&LinkReportRow> = rows.iter().filter(|l| state.shows(l, side)).collect();
    if rows.is_empty() {
        let broken_only = side != Side::In && state.broken_only;
        let text = match (broken_only, more) {
            (true, true) => tr("None of those shown is broken."),
            (true, false) => tr("None of them is broken."),
            (false, _) => tr("All of them are left out by what you chose to leave out."),
        };
        theme::empty(ui, text, "");
        return;
    }
    let address = if side == Side::In {
        tr("On the page")
    } else {
        tr("Leads to")
    };
    let text = if side == Side::Images {
        tr("Alternative text")
    } else {
        tr("Link text")
    };
    let mut columns = vec![(address, 400.0)];
    if side != Side::In {
        columns.push((tr("Code"), 70.0));
    }
    if side == Side::Images {
        columns.push((tr("Size"), 90.0));
    }
    columns.push((text, 240.0));
    columns.push((tr("Kind"), 100.0));
    columns.push((tr("Place"), 110.0));
    columns.push(("rel", 110.0));
    columns.push((tr("As written"), 240.0));
    egui::ScrollArea::horizontal()
        .id_salt("links-across")
        .auto_shrink(false)
        .show(ui, |ui| {
            let height = ui.available_height();
            let mut builder = TableBuilder::new(ui)
                .id_salt(("links", side as u8))
                .striped(true)
                .cell_layout(Layout::left_to_right(Align::Center))
                .auto_shrink(false)
                .sense(egui::Sense::click())
                .max_scroll_height(height);
            for (_, width) in &columns {
                builder = builder.column(
                    Column::initial(*width)
                        .resizable(true)
                        .clip(true)
                        .at_least(40.0),
                );
            }
            builder
                .header(24.0, |mut row| {
                    for (name, _) in &columns {
                        row.col(|ui| {
                            theme::line(ui, theme::strong(*name));
                        });
                    }
                })
                .body(|body| {
                    body.rows(ROW_HEIGHT, rows.len(), |mut row| {
                        let l = rows[row.index()];
                        let url = if side == Side::In {
                            &l.source
                        } else {
                            &l.target
                        };
                        row.col(|ui| {
                            let link = egui::Link::new(views::shorten(url));
                            ui.scope(|ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                                let mut response = ui.add(link);
                                if side == Side::Images {
                                    // Fetched only once the preview shows, and forgotten after.
                                    response = response.on_hover_ui(|ui| {
                                        *hovered = Some(url.clone());
                                        crate::picture::tooltip(ui, &state.picture, url);
                                    });
                                }
                                if response.clicked() {
                                    actions.push(Action::GoTo(url.clone()));
                                }
                                response.context_menu(|ui| link_menu(ui, l, side, actions));
                            });
                        });
                        if side != Side::In {
                            row.col(|ui| {
                                let outcome = l.target_outcome.as_deref().unwrap_or("");
                                let text = match (l.target_status, outcome) {
                                    (Some(s), _) => s.to_string(),
                                    (None, "") => "–".into(),
                                    (None, o) => views::outcome_name(o).to_string(),
                                };
                                let color = if outcome.is_empty() {
                                    theme::palette(ui).muted
                                } else {
                                    code_color(ui, outcome, l.target_status)
                                };
                                theme::line(ui, RichText::new(text).color(color));
                            });
                        }
                        if side == Side::Images {
                            row.col(|ui| {
                                // An error page's size is not the picture's.
                                let size = l
                                    .target_size
                                    .filter(|_| l.target_status.is_some_and(|c| c < 300))
                                    .map_or("–".into(), crate::i18n::size);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    theme::line(ui, size);
                                });
                            });
                        }
                        row.col(|ui| {
                            let text = [&l.anchor, &l.alt, &l.label]
                                .into_iter()
                                .flatten()
                                .find(|t| !t.is_empty());
                            theme::line(ui, views::shorten(text.map_or("", String::as_str)));
                        });
                        row.col(|ui| {
                            theme::line(ui, kind_name(&l.kind));
                        });
                        row.col(|ui| {
                            let place = l.position.as_deref().map_or("", position_name);
                            theme::line(ui, place);
                        });
                        row.col(|ui| {
                            theme::line(ui, views::shorten(l.rel.as_deref().unwrap_or("")));
                        });
                        row.col(|ui| {
                            theme::line(ui, views::shorten(&l.raw_href));
                        });
                        row.response()
                            .context_menu(|ui| link_menu(ui, l, side, actions));
                    });
                });
        });
}

/// What the crawl's searches found on the page, with the text around each match.
fn words(ui: &mut Ui, d: &Detail, hues: &[u16], has: Has, actions: &mut Vec<Action>) {
    if !has.words {
        let text = tr("This crawl didn't look for any words or phrases");
        theme::empty(ui, text, "");
        return;
    }
    if d.words.is_empty() {
        theme::empty(ui, tr("Only pages are searched."), "");
        return;
    }
    let p = theme::palette(ui);
    egui::ScrollArea::vertical()
        .id_salt("words")
        .auto_shrink(false)
        .show(ui, |ui| {
            for (i, (search, found)) in d.words.iter().enumerate() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if let Some(hue) = hues.get(i) {
                        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover());
                        let color = crate::segments::color(ui, *hue);
                        ui.painter().circle_filled(dot.center(), 4.0, color);
                    }
                    let name = theme::strong(views::shorten(&search.name));
                    if ui
                        .link(name)
                        .on_hover_text(tr("Show every page in this list"))
                        .clicked()
                    {
                        let filter = Filter::Search(i as u32);
                        actions.push(Action::Show(View::Words, filter));
                    }
                    let (text, color) = match found {
                        Some(f) => (
                            fill(tr("matches: {n}"), &[("n", &number(f.hits.into()))]),
                            p.muted,
                        ),
                        None if !d.words_sure => (
                            tr("not found, but the page was too long to read to the end").into(),
                            p.notice,
                        ),
                        None if search.missing => (tr("not on the page").into(), p.notice),
                        None => (tr("not on the page").into(), p.muted),
                    };
                    ui.label(RichText::new(text).color(color));
                });
                let Some(f) = found else { continue };
                for m in &f.kept {
                    let mut job = LayoutJob::default();
                    for (text, hit) in [(&m.before, false), (&m.text, true), (&m.after, false)] {
                        let text = if hit {
                            theme::strong(text).background_color(p.tint)
                        } else {
                            RichText::new(text)
                        };
                        text.append_to(&mut job, ui.style(), FontSelection::Default, Align::Center);
                    }
                    ui.add(egui::Label::new(job).wrap());
                }
                if f.hits as usize > f.kept.len() {
                    let text = fill(
                        tr("The first {n} are shown."),
                        &[("n", &number(f.kept.len() as u64))],
                    );
                    let text = theme::muted(ui, text);
                    ui.label(text.small());
                }
            }
        });
}

/// As much of a text as fits, ending in … where it was cut.
fn cut(text: &str, font: f64, max_px: u32) -> String {
    if text_width_px(text, font) <= max_px {
        return text.to_string();
    }
    let mut out = String::new();
    for word in text.split_inclusive(' ') {
        if text_width_px(&format!("{out}{word} …"), font) > max_px {
            break;
        }
        out += word;
    }
    format!("{} …", out.trim_end())
}

/// Widths that search engines usually show on a computer screen. They change without notice.
const TITLE_PX: u32 = 600;
const DESCRIPTION_PX: u32 = 1_000;

fn preview(ui: &mut Ui, d: &Detail) {
    let r = &d.row.row;
    if r.word_count.is_none() {
        theme::empty(ui, tr("Only pages have a search preview."), "");
        return;
    }
    let p = theme::palette(ui);
    egui::ScrollArea::vertical()
        .id_salt("preview")
        .auto_shrink(false)
        .show(ui, |ui| {
            egui::Frame::new()
                .fill(p.sheet)
                .stroke(egui::Stroke::new(1.0, p.line))
                .corner_radius(7)
                .inner_margin(14)
                .show(ui, |ui| {
                    ui.set_max_width(640.0);
                    let path = url::Url::parse(&r.url)
                        .map(|u| {
                            let mut parts = vec![u.host_str().unwrap_or("").to_string()];
                            parts.extend(
                                u.path()
                                    .split('/')
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string),
                            );
                            parts.join(" › ")
                        })
                        .unwrap_or_else(|_| r.url.clone());
                    let path = theme::muted(ui, views::shorten(&path));
                    ui.label(path.small());
                    let title = match r.title.as_deref().filter(|t| !t.trim().is_empty()) {
                        Some(t) => cut(t, TITLE_FONT_PX, TITLE_PX),
                        None => tr("(no title; search engines make one up)").into(),
                    };
                    ui.label(
                        RichText::new(title)
                            .font(FontId::proportional(19.0))
                            .color(p.accent),
                    );
                    let text = match r.description.as_deref().filter(|t| !t.trim().is_empty()) {
                        Some(t) => cut(t, DESCRIPTION_FONT_PX, DESCRIPTION_PX),
                        None => {
                            tr("(no description; search engines pick a text from the page)").into()
                        }
                    };
                    ui.label(text);
                });
            ui.add_space(8.0);
            for (name, px, max) in [
                (tr("Title"), r.title_px, TITLE_PX),
                (tr("Description"), r.description_px, DESCRIPTION_PX),
            ] {
                let px = px.unwrap_or(0);
                let text = fill(
                    tr("{name}: {px} of about {max} pixels"),
                    &[
                        ("name", name),
                        ("px", &number(px.into())),
                        ("max", &number(max.into())),
                    ],
                );
                let color: Color32 = if px > max { p.notice } else { p.muted };
                ui.label(RichText::new(text).color(color));
            }
            let note = theme::muted(
                ui,
                tr("An estimate. Search engines decide themselves what they show."),
            );
            ui.label(note.small());
        });
}

fn headers(ui: &mut Ui, d: &Detail) {
    if d.headers.is_empty() {
        theme::empty(ui, tr("No response headers were received."), "");
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("headers")
        .auto_shrink(false)
        .show(ui, |ui| {
            egui::Grid::new("header-list")
                .num_columns(2)
                .striped(true)
                .spacing(vec2(16.0, 4.0))
                .show(ui, |ui| {
                    for (name, value) in &d.headers {
                        ui.label(RichText::new(name).monospace());
                        ui.add(
                            egui::Label::new(RichText::new(views::shorten(value)).monospace())
                                .wrap(),
                        );
                        ui.end_row();
                    }
                });
        });
}

fn source(
    ui: &mut Ui,
    d: &Detail,
    text: &SourceText,
    exporting: bool,
    state: &mut State,
    actions: &mut Vec<Action>,
) {
    let Some(html) = &d.source else {
        ui.vertical_centered(|ui| {
            ui.add_space(16.0);
            ui.label(theme::strong(tr("The source was not saved")));
            let hint = theme::muted(
                ui,
                tr("Turn on “Save the source of pages” in the settings and crawl again to read it here."),
            );
            ui.label(hint);
            if ui.button(tr("Open the settings")).clicked() {
                actions.push(Action::OpenSettings(Section::Source));
            }
        });
        return;
    };
    let wanted = state.source_search.to_lowercase();
    let mut to = None;
    ui.horizontal(|ui| {
        let field = ui
            .add(
                egui::TextEdit::singleline(&mut state.source_search)
                    .id_salt("find-in-source")
                    .hint_text(tr("Find in the source"))
                    .prefix(theme::search_sign())
                    .desired_width(220.0),
            )
            .accessible_name(tr("Find in the source"));
        if field.changed() && !wanted.is_empty() {
            to = text
                .lines
                .iter()
                .position(|(_, r)| html[r.clone()].to_lowercase().contains(&wanted));
        }
        if ui.button(tr("Copy all")).clicked() {
            ui.copy_text(html.clone());
        }
        let save = egui::Button::new((crate::bar::export_sign(), tr("Save as a file…")));
        if ui.add_enabled(!exporting, save).clicked() {
            actions.push(Action::Export(Report::Source));
        }
    });
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let height = ui.fonts_mut(|f| f.row_height(&mono));
    let spacing = ui.spacing().item_spacing.y;
    let p = theme::palette(ui);
    let mut area = egui::ScrollArea::both()
        .id_salt("source")
        .auto_shrink(false);
    if let Some(line) = to {
        area = area.vertical_scroll_offset(line as f32 * (height + spacing));
    }
    area.show_rows(ui, height, text.lines.len(), |ui, range| {
        for (n, r) in &text.lines[range] {
            let piece = &html[r.clone()];
            ui.horizontal(|ui| {
                let n = n.map(|n| n.to_string()).unwrap_or_default();
                ui.label(RichText::new(format!("{n:>6}")).monospace().color(p.dim));
                let hit = !wanted.is_empty() && piece.to_lowercase().contains(&wanted);
                let mut line = RichText::new(piece).monospace();
                if hit {
                    line = line.background_color(p.tint);
                }
                ui.add(egui::Label::new(line).extend());
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_at_whole_words() {
        assert_eq!(cut("Short", TITLE_FONT_PX, 600), "Short");
        let long = "Räksmörgås ".repeat(20);
        let out = cut(&long, TITLE_FONT_PX, 600);
        assert!(out.ends_with("gås …"), "{out}");
        assert!(text_width_px(&out, TITLE_FONT_PX) <= 600);
        // One endless word still ends in something.
        assert_eq!(cut(&"x".repeat(900), TITLE_FONT_PX, 600), " …");
    }
}
