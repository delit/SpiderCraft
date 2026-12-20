//! "AI readiness": whether AI services can read the website and cite it. Which AI crawlers
//! robots.txt lets in, how the server answered them, llms.txt, and the checks about it.

use crate::app::{Action, App};
use crate::i18n::{fill, number, tr};
use crate::views::{self, View};
use crate::{dashboard, insights, theme};
use eframe::egui::{self, Color32, RichText, Ui};
use spidercraft_core::rules::ai::{self, Access, BotRow, Purpose, Report};
use spidercraft_store::Filter;
use spidercraft_store::{BotProbe, SiteFile};

/// The checks shown here, in this order.
const CHECKS: &[&str] = &[
    "ai.search_bot_blocked",
    "ai.user_bot_blocked",
    "ai.firewall_blocked",
    "ai.js_only_content",
    "ai.noai_directive",
    "ai.training_bot_blocked",
    "ai.llms_txt_missing",
    "ai.llms_txt_invalid",
    "structured.incomplete",
    "structured.no_organization",
    "structured.missing",
    "structured.invalid_json",
    "structured.no_type",
];

pub fn show(app: &mut App, ui: &mut Ui) {
    egui::CentralPanel::default_margins().show(ui, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let room = egui::Margin {
                    left: 10,
                    right: 22,
                    top: 4,
                    bottom: 12,
                };
                egui::Frame::new()
                    .inner_margin(room)
                    .show(ui, |ui| body(app, ui));
            });
    });
}

fn body(app: &mut App, ui: &mut Ui) {
    let Some(open) = &app.open else { return };
    let p = theme::palette(ui);
    ui.label(theme::strong(tr("AI readiness")).size(20.0).color(p.title));
    ui.add_space(2.0);
    ui.label(theme::muted(
        ui,
        tr("Whether AI services such as ChatGPT, Claude and Perplexity can read the website and cite it."),
    ));
    ui.add_space(10.0);
    let report = open.snapshot.ai.clone();
    let list = open.snapshot.info.mode == "list";
    if report.read {
        dashboard::panel(ui, tr("AI crawlers"), |ui| crawlers(ui, &report));
        dashboard::panel(ui, tr("Files for AI services"), |ui| files(ui, &report));
    } else {
        let why = if list {
            tr(
                "A list crawl doesn't read robots.txt and llms.txt. Crawl the website from its start page to see the AI crawlers here.",
            )
        } else if app.is_live() {
            tr("The AI crawlers are shown here once the crawl has read robots.txt.")
        } else {
            tr(
                "This crawl was made before SpiderCraft read robots.txt and llms.txt for AI services. Crawl the website again to see the AI crawlers here.",
            )
        };
        ui.label(why);
        ui.add_space(12.0);
    }
    dashboard::panel(ui, tr("Checks for AI and GEO"), |ui| checks(app, ui));
}

fn purpose(p: Purpose) -> &'static str {
    match p {
        Purpose::Search => tr("AI search"),
        Purpose::User => tr("Fetches for a user"),
        Purpose::Training => tr("Training"),
    }
}

fn purpose_help(p: Purpose) -> &'static str {
    match p {
        Purpose::Search => tr("Finds pages to show and cite in the service's answers."),
        Purpose::User => tr("Opens a page when someone asks the service about it."),
        Purpose::Training => tr("Collects text to train AI models."),
    }
}

/// What robots.txt says about the start page, and how serious a block is.
fn robots_cell(ui: &mut Ui, row: &BotRow) {
    let p = theme::palette(ui);
    let (text, color, hover) = match &row.robots {
        Access::NoFile => (
            tr("Allowed"),
            p.good,
            tr("The website has no robots.txt.").to_string(),
        ),
        Access::Allowed => (tr("Allowed"), p.good, String::new()),
        Access::NotRead => (
            tr("Not read"),
            p.muted,
            tr("The crawl was set to ignore robots.txt.").to_string(),
        ),
        Access::Blocked { line_no, line } => {
            let color = if row.bot.purpose == Purpose::Training {
                p.notice
            } else {
                p.bad
            };
            let hover = if *line_no == 0 {
                line.clone()
            } else {
                fill(
                    tr("robots.txt line {n}: {line}"),
                    &[("n", &number(*line_no as u64)), ("line", line)],
                )
            };
            (tr("Blocked"), color, hover)
        }
    };
    let r = ui.label(RichText::new(text).color(color));
    if !hover.is_empty() {
        r.on_hover_text(hover);
    }
}

/// How the server answered the crawler, next to how it answered a browser.
fn answer_cell(ui: &mut Ui, row: &BotRow) {
    let p = theme::palette(ui);
    let (text, color, hover): (String, Color32, Option<String>) =
        match (&row.answer, row.bot.user_agent) {
            (_, None) => (
                tr("No crawler of its own").into(),
                p.muted,
                Some(
                    tr("The name only says what pages fetched by the company's other crawlers may be used for.")
                        .into(),
                ),
            ),
            (None, Some(_)) if row.robots.blocked() => (
                tr("Not tried").into(),
                p.muted,
                Some(tr("robots.txt keeps the crawler out, so the page was not asked for in its name.").into()),
            ),
            (None, Some(_)) => (tr("Not tried").into(), p.muted, None),
            (Some(a), _) if row.refused.is_some() => (refusal(a), p.bad, row.refused.clone()),
            (Some(a), _) => (
                fill(tr("Answered {code}"), &[("code", &code(a))]),
                p.good,
                None,
            ),
        };
    let r = ui.label(RichText::new(text).color(color));
    if let Some(h) = hover {
        r.on_hover_text(h);
    }
}

fn code(a: &BotProbe) -> String {
    a.status.map_or_else(|| "–".into(), |s| s.to_string())
}

fn refusal(a: &BotProbe) -> String {
    match a.status {
        None => tr("No answer").into(),
        Some(s) if s >= 400 => fill(tr("Turned away ({code})"), &[("code", &s.to_string())]),
        Some(_) => tr("Robot check").into(),
    }
}

fn crawlers(ui: &mut Ui, r: &Report) {
    let p = theme::palette(ui);
    let browser_ok = r.browser.as_ref().is_some_and(ai::browser_let_in);
    if let Some(b) = &r.browser
        && !browser_ok
    {
        ui.label(
            RichText::new(fill(
                tr("A web browser was turned away too ({answer}), so the answers say nothing about AI crawlers."),
                &[("answer", &refusal(b))],
            ))
            .color(p.notice),
        );
        ui.add_space(6.0);
    }
    egui::Grid::new("ai crawlers")
        .num_columns(5)
        .spacing([18.0, 6.0])
        .striped(true)
        .show(ui, |ui| {
            for h in [
                tr("Crawler"),
                tr("Company"),
                tr("Used for"),
                tr("robots.txt"),
                tr("The server's answer"),
            ] {
                ui.label(theme::strong(h).color(p.muted));
            }
            ui.end_row();
            for row in &r.bots {
                ui.label(row.bot.token);
                ui.label(row.bot.owner);
                ui.label(purpose(row.bot.purpose))
                    .on_hover_text(purpose_help(row.bot.purpose));
                robots_cell(ui, row);
                answer_cell(ui, row);
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    let note = match &r.browser {
        Some(b) => fill(
            tr(
                "The start page was also asked for as each crawler; a web browser got {code}. The test only uses the crawlers' names, so a server that checks where a crawler comes from may answer the real one differently.",
            ),
            &[("code", &code(b))],
        ),
        None => tr(
            "To see how the server answers each crawler, turn on “Try the start page as each AI crawler” under robots.txt and nofollow in the settings.",
        )
        .into(),
    };
    ui.label(theme::muted(ui, note));
}

fn file_row(ui: &mut Ui, name: &str, f: Option<&SiteFile>, text: String, color: Color32) {
    ui.label(theme::strong(name));
    let r = ui.label(RichText::new(text).color(color));
    if let Some(url) = f.map(|f| f.url.as_str()) {
        r.on_hover_text(url);
    }
    ui.end_row();
}

fn files(ui: &mut Ui, r: &Report) {
    let p = theme::palette(ui);
    let found = |f: &SiteFile| f.status.is_some_and(|s| (200..300).contains(&s));
    let ignored = r.robots.is_none();
    egui::Grid::new("ai files")
        .num_columns(2)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            let robots = r.robots.as_ref();
            let (text, color) = match robots {
                _ if ignored => (
                    tr("Not read: the crawl was set to ignore robots.txt").to_string(),
                    p.muted,
                ),
                Some(f) if found(f) => (tr("Found").to_string(), p.good),
                Some(f) if f.status.is_some_and(|s| s < 500) => (
                    tr("Not found: every crawler may read everything").into(),
                    p.muted,
                ),
                _ => (
                    tr("Could not be read: crawlers treat everything as blocked").into(),
                    p.bad,
                ),
            };
            file_row(ui, "robots.txt", robots, text, color);
            let llms = r.llms.as_ref();
            let (text, color) = match (llms, &r.llms_problem) {
                (Some(f), None) if ai::llms_found(f) => (tr("Found").to_string(), p.good),
                (Some(_), Some(problem)) => (
                    fill(
                        tr("Found, but it doesn't follow the format: {problem}"),
                        &[("problem", problem)],
                    ),
                    p.notice,
                ),
                _ => (tr("Not found (optional)").into(), p.muted),
            };
            file_row(ui, "llms.txt", llms, text, color);
        });
}

fn checks(app: &mut App, ui: &mut Ui) {
    let Some(open) = &app.open else { return };
    let p = theme::palette(ui);
    if open.snapshot.audit.is_none() {
        ui.label(theme::muted(
            ui,
            tr("The checks have not been run on this crawl."),
        ));
        return;
    }
    let internal = app.prefs.only_internal;
    let rows: Vec<(&str, String, u64)> = CHECKS
        .iter()
        .filter_map(|id| {
            let c = open.snapshot.checks.iter().find(|c| c.check_id == *id)?;
            c.enabled.then(|| {
                let n = if internal { c.internal_urls } else { c.urls };
                (*id, c.priority.clone(), n)
            })
        })
        .collect();
    let normal = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 1.0);
    for (id, priority, n) in rows {
        let name = views::check_name(id);
        let (dot, figure) = if n == 0 {
            (p.good, p.muted)
        } else {
            (theme::priority_color(&p, &priority), p.text)
        };
        let response = insights::row(ui, dot, name, &number(n), figure).on_hover_text(name);
        insights::check_menu(&response, id, app);
        if response.clicked() {
            app.actions.push(Action::Show(
                View::of_check(id),
                Filter::Check(id.to_string()),
            ));
        }
    }
    ui.spacing_mut().item_spacing.y = normal;
}
