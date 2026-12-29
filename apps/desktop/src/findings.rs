//! The right panel: what the checks found, explained; pictures of the site; and its sitemap.

use crate::app::{Action, App};
use crate::fold::{self, Toward};
use crate::i18n::{self, fill, number, tr};
use crate::settings::Section;
use crate::theme;
use crate::views::{self, View};
use crate::{sitemap, visual};
use eframe::egui::{self, Align, Layout, RichText, Ui, vec2};
use spidercraft_core::rules;
use spidercraft_store::{CheckRow, CrawlInfo, CrawlState, Filter, Side};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Findings,
    Pictures,
    Sitemap,
}

#[derive(Default)]
pub struct State {
    pub tab: Tab,
    /// Checks whose name contains this, also those that found nothing.
    pub search: String,
    /// The check explained at the bottom.
    pub check: Option<String>,
    /// A priority whose findings glow for a moment, to show where to look.
    pub point_at: Option<PointAt>,
}

pub struct PointAt {
    pub priority: String,
    /// When the glow started, in the window's time.
    pub since: f64,
    /// Whether the list has been scrolled to it.
    pub shown: bool,
}

/// How long the glow lasts, in seconds: two slow, soft pulses.
const GLOW: f64 = 1.8;

impl PointAt {
    pub fn new(priority: &str, now: f64) -> PointAt {
        PointAt {
            priority: priority.into(),
            since: now,
            shown: false,
        }
    }

    /// How strong the glow is now, from 0 to 1, or None when it is over.
    fn strength(&self, now: f64) -> Option<f32> {
        let t = now - self.since;
        if !(0.0..GLOW).contains(&t) {
            return None;
        }
        let wave = (std::f64::consts::PI * t / (GLOW / 2.0)).sin();
        Some((wave * wave) as f32)
    }
}

impl State {
    pub fn forget(&mut self) {
        self.check = None;
        self.search.clear();
    }
}

pub fn priority_name(priority: &str) -> &'static str {
    match priority {
        "high" => tr("High priority"),
        "medium" => tr("Medium priority"),
        _ => tr("Low priority"),
    }
}

pub fn kind_name(kind: &str) -> &'static str {
    match kind {
        "issue" => tr("Error"),
        "warning" => tr("Warning"),
        _ => tr("Opportunity"),
    }
}

/// The checks with the addresses they found on one side.
pub fn on_side(checks: &[CheckRow], side: Side) -> Vec<CheckRow> {
    let mut checks = checks.to_vec();
    for c in &mut checks {
        c.urls = c.urls_on(side);
    }
    checks
}

fn rank(c: &CheckRow) -> (u8, u8, std::cmp::Reverse<u64>) {
    let priority = match c.priority.as_str() {
        "high" => 0,
        "medium" => 1,
        _ => 2,
    };
    let kind = match c.kind.as_str() {
        "issue" => 0,
        "warning" => 1,
        _ => 2,
    };
    (priority, kind, std::cmp::Reverse(c.urls))
}

/// Checks with findings, most important first.
pub fn found(checks: &[CheckRow]) -> Vec<&CheckRow> {
    let mut out: Vec<_> = checks.iter().filter(|c| c.urls > 0).collect();
    out.sort_by_key(|c| rank(c));
    out
}

/// Why a check gives no answer for this crawl, if it doesn't.
pub fn not_run(id: &str, info: &CrawlInfo) -> Option<&'static str> {
    // Whether anything links to a page is only known when the whole site has been read.
    if id != "canonical.unlinked" {
        return None;
    }
    if info.mode == "list" {
        Some(tr(
            "Can't be checked in a crawl of a list, which doesn't see every link.",
        ))
    } else if info.state != CrawlState::Finished {
        Some(tr("Is checked when the crawl is finished."))
    } else if info.stop_reason.is_some() {
        Some(tr(
            "Can't be checked, because the crawl stopped at its limit.",
        ))
    } else {
        None
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let mut open = app.prefs.show_findings;
    let mut flip = false;
    let hidden = fold::strip(egui::Panel::right("findings-hidden"), ui, false);
    let shown = egui::Panel::right("findings")
        .resizable(true)
        .default_size(330.0)
        .size_range(240.0..=620.0);
    egui::Panel::show_switched(ui, &mut open, hidden, shown, |ui, expanded| {
        if !expanded {
            flip = fold::show_again(ui, Toward::Left, tr("Show the findings"));
            return;
        }
        ui.add_space(6.0);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            flip = fold::button(ui, Toward::Right, tr("Hide the findings")).clicked();
            let wrapped = Layout::left_to_right(Align::Min).with_main_wrap(true);
            ui.with_layout(wrapped, |ui| {
                for (tab, name) in [
                    (Tab::Findings, tr("Findings")),
                    (Tab::Pictures, tr("Visualization")),
                    (Tab::Sitemap, tr("Sitemap")),
                ] {
                    ui.selectable_value(&mut app.side.tab, tab, name);
                }
            });
        });
        ui.separator();
        match app.side.tab {
            Tab::Findings => list(app, ui),
            Tab::Pictures => visual::tab(app, ui),
            Tab::Sitemap => sitemap::tab(app, ui),
        }
    });
    app.prefs.show_findings = open != flip;
}

fn list(app: &mut App, ui: &mut Ui) {
    let live = app.is_live();
    if let Some(id) = app.side.check.clone() {
        egui::Panel::bottom("explanation")
            .resizable(true)
            .default_size(270.0)
            .size_range(120.0..=600.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| explain(app, ui, &id));
            });
    }
    let Some(open) = &app.open else { return };
    ui.add_space(2.0);
    ui.add(
        egui::TextEdit::singleline(&mut app.side.search)
            .id_salt("find-check")
            .hint_text(tr("Find a check"))
            .prefix(theme::search_sign())
            .desired_width(f32::INFINITY),
    )
    .on_hover_text(tr("Also finds the checks that found nothing"))
    .accessible_name(tr("Find a check"));
    if live {
        let text = theme::muted(
            ui,
            tr("The checks run now and then during the crawl, and one last time at the end."),
        );
        ui.label(text.small());
    } else if app.checking {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(theme::muted(ui, tr("Running the checks…")));
        });
    }
    let snapshot = &open.snapshot;
    let checks = on_side(&snapshot.checks, app.prefs.side());
    let wanted = app.side.search.trim().to_lowercase();
    let searching = !wanted.is_empty();
    let mut rows: Vec<&CheckRow> = if searching {
        checks
            .iter()
            .filter(|c| {
                views::check_name(&c.check_id)
                    .to_lowercase()
                    .contains(&wanted)
            })
            .collect()
    } else {
        found(&checks)
    };
    rows.sort_by_key(|c| rank(c));
    if rows.is_empty() {
        let text = if snapshot.audit.is_none() && live {
            tr("The first results come after a few seconds.")
        } else if snapshot.audit.is_none() {
            if !app.checking && ui.button(tr("Run the checks")).clicked() {
                app.actions.push(Action::RunChecks);
            }
            tr("The checks have not been run on this crawl.")
        } else if searching {
            tr("No check with that name")
        } else {
            tr("The checks found nothing to fix.")
        };
        theme::empty(ui, text, "");
        return;
    }
    let p = theme::palette(ui);
    let info = &snapshot.info;
    let show = &app.side.check;
    let actions = &mut app.actions;
    let mut selected = None;
    let now = ui.input(|i| i.time);
    let glow = app.side.point_at.as_mut().and_then(|g| {
        let strength = g.strength(now);
        strength.map(|s| (g, s))
    });
    if glow.is_some() {
        ui.ctx().request_repaint();
    }
    let mut ended = false;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let mut last = "";
            // Behind the findings of the priority that glows: where it is painted, and where
            // the section starts and ends.
            let mut glowing: Option<(egui::layers::ShapeIdx, f32, egui::Color32)> = None;
            let mut section = egui::Rect::NOTHING;
            for c in rows {
                if last != c.priority {
                    last = &c.priority;
                    if let Some((at, s, color)) = glowing.take() {
                        ended = true;
                        paint_glow(ui, at, section, color, s);
                    }
                    ui.add_space(8.0);
                    if let Some((g, s)) = &glow
                        && g.priority == c.priority
                    {
                        glowing = Some((
                            ui.painter().add(egui::Shape::Noop),
                            *s,
                            theme::priority_color(&p, &c.priority),
                        ));
                        section = egui::Rect::from_min_size(ui.cursor().min, egui::Vec2::ZERO);
                    }
                    ui.horizontal(|ui| {
                        theme::dot(ui, theme::priority_color(&p, last));
                        ui.label(theme::strong(priority_name(last)).size(16.0));
                    });
                }
                let count = if !c.enabled {
                    tr("off").to_string()
                } else if not_run(&c.check_id, info).is_some() {
                    "–".into()
                } else {
                    number(c.urls)
                };
                let muted = c.urls == 0;
                let color = if muted { p.muted } else { p.text };
                let text = views::check_name(&c.check_id);
                let name = RichText::new(text).color(color);
                let on = show.as_deref() == Some(c.check_id.as_str());
                let button = egui::Button::selectable(on, name)
                    .right_text(RichText::new(&count).color(color))
                    .truncate()
                    .min_size(vec2(ui.available_width(), 24.0));
                let response = ui.add(button);
                if glowing.is_some() {
                    section = section.union(response.rect);
                }
                if theme::whole_on_hover(ui, response, text, &count).clicked() {
                    if c.urls > 0 {
                        actions.push(Action::Show(
                            View::of_check(&c.check_id),
                            Filter::Check(c.check_id.clone()),
                        ));
                    }
                    selected = Some(c.check_id.clone());
                }
            }
            if let Some((at, s, color)) = glowing.take() {
                ended = true;
                paint_glow(ui, at, section, color, s);
            }
            // Bring the section into sight once, at the start.
            if let Some((g, _)) = glow
                && !g.shown
                && ended
            {
                g.shown = true;
                ui.scroll_to_rect(section, Some(egui::Align::TOP));
            }
            ui.add_space(8.0);
        });
    if selected.is_some() {
        app.side.check = selected;
    }
    let over = app
        .side
        .point_at
        .as_ref()
        .is_some_and(|g| g.strength(now).is_none() && now > g.since);
    if over {
        app.side.point_at = None;
    }
}

/// A soft tint behind a section of findings, with a thin line of the same colour on its left.
fn paint_glow(
    ui: &Ui,
    at: egui::layers::ShapeIdx,
    section: egui::Rect,
    color: egui::Color32,
    strength: f32,
) {
    let area = section.expand2(vec2(4.0, 3.0));
    let fill = egui::Shape::rect_filled(area, 6, color.gamma_multiply(0.16 * strength));
    let edge = egui::Rect::from_min_max(area.min, egui::pos2(area.left() + 3.0, area.bottom()));
    let line = egui::Shape::rect_filled(edge, 2, color.gamma_multiply(0.8 * strength));
    ui.painter().set(at, egui::Shape::Vec(vec![fill, line]));
}

/// Put before a WCAG level's key, so that a level can be explained where a check is.
pub const LEVEL: &str = "level:";

/// A WCAG level: what it means, and its checks with how many addresses each found.
fn explain_level(app: &mut App, ui: &mut Ui, key: &str) {
    let Some(level) = rules::Wcag::ALL.into_iter().find(|w| w.key() == key) else {
        return;
    };
    let Some(open) = &app.open else { return };
    ui.add_space(6.0);
    let mut close = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            close = ui
                .small_button("×")
                .on_hover_text(tr("Close the explanation"))
                .accessible_name(tr("Close the explanation"))
                .clicked();
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                let accent = theme::palette(ui).accent;
                ui.label(
                    theme::strong(views::level_name(key))
                        .size(16.5)
                        .color(accent),
                );
            });
        });
    });
    let version = match key {
        "wcag20a" | "wcag20aa" | "wcag20aaa" => tr(
            "WCAG 2.0, from 2008, is the base of the Web Content Accessibility Guidelines; the later versions add to it.",
        ),
        "wcag21a" | "wcag21aa" => tr(
            "WCAG 2.1, from 2018, added rules for phones, for people who see poorly and for people with cognitive disabilities.",
        ),
        "wcag22aa" => tr(
            "WCAG 2.2, from 2023, added rules about, for example, focus that must not be hidden and targets large enough to hit.",
        ),
        _ => tr(
            "Not a rule in WCAG, but widely agreed good practice that makes pages easier to use with assistive technology.",
        ),
    };
    let degree = if key.ends_with("aaa") {
        Some(tr(
            "Level AAA is the highest. It is hard to reach for a whole website and seldom required, but good to meet where you can.",
        ))
    } else if key.ends_with("aa") {
        Some(tr(
            "Level AA is the one most laws ask for, among them the EU's rules for public websites and for online shops. It adds to level A, for example enough contrast and clear headings and labels.",
        ))
    } else if key.ends_with('a') && key != "practice" {
        Some(tr(
            "Level A is the least: what has to work for anyone to be able to use a page at all, such as text for images and pages that work with the keyboard.",
        ))
    } else {
        None
    };
    let size = egui::TextStyle::Body.resolve(ui.style()).size + 1.5;
    let accent = theme::palette(ui).accent;
    ui.add_space(6.0);
    ui.label(theme::strong(tr("What it is")).size(size).color(accent));
    ui.label(version);
    if let Some(degree) = degree {
        ui.add_space(4.0);
        ui.label(degree);
    }
    ui.add_space(6.0);
    ui.label(
        theme::strong(tr("What SpiderCraft checks"))
            .size(size)
            .color(accent),
    );
    ui.label(tr(
        "What can be read from the HTML of each page. A person still has to try the rest, for example with a screen reader and with only the keyboard.",
    ));
    ui.add_space(6.0);
    ui.label(
        theme::strong(tr("Checks at this level"))
            .size(size)
            .color(accent),
    );
    let mut chosen = None;
    for id in level.checks() {
        let found = open
            .snapshot
            .checks
            .iter()
            .find(|c| c.check_id == id)
            .map_or(0, |c| c.urls_on(app.prefs.side()));
        ui.horizontal(|ui| {
            if ui.link(views::check_name(id)).clicked() {
                chosen = Some(id);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::muted(ui, number(found)));
            });
        });
    }
    if close {
        app.side.check = None;
    }
    if let Some(id) = chosen {
        app.actions.push(Action::Show(
            View::of_check(id),
            Filter::Check(id.to_string()),
        ));
    }
}

/// Explained where a check is: the health score of the summary.
pub const HEALTH: &str = "summary:health";

fn explain(app: &mut App, ui: &mut Ui, id: &str) {
    if id == HEALTH {
        crate::insights::explain_health(app, ui);
        return;
    }
    if let Some(key) = id.strip_prefix(LEVEL) {
        explain_level(app, ui, key);
        return;
    }
    let Some(text) = rules::text(id, i18n::current()) else {
        return;
    };
    let Some(open) = &app.open else { return };
    let row = open.snapshot.checks.iter().find(|c| c.check_id == id);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if ui
                .small_button("×")
                .on_hover_text(tr("Close the explanation"))
                .accessible_name(tr("Close the explanation"))
                .clicked()
            {
                app.side.check = None;
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                // In the accent colour, so that it reads as a part of its own.
                let accent = theme::palette(ui).accent;
                ui.label(theme::strong(&text.name).size(16.5).color(accent));
            });
        });
    });
    if let Some(c) = row {
        let p = theme::palette(ui);
        ui.horizontal_wrapped(|ui| {
            theme::dot(ui, theme::priority_color(&p, &c.priority));
            let mut line = format!("{} · {}", kind_name(&c.kind), priority_name(&c.priority));
            let urls = c.urls_on(app.prefs.side());
            if urls > 0 {
                line += " · ";
                line += &fill(tr("Addresses: {n}"), &[("n", &number(urls))]);
            }
            let line = theme::muted(ui, line);
            ui.label(line);
        });
        let why = if !c.enabled {
            Some(tr("This check is turned off in the settings."))
        } else {
            not_run(id, &open.snapshot.info)
        };
        if let Some(why) = why {
            ui.label(RichText::new(why).color(p.notice));
        }
    }
    // Accessibility checks say which WCAG level they belong to, and which success criterion.
    if let Some((level, criterion)) = rules::wcag(id) {
        let level = views::level_name(level.key());
        let line = if criterion.is_empty() {
            level.to_string()
        } else {
            fill(
                tr("{level}, success criterion {criterion}"),
                &[("level", level), ("criterion", criterion)],
            )
        };
        ui.label(theme::muted(ui, line));
    }
    for (title, body) in [
        (tr("What it is"), &text.what),
        (tr("Why it matters"), &text.why),
        (tr("How to fix it"), &text.fix),
    ] {
        ui.add_space(6.0);
        let size = egui::TextStyle::Body.resolve(ui.style()).size + 1.5;
        let accent = theme::palette(ui).accent;
        ui.label(theme::strong(title).size(size).color(accent));
        ui.label(body);
    }
    ui.add_space(6.0);
    if ui.link(tr("Settings for the checks")).clicked() {
        app.actions.push(Action::OpenSettings(Section::Checks));
    }
}
