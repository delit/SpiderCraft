//! The summary: the crawl in a few numbers, with a way into every one of them.

use crate::app::{Action, App};
use crate::charts;
use crate::findings;
use crate::i18n::{fill, number, tr};
use crate::insights::{self, Delta, Figures};
use crate::segments;
use crate::theme;
use crate::views::{self, View};
use eframe::egui::{self, RichText, Sense, TextStyle, Ui, vec2};
use spidercraft_core::config::{RobotsMode, ScopeMode};
use spidercraft_store::{
    CheckRow, Content, CrawlInfo, CrawlState, Filter, Highlights, Overview, Side,
};

pub fn scope_name(s: ScopeMode) -> &'static str {
    match s {
        ScopeMode::Folder => tr("Subfolder"),
        ScopeMode::Host => tr("Subdomain"),
        ScopeMode::AllSubdomains => tr("All subdomains"),
        ScopeMode::SingleUrl => tr("Exact URL"),
    }
}

/// The scopes in the order they are offered.
pub const SCOPES: [ScopeMode; 4] = [
    ScopeMode::Host,
    ScopeMode::Folder,
    ScopeMode::AllSubdomains,
    ScopeMode::SingleUrl,
];

pub fn scope_help(s: ScopeMode) -> &'static str {
    match s {
        ScopeMode::Folder => tr(
            "Only pages in the same folder as the start address, and in folders below it. example.com/shop/ crawls example.com/shop/shoes but not example.com/about.",
        ),
        ScopeMode::Host => tr(
            "Every page with the same host name as the start address, whatever folder you start in. www.example.com does not include blog.example.com.",
        ),
        ScopeMode::AllSubdomains => tr(
            "The whole domain with everything in front of it, such as www.example.com, blog.example.com and shop.example.com.",
        ),
        ScopeMode::SingleUrl => tr(
            "Only the page you write. Its links are tested, but the pages they lead to are not crawled.",
        ),
    }
}

pub fn robots_name(m: RobotsMode) -> &'static str {
    match m {
        RobotsMode::Respect => tr("Follow robots.txt"),
        RobotsMode::Ignore => tr("Turn robots.txt off"),
        RobotsMode::Report => tr("Crawl anyway, but mark what is blocked"),
    }
}

pub fn state_name(info: &CrawlInfo, running: bool) -> &'static str {
    match info.state {
        CrawlState::Finished if info.stop_reason.is_some() => tr("Stopped at the limit"),
        CrawlState::Finished => tr("Finished"),
        CrawlState::Paused if running => tr("Paused"),
        CrawlState::Running if running => tr("Running"),
        // Not running any more, whatever the file says: the program closed in the middle.
        _ => tr("Not finished"),
    }
}

/// A card of the summary: a number, what it counts and how it has changed.
fn card(
    ui: &mut Ui,
    width: f32,
    figure: &str,
    name: &str,
    hover: &str,
    color: egui::Color32,
    delta: Option<Delta>,
) -> bool {
    let p = theme::palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 84.0), Sense::click());
    let label = format!("{name}: {figure}");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let hot = response.hovered() || response.has_focus();
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(10),
        p.sheet,
        egui::Stroke::new(1.0, if hot { p.accent } else { p.line }),
        egui::StrokeKind::Inside,
    );
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(14.0, 9.0)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    inner.spacing_mut().item_spacing.y = 0.0;
    let figure = RichText::new(figure)
        .text_style(TextStyle::Name("figure".into()))
        .color(color);
    theme::line(&mut inner, figure);
    let name = theme::muted(&inner, name);
    theme::line(&mut inner, name);
    // How the number has changed since the crawl before, quietly in the upper right corner.
    if let Some(d) = delta {
        ui.painter().text(
            rect.right_top() + vec2(-14.0, 12.0),
            egui::Align2::RIGHT_TOP,
            d.text(),
            egui::FontId::proportional(12.0),
            d.soft_color(ui),
        );
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let clicked = response.clicked();
    if !hover.is_empty() {
        response.on_hover_text(hover);
    }
    clicked
}

/// A card with a number and its name; true when it was clicked.
pub(crate) fn plain_card(
    ui: &mut Ui,
    width: f32,
    figure: &str,
    name: &str,
    color: egui::Color32,
) -> bool {
    card(ui, width, figure, name, "", color, None)
}

/// The numbers the summary shows: of both sides, of the crawled website alone, or of the
/// other websites it links to.
struct Seen {
    side: Side,
    o: Overview,
    checks: Vec<CheckRow>,
    /// The checks have run.
    checked: bool,
    /// Addresses per segment, and last those in none.
    segments: Vec<u64>,
    highlights: Highlights,
    now: Figures,
    /// The same figures for the crawl before, and its date.
    before: Option<(Figures, String)>,
}

/// An overview and checks that count only the addresses on one side.
fn narrow(o: &Overview, checks: &[CheckRow], side: Side) -> (Overview, Vec<CheckRow>) {
    let mut o = o.clone();
    o.tallies.retain(|t| side.has(t.internal));
    o.codes.retain(|c| side.has(c.internal));
    (o, findings::on_side(checks, side))
}

impl Seen {
    fn of(app: &App) -> Option<Seen> {
        let open = app.open.as_ref()?;
        let side = app.prefs.side();
        let snap = &open.snapshot;
        let (o, checks) = narrow(&snap.overview, &snap.checks, side);
        let facts = &snap.segments;
        let segments = facts.on(side);
        let checked = snap.audit.is_some();
        let now = Figures::of(&o, &checks, snap.health.as_ref(), side);
        let before = insights::before(app).map(|b| {
            let (o, checks) = narrow(&b.overview, &b.checks, side);
            (
                Figures::of(&o, &checks, b.health.as_ref(), side),
                insights::day(&b.started_at),
            )
        });
        Some(Seen {
            side,
            o,
            checks,
            checked,
            segments,
            highlights: snap.highlights[side as usize].clone(),
            now,
            before,
        })
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    insights::want(app);
    let Some(seen) = Seen::of(app) else {
        egui::CentralPanel::default_margins().show(ui, |_| {});
        return;
    };
    egui::CentralPanel::default_margins().show(ui, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                // Room on the sides, so that nothing touches the panels or the scroll bar.
                let room = egui::Margin {
                    left: 10,
                    right: 22,
                    top: 4,
                    bottom: 12,
                };
                egui::Frame::new().inner_margin(room).show(ui, |ui| {
                    cards(app, ui, &seen);
                    ui.add_space(GAP);
                    grid(app, ui, &seen);
                });
            });
    });
}

/// The space between the panels, across and down.
const GAP: f32 = 14.0;

/// The panels of the summary.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Block {
    Health,
    FixFirst,
    Broken,
    Codes,
    Crawled,
    Times,
    Titles,
    Depth,
    Indexable,
    Segments,
    About,
}

/// The panels in columns: three in a wide window, two in a middling one and one in a narrow
/// one. What to fix comes first; how the website answered next to it.
fn grid(app: &mut App, ui: &mut Ui, seen: &Seen) {
    use Block::*;
    let width = ui.available_width();
    let columns: Vec<Vec<Block>> = if width >= 1150.0 {
        vec![
            vec![Health, FixFirst, Broken],
            vec![Codes, Crawled, Indexable, Segments],
            vec![Times, Titles, Depth, About],
        ]
    } else if width >= 720.0 {
        vec![
            vec![Health, FixFirst, Broken, Titles, About],
            vec![Codes, Crawled, Times, Depth, Indexable, Segments],
        ]
    } else {
        vec![vec![
            Health, FixFirst, Codes, Crawled, Times, Broken, Titles, Depth, Indexable, Segments,
            About,
        ]]
    };
    let n = columns.len();
    let normal = std::mem::replace(&mut ui.spacing_mut().item_spacing.x, GAP);
    ui.columns(n, |c| {
        for (column, blocks) in c.iter_mut().zip(columns) {
            column.spacing_mut().item_spacing.x = normal;
            for block in blocks {
                draw(app, column, seen, block);
            }
        }
    });
}

/// One panel, with its name; nothing when it has nothing to show.
fn draw(app: &mut App, ui: &mut Ui, seen: &Seen, block: Block) {
    use Block::*;
    let o = &seen.o;
    // These are about the pages of the crawled website.
    let own = matches!(block, Health | Times | Titles | Depth | Indexable);
    if own && seen.side == Side::External {
        return;
    }
    match block {
        Block::Health => panel(ui, tr("Site health"), |ui| {
            insights::health_block(app, ui, &seen.now, seen.before.clone());
        }),
        Block::FixFirst => panel(ui, tr("Fix these first"), |ui| top_findings(app, ui, seen)),
        Block::Broken => panel(ui, tr("Broken addresses with the most links"), |ui| {
            insights::broken_block(app, ui, &seen.highlights.broken);
        }),
        Block::Codes => panel(ui, tr("Response codes"), |ui| {
            let parts = charts::class_parts(ui, o);
            if let Some(c) = charts::ring(ui, "answer-ring", &parts, tr("Addresses")) {
                app.actions
                    .push(Action::Show(View::Responses, Filter::Class(c)));
            }
        }),
        Block::Crawled => panel(ui, tr("What was crawled"), |ui| {
            let parts = charts::content_parts(ui, o);
            if let Some(c) = charts::ring(ui, "content-ring", &parts, tr("Addresses")) {
                app.actions
                    .push(Action::Show(View::All, Filter::Content(c)));
            }
        }),
        Block::Times => panel(ui, tr("Response times"), |ui| {
            insights::speed_block(app, ui, o, &seen.highlights.slowest);
        }),
        Block::Titles => panel(ui, tr("Titles and descriptions"), |ui| {
            insights::titles_block(app, ui, &seen.checks, seen.checked);
        }),
        Block::Depth => panel(ui, tr("Clicks from the start address"), |ui| {
            charts::depth(ui, o);
        }),
        Block::Indexable => {
            if o.indexable + o.not_indexable > 0 {
                panel(ui, tr("Pages that search engines can index"), |ui| {
                    index_ring(app, ui, seen);
                });
            }
        }
        Block::Segments => {
            if !app.segments.is_empty() && seen.segments.len() == app.segments.len() + 1 {
                panel(ui, tr("Segments"), |ui| segment_ring(app, ui, seen));
            }
        }
        Block::About => {
            if let Some(open) = &app.open {
                let info = open.snapshot.info.clone();
                // The whole crawl, whichever side is shown: its speed is worked out from it.
                let crawled = open.snapshot.overview.count(|_| true);
                panel(ui, tr("About this crawl"), |ui| {
                    insights::facts_block(app, ui, &info, crawled);
                });
            }
        }
    }
}

/// A panel of the summary: a box with its name at the top and a thin line under it.
pub(crate) fn panel(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    let p = theme::palette(ui);
    egui::Frame::new()
        .fill(p.sheet)
        .stroke(egui::Stroke::new(1.0, p.line))
        .corner_radius(10)
        .inner_margin(egui::Margin {
            left: 16,
            right: 16,
            top: 12,
            bottom: 14,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(theme::strong(title).size(15.5).color(p.title)).truncate());
            ui.add_space(4.0);
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            // The line reaches the edges of the box.
            let line = line.expand2(vec2(16.0, 0.0));
            ui.painter().rect_filled(line, 0, p.line);
            ui.add_space(10.0);
            add(ui);
        });
    ui.add_space(GAP);
}

fn cards(app: &mut App, ui: &mut Ui, seen: &Seen) {
    let p = theme::palette(ui);
    let f = &seen.now;
    let alarm = |n: u64| if n > 0 { p.bad } else { p.text };
    let crawled = if seen.side == Side::Internal {
        (
            tr("Own addresses crawled"),
            tr(
                "Every address on the website itself that was crawled: pages, images, style sheets, scripts and other files.",
            ),
        )
    } else {
        (
            tr("Addresses crawled"),
            tr(
                "Every address that was crawled: on the website itself and links to other websites; pages, images, style sheets, scripts and other files.",
            ),
        )
    };
    let external = seen.side == Side::External;
    // Each card: its number, name, what it counts, colour and where a click leads.
    let cards = [
        (
            f.crawled,
            crawled.0,
            crawled.1,
            p.text,
            View::All,
            Filter::None,
        ),
        (
            f.pages,
            tr("Pages on the website"),
            tr("HTML pages on the website itself."),
            p.text,
            View::Internal,
            Filter::Content(Content::Page),
        ),
        (
            f.indexable,
            tr("Indexable pages"),
            tr(
                "Pages on the website that answer and that nothing keeps out of search engines: no noindex, and no canonical link to another page.",
            ),
            p.text,
            View::Directives,
            Filter::Indexable(true),
        ),
        (
            f.errors,
            tr("Broken addresses"),
            if external {
                tr(
                    "Addresses on other websites that answered not found (4xx), with a server error (5xx) or not at all.",
                )
            } else {
                tr(
                    "Addresses on the website itself that answered not found (4xx), with a server error (5xx) or not at all.",
                )
            },
            alarm(f.errors),
            // The filters beside the list tell the kinds of errors apart.
            View::Responses,
            Filter::None,
        ),
        (
            f.external,
            tr("Links to other websites"),
            tr("Addresses on other websites that the pages link to."),
            p.text,
            View::External,
            Filter::None,
        ),
        (
            f.high,
            tr("Serious problems"),
            tr(
                "Kinds of findings with high priority. They are listed first in the panel on the right, each with its number of addresses.",
            ),
            alarm(f.high),
            View::All,
            Filter::None,
        ),
    ];
    let cards: Vec<_> = cards
        .into_iter()
        .enumerate()
        // Cards about the other side would say nothing true.
        .filter(|(i, _)| match seen.side {
            Side::Both => true,
            Side::Internal => *i != 4,
            Side::External => *i > 2,
        })
        .collect();
    let mut go = None;
    let gap = ui.spacing().item_spacing.x;
    let n = cards.len() as f32;
    let per_row = if ui.available_width() > n * (150.0 + gap) {
        n
    } else if ui.available_width() > (n / 2.0).ceil() * (150.0 + gap) {
        (n / 2.0).ceil()
    } else {
        2.0
    };
    let width = ((ui.available_width() - (per_row - 1.0) * gap) / per_row).floor();
    // Changes since the crawl before: more errors are bad, more pages that can be indexed good.
    let deltas = seen.before.as_ref().map(|(b, _)| {
        [
            Delta::new(f.crawled, b.crawled, None),
            Delta::new(f.pages, b.pages, None),
            Delta::new(f.indexable, b.indexable, Some(true)),
            Delta::new(f.errors, b.errors, Some(false)),
            Delta::new(f.external, b.external, None),
            Delta::new(f.high, b.high, Some(false)),
        ]
    });
    let since = seen.before.as_ref().map(|(_, date)| {
        fill(
            tr("The arrow shows the change since the crawl on {date}."),
            &[("date", date)],
        )
    });
    ui.horizontal_wrapped(|ui| {
        for (i, (n, name, hover, color, view, filter)) in cards {
            let delta = deltas.map(|d| d[i]);
            let hover = match &since {
                Some(s) => format!("{hover}\n{s}"),
                None => hover.to_string(),
            };
            if card(ui, width, &number(n), name, &hover, color, delta) {
                go = Some((i, view, filter));
            }
        }
    });
    if let Some((i, view, filter)) = go {
        if i == 5 {
            // Kinds of findings, not addresses: they are listed in the panel on the right,
            // where each one opens its own addresses.
            app.prefs.show_findings = true;
            app.side.tab = findings::Tab::Findings;
            app.side.search.clear();
            // A soft glow over the high-priority findings shows where to look.
            let now = ui.input(|i| i.time);
            app.side.point_at = Some(findings::PointAt::new("high", now));
        } else {
            app.actions.push(Action::Show(view, filter));
        }
    }
}

fn top_findings(app: &mut App, ui: &mut Ui, seen: &Seen) {
    let Some(open) = &app.open else { return };
    let p = theme::palette(ui);
    let found = findings::found(&seen.checks);
    if found.is_empty() {
        let text = if open.snapshot.audit.is_some() {
            tr("The checks found nothing to fix.")
        } else if app.is_live() {
            tr("What needs fixing shows up here while the crawl goes on.")
        } else {
            tr("The checks have not been run on this crawl.")
        };
        let text = theme::muted(ui, text);
        ui.label(text);
        return;
    }
    let normal = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 1.0);
    for c in found.iter().take(8) {
        let color = theme::priority_color(&p, &c.priority);
        let name = views::check_name(&c.check_id);
        let response = insights::row(ui, color, name, &number(c.urls), p.text).on_hover_text(name);
        insights::check_menu(&response, &c.check_id, app);
        if response.clicked() {
            app.actions.push(Action::Show(
                View::of_check(&c.check_id),
                Filter::Check(c.check_id.clone()),
            ));
        }
    }
    ui.spacing_mut().item_spacing.y = normal;
    if found.len() > 8 {
        ui.add_space(6.0);
        let more = fill(
            tr("{n} more kinds of findings in the panel on the right"),
            &[("n", &number(found.len() as u64 - 8))],
        );
        let more = theme::muted(ui, more);
        ui.label(more);
    }
}

/// How the addresses spread over the segments.
fn segment_ring(app: &mut App, ui: &mut Ui, seen: &Seen) {
    let segs = &app.segments;
    let urls = &seen.segments;
    let mut parts: Vec<charts::Part<Option<u32>>> = (0..segs.len())
        .map(|i| charts::Part {
            what: Some(i as u32),
            name: segs.name(i).to_string(),
            n: urls[i],
            color: segments::color(ui, segs.hue(i)),
        })
        .collect();
    parts.push(charts::Part {
        what: None,
        name: tr("In no segment").into(),
        n: urls[segs.len()],
        color: segments::none_color(ui),
    });
    parts.retain(|p| p.n > 0);
    // An address can be in several segments, so the parts are counted per segment.
    if let Some(Some(n)) = charts::ring(ui, "segment-ring", &parts, tr("Addresses")) {
        app.actions
            .push(Action::Show(View::Segments, Filter::Segment(n)));
    }
}

/// How many pages search engines can index, as a ring.
fn index_ring(app: &mut App, ui: &mut Ui, seen: &Seen) {
    let o = &seen.o;
    let p = theme::palette(ui);
    let parts = [
        charts::Part {
            what: true,
            name: tr("Can be indexed").into(),
            n: o.indexable,
            color: p.good,
        },
        charts::Part {
            what: false,
            name: tr("Cannot be indexed").into(),
            n: o.not_indexable,
            color: p.notice,
        },
    ];
    if let Some(yes) = charts::ring(ui, "index-ring", &parts, tr("Pages")) {
        app.actions
            .push(Action::Show(View::Directives, Filter::Indexable(yes)));
    }
}
