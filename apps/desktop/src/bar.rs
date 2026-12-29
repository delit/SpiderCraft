//! The strips at the top and bottom of the window: starting and steering a crawl, messages and
//! progress. Also the window for a list of addresses.

use crate::app::{Action, App, Mode, NoticeAction, Tone};
use crate::dashboard::{SCOPES, scope_help, scope_name, state_name};
use crate::export::{self, Has, Report, Whose};
use crate::i18n::{self, decimal, duration, fill, number, tr};
use crate::prefs::FileType;
use crate::settings::Section;
use crate::theme;
use eframe::egui::{self, Align, Key, Layout, RichText, TextStyle, Ui, vec2};
use spidercraft_core::RunState;
use spidercraft_core::config::RobotsMode;

/// Height of the fields and buttons in the top bar.
const TALL: f32 = 39.0;

pub fn top(app: &mut App, ui: &mut Ui) {
    egui::Panel::top("bar")
        .frame(
            egui::Frame::new()
                .fill(theme::palette(ui).panel)
                .inner_margin(egui::Margin::symmetric(12, 12)),
        )
        .show(ui, |ui| {
            let width = ui.available_width();
            let style = ui.style_mut();
            style.spacing.interact_size.y = TALL;
            style.spacing.button_padding.x = if width < 1150.0 { 10.0 } else { 14.0 };
            for name in [TextStyle::Body, TextStyle::Button] {
                if let Some(font) = style.text_styles.get_mut(&name) {
                    font.size = 15.0;
                }
            }
            if width < 1030.0 {
                // A small window, or large text: everything doesn't fit beside each other.
                ui.horizontal(|ui| what(app, ui));
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    name(ui);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| buttons(app, ui));
                });
                return;
            }
            ui.horizontal(|ui| {
                name(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    buttons(app, ui);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| what(app, ui));
                });
            });
        });
}

fn name(ui: &mut Ui) {
    let accent = theme::palette(ui).accent;
    theme::mark(ui, 26.0, accent);
    ui.label(theme::strong("SpiderCraft").size(20.0).color(accent));
    ui.add_space(6.0);
}

/// The buttons at the right end; drawn from right to left.
fn buttons(app: &mut App, ui: &mut Ui) {
    if ui
        .button((sign(Sign::Settings), tr("Settings")))
        .on_hover_text(tr("Choose what to crawl and check (Ctrl+comma)"))
        .clicked()
    {
        app.actions.push(Action::OpenSettings(Section::Scope));
    }
    reports(app, ui);
    ui.add_space(6.0);
    steer(app, ui);
}

fn reports(app: &mut App, ui: &mut Ui) {
    if app.open.is_none() {
        return;
    }
    let has = Has::of(app);
    let listed = !app.table.view.is_overview(&app.table.filter) && !app.table.ids.is_empty();
    let selected = app.table.selected.len();
    ui.add_enabled_ui(!app.exporting, |ui| {
        ui.menu_button((sign(Sign::Export), tr("Export")), |ui| {
            let view = egui::Button::new(tr("This view"));
            let changes = app.table.view == crate::views::View::Changes
                && crate::changes::diff(app).is_some();
            if ui.add_enabled(listed || changes, view).clicked() {
                let report = if changes {
                    Report::Changes
                } else {
                    Report::View
                };
                app.actions.push(Action::Export(report));
            }
            ui.add_enabled_ui(listed, |ui| {
                ui.menu_button(tr("For every address in this view"), |ui| {
                    export::parts_menu(ui, Whose::View, has, &mut app.actions);
                });
            });
            ui.add_enabled_ui(listed && selected > 0, |ui| {
                ui.menu_button(tr("For the selected addresses"), |ui| {
                    export::parts_menu(ui, Whose::Selected, has, &mut app.actions);
                });
            });
            ui.separator();
            let whole = theme::muted(ui, tr("The whole crawl"));
            ui.label(whole);
            for r in Report::WHOLE {
                if ui
                    .add_enabled(has.can(r), egui::Button::new(r.name()))
                    .clicked()
                {
                    app.actions.push(Action::Export(r));
                }
            }
            ui.separator();
            let kind = theme::muted(ui, tr("Kind of file"));
            ui.label(kind);
            for t in [FileType::Excel, FileType::Csv] {
                let name = (file_sign(t), t.name());
                ui.radio_value(&mut app.prefs.file_type, t, name);
            }
        });
    });
}

/// The buttons that steer a running crawl; drawn from right to left. It is started from the
/// address field.
fn steer(app: &mut App, ui: &mut Ui) {
    let Some(r) = &app.running else {
        return;
    };
    let state = r.handle.progress().state;
    let busy = r.stopping || state == RunState::Analysing;
    if ui
        .add_enabled(!busy, egui::Button::new(tr("Stop")))
        .on_hover_text(tr(
            "Stop here. The crawl is saved and can be continued later.",
        ))
        .clicked()
    {
        app.actions.push(Action::Stop);
    }
    if state == RunState::Paused {
        if theme::primary(ui, !busy, tr("Resume")).clicked() {
            app.actions.push(Action::Resume);
        }
    } else if theme::primary(ui, !busy, tr("Pause")).clicked() {
        app.actions.push(Action::Pause);
    }
}

/// The list of addresses to crawl, and the start button.
fn list_button(app: &mut App, ui: &mut Ui, k: f32) {
    let n = app.listed().map_or(0, |(urls, _)| urls.len());
    let text = if n == 0 {
        tr("Enter addresses…").to_string()
    } else {
        fill(tr("Addresses: {n}…"), &[("n", &number(n as u64))])
    };
    if ui
        .button(text)
        .on_hover_text(tr(
            "A list of addresses is crawled. The kind of crawl is chosen in the settings.",
        ))
        .clicked()
    {
        app.addresses_open = true;
    }
    start_button(app, ui, vec2(TALL, TALL) * k, k);
}

/// The address and the start button as one wide row, for the first page, half as large again
/// as in the bar at the top.
pub fn start_row(app: &mut App, ui: &mut Ui) {
    const K: f32 = 1.5;
    let style = ui.style_mut();
    style.spacing.interact_size.y = TALL * K;
    for name in [TextStyle::Body, TextStyle::Button] {
        if let Some(font) = style.text_styles.get_mut(&name) {
            // The text a little smaller than the field (D-088).
            font.size = 19.0;
        }
    }
    ui.horizontal(|ui| {
        if app.mode == Mode::List {
            list_button(app, ui, K);
        } else {
            // The field takes a little less than it is given; this makes it as wide as the row.
            address_field(app, ui, ui.available_width() + 24.0, K);
        }
    });
}

/// What to crawl: the kind of crawl, the address and how far to go.
fn what(app: &mut App, ui: &mut Ui) {
    let idle = app.running.is_none() && !app.starting;
    ui.add_enabled_ui(idle, |ui| {
        // The kind of crawl is chosen in the settings.
        if app.mode == Mode::List {
            list_button(app, ui, 1.0);
            return;
        }
        let scope_width = 160.0;
        address_field(
            app,
            ui,
            (ui.available_width() - scope_width - 40.0).max(150.0),
            1.0,
        );
        let scope = &mut app.prefs.crawl.scope;
        egui::ComboBox::from_id_salt("scope")
            .selected_text(scope_name(*scope))
            .width(scope_width - 10.0)
            .show_ui(ui, |ui| {
                for s in SCOPES {
                    ui.selectable_value(scope, s, scope_name(s))
                        .on_hover_text(scope_help(s));
                }
            })
            .response
            .accessible_name(tr("Where to crawl"));
        theme::info(ui, tr("What the choices mean"), |ui| {
            ui.set_max_width(430.0);
            ui.label(theme::strong(tr("How much of the website to crawl")).size(15.0));
            for s in SCOPES {
                ui.add_space(6.0);
                ui.label(theme::strong(scope_name(s)));
                let help = theme::muted(ui, scope_help(s));
                ui.label(help);
            }
        });
    });
}

/// The address, with the addresses used before and the start button inside the same frame;
/// `k` is how many times larger than in the bar at the top.
fn address_field(app: &mut App, ui: &mut Ui, width: f32, k: f32) {
    let (tall, icon) = (TALL * k, ICON * k);
    let p = theme::palette(ui);
    let recent = !app.prefs.recent.is_empty();
    let buttons = if recent { 2.0 } else { 1.0 };
    let progress = crawl_part(app, &p);
    let percent = progress.and_then(|(part, _)| part);
    let percent_room = if percent.is_some() { 52.0 * k } else { 0.0 };
    // The background is painted when the field's size is known, behind everything in it.
    let back = ui.painter().add(egui::Shape::Noop);
    let frame = egui::Frame::new()
        .corner_radius(6)
        .inner_margin(egui::Margin {
            right: 4,
            ..Default::default()
        });
    let inner = frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let room = width - buttons * (icon.x + 3.0) - 28.0 - percent_room;
        let field = ui
            .add(
                egui::TextEdit::singleline(&mut app.address)
                    .id_salt("address")
                    .frame(
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::symmetric((12.0 * k) as i8, 4)),
                    )
                    .hint_text(tr("The website's address, for example example.com"))
                    .min_size(vec2(0.0, tall))
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(room.max(80.0)),
            )
            .accessible_name(tr("The website's address, for example example.com"));
        if std::mem::take(&mut app.focus_address) {
            field.request_focus();
        }
        if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            app.actions.push(Action::Start);
        }
        if let Some(part) = percent {
            let n = ((part * 100.0).floor() as u64).min(100);
            let text = fill(tr("{n}%"), &[("n", &n.to_string())]);
            ui.allocate_ui_with_layout(
                vec2(percent_room - 3.0, tall),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| ui.label(RichText::new(text).color(p.muted)),
            );
        }
        if recent {
            let label = tr("Addresses used before");
            let open = icon_button(ui, Icon::Recent, icon, k, label).on_hover_text(label);
            // Opened inward, under the address, not out past its right end.
            egui::Popup::menu(&open)
                .align(egui::RectAlign::BOTTOM_END)
                .show(|ui| {
                    for r in app.prefs.recent.clone() {
                        if ui.button(&r).clicked() {
                            app.address = r;
                        }
                    }
                    ui.separator();
                    if ui.button(tr("Clear this list")).clicked() {
                        app.prefs.recent.clear();
                    }
                });
        }
        start_button(app, ui, icon, k);
        field.has_focus()
    });
    let (rect, focused) = (inner.response.rect, inner.inner);
    ui.painter()
        .set(back, progress_fill(ui, rect, p.sheet, progress));
    let hovered = ui.rect_contains_pointer(rect) && ui.is_enabled();
    let edge = if focused {
        egui::Stroke::new(1.5, p.accent)
    } else {
        egui::Stroke::new(1.0, if hovered { p.muted } else { p.line })
    };
    ui.painter()
        .rect_stroke(rect, 6, edge, egui::StrokeKind::Inside);
    if progress.is_some() {
        // Read out by screen readers, and found by the tests.
        let edge = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 6.0, rect.bottom() - 3.0),
            egui::pos2(rect.right() - 6.0, rect.bottom() - 1.0),
        );
        let id = ui.make_persistent_id("crawl-progress");
        let response = ui.interact(edge, id, egui::Sense::hover());
        let label = tr("Crawl progress");
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, label));
    }
}

/// How far a crawl has come, if one runs or starts: the part done, when it is known, and the
/// colour to show it in.
fn crawl_part(app: &App, p: &theme::Palette) -> Option<(Option<f32>, egui::Color32)> {
    match &app.running {
        Some(r) => {
            let g = r.handle.progress();
            let all = g.crawled + g.remaining;
            let part = (all > 0).then(|| (g.crawled as f32 / all as f32).clamp(0.0, 1.0));
            let color = if g.state == RunState::Paused || r.stopping {
                p.notice
            } else {
                p.accent
            };
            Some((part, color))
        }
        None if app.starting => Some((None, p.accent)),
        None => None,
    }
}

/// The address field's background. While a crawl runs, a soft tint of the accent fills it from the
/// left as far as the crawl has come, with a clear edge; while it starts, a soft piece moves to and
/// fro. The status bar still tells the details.
fn progress_fill(
    ui: &Ui,
    field: egui::Rect,
    sheet: egui::Color32,
    progress: Option<(Option<f32>, egui::Color32)>,
) -> egui::Shape {
    let mut shapes = vec![egui::Shape::rect_filled(field, 6, sheet)];
    let Some((part, color)) = progress else {
        return egui::Shape::Vec(shapes);
    };
    let dark = ui.visuals().dark_mode;
    let tint = color.gamma_multiply(if dark { 0.32 } else { 0.26 });
    match part {
        Some(part) => {
            let right = field.left() + field.width() * part;
            let whole = part >= 0.999;
            let corners = egui::CornerRadius {
                nw: 6,
                sw: 6,
                ne: if whole { 6 } else { 0 },
                se: if whole { 6 } else { 0 },
            };
            let done = egui::Rect::from_min_max(field.min, egui::pos2(right, field.bottom()));
            shapes.push(egui::Shape::rect_filled(done, corners, tint));
            if !whole && part > 0.0 {
                let edge = [
                    egui::pos2(right, field.top() + 1.0),
                    egui::pos2(right, field.bottom() - 1.0),
                ];
                let stroke = egui::Stroke::new(1.5, color.gamma_multiply(0.7));
                shapes.push(egui::Shape::line_segment(edge, stroke));
            }
        }
        None => {
            let t = ui.input(|i| i.time) as f32;
            let piece = field.width() * 0.2;
            let at = (t * 0.6).fract();
            let at = if at < 0.5 { at * 2.0 } else { 2.0 - at * 2.0 };
            let left = field.left() + (field.width() - piece) * at;
            ui.ctx().request_repaint();
            let moving = egui::Rect::from_min_max(
                egui::pos2(left, field.top()),
                egui::pos2(left + piece, field.bottom()),
            );
            shapes.push(egui::Shape::rect_filled(moving, 6, tint));
        }
    }
    egui::Shape::Vec(shapes)
}

/// The signs in front of the names of the buttons at the right end.
#[derive(Clone, Copy)]
enum Sign {
    Settings,
    Export,
}

/// The export sign, for export buttons elsewhere.
pub(crate) fn export_sign() -> egui::Atom<'static> {
    sign(Sign::Export)
}

/// The signs in front of the entries of the right-click menus on addresses.
#[derive(Clone, Copy)]
pub(crate) enum MenuSign {
    Copy,
    /// Copy whole rows.
    Rows,
    /// Open in the web browser.
    Browser,
    /// Show it in SpiderCraft.
    Show,
    Export,
    /// Save to the computer.
    Download,
    /// Open a file.
    Folder,
}

/// A menu entry with its sign in front.
pub(crate) fn menu_entry(which: MenuSign, text: &str) -> egui::Button<'static> {
    egui::Button::new((menu_sign(which), text.to_string()))
}

pub(crate) fn menu_sign(which: MenuSign) -> egui::Atom<'static> {
    if let MenuSign::Export = which {
        return sign(Sign::Export);
    }
    egui::Atom::paint(vec2(16.0, 16.0), move |ui, args| {
        let (c, color) = (args.rect.center(), args.fallback_text_color);
        let stroke = egui::Stroke::new(1.4, color);
        let painter = ui.painter();
        let at = |x: f32, y: f32| c + vec2(x, y);
        let rect =
            |a: (f32, f32), b: (f32, f32)| egui::Rect::from_two_pos(at(a.0, a.1), at(b.0, b.1));
        match which {
            MenuSign::Copy => {
                // Two sheets, one on top of the other.
                let back = rect((-6.0, -6.5), (2.5, 3.5));
                painter.rect_stroke(back, 1.5, stroke, egui::StrokeKind::Middle);
                let front = rect((-2.5, -3.0), (6.0, 7.0));
                let fill = ui.visuals().window_fill;
                painter.rect(front, 1.5, fill, stroke, egui::StrokeKind::Middle);
            }
            MenuSign::Rows => {
                // Lines of a table.
                for y in [-4.5, 0.0, 4.5] {
                    painter.circle_filled(at(-5.5, y), 1.1, color);
                    painter.line_segment([at(-2.5, y), at(6.5, y)], stroke);
                }
            }
            MenuSign::Browser => {
                // A globe.
                painter.circle_stroke(c, 6.5, stroke);
                painter.add(egui::Shape::ellipse_stroke(c, vec2(2.8, 6.5), stroke));
                painter.line_segment([at(-6.5, 0.0), at(6.5, 0.0)], stroke);
            }
            MenuSign::Show => {
                // A magnifying glass.
                painter.circle_stroke(at(-1.5, -1.5), 4.5, stroke);
                let handle = egui::Stroke::new(2.2, color);
                painter.line_segment([at(1.8, 1.8), at(6.0, 6.0)], handle);
            }
            MenuSign::Download => {
                // An arrow down onto a tray.
                painter.line_segment([at(0.0, -6.5), at(0.0, 2.5)], stroke);
                painter.line_segment([at(-3.5, -1.0), at(0.0, 2.5)], stroke);
                painter.line_segment([at(3.5, -1.0), at(0.0, 2.5)], stroke);
                painter.line_segment([at(-6.0, 3.0), at(-6.0, 6.0)], stroke);
                painter.line_segment([at(-6.0, 6.0), at(6.0, 6.0)], stroke);
                painter.line_segment([at(6.0, 6.0), at(6.0, 3.0)], stroke);
            }
            MenuSign::Folder => {
                let edge = vec![
                    at(-6.5, 5.5),
                    at(-6.5, -5.5),
                    at(-2.0, -5.5),
                    at(0.0, -3.0),
                    at(6.5, -3.0),
                    at(6.5, 5.5),
                ];
                painter.add(egui::Shape::closed_line(edge, stroke));
            }
            MenuSign::Export => {}
        }
    })
}

/// A small picture of a kind of file: Excel's green square with an X, or a sheet with a comma.
pub(crate) fn file_sign(t: FileType) -> egui::Atom<'static> {
    egui::Atom::paint(vec2(16.0, 16.0), move |ui, args| {
        paint_file(
            ui.painter(),
            args.rect.center(),
            t,
            args.fallback_text_color,
            1.0,
        );
    })
}

/// The same picture anywhere, `k` times as large.
pub(crate) fn paint_file(
    painter: &egui::Painter,
    c: egui::Pos2,
    t: FileType,
    color: egui::Color32,
    k: f32,
) {
    let at = |x: f32, y: f32| c + vec2(x, y) * k;
    match t {
        FileType::Excel => {
            let green = egui::Color32::from_rgb(0x1f, 0x7f, 0x4c);
            let square = egui::Rect::from_center_size(c, vec2(15.0, 15.0) * k);
            painter.rect_filled(square, 3.0 * k, green);
            let white = egui::Stroke::new(1.9 * k, egui::Color32::WHITE);
            painter.line_segment([at(-3.2, -4.0), at(3.2, 4.0)], white);
            painter.line_segment([at(3.2, -4.0), at(-3.2, 4.0)], white);
        }
        FileType::Csv => {
            // A sheet with a corner folded down.
            let stroke = egui::Stroke::new(1.4 * k.sqrt(), color);
            let edge = vec![
                at(-5.5, -7.0),
                at(2.0, -7.0),
                at(5.5, -3.5),
                at(5.5, 7.0),
                at(-5.5, 7.0),
            ];
            painter.add(egui::Shape::closed_line(edge, stroke));
            for x in [-2.6, 2.0] {
                painter.circle_filled(at(x, 1.5), 1.3 * k, color);
                painter.line_segment([at(x + 0.5, 2.0), at(x - 0.8, 4.4)], stroke);
            }
        }
    }
}

/// A character in a small frame, such as the comma between the values of a file.
pub(crate) fn character_sign(character: &'static str) -> egui::Atom<'static> {
    egui::Atom::paint(vec2(16.0, 16.0), move |ui, args| {
        let (c, color) = (args.rect.center(), args.fallback_text_color);
        let frame = egui::Rect::from_center_size(c, vec2(15.0, 15.0));
        let stroke = egui::Stroke::new(1.2, color.gamma_multiply(0.6));
        let painter = ui.painter();
        painter.rect_stroke(frame, 3, stroke, egui::StrokeKind::Inside);
        // Commas hang low; they stand in the middle here.
        let up = if matches!(character, "," | ";") {
            2.5
        } else {
            0.0
        };
        let font = egui::FontId::proportional(13.0);
        let middle = egui::Align2::CENTER_CENTER;
        painter.text(c - vec2(0.0, up), middle, character, font, color);
    })
}

/// A sign drawn in the colour of the button's text.
fn sign(which: Sign) -> egui::Atom<'static> {
    egui::Atom::paint(vec2(16.0, 16.0), move |ui, args| {
        let (c, color) = (args.rect.center(), args.fallback_text_color);
        let stroke = egui::Stroke::new(1.5, color);
        let painter = ui.painter();
        let at = |x: f32, y: f32| c + vec2(x, y);
        match which {
            Sign::Settings => {
                // A cog: eight teeth round a ring.
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::TAU / 8.0;
                    let (sin, cos) = a.sin_cos();
                    let tooth = vec![at(cos * 4.5, sin * 4.5), at(cos * 7.0, sin * 7.0)];
                    painter.add(egui::Shape::line(tooth, egui::Stroke::new(2.4, color)));
                }
                painter.circle_stroke(c, 4.6, stroke);
                painter.circle_stroke(c, 1.6, stroke);
            }
            Sign::Export => {
                // An arrow down into a tray.
                painter.line_segment([at(0.0, -6.5), at(0.0, 2.5)], stroke);
                let head = vec![at(-3.5, -1.0), at(0.0, 2.5), at(3.5, -1.0)];
                painter.add(egui::Shape::line(head, stroke));
                let tray = vec![at(-6.5, 1.5), at(-6.5, 6.0), at(6.5, 6.0), at(6.5, 1.5)];
                painter.add(egui::Shape::line(tray, stroke));
            }
        }
    })
}

/// Size of the buttons inside the address field.
const ICON: egui::Vec2 = vec2(33.0, 31.0);

#[derive(Clone, Copy, PartialEq)]
enum Icon {
    Recent,
    Start,
    Starting,
}

fn start_button(app: &mut App, ui: &mut Ui, size: egui::Vec2, k: f32) {
    let icon = if app.starting {
        Icon::Starting
    } else {
        Icon::Start
    };
    let start = icon_button(ui, icon, size, k, tr("Start"));
    if start.clicked() {
        app.actions.push(Action::Start);
    }
    start.on_hover_text(tr("Start the crawl (Enter)"));
}

/// A button that is only a drawn sign, `k` times its usual size; `label` is its name for screen
/// readers.
fn icon_button(ui: &mut Ui, icon: Icon, size: egui::Vec2, k: f32, label: &str) -> egui::Response {
    let p = theme::palette(ui);
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let hot = enabled && (response.hovered() || response.has_focus());
    let (c, painter) = (rect.center(), ui.painter());
    let at = |x: f32, y: f32| c + vec2(x, y) * k;
    match icon {
        Icon::Recent => {
            if hot {
                painter.rect_filled(rect, 5, p.tint);
            }
            let color = if hot { p.text } else { p.muted };
            let chevron = vec![at(-5.0, -2.5), at(0.0, 2.5), at(5.0, -2.5)];
            painter.add(egui::Shape::line(
                chevron,
                egui::Stroke::new(1.8 * k, color),
            ));
        }
        Icon::Start | Icon::Starting => {
            let fill = match (enabled, hot) {
                (false, _) => p.line,
                (true, true) => p.accent.lerp_to_gamma(p.text, 0.15),
                (true, false) => p.accent,
            };
            painter.rect_filled(rect, 5, fill);
            let sign = if enabled { p.on_accent } else { p.muted };
            if icon == Icon::Starting {
                ui.put(rect.shrink(8.0 * k), egui::Spinner::new().color(sign));
            } else {
                // A little to the right, as the eye sees the middle of a triangle there.
                let play = vec![at(-3.5, -6.5), at(6.5, 0.0), at(-3.5, 6.5)];
                painter.add(egui::Shape::convex_polygon(play, sign, egui::Stroke::NONE));
            }
        }
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

pub fn notices(app: &mut App, ui: &mut Ui) {
    if app.notices.is_empty() {
        return;
    }
    let p = theme::palette(ui);
    egui::Panel::top("notices")
        .frame(
            egui::Frame::new()
                .fill(p.sheet)
                .inner_margin(egui::Margin::symmetric(10, 4)),
        )
        .show(ui, |ui| {
            let mut close = None;
            for (i, n) in app.notices.iter().enumerate() {
                ui.horizontal(|ui| {
                    let color = match n.tone {
                        Tone::Info => p.accent,
                        Tone::Good => p.good,
                        Tone::Problem => p.bad,
                    };
                    theme::dot(ui, color);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .small_button("×")
                            .on_hover_text(tr("Close the message"))
                            .accessible_name(tr("Close the message"))
                            .clicked()
                        {
                            close = Some(i);
                        }
                        // Drawn from right to left.
                        for (text, action) in n.buttons.iter().rev() {
                            if !ui.button(text).clicked() {
                                continue;
                            }
                            // A saved file can be both opened and shown.
                            if !matches!(
                                action,
                                NoticeAction::Reveal(_) | NoticeAction::OpenFile(_)
                            ) {
                                close = Some(i);
                            }
                            app.actions.push(match action.clone() {
                                NoticeAction::Reveal(path) => Action::Reveal(path),
                                NoticeAction::OpenFile(path) => Action::OpenFile(path),
                                NoticeAction::RunChecks => Action::RunChecks,
                                NoticeAction::SearchAgain => Action::SearchAgain,
                                NoticeAction::Login => Action::OpenSettings(Section::Login),
                            });
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(&n.text).wrap());
                        });
                    });
                });
            }
            if let Some(i) = close {
                app.notices.remove(i);
            }
        });
}

pub fn status(app: &mut App, ui: &mut Ui) {
    let p = theme::palette(ui);
    egui::Panel::bottom("status")
        .frame(
            egui::Frame::new()
                .fill(p.panel)
                .inner_margin(egui::Margin::symmetric(10, 4)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(20.0);
                if app.prefs.crawl.robots.mode != RobotsMode::Respect {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let text = match app.prefs.crawl.robots.mode {
                            RobotsMode::Ignore => tr("robots.txt is off"),
                            _ => tr("robots.txt is only reported"),
                        };
                        if ui
                            .link(RichText::new(text).color(p.notice))
                            .on_hover_text(tr("Applies to the next crawl. Click to change."))
                            .clicked()
                        {
                            app.actions.push(Action::OpenSettings(Section::Robots));
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            progress(app, ui);
                        });
                    });
                } else {
                    progress(app, ui);
                }
            });
        });
}

fn progress(app: &mut App, ui: &mut Ui) {
    let p = theme::palette(ui);
    if let Some(r) = &app.running {
        let g = r.handle.progress();
        let (state, color) = match g.state {
            _ if r.stopping => (tr("Stopping"), p.notice),
            RunState::Starting => (tr("Starting"), p.accent),
            RunState::Running => (tr("Crawling"), p.good),
            RunState::Paused => (tr("Paused"), p.notice),
            _ => (tr("Running the checks"), p.accent),
        };
        theme::dot(ui, color);
        ui.label(theme::strong(state));
        let all = g.crawled + g.remaining;
        if all > 0 {
            let part = g.crawled as f32 / all as f32;
            ui.add(
                egui::ProgressBar::new(part)
                    .desired_width(120.0)
                    .fill(p.accent)
                    .desired_height(8.0),
            );
        }
        let mut text = fill(
            tr("{done} of {all} found so far"),
            &[("done", &number(g.crawled)), ("all", &number(all))],
        );
        if matches!(g.state, RunState::Running | RunState::Starting) {
            text += " · ";
            text += &fill(
                tr("{now} per second now, {average} on average"),
                &[
                    ("now", &decimal(g.current_rate, 1)),
                    ("average", &decimal(g.avg_rate, 1)),
                ],
            );
        }
        text += " · ";
        text += &duration(g.elapsed_secs);
        ui.label(text);
        if g.throttled {
            ui.label(
                RichText::new(tr("Slowed down, because the website asked for it")).color(p.notice),
            );
        }
        if !app.is_live() && ui.link(tr("Show this crawl")).clicked() {
            app.actions.push(Action::ShowRunning);
        }
        return;
    }
    if app.starting {
        ui.spinner();
        ui.label(tr("Starting…"));
        return;
    }
    let Some(open) = &app.open else {
        let text = theme::muted(ui, tr("Ready"));
        ui.label(text);
        return;
    };
    let info = &open.snapshot.info;
    let mut text = format!("{} · {}", open.domain(), state_name(info, false));
    if let Some(t) = &info.finished_at {
        text += " · ";
        text += &i18n::local_time(t);
    }
    let text = theme::muted(ui, text);
    ui.label(text);
    if info.state != spidercraft_store::CrawlState::Finished
        && ui
            .button(tr("Continue this crawl"))
            .on_hover_text(tr("Crawl the addresses that are left"))
            .clicked()
    {
        app.actions.push(Action::Continue(open.path.clone()));
    }
}

/// The field for a list of addresses, and below it how many it holds and what is left out.
/// Returns how many there are.
pub(crate) fn address_list(ui: &mut Ui, text: &mut String, rows: usize) -> usize {
    egui::ScrollArea::vertical()
        .id_salt("address-list")
        .max_height(rows as f32 * 23.0)
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(text)
                    .id_salt("list")
                    .desired_width(f32::INFINITY)
                    .desired_rows(rows)
                    .hint_text("https://example.com/\nhttps://example.com/about"),
            )
            .accessible_name(tr("Addresses to crawl"));
        });
    match spidercraft_core::files::parse_url_list(text) {
        Ok((urls, rejected)) => {
            if let Some(bad) = rejected.first() {
                let color = theme::palette(ui).notice;
                let text = fill(
                    tr(
                        "Left out, because they are not complete addresses: {n}. For example: {line}",
                    ),
                    &[
                        ("n", &number(rejected.len() as u64)),
                        ("line", &bad.chars().take(60).collect::<String>()),
                    ],
                );
                ui.label(RichText::new(text).color(color));
            }
            ui.label(fill(
                tr("Addresses: {n}"),
                &[("n", &number(urls.len() as u64))],
            ));
            urls.len()
        }
        Err(e) => {
            ui.label(RichText::new(e.to_string()).color(theme::palette(ui).bad));
            0
        }
    }
}

/// The window where a list of addresses is typed, pasted or opened.
pub fn addresses_window(app: &mut App) {
    if !app.addresses_open {
        return;
    }
    let mut open = true;
    let ctx = app.ctx.clone();
    let modal = theme::modal(&ctx, "addresses").show(&ctx, |ui| {
        ui.set_width(560.0);
        ui.heading(tr("List of addresses"));
        let hint = theme::muted(
            ui,
            tr("One address per line, with http:// or https://. Only these are crawled, and the links on them are checked."),
        );
        ui.label(hint);
        let count = address_list(ui, &mut app.addresses, 14);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if theme::primary(ui, count > 0, tr("Crawl the list")).clicked() {
                app.actions.push(Action::Start);
                open = false;
            }
            if ui
                .button(tr("Open a file…"))
                .on_hover_text(tr("A text file, a table with addresses in the first column, or an XML sitemap"))
                .clicked()
            {
                app.actions.push(Action::PickAddressFile);
            }
            if ui.button(tr("Close")).clicked() {
                open = false;
            }
        });
    });
    app.addresses_open = open && !modal.should_close();
}
