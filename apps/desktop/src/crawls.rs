//! Stored crawls: the page in the settings that lists them all, and the first page with the
//! latest ones.

use crate::app::{Action, App};
use crate::dashboard::state_name;
use crate::i18n::{self, fill, number, percent, size, tr};
use crate::reader::CrawlEntry;
use crate::settings::Section;
use crate::theme;
use eframe::egui::{self, Align, Layout, RichText, Ui, vec2};
use spidercraft_store::CrawlState;
use std::path::PathBuf;

#[derive(Default)]
pub struct State {
    pub list: Option<Vec<CrawlEntry>>,
    search: String,
    /// The crawls the user is asked about before they are deleted, with their names.
    pub confirm: Option<Vec<(PathBuf, String)>>,
}

/// What a crawl is called: its start address, or its file if it can't be read.
fn name_of(c: &CrawlEntry) -> String {
    match &c.info {
        Ok(i) => i.start.clone(),
        Err(_) => {
            let file = c.path.file_name().unwrap_or_default();
            file.to_string_lossy().to_string()
        }
    }
}

fn mode_name(mode: &str) -> &'static str {
    if mode == "list" {
        tr("List of addresses")
    } else {
        tr("Whole website")
    }
}

fn changed(c: &CrawlEntry) -> String {
    c.modified.map(i18n::local_file_time).unwrap_or_default()
}

/// Shown when no crawl is open: the address, three ways on, and a few words about the program.
/// `start` is false while a crawl is starting, when the bar at the top has the address.
pub fn welcome(app: &mut App, ui: &mut Ui, start: bool) {
    egui::CentralPanel::default_margins().show(ui, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let width = ui.available_width().min(820.0);
                let side = (ui.available_width() - width) / 2.0;
                ui.horizontal(|ui| {
                    ui.add_space(side);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        page(app, ui, start);
                    });
                });
            });
    });
}

/// The ways on from the first page.
#[derive(Clone, Copy)]
enum Way {
    Settings,
    Crawls,
    Appearance,
}

impl Way {
    const ALL: [Way; 3] = [Way::Settings, Way::Crawls, Way::Appearance];

    fn name(self) -> &'static str {
        match self {
            Way::Settings => tr("Crawl settings"),
            Way::Crawls => tr("Saved crawls"),
            Way::Appearance => tr("Appearance"),
        }
    }

    fn help(self) -> &'static str {
        match self {
            Way::Settings => tr("How much of the website to crawl, how fast, and what to check."),
            Way::Crawls => tr("Open, continue or delete the crawls on this computer."),
            Way::Appearance => tr("Light or dark, the accent color and the size of the text."),
        }
    }

    fn action(self) -> Action {
        match self {
            Way::Settings => Action::OpenSettings(Section::Scope),
            Way::Crawls => Action::OpenCrawls,
            Way::Appearance => Action::OpenSettings(Section::Appearance),
        }
    }
}

fn page(app: &mut App, ui: &mut Ui, start: bool) {
    let p = theme::palette(ui);
    ui.add_space((ui.available_height() * 0.08).clamp(24.0, 72.0));
    ui.vertical_centered(|ui| {
        theme::mark(ui, 64.0, p.accent);
        ui.add_space(10.0);
        ui.label(theme::strong(tr("Crawl a website and see what to fix")).size(26.0));
        ui.add_space(2.0);
        let hint = theme::muted(
            ui,
            tr("Write the address and press Start. The results show up while the crawl runs."),
        );
        ui.label(hint);
    });
    ui.add_space(22.0);
    if start {
        crate::bar::start_row(app, ui);
    }
    ui.add_space(16.0);
    let gap = 14.0;
    let wide = ui.available_width() >= 560.0;
    let width = if wide {
        (ui.available_width() - 2.0 * gap) / 3.0
    } else {
        ui.available_width()
    };
    let mut chosen = None;
    let mut cards = |ui: &mut Ui| {
        for way in Way::ALL {
            if card(ui, way, width).clicked() {
                chosen = Some(way);
            }
        }
    };
    if wide {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            cards(ui);
        });
    } else {
        ui.spacing_mut().item_spacing.y = 10.0;
        cards(ui);
    }
    if let Some(way) = chosen {
        app.actions.push(way.action());
    }
    ui.add_space(48.0);
    ui.vertical_centered(|ui| {
        let name = format!("SpiderCraft {}", env!("CARGO_PKG_VERSION"));
        ui.label(theme::muted(ui, name).small());
        let about = tr("Open source · MIT or Apache-2.0 · No tracking, nothing is sent anywhere but to the website");
        ui.label(RichText::new(about).small().color(p.muted.gamma_multiply(0.8)));
    });
    ui.add_space(16.0);
}

/// A large button with a sign, a name and a few words, all in the middle.
fn card(ui: &mut Ui, way: Way, width: f32) -> egui::Response {
    let p = theme::palette(ui);
    let (pad, sign) = (16.0, 56.0);
    let inner = width - 2.0 * pad;
    // Laid out around the middle, line by line.
    let centred = |ui: &Ui, text: &str, font: egui::FontId, color: egui::Color32| {
        let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, inner);
        job.halign = egui::Align::Center;
        ui.painter().layout_job(job)
    };
    let strong = egui::TextStyle::Name("strong".into()).resolve(ui.style());
    let name = centred(
        ui,
        way.name(),
        egui::FontId::new(16.5, strong.family),
        p.title,
    );
    let small = egui::TextStyle::Small.resolve(ui.style());
    let help = centred(ui, way.help(), small, p.muted);
    let height = pad + sign + 12.0 + name.size().y + 4.0 + help.size().y + pad;
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, height.max(170.0)), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, way.name()));
    let hot = response.hovered() || response.has_focus();
    let (fill, edge) = if hot {
        (
            p.sheet.lerp_to_gamma(p.tint, 0.55),
            egui::Stroke::new(1.5, p.accent),
        )
    } else {
        (p.sheet, egui::Stroke::new(1.0, p.line))
    };
    let painter = ui.painter();
    painter.rect(rect, 12, fill, edge, egui::StrokeKind::Inside);
    let centre = egui::pos2(rect.center().x, rect.top() + pad + sign / 2.0);
    painter.circle_filled(centre, sign / 2.0, p.tint);
    way_sign(painter, centre, way, p.accent);
    let top = rect.top() + pad + sign + 12.0;
    let at = |g: &egui::Galley, y: f32| egui::pos2(rect.center().x - g.rect.center().x, y);
    let below = top + name.size().y + 4.0;
    painter.galley(at(&name, top), name, p.title);
    painter.galley(at(&help, below), help, p.muted);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// The sign of a way on: sliders, a stack of crawls, or light and dark.
fn way_sign(painter: &egui::Painter, c: egui::Pos2, way: Way, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.2, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    match way {
        Way::Settings => {
            for (y, knob) in [(-8.0, 4.0), (0.0, -5.0), (8.0, 2.0)] {
                painter.line_segment([at(-12.0, y), at(12.0, y)], stroke);
                painter.circle_filled(at(knob, y), 3.6, color);
            }
        }
        Way::Crawls => {
            for (dy, w) in [(-7.0, 9.0), (0.0, 11.0), (7.0, 13.0)] {
                let r = egui::Rect::from_center_size(at(0.0, dy), vec2(2.0 * w, 5.0));
                painter.rect_stroke(r, 2, stroke, egui::StrokeKind::Middle);
            }
        }
        Way::Appearance => {
            painter.circle_stroke(c, 12.0, stroke);
            let half: Vec<egui::Pos2> = (0..=24)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 24.0;
                    at(12.0 * a.cos(), 12.0 * a.sin())
                })
                .collect();
            painter.add(egui::Shape::convex_polygon(half, color, egui::Stroke::NONE));
        }
    }
}

/// The stored crawls, as a page in the settings.
pub fn list(app: &mut App, ui: &mut Ui) {
    let running = app.running.as_ref().map(|r| r.path.clone());
    // All but the one that runs. Not offered during a search, when it could be taken to mean
    // the crawls that were found.
    let every: Vec<&CrawlEntry> = if app.crawls.search.is_empty() {
        let all = app.crawls.list.iter().flatten();
        all.filter(|c| running.as_ref() != Some(&c.path)).collect()
    } else {
        vec![]
    };
    let every: Vec<(PathBuf, String)> = every
        .into_iter()
        .map(|c| (c.path.clone(), name_of(c)))
        .collect();
    ui.horizontal(|ui| {
        ui.label(theme::strong(tr("Saved crawls")).size(16.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(18.0);
            ui.add(
                egui::TextEdit::singleline(&mut app.crawls.search)
                    .id_salt("find-crawl")
                    .hint_text(tr("Find an address"))
                    .prefix(theme::search_sign())
                    .desired_width(200.0),
            )
            .accessible_name(tr("Find an address"));
            if !every.is_empty() {
                ui.add_space(4.0);
                let text = theme::muted(ui, tr("Delete all"));
                if ui.button(text).clicked() {
                    app.crawls.confirm = Some(every);
                }
            }
        });
    });
    let folder = fill(
        tr("Saved in {folder}"),
        &[(
            "folder",
            &theme::without_home(&app.paths.crawls.display().to_string()),
        )],
    );
    let folder = theme::muted(ui, folder);
    ui.label(folder.small());
    ui.add_space(4.0);
    let Some(all) = &app.crawls.list else {
        ui.spinner();
        return;
    };
    let wanted = app.crawls.search.to_lowercase();
    let rows: Vec<&CrawlEntry> = all
        .iter()
        .filter(|c| match &c.info {
            Ok(i) => i.start.to_lowercase().contains(&wanted),
            Err(_) => wanted.is_empty(),
        })
        .collect();
    if rows.is_empty() {
        theme::empty(ui, tr("No saved crawls"), "");
        return;
    }
    let busy = app.running.is_some() || app.starting;
    let actions = &mut app.actions;
    let mut ask = None;
    let p = theme::palette(ui);
    const ROW: f32 = 64.0;
    ui.add_space(6.0);
    egui::ScrollArea::vertical()
        .id_salt("stored")
        .auto_shrink(false)
        .show_rows(ui, ROW, rows.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (n, c) in rows[range.clone()].iter().enumerate() {
                let odd = (range.start + n) % 2 == 1;
                let on = running.as_ref() == Some(&c.path);
                // Room between the rows and the scroll bar, as in the other sections.
                let width = (ui.available_width() - 18.0).max(520.0);
                let (rect, response) =
                    ui.allocate_exact_size(vec2(width, ROW), egui::Sense::click());
                let name = name_of(c);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, c.info.is_ok(), &name)
                });
                // The whole row lights up under the pointer, also over its buttons.
                let hot = ui.rect_contains_pointer(rect) || response.has_focus();
                // Rows follow each other without room or edges; every other one is a shade
                // darker, and the one under the pointer takes the accent's tint.
                let back = if hot {
                    p.sheet.lerp_to_gamma(p.tint, 0.7)
                } else if odd {
                    p.sheet.lerp_to_gamma(p.line, 0.35)
                } else {
                    p.sheet
                };
                let painter = ui.painter().clone();
                painter.rect_filled(rect, 4, back);
                // A round sign: a globe for a website, a list for a list of addresses.
                let sign = egui::pos2(rect.left() + 32.0, rect.center().y);
                painter.circle_filled(sign, 17.0, p.tint);
                let list = c.info.as_ref().is_ok_and(|i| i.mode == "list");
                site_sign(&painter, sign, list, p.accent);
                // Two lines: the address, and the state with the numbers.
                let buttons = 330.0;
                let left = rect.left() + 64.0;
                let room = (rect.right() - buttons - left).max(80.0);
                let (title, state, color, details) = match &c.info {
                    Ok(i) => {
                        let color = match (i.state, on) {
                            (CrawlState::Finished, _) => p.good,
                            (_, true) => p.accent,
                            _ => p.notice,
                        };
                        let crawled = if i.state == CrawlState::Finished {
                            number(c.requested)
                        } else {
                            let done = percent(c.requested, c.requested + c.waiting);
                            format!("{} · {done}", number(c.requested))
                        };
                        let crawled = fill(tr("Addresses: {n}"), &[("n", &crawled)]);
                        let title = if i.mode == "list" {
                            format!("{} · {}", mode_name(&i.mode), i.start)
                        } else {
                            i.start.clone()
                        };
                        let details =
                            format!("  ·  {crawled}  ·  {}  ·  {}", changed(c), size(c.size));
                        (title, state_name(i, on).to_string(), color, details)
                    }
                    Err(why) => (
                        fill(tr("Can't be read: {reason}"), &[("reason", why)]),
                        String::new(),
                        p.bad,
                        format!("{}  ·  {}", changed(c), size(c.size)),
                    ),
                };
                let one_line = |text: String, font: egui::FontId, color| {
                    let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                    ui.fonts_mut(|f| f.layout_job(job))
                };
                let body = egui::TextStyle::Body.resolve(ui.style());
                let small = egui::TextStyle::Small.resolve(ui.style());
                let title = one_line(
                    title,
                    egui::FontId::new(body.size + 0.5, body.family.clone()),
                    p.text,
                );
                let mut job = egui::text::LayoutJob::default();
                let format = |color| egui::TextFormat::simple(small.clone(), color);
                if !state.is_empty() {
                    job.append("● ", 0.0, format(color));
                    job.append(&state, 0.0, format(p.muted));
                }
                job.append(&details, 0.0, format(p.muted));
                job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                let below = ui.fonts_mut(|f| f.layout_job(job));
                let top = rect.center().y - (title.size().y + 3.0 + below.size().y) / 2.0;
                let title_height = title.size().y;
                painter.galley(egui::pos2(left, top), title, p.text);
                painter.galley(egui::pos2(left, top + title_height + 3.0), below, p.muted);
                // The buttons at the right end.
                let area = egui::Rect::from_min_max(
                    egui::pos2(rect.right() - buttons, rect.top()),
                    egui::pos2(rect.right() - 12.0, rect.bottom()),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(area)
                        .layout(Layout::right_to_left(Align::Center)),
                    |ui| {
                        theme::large_buttons(ui);
                        ui.spacing_mut().item_spacing.x = 6.0;
                        // Quiet, since a click on the row opens it.
                        let quiet = |text| egui::Button::new(theme::muted(ui, text));
                        let (go_on, delete) = (quiet(tr("Continue")), quiet(tr("Delete")));
                        // From the right: Open, so that it stands in the same place on every
                        // row, then Continue and Delete.
                        if let Ok(i) = &c.info {
                            if ui.add(quiet(tr("Open"))).clicked() {
                                actions.push(Action::Open(c.path.clone()));
                            }
                            if i.state != CrawlState::Finished
                                && !on
                                && ui.add_enabled(!busy, go_on).clicked()
                            {
                                actions.push(Action::Continue(c.path.clone()));
                            }
                        }
                        if ui.add_enabled(!on, delete).clicked() {
                            ask = Some(vec![(c.path.clone(), name.clone())]);
                        }
                    },
                );
                // A click anywhere else on the row opens the crawl too.
                if c.info.is_ok() {
                    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if response.clicked() {
                        actions.push(Action::Open(c.path.clone()));
                    }
                }
            }
        });
    if ask.is_some() {
        app.crawls.confirm = ask;
    }
}

/// A globe for a crawl of a website, or a list for a crawl of a list of addresses.
fn site_sign(painter: &egui::Painter, c: egui::Pos2, list: bool, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.8, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    if list {
        for y in [-6.0, 0.0, 6.0] {
            painter.circle_filled(at(-7.0, y), 1.6, color);
            painter.line_segment([at(-3.0, y), at(8.0, y)], stroke);
        }
        return;
    }
    const R: f32 = 7.0;
    let stroke = egui::Stroke::new(1.5, color);
    painter.circle_stroke(c, R, stroke);
    painter.line_segment([at(-R, 0.0), at(R, 0.0)], stroke);
    let meridian: Vec<egui::Pos2> = (0..=16)
        .map(|i| {
            let a = std::f32::consts::PI * (i as f32 / 16.0 - 0.5);
            at(0.44 * R * a.cos(), R * a.sin())
        })
        .collect();
    painter.add(egui::Shape::line(meridian.clone(), stroke));
    let other: Vec<egui::Pos2> = meridian
        .iter()
        .map(|q| egui::pos2(2.0 * c.x - q.x, q.y))
        .collect();
    painter.add(egui::Shape::line(other, stroke));
}

/// A bin with a lid.
fn bin_sign(painter: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.0, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let line = |points: &[egui::Pos2]| {
        painter.add(egui::Shape::line(points.to_vec(), stroke));
    };
    line(&[at(-10.0, -6.5), at(10.0, -6.5)]);
    line(&[
        at(-3.5, -6.5),
        at(-3.5, -10.0),
        at(3.5, -10.0),
        at(3.5, -6.5),
    ]);
    line(&[at(-7.5, -6.5), at(-6.5, 10.0), at(6.5, 10.0), at(7.5, -6.5)]);
    for x in [-2.3, 2.3] {
        line(&[at(x, -2.0), at(x, 5.8)]);
    }
}

/// Asks before stored crawls are deleted.
pub fn confirm(app: &mut App) {
    let Some(chosen) = app.crawls.confirm.clone() else {
        return;
    };
    let ctx = app.ctx.clone();
    let paths: Vec<PathBuf> = chosen.iter().map(|(path, _)| path.clone()).collect();
    let known: Vec<&CrawlEntry> = (app.crawls.list.iter().flatten())
        .filter(|c| paths.contains(&c.path))
        .collect();
    let one = paths.len() == 1;
    let (name, details) = if one {
        let details = known.first().map(|c| {
            let addresses = fill(tr("Addresses: {n}"), &[("n", &number(c.requested))]);
            format!("{addresses}  ·  {}  ·  {}", changed(c), size(c.size))
        });
        (chosen[0].1.clone(), details)
    } else {
        let n = number(paths.len() as u64);
        let mut details = size(known.iter().map(|c| c.size).sum());
        if app.running.is_some() {
            details = format!("{details}  ·  {}", tr("The crawl that is running is kept."));
        }
        (fill(tr("Crawls: {n}"), &[("n", &n)]), Some(details))
    };
    let (title, text, keep) = if one {
        (
            tr("Delete this crawl?"),
            tr("Everything in the crawl is removed from this computer. This can't be undone."),
            tr("Keep it"),
        )
    } else {
        (
            tr("Delete all saved crawls?"),
            tr("Everything in them is removed from this computer. This can't be undone."),
            tr("Keep them"),
        )
    };
    let modal = theme::modal(&ctx, "delete-crawl").show(&ctx, |ui| {
        ui.set_width(440.0);
        let p = theme::palette(ui);
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            let (tile, _) = ui.allocate_exact_size(vec2(48.0, 48.0), egui::Sense::hover());
            let back = p.panel.lerp_to_gamma(p.bad, 0.2);
            ui.painter().rect_filled(tile, 12, back);
            bin_sign(ui.painter(), tile.center(), p.bad);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.label(theme::strong(title).size(18.0));
                ui.add(egui::Label::new(theme::muted(ui, text)).wrap());
            });
        });
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(p.sheet)
            .stroke(egui::Stroke::new(1.0, p.line))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(theme::strong(name)).truncate());
                if let Some(details) = details {
                    ui.label(theme::muted(ui, &details).small());
                }
            });
        ui.add_space(14.0);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 36.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                theme::large_buttons(ui);
                if theme::danger(ui, if one { tr("Delete") } else { tr("Delete all") }).clicked() {
                    app.actions.push(Action::Delete(paths.clone()));
                    app.crawls.confirm = None;
                }
                if ui.button(keep).clicked() {
                    app.crawls.confirm = None;
                }
            },
        );
    });
    if modal.should_close() {
        app.crawls.confirm = None;
    }
}
