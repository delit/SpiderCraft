//! The summary: the crawl in a few numbers, with a way into every one of them.

use crate::app::{Action, App};
use crate::charts;
use crate::findings;
use crate::i18n::{fill, number, tr};
use crate::segments;
use crate::theme;
use crate::views::{self, View};
use eframe::egui::{self, RichText, Sense, TextStyle, Ui, vec2};
use spidercraft_core::config::{RobotsMode, ScopeMode};
use spidercraft_store::{CheckRow, Class, Content, CrawlInfo, CrawlState, Filter, Overview};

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

// Which addresses a card counts.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Reach {
    All,
    Internal,
    External,
    /// Not addresses.
    Other,
}

impl Reach {
    fn name(self) -> &'static str {
        match self {
            Reach::All => tr("All"),
            Reach::Internal => tr("Internal"),
            Reach::External => tr("External"),
            Reach::Other => "",
        }
    }
}

/// A small mark in the corner of a card that says which addresses it counts.
fn tag(ui: &Ui, card: egui::Rect, reach: Reach) {
    let p = theme::palette(ui);
    let (fill, color, edge) = match reach {
        Reach::Other => return,
        Reach::Internal => (p.tint, p.accent, egui::Stroke::NONE),
        Reach::All | Reach::External => (
            egui::Color32::TRANSPARENT,
            p.muted,
            egui::Stroke::new(1.0, p.line),
        ),
    };
    let font = egui::FontId::new(10.5, egui::FontFamily::Name("bold".into()));
    let font = if ui.fonts(|f| f.families().contains(&font.family)) {
        font
    } else {
        egui::FontId::proportional(10.5)
    };
    let text = ui
        .painter()
        .layout_no_wrap(reach.name().to_uppercase(), font, color);
    let size = text.size() + vec2(14.0, 5.0);
    let at = egui::pos2(card.right() - size.x - 10.0, card.top() + 10.0);
    let rect = egui::Rect::from_min_size(at, size);
    let painter = ui.painter();
    painter.rect(rect, 9, fill, edge, egui::StrokeKind::Inside);
    painter.galley(rect.min + vec2(7.0, 2.5), text, color);
}

#[allow(clippy::too_many_arguments)]
fn card(
    ui: &mut Ui,
    width: f32,
    figure: &str,
    (short, long): (&str, &str),
    reach: Reach,
    hover: &str,
    color: egui::Color32,
) -> bool {
    let p = theme::palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 78.0), Sense::click());
    // A narrow card has no room for the mark, so its name says it instead.
    let room = width >= 170.0;
    let name = if room { short } else { long };
    let label = match reach {
        Reach::Other => format!("{long}: {figure}"),
        _ => format!("{name} ({}): {figure}", reach.name()),
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    let hot = response.hovered() || response.has_focus();
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(7),
        p.sheet,
        egui::Stroke::new(1.0, if hot { p.accent } else { p.line }),
        egui::StrokeKind::Inside,
    );
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(12.0, 8.0)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    inner.spacing_mut().item_spacing.y = 0.0;
    let figure = RichText::new(figure)
        .text_style(TextStyle::Name("figure".into()))
        .color(color);
    theme::line(&mut inner, figure);
    let name = theme::muted(&inner, name);
    theme::line(&mut inner, name);
    if room {
        tag(ui, rect, reach);
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let clicked = response.clicked();
    if !hover.is_empty() {
        response.on_hover_text(hover);
    }
    clicked
}

/// A card with a number and its name, which counts no addresses.
pub(crate) fn plain_card(ui: &mut Ui, width: f32, figure: &str, name: &str, color: egui::Color32) {
    card(ui, width, figure, (name, name), Reach::Other, "", color);
}

/// The numbers the summary shows: with "Only internal" on, those of the crawled website alone.
struct Seen {
    internal: bool,
    o: Overview,
    checks: Vec<CheckRow>,
    /// Addresses per segment, and last those in none.
    segments: Vec<u64>,
}

impl Seen {
    fn of(app: &App) -> Option<Seen> {
        let open = app.open.as_ref()?;
        let internal = app.prefs.only_internal;
        let mut o = open.snapshot.overview.clone();
        let mut checks = open.snapshot.checks.clone();
        let facts = &open.snapshot.segments;
        let segments = if internal {
            o.tallies.retain(|t| t.internal);
            o.codes.retain(|c| c.internal);
            for c in &mut checks {
                c.urls = c.internal_urls;
            }
            facts.internal.clone()
        } else {
            facts.urls.clone()
        };
        Some(Seen {
            internal,
            o,
            checks,
            segments,
        })
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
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
                    let wide = ui.available_width() > 760.0;
                    if wide {
                        // The space between the columns.
                        let normal = std::mem::replace(&mut ui.spacing_mut().item_spacing.x, 48.0);
                        ui.columns(2, |c| {
                            for column in c.iter_mut() {
                                column.spacing_mut().item_spacing.x = normal;
                            }
                            top_findings(app, &mut c[0], &seen);
                            rings(app, &mut c[0], &seen);
                            bars(app, &mut c[1], &seen);
                        });
                    } else {
                        top_findings(app, ui, &seen);
                        bars(app, ui, &seen);
                        rings(app, ui, &seen);
                    }
                });
            });
    });
}

/// Starts a new block: the space above it is what keeps the blocks apart.
fn heading(ui: &mut Ui, text: &str) {
    let color = theme::palette(ui).title;
    ui.add_space(24.0);
    ui.label(theme::strong(text).size(18.0).color(color));
    ui.add_space(5.0);
}

fn cards(app: &mut App, ui: &mut Ui, seen: &Seen) {
    let o = &seen.o;
    let p = theme::palette(ui);
    let internal_errors = o.count(|t| {
        t.internal
            && matches!(
                t.class,
                Class::ClientError | Class::ServerError | Class::NoResponse
            )
    });
    let high = seen
        .checks
        .iter()
        .filter(|c| c.priority == "high" && c.urls > 0)
        .count() as u64;
    let alarm = |n: u64| if n > 0 { p.bad } else { p.text };
    let (internal, external) = (o.count(|t| t.internal), o.count(|t| !t.internal));
    let split = fill(
        tr("{internal} internal and {external} external"),
        &[
            ("internal", &number(internal)),
            ("external", &number(external)),
        ],
    );
    // Only the website's own addresses: the external card would say nothing true.
    let (all, split) = if seen.internal {
        (Reach::Internal, "")
    } else {
        (Reach::All, split.as_str())
    };
    let cards = [
        (
            o.count(|_| true),
            (tr("Crawled addresses"), tr("Crawled addresses")),
            all,
            split,
            p.text,
            View::All,
            Filter::None,
        ),
        (
            o.count(|t| t.content == Content::Page),
            (tr("Pages"), tr("Pages")),
            Reach::Internal,
            "",
            p.text,
            View::Internal,
            Filter::Content(Content::Page),
        ),
        (
            o.indexable,
            (tr("Can be indexed"), tr("Can be indexed")),
            Reach::Internal,
            "",
            p.text,
            View::Directives,
            Filter::Indexable(true),
        ),
        (
            internal_errors,
            (tr("Errors"), tr("Internal errors")),
            Reach::Internal,
            tr("Not found, server errors and no answer"),
            alarm(internal_errors),
            // The filters beside the list tell the kinds of errors apart.
            View::Responses,
            Filter::None,
        ),
        (
            external,
            (tr("Addresses"), tr("External addresses")),
            Reach::External,
            tr("Links to other websites"),
            p.text,
            View::External,
            Filter::None,
        ),
        (
            high,
            (tr("High-priority findings"), tr("High-priority findings")),
            Reach::Other,
            tr(
                "Kinds of findings with high priority. They are listed first in the panel on the right, each with its number of addresses.",
            ),
            alarm(high),
            View::All,
            Filter::None,
        ),
    ];
    let cards: Vec<_> = cards
        .into_iter()
        .enumerate()
        .filter(|(_, c)| !(seen.internal && c.2 == Reach::External))
        .collect();
    let mut go = None;
    let gap = ui.spacing().item_spacing.x;
    let n = cards.len() as f32;
    let per_row = if ui.available_width() > n * (140.0 + gap) {
        n
    } else {
        (n / 2.0).ceil()
    };
    let width = ((ui.available_width() - (per_row - 1.0) * gap) / per_row).floor();
    ui.horizontal_wrapped(|ui| {
        for (i, (n, names, reach, hover, color, view, filter)) in cards {
            if card(ui, width, &number(n), names, reach, hover, color) {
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
    heading(ui, tr("Fix these first"));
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
    let normal = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 2.0);
    for c in found.iter().take(8) {
        let name = (
            RichText::new("●").color(theme::priority_color(&p, &c.priority)),
            RichText::new(views::check_name(&c.check_id)),
        );
        let button = egui::Button::selectable(false, name)
            .right_text(number(c.urls))
            .truncate()
            .min_size(vec2(ui.available_width(), 26.0));
        if ui.add(button).clicked() {
            app.actions.push(Action::Show(
                View::of_check(&c.check_id),
                Filter::Check(c.check_id.clone()),
            ));
        }
    }
    if found.len() > 8 {
        let more = fill(
            tr("{n} more kinds of findings in the panel on the right"),
            &[("n", &number(found.len() as u64 - 8))],
        );
        let more = theme::muted(ui, more);
        ui.label(more);
    }
    ui.spacing_mut().item_spacing.y = normal;
}

/// How the addresses answered as a ring, then what was crawled and how deep, as bars.
fn bars(app: &mut App, ui: &mut Ui, seen: &Seen) {
    let o = &seen.o;
    heading(ui, tr("Response codes"));
    let parts = charts::class_parts(ui, o);
    if let Some(c) = charts::ring(ui, "answer-ring", &parts, tr("Addresses")) {
        app.actions
            .push(Action::Show(View::Responses, Filter::Class(c)));
    }
    heading(ui, tr("What was crawled"));
    if let Some(c) = charts::contents(ui, o) {
        app.actions
            .push(Action::Show(View::All, Filter::Content(c)));
    }
    heading(ui, tr("Clicks from the start address"));
    charts::depth(ui, o);
}

/// How the addresses spread over the segments, when there are some.
fn segment_ring(app: &mut App, ui: &mut Ui, seen: &Seen) {
    let segs = &app.segments;
    let urls = &seen.segments;
    if segs.is_empty() || urls.len() != segs.len() + 1 {
        return;
    }
    heading(ui, tr("Segments"));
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

/// The segments, what the crawl is made of, and how many pages search engines can index, as rings.
fn rings(app: &mut App, ui: &mut Ui, seen: &Seen) {
    let o = &seen.o;
    segment_ring(app, ui, seen);
    heading(ui, tr("What the crawl is made of"));
    let parts = charts::content_parts(ui, o);
    if let Some(c) = charts::ring(ui, "content-ring", &parts, tr("Addresses")) {
        app.actions
            .push(Action::Show(View::All, Filter::Content(c)));
    }
    if o.indexable + o.not_indexable == 0 {
        return;
    }
    heading(ui, tr("Pages that search engines can index"));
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
