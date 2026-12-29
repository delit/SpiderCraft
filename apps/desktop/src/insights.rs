//! The parts of the summary that say how the website is doing: a health score, what changed
//! since the crawl before, response times, titles and descriptions, the broken addresses that
//! most pages link to, and facts about the crawl itself.

use crate::app::{Action, App, Event};
use crate::charts;
use crate::dashboard::{robots_name, scope_name, state_name};
use crate::findings;
use crate::i18n::{decimal, duration, fill, local_time, number, tr};
use crate::theme;
use crate::views::{self, View};
use eframe::egui::{self, Align2, Color32, FontId, Response, RichText, Sense, Ui, pos2, vec2};
use spidercraft_core::CrawlConfig;
use spidercraft_store::{CheckRow, Content, CrawlInfo, Filter, Overview, Ranked, Side, Store};
use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::Arc;

/// Addresses listed in each short list.
pub const SHOWN: usize = 5;

/// The numbers on the cards, and the health score, for one crawl.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Figures {
    pub crawled: u64,
    pub pages: u64,
    pub indexable: u64,
    pub errors: u64,
    pub external: u64,
    pub high: u64,
    /// `None` until the checks have run.
    pub health: Option<u8>,
}

impl Figures {
    /// From an overview and checks that already count only what the summary shows.
    pub fn of(o: &Overview, checks: &[CheckRow], health: Option<&Health>, side: Side) -> Figures {
        use spidercraft_store::Class;
        let pages = o.count(|t| t.content == Content::Page);
        Figures {
            crawled: o.count(|_| true),
            pages,
            indexable: o.indexable,
            errors: o.count(|t| {
                // Without a choice, the website's own.
                t.internal == (side != Side::External)
                    && matches!(
                        t.class,
                        Class::ClientError | Class::ServerError | Class::NoResponse
                    )
            }),
            external: o.count(|t| !t.internal),
            high: checks
                .iter()
                .filter(|c| c.priority == "high" && c.urls > 0)
                .count() as u64,
            health: health.map(|h| h.score),
        }
    }
}

/// How much one kind of finding takes off the score of an address where it is found: a share
/// of what is left. Faults count more than warnings; ideas for improvement count nothing.
pub fn weight(kind: &str, priority: &str) -> f64 {
    match (kind, priority) {
        ("issue", "high") => 0.40,
        ("issue", "medium") => 0.15,
        ("issue", _) => 0.04,
        ("warning", "high") => 0.25,
        ("warning", "medium") => 0.08,
        ("warning", _) => 0.01,
        _ => 0.0,
    }
}

/// The health of a website, counted address by address.
#[derive(Debug, Clone, PartialEq)]
pub struct Health {
    /// From 0 to 100.
    pub score: u8,
    /// The website's own addresses that were counted, and how many of them had nothing to fix.
    pub addresses: u64,
    pub clean: u64,
    /// What each kind of finding costs, in points: the score would be that much higher
    /// without it. The most costly first.
    pub costs: Vec<(String, f64)>,
}

impl Health {
    /// Every address starts at 100 and loses a share of what is left for each kind of finding
    /// there; the website's score is the average of its addresses. A fault on every page thus
    /// costs much more than the same fault on one page, and many small things on a page never
    /// cost more than the page has.
    pub fn count(addresses: u64, marks: &[(i64, String)], checks: &[CheckRow]) -> Health {
        let weights: std::collections::HashMap<&str, f64> = checks
            .iter()
            .filter(|c| c.enabled)
            .map(|c| (c.check_id.as_str(), weight(&c.kind, &c.priority)))
            .collect();
        let w = |id: &str| weights.get(id).copied().unwrap_or(0.0);
        let n = addresses.max(1) as f64;
        let mut lost = 0.0;
        let mut hurt = 0u64;
        let mut costs: std::collections::HashMap<&str, f64> = Default::default();
        for page in marks.chunk_by(|a, b| a.0 == b.0) {
            let kept: f64 = page.iter().map(|(_, id)| 1.0 - w(id)).product();
            if kept < 1.0 {
                hurt += 1;
            }
            lost += 1.0 - kept;
            for (_, id) in page {
                let w = w(id);
                if w > 0.0 {
                    // Without it, the address would keep its share back.
                    *costs.entry(id).or_default() += kept * w / (1.0 - w) * 100.0 / n;
                }
            }
        }
        let mut costs: Vec<(String, f64)> = costs
            .into_iter()
            .map(|(id, points)| (id.to_string(), points))
            .collect();
        costs.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let addresses = addresses.max(hurt);
        Health {
            score: (100.0 * (1.0 - lost / n)).clamp(0.0, 100.0).round() as u8,
            addresses,
            clean: addresses - hurt,
            costs,
        }
    }
}

/// What a health score means, and its colour.
pub fn grade(ui: &Ui, score: u8) -> (&'static str, Color32) {
    let p = theme::palette(ui);
    match score {
        90.. => (tr("Excellent"), p.good),
        70.. => (tr("Good"), p.good),
        50.. => (tr("Needs work"), p.notice),
        _ => (tr("Poor"), p.bad),
    }
}

// ---------------------------------------------------------------------------------------------
// The crawl before

/// The crawl of the same website before the open one, to compare the figures with.
pub struct Before {
    /// The crawl it is compared with.
    pub now: PathBuf,
    pub started_at: String,
    pub overview: Overview,
    pub checks: Vec<CheckRow>,
    pub health: Option<Health>,
}

#[derive(Default)]
pub struct Trend {
    /// The crawl and the time its checks ran when the comparison was asked for.
    asked: Option<(PathBuf, String)>,
    pub before: Option<Box<Before>>,
}

/// Look for the crawl before the open one when what is open, or its checks, have changed.
pub fn want(app: &mut App) {
    let Some(open) = &app.open else { return };
    if app.is_live() {
        return;
    }
    let ran = open
        .snapshot
        .audit
        .as_ref()
        .map_or(String::new(), |a| a.ran_at.clone());
    let key = (open.path.clone(), ran);
    if app.trend.asked.as_ref() == Some(&key) {
        return;
    }
    app.trend.asked = Some(key);
    let (path, info) = (open.path.clone(), open.snapshot.info.clone());
    let dir = app.paths.crawls.clone();
    app.jobs.run(move || {
        let before = crate::changes::earlier_crawls(&dir, &info, &path)
            .into_iter()
            .find(|e| e.finished)
            .and_then(|e| {
                let store = Store::open(&e.path).ok()?;
                Some(Box::new(Before {
                    now: path.clone(),
                    started_at: e.started_at,
                    overview: store.overview().ok()?,
                    health: health_of(&store).ok()?,
                    checks: store.check_summary().ok()?,
                }))
            });
        Event::Trend(path, before)
    });
}

/// The health of a crawl, when its checks have run.
pub fn health_of(store: &Store) -> anyhow::Result<Option<Health>> {
    if store.audit_info()?.is_none() {
        return Ok(None);
    }
    let checks = store.check_summary()?;
    let (addresses, marks) = store.health_marks()?;
    Ok(Some(Health::count(addresses, &marks, &checks)))
}

pub fn take(app: &mut App, path: PathBuf, before: Option<Box<Before>>) {
    if app.open.as_ref().is_some_and(|o| o.path == path) {
        app.trend.before = before;
    }
}

/// The crawl before the open one, when there is one.
pub fn before(app: &App) -> Option<&Before> {
    let b = app.trend.before.as_deref()?;
    (app.open.as_ref()?.path == b.now && !app.is_live()).then_some(b)
}

/// The date of a crawl, short.
pub fn day(started_at: &str) -> String {
    local_time(started_at)
        .split(' ')
        .next()
        .unwrap_or_default()
        .to_string()
}

/// A change in a number since the crawl before: up or down, and whether that is good.
#[derive(Debug, Clone, Copy)]
pub struct Delta {
    pub change: i64,
    /// `Some(true)` when more is better, `Some(false)` when fewer is, `None` when neither.
    pub more_is_better: Option<bool>,
}

impl Delta {
    pub fn new(now: u64, before: u64, more_is_better: Option<bool>) -> Delta {
        Delta {
            change: now as i64 - before as i64,
            more_is_better,
        }
    }

    pub fn text(self) -> String {
        match self.change {
            0 => "±0".into(),
            c if c > 0 => format!("↑ {}", number(c as u64)),
            c => format!("↓ {}", number(c.unsigned_abs())),
        }
    }

    /// A quiet colour, that hints at good or bad without drawing the eye from the numbers.
    pub fn soft_color(self, ui: &Ui) -> Color32 {
        let muted = theme::palette(ui).muted;
        muted.lerp_to_gamma(self.color(ui), 0.45)
    }

    pub fn color(self, ui: &Ui) -> Color32 {
        let p = theme::palette(ui);
        match (self.change.signum(), self.more_is_better) {
            (0, _) | (_, None) => p.muted,
            (1, Some(true)) | (-1, Some(false)) => p.good,
            _ => p.bad,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The blocks. Each one draws only its content: the summary puts it in a panel with its name.

/// Text on one line, cut short with "…" where `width` ends.
fn fitted(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(12.0));
    ui.painter().layout_job(job)
}

/// A row of the whole width: a coloured dot, a text that is cut short, and a figure on the
/// right that is never covered. Returns the row, which can be clicked.
pub fn row(ui: &mut Ui, dot: Color32, text: &str, figure: &str, figure_color: Color32) -> Response {
    let p = theme::palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    let label = format!("{text}, {figure}");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 5, p.tint);
    }
    let font = egui::TextStyle::Body.resolve(ui.style());
    let painter = ui.painter_at(rect);
    painter.circle_filled(pos2(rect.left() + 10.0, rect.center().y), 3.5, dot);
    let figure = painter.layout_no_wrap(figure.to_string(), font.clone(), figure_color);
    let room = rect.width() - 22.0 - figure.size().x - 18.0;
    let name = fitted(ui, text, font, p.text, room);
    let middle = |h: f32| rect.center().y - h / 2.0;
    painter.galley(
        pos2(
            rect.right() - 6.0 - figure.size().x,
            middle(figure.size().y),
        ),
        figure,
        figure_color,
    );
    painter.galley(
        pos2(rect.left() + 22.0, middle(name.size().y)),
        name,
        p.text,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What can be done with an address by a right click: see it here, open it in the web browser
/// or copy it.
pub fn address_menu(response: &Response, url: &str, actions: &mut Vec<Action>) {
    use crate::bar::{MenuSign, menu_entry};
    response.context_menu(|ui| {
        if ui
            .add(menu_entry(MenuSign::Show, tr("Show the details")))
            .clicked()
        {
            actions.push(Action::GoTo(url.to_string()));
        }
        if ui
            .add(menu_entry(MenuSign::Browser, tr("Open in the web browser")))
            .clicked()
        {
            actions.push(Action::Browse(url.to_string()));
        }
        ui.separator();
        if ui
            .add(menu_entry(MenuSign::Copy, tr("Copy address")))
            .clicked()
        {
            ui.copy_text(url.to_string());
        }
    });
}

/// What can be done with a kind of finding by a right click: list its addresses, or read what
/// it means.
pub fn check_menu(response: &Response, id: &str, app: &mut App) {
    use crate::bar::{MenuSign, menu_entry};
    response.context_menu(|ui| {
        if ui
            .add(menu_entry(
                MenuSign::Show,
                tr("Show every address with this finding"),
            ))
            .clicked()
        {
            app.actions.push(Action::Show(
                View::of_check(id),
                Filter::Check(id.to_string()),
            ));
        }
        if ui.button(tr("What this finding means")).clicked() {
            app.prefs.show_findings = true;
            app.side.tab = findings::Tab::Findings;
            app.side.check = Some(id.to_string());
        }
    });
}

/// The health score as a gauge, with what it means and how it has changed. A click on it
/// explains the score in the panel on the right.
pub fn health_block(app: &mut App, ui: &mut Ui, now: &Figures, before: Option<(Figures, String)>) {
    let p = theme::palette(ui);
    let Some(score) = now.health else {
        let text = if app.is_live() {
            tr("The score shows up when the crawl is finished and the checks have run.")
        } else {
            tr("The score shows up when the checks have run.")
        };
        ui.label(theme::muted(ui, text));
        return;
    };
    let (name, color) = grade(ui, score);
    let mut open = false;
    ui.horizontal(|ui| {
        let size = 104.0;
        let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
        let label = format!("{}: {score} / 100, {name}", tr("Site health"));
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        let painter = ui.painter();
        let (outer, inner) = (size / 2.0 - 2.0, size / 2.0 - 13.0);
        charts::arc(
            painter,
            rect.center(),
            inner,
            outer,
            0.0,
            TAU,
            p.line.gamma_multiply(0.6),
        );
        if score > 0 {
            charts::arc(
                painter,
                rect.center(),
                inner,
                outer,
                0.0,
                TAU * score as f32 / 100.0,
                color,
            );
        }
        painter.text(
            rect.center() - vec2(0.0, 4.0),
            Align2::CENTER_CENTER,
            score.to_string(),
            FontId::proportional(28.0),
            p.title,
        );
        painter.text(
            rect.center() + vec2(0.0, 17.0),
            Align2::CENTER_CENTER,
            "/ 100",
            FontId::proportional(11.0),
            p.muted,
        );
        let response = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tr("Click to see how the score is counted."));
        open |= response.clicked();
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.add_space(8.0);
            ui.label(theme::strong(name).size(20.0).color(color));
            // The two lines belong together.
            ui.spacing_mut().item_spacing.y = 1.0;
            if let Some(h) = app.open.as_ref().and_then(|o| o.snapshot.health.as_ref()) {
                let clean = fill(
                    tr("{clean} of {n} addresses have nothing to fix."),
                    &[("clean", &number(h.clean)), ("n", &number(h.addresses))],
                );
                ui.label(theme::muted(ui, clean));
            }
            if let Some((was, date)) = &before
                && let Some(old) = was.health
            {
                let d = Delta::new(score as u64, old as u64, Some(true));
                let text = fill(
                    tr("{change} since the crawl on {date} ({old})"),
                    &[
                        ("change", &d.text()),
                        ("date", date),
                        ("old", &old.to_string()),
                    ],
                );
                ui.label(RichText::new(text).color(d.soft_color(ui)));
            }
            // A quiet way to the explanation, that does not compete with the score.
            ui.add_space(6.0);
            let how = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let (rect, sign) = ui.allocate_exact_size(vec2(15.0, 15.0), Sense::click());
                    let size = egui::TextStyle::Small.resolve(ui.style()).size;
                    let quiet = p.muted.gamma_multiply(0.75);
                    let text = RichText::new(tr("How the score is counted"))
                        .size(size)
                        .color(quiet);
                    let text = ui.add(egui::Label::new(text).sense(Sense::click()));
                    let hot = sign.hovered() || text.hovered();
                    let color = if hot { p.accent } else { quiet };
                    let ring = egui::Stroke::new(1.2, color);
                    ui.painter().circle_stroke(rect.center(), 6.5, ring);
                    let font = FontId::proportional(10.0);
                    ui.painter()
                        .text(rect.center(), Align2::CENTER_CENTER, "?", font, color);
                    sign | text
                })
                .inner
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            open |= how.clicked();
        });
    });
    if open {
        app.prefs.show_findings = true;
        app.side.tab = findings::Tab::Findings;
        app.side.check = Some(findings::HEALTH.to_string());
    }
}

/// The health score explained in the panel on the right: what it is, how it is counted, what
/// the grades mean, what costs the most here and how to raise it.
pub fn explain_health(app: &mut App, ui: &mut Ui) {
    let Some(open) = &app.open else { return };
    let p = theme::palette(ui);
    let health = open.snapshot.health.clone();
    let size = egui::TextStyle::Body.resolve(ui.style()).size + 1.5;
    let title = |ui: &mut Ui, text: &str| {
        ui.add_space(10.0);
        ui.label(theme::strong(text).size(size).color(p.accent));
        ui.add_space(2.0);
    };
    let point = |ui: &mut Ui, color: Color32, text: &str| {
        ui.horizontal(|ui| {
            theme::dot(ui, color);
            ui.add(egui::Label::new(text).wrap());
        });
    };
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
                ui.label(theme::strong(tr("Site health")).size(16.5).color(p.accent));
            });
        });
    });
    if let Some(h) = &health {
        let (name, color) = grade(ui, h.score);
        ui.horizontal(|ui| {
            theme::dot(ui, color);
            ui.label(theme::strong(format!("{} / 100 · {name}", h.score)).color(color));
        });
        ui.label(theme::muted(
            ui,
            fill(
                tr("{clean} of the website's {n} own addresses have nothing to fix."),
                &[("clean", &number(h.clean)), ("n", &number(h.addresses))],
            ),
        ));
    }

    title(ui, tr("What it is"));
    ui.label(tr(
        "One number from 0 to 100 for how well the website's own addresses are doing. 100 means that the checks found no errors or warnings on any of them. The score sums up; the findings in the panel above say exactly what to fix.",
    ));

    title(ui, tr("How it is counted"));
    ui.label(tr("1. Every address of the website starts at 100."));
    ui.label(tr(
        "2. Each kind of problem found at an address takes a share of what the address has left:",
    ));
    ui.add_space(2.0);
    let share = |n: f64| format!("{} %", decimal(n * 100.0, 0));
    for (kind, priority) in [
        ("issue", "high"),
        ("issue", "medium"),
        ("issue", "low"),
        ("warning", "high"),
        ("warning", "medium"),
        ("warning", "low"),
    ] {
        let text = fill(
            tr("{kind}, {priority}: {share}"),
            &[
                ("kind", findings::kind_name(kind)),
                (
                    "priority",
                    &findings::priority_name(priority).to_lowercase(),
                ),
                ("share", &share(weight(kind, priority))),
            ],
        );
        point(ui, theme::priority_color(&p, priority), &text);
    }
    point(
        ui,
        p.muted,
        tr("Opportunities: nothing. They are ideas, not faults."),
    );
    ui.add_space(2.0);
    ui.label(tr(
        "3. The website's score is the average of all its addresses.",
    ));
    ui.add_space(6.0);
    ui.label(theme::muted(
        ui,
        tr(
            "Example: a page with one error of high priority and two warnings of low priority keeps 100 × 0.60 × 0.99 × 0.99 ≈ 59. A page without problems keeps 100.",
        ),
    ));
    ui.add_space(6.0);
    ui.label(tr(
        "So a problem on every page weighs much more than the same problem on a single page, and small things, such as a missing security header, barely move the score. An address can never lose more than it has.",
    ));

    title(ui, tr("What the grades mean"));
    point(
        ui,
        p.good,
        tr("90–100, Excellent: only small things are left, if anything."),
    );
    point(
        ui,
        p.good,
        tr("70–89, Good: the website works well. Fix the rest when there is time."),
    );
    point(
        ui,
        p.notice,
        tr("50–69, Needs work: start with the errors of high priority."),
    );
    point(
        ui,
        p.bad,
        tr(
            "0–49, Poor: errors on many addresses that are likely to hurt how visitors and search engines see the website.",
        ),
    );

    let mut go = None;
    if let Some(h) = &health
        && !h.costs.is_empty()
    {
        title(ui, tr("What costs the most here"));
        ui.label(theme::muted(
            ui,
            tr("How many points the score would rise if this kind of finding were fixed everywhere:"),
        ));
        ui.add_space(2.0);
        let checks = &open.snapshot.checks;
        let normal = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 1.0);
        for (id, points) in h.costs.iter().take(SHOWN) {
            let name = views::check_name(id);
            let figure = format!("+{}", decimal(*points, 1));
            let c = checks.iter().find(|c| &c.check_id == id);
            let color = c.map_or(p.muted, |c| theme::priority_color(&p, &c.priority));
            let urls = c.map_or(0, |c| c.internal_urls);
            if row(ui, color, name, &figure, p.good)
                .on_hover_text(fill(
                    tr("{name}: {n} addresses"),
                    &[("name", name), ("n", &number(urls))],
                ))
                .clicked()
            {
                go = Some(id.clone());
            }
        }
        ui.spacing_mut().item_spacing.y = normal;
    }

    title(ui, tr("How to raise it"));
    ui.label(tr(
        "Fix what costs the most first: often one fault in a template that is on every page. Then crawl the website again. The summary shows how much the score has changed since the crawl before.",
    ));

    title(ui, tr("Good to know"));
    ui.label(tr(
        "Only the website's own addresses count; addresses on other websites are left out. Checks that are turned off in the settings don't count either.",
    ));
    ui.add_space(4.0);
    ui.label(tr(
        "Other tools count in other ways: some count only the share of addresses with errors, others weigh errors and warnings differently. Scores from different tools can therefore not be compared. Use the score to follow your own website from one crawl to the next.",
    ));
    ui.add_space(6.0);
    if close {
        app.side.check = None;
    }
    if let Some(id) = go {
        app.actions
            .push(Action::Show(View::of_check(&id), Filter::Check(id.clone())));
        app.side.check = Some(id);
    }
}

/// An address without its scheme, which says nothing in a short list.
fn short(url: &str) -> &str {
    url.strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url)
}

/// The broken addresses that most pages link to: fixing one of them fixes many links at once.
pub fn broken_block(app: &mut App, ui: &mut Ui, broken: &[Ranked]) {
    if broken.is_empty() {
        let text = if app.is_live() {
            tr("Broken addresses that pages link to show up here while the crawl goes on.")
        } else {
            tr("No page links to a broken address.")
        };
        ui.label(theme::muted(ui, text));
        return;
    }
    let p = theme::palette(ui);
    let normal = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 1.0);
    for r in broken {
        let answer = match r.status {
            Some(s) => s.to_string(),
            None => views::class_name(r.class).to_string(),
        };
        let figure = pages(r.n);
        let hover = fill(
            tr("{url}\nAnswer: {answer}. Linked from {pages}."),
            &[("url", &r.url), ("answer", &answer), ("pages", &figure)],
        );
        let color = theme::class_color(&p, r.class);
        let response = row(ui, color, short(&r.url), &figure, p.muted).on_hover_text(hover);
        address_menu(&response, &r.url, &mut app.actions);
        if response.clicked() {
            app.actions.push(Action::GoTo(r.url.clone()));
        }
    }
    ui.spacing_mut().item_spacing.y = normal;
}

/// A number of pages, in one word or the other.
fn pages(n: u64) -> String {
    if n == 1 {
        tr("1 page").to_string()
    } else {
        fill(tr("{n} pages"), &[("n", &number(n))])
    }
}

/// A time in milliseconds, or in seconds when it is long.
fn ms(n: u64) -> String {
    if n >= 1_000 {
        format!("{} s", decimal(n as f64 / 1_000.0, 1))
    } else {
        format!("{} ms", number(n))
    }
}

/// A small figure with its name under it, in a box of its own.
fn stat(ui: &mut Ui, width: f32, figure: &str, name: &str, color: Color32) {
    let p = theme::palette(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 64.0), Sense::hover());
    ui.painter().rect(
        rect,
        8,
        p.panel,
        egui::Stroke::new(1.0, p.line),
        egui::StrokeKind::Inside,
    );
    let room = rect.width() - 24.0;
    let big = fitted(ui, figure, FontId::proportional(22.0), color, room);
    let small = fitted(ui, name, FontId::proportional(12.5), p.muted, room);
    ui.painter()
        .galley(rect.left_top() + vec2(12.0, 9.0), big, color);
    ui.painter()
        .galley(rect.left_top() + vec2(12.0, 40.0), small, p.muted);
}

/// How fast the pages answered: on average, and the slowest of them.
pub fn speed_block(app: &mut App, ui: &mut Ui, o: &Overview, slowest: &[Ranked]) {
    let p = theme::palette(ui);
    let pages: Vec<_> = o
        .tallies
        .iter()
        .filter(|t| t.content == Content::Page)
        .collect();
    let n: u64 = pages.iter().map(|t| t.urls).sum();
    if n == 0 {
        ui.label(theme::muted(
            ui,
            tr("Response times show up when pages have been read."),
        ));
        return;
    }
    let average = pages.iter().map(|t| t.total_ms).sum::<u64>() / n;
    let top = slowest.first().map_or(0, |r| r.n);
    let slow = |ms: u64| match ms {
        0..1_000 => p.text,
        1_000..3_000 => p.notice,
        _ => p.bad,
    };
    let gap = 10.0;
    let width = ((ui.available_width() - gap) / 2.0).floor();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        stat(
            ui,
            width,
            &ms(average),
            tr("Average for a page"),
            slow(average),
        );
        stat(ui, width, &ms(top), tr("The slowest page"), slow(top));
    });
    if slowest.is_empty() {
        return;
    }
    ui.add_space(10.0);
    ui.label(theme::muted(ui, tr("Slowest pages")));
    let normal = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 1.0);
    for r in slowest {
        let hover = fill(
            tr("{url}\nAnswered in {time}."),
            &[("url", &r.url), ("time", &ms(r.n))],
        );
        let response = row(ui, slow(r.n), short(&r.url), &ms(r.n), slow(r.n)).on_hover_text(hover);
        address_menu(&response, &r.url, &mut app.actions);
        if response.clicked() {
            app.actions.push(Action::GoTo(r.url.clone()));
        }
    }
    ui.spacing_mut().item_spacing.y = normal;
}

/// The checks of titles and descriptions side by side, each number a way to its addresses.
pub fn titles_block(app: &mut App, ui: &mut Ui, checks: &[CheckRow], checked: bool) {
    if !checked {
        ui.label(theme::muted(
            ui,
            tr("The numbers show up when the checks have run."),
        ));
        return;
    }
    let p = theme::palette(ui);
    let rows = [
        (tr("Missing"), "missing"),
        (tr("The same on several pages"), "duplicate"),
        (tr("Too long"), "too_long"),
        (tr("Too short"), "too_short"),
        (tr("More than one on a page"), "multiple"),
    ];
    let font = egui::TextStyle::Body.resolve(ui.style());
    let width = ui.available_width();
    // Two narrow columns of numbers on the right; the names have the rest and are cut short.
    let cell = (width * 0.22).clamp(64.0, 110.0);
    let name_width = width - 2.0 * cell;
    let mut go = None;
    let (rect, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
    for (i, head) in [tr("Titles"), tr("Descriptions")].into_iter().enumerate() {
        let g = fitted(ui, head, FontId::proportional(12.5), p.muted, cell - 8.0);
        let right = rect.left() + name_width + cell * (i as f32 + 1.0) - 8.0;
        ui.painter().galley(
            pos2(right - g.size().x, rect.center().y - g.size().y / 2.0),
            g,
            p.muted,
        );
    }
    let normal = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 1.0);
    for (name, key) in rows {
        let (rect, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
        let g = fitted(ui, name, font.clone(), p.text, name_width - 10.0);
        ui.painter().galley(
            pos2(rect.left() + 4.0, rect.center().y - g.size().y / 2.0),
            g,
            p.text,
        );
        for (i, kind) in ["title", "description"].into_iter().enumerate() {
            let id = format!("{kind}.{key}");
            let cell_rect = egui::Rect::from_min_size(
                pos2(rect.left() + name_width + cell * i as f32, rect.top()),
                vec2(cell, rect.height()),
            );
            let found = checks.iter().find(|c| c.check_id == id && c.enabled);
            let (text, color) = match found {
                None => ("–".to_string(), p.muted),
                Some(c) if c.urls == 0 => ("0".to_string(), p.muted),
                Some(c) => (number(c.urls), theme::priority_color(&p, &c.priority)),
            };
            let response = ui.interact(cell_rect, ui.make_persistent_id(&id), Sense::click());
            let label = format!("{}: {text}", views::check_name(&id));
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
            if response.hovered() {
                ui.painter().rect_filled(cell_rect.shrink(1.0), 5, p.tint);
            }
            let g = ui.painter().layout_no_wrap(text, font.clone(), color);
            ui.painter().galley(
                pos2(
                    cell_rect.right() - 8.0 - g.size().x,
                    cell_rect.center().y - g.size().y / 2.0,
                ),
                g,
                color,
            );
            let clicked = response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(views::check_name(&id))
                .clicked();
            if clicked && found.is_some() {
                go = Some(id);
            }
        }
    }
    ui.spacing_mut().item_spacing.y = normal;
    if let Some(id) = go {
        app.actions
            .push(Action::Show(View::of_check(&id), Filter::Check(id)));
    }
}

/// When the crawl was made, how long it took and with which settings.
pub fn facts_block(app: &App, ui: &mut Ui, info: &CrawlInfo, crawled: u64) {
    use time::OffsetDateTime;
    use time::format_description::well_known::Rfc3339;
    let p = theme::palette(ui);
    let took = info.finished_at.as_deref().and_then(|end| {
        let a = OffsetDateTime::parse(&info.started_at, &Rfc3339).ok()?;
        let b = OffsetDateTime::parse(end, &Rfc3339).ok()?;
        Some((b - a).as_seconds_f64().max(0.0))
    });
    let config = CrawlConfig::from_json(&info.config_json).ok();
    let mut rows: Vec<(&str, String)> = vec![
        (tr("Start address"), info.start.clone()),
        (tr("Started"), local_time(&info.started_at)),
    ];
    match took {
        Some(secs) => {
            rows.push((tr("Took"), duration(secs)));
            if secs >= 1.0 {
                rows.push((
                    tr("Speed"),
                    fill(
                        tr("{n} addresses a second"),
                        &[("n", &decimal(crawled as f64 / secs, 1))],
                    ),
                ));
            }
        }
        None => rows.push((tr("State"), state_name(info, app.is_live()).to_string())),
    }
    if let Some(c) = &config {
        rows.push((tr("What to crawl"), scope_name(c.scope).to_string()));
        rows.push((tr("robots.txt"), robots_name(c.robots.mode).to_string()));
        if c.javascript.run {
            rows.push((tr("JavaScript"), tr("Run in a browser").to_string()));
        }
    }
    rows.push((tr("Made with"), format!("SpiderCraft {}", info.app_version)));
    let font = egui::TextStyle::Body.resolve(ui.style());
    let width = ui.available_width();
    let names = (width * 0.36).clamp(90.0, 140.0);
    for (name, value) in rows {
        let (rect, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
        let a = fitted(ui, name, font.clone(), p.muted, names - 10.0);
        let b = fitted(ui, &value, font.clone(), p.text, width - names);
        let cut = b.elided;
        ui.painter().galley(
            pos2(rect.left(), rect.center().y - a.size().y / 2.0),
            a,
            p.muted,
        );
        ui.painter().galley(
            pos2(rect.left() + names, rect.center().y - b.size().y / 2.0),
            b,
            p.text,
        );
        if cut {
            response.on_hover_text(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(id: &str, kind: &str, priority: &str) -> CheckRow {
        CheckRow {
            check_id: id.into(),
            kind: kind.into(),
            priority: priority.into(),
            enabled: true,
            urls: 0,
            findings: 0,
            internal_urls: 0,
        }
    }

    fn checks() -> Vec<CheckRow> {
        vec![
            check("broken", "issue", "high"),
            check("header", "warning", "low"),
            check("idea", "opportunity", "medium"),
        ]
    }

    fn marks(list: &[(i64, &str)]) -> Vec<(i64, String)> {
        list.iter().map(|(u, id)| (*u, id.to_string())).collect()
    }

    #[test]
    fn a_website_without_findings_is_perfectly_healthy() {
        let h = Health::count(10, &[], &checks());
        assert_eq!((h.score, h.clean, h.addresses), (100, 10, 10));
        // Ideas for improvement cost nothing.
        let h = Health::count(10, &marks(&[(1, "idea")]), &checks());
        assert_eq!(h.score, 100);
    }

    #[test]
    fn a_fault_everywhere_costs_more_than_on_one_page() {
        let one = Health::count(10, &marks(&[(1, "broken")]), &checks());
        let all: Vec<(i64, &str)> = (1..=10).map(|u| (u, "broken")).collect();
        let all = Health::count(10, &marks(&all), &checks());
        assert_eq!((one.score, one.clean), (96, 9));
        assert_eq!((all.score, all.clean), (60, 0));
    }

    #[test]
    fn small_things_barely_move_the_score() {
        let all: Vec<(i64, &str)> = (1..=10).map(|u| (u, "header")).collect();
        assert_eq!(Health::count(10, &marks(&all), &checks()).score, 99);
    }

    #[test]
    fn an_address_never_loses_more_than_it_has() {
        let many: Vec<CheckRow> = (0..30)
            .map(|i| check(&format!("c{i}"), "issue", "high"))
            .collect();
        let all: Vec<(i64, String)> = (0..30).map(|i| (1, format!("c{i}"))).collect();
        let h = Health::count(1, &all, &many);
        assert_eq!(h.score, 0);
        let h = Health::count(2, &all, &many);
        assert_eq!(h.score, 50);
    }

    #[test]
    fn what_a_kind_costs_is_what_fixing_it_would_give_back() {
        let list = marks(&[(1, "broken"), (1, "header"), (2, "header")]);
        let h = Health::count(4, &list, &checks());
        let without = Health::count(4, &marks(&[(1, "header"), (2, "header")]), &checks());
        let (id, points) = &h.costs[0];
        assert_eq!(id, "broken");
        // With it, the first address keeps 0.60 × 0.99; without it, 0.99.
        let gained = 100.0 * (0.99 - 0.6 * 0.99) / 4.0;
        assert!((points - gained).abs() < 1e-9, "{points} {gained}");
        assert!(without.score > h.score);
    }

    #[test]
    fn a_change_is_good_or_bad_by_what_it_counts() {
        assert_eq!(Delta::new(5, 3, Some(false)).text(), "↑ 2");
        assert_eq!(Delta::new(3, 5, Some(false)).text(), "↓ 2");
        assert_eq!(Delta::new(3, 3, None).text(), "±0");
    }
}
