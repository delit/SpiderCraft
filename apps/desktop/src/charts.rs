//! Bar charts, drawn as rows of name, bar and number so that they can be read as a table too.

use crate::i18n::{fill, number, percent, tr};
use crate::theme;
use crate::views;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, TextStyle, Ui,
    pos2, vec2,
};
use spidercraft_store::{Class, Content, Overview};
use std::f32::consts::{FRAC_PI_2, TAU};

const HEIGHT: f32 = 24.0;

/// One row. Each part of the bar has a colour and a number; `max` is the number that fills the
/// width.
fn bar(
    ui: &mut Ui,
    name: &str,
    name_width: f32,
    parts: &[(u64, Color32)],
    max: u64,
    hover: &str,
    clickable: bool,
) -> bool {
    let p = theme::palette(ui);
    let total: u64 = parts.iter().map(|(n, _)| n).sum();
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), sense);
    let label = format!("{name}: {}", number(total));
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            if clickable {
                egui::Role::Button
            } else {
                egui::Role::Label
            },
            true,
            &label,
        )
    });
    if clickable && (response.hovered() || response.has_focus()) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), p.tint);
    }
    let font = TextStyle::Body.resolve(ui.style());
    let painter = ui.painter_at(rect);
    let name_clip = Rect::from_min_size(rect.min, vec2(name_width - 6.0, HEIGHT));
    painter.with_clip_rect(name_clip).text(
        pos2(rect.left() + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        font.clone(),
        p.text,
    );
    let number_width = 62.0;
    let space = (rect.width() - name_width - number_width).max(10.0);
    let mut x = rect.left() + name_width;
    painter.rect_filled(
        Rect::from_min_size(pos2(x, rect.center().y - 5.0), vec2(space, 10.0)),
        CornerRadius::same(2),
        p.line.gamma_multiply(0.5),
    );
    for (n, color) in parts.iter().filter(|(n, _)| *n > 0) {
        let width = (space * *n as f32 / max.max(1) as f32).max(1.5);
        painter.rect_filled(
            Rect::from_min_size(pos2(x, rect.center().y - 5.0), vec2(width, 10.0)),
            CornerRadius::same(2),
            *color,
        );
        x += width;
    }
    painter.text(
        pos2(rect.right() - 4.0, rect.center().y),
        Align2::RIGHT_CENTER,
        number(total),
        font,
        if total == 0 { p.muted } else { p.text },
    );
    let clicked = response.clicked();
    response.on_hover_text(hover);
    clicked
}

/// Addresses per kind of content; returns the one clicked.
pub fn contents(ui: &mut Ui, o: &Overview) -> Option<Content> {
    let p = theme::palette(ui);
    let all = o.count(|_| true);
    let mut clicked = None;
    for c in Content::ALL {
        let n = o.count(|t| t.content == c);
        if n > 0
            && bar(
                ui,
                views::content_name(c),
                130.0,
                &[(n, p.accent)],
                all,
                &percent(n, all),
                true,
            )
        {
            clicked = Some(c);
        }
    }
    clicked
}

/// Internal addresses per number of clicks from the start, coloured by how they answered.
pub fn depth(ui: &mut Ui, o: &Overview) {
    const SHOWN: u32 = 15;
    let p = theme::palette(ui);
    let deepest = o
        .tallies
        .iter()
        .filter(|t| t.internal)
        .map(|t| t.depth)
        .max()
        .unwrap_or(0);
    let last = deepest.min(SHOWN);
    let at = |t: &spidercraft_store::Tally, d: u32| {
        t.internal && (t.depth == d || d == SHOWN && t.depth > d)
    };
    let max = (0..=last).map(|d| o.count(|t| at(t, d))).max().unwrap_or(0);
    for d in 0..=last {
        let parts: Vec<_> = Class::ALL
            .iter()
            .map(|c| {
                (
                    o.count(|t| at(t, d) && t.class == *c),
                    theme::class_color(&p, *c),
                )
            })
            .collect();
        let name = match d {
            0 => tr("Start").to_string(),
            SHOWN if deepest > SHOWN => fill(tr("{n} or more"), &[("n", &d.to_string())]),
            _ => d.to_string(),
        };
        let hover: Vec<String> = Class::ALL
            .iter()
            .zip(&parts)
            .filter(|(_, (n, _))| *n > 0)
            .map(|(c, (n, _))| format!("{}: {}", views::class_name(*c), number(*n)))
            .collect();
        bar(ui, &name, 90.0, &parts, max, &hover.join("\n"), false);
    }
}

/// One part of a ring.
pub struct Part<T> {
    pub what: T,
    pub name: String,
    pub n: u64,
    pub color: Color32,
}

/// The kinds of content, each with a colour of its own that is easy to tell apart and to read.
/// Addresses per kind of answer, in the colours of the bars.
pub fn class_parts(ui: &Ui, o: &Overview) -> Vec<Part<Class>> {
    let p = theme::palette(ui);
    Class::ALL
        .into_iter()
        .map(|c| Part {
            what: c,
            name: views::class_name(c).into(),
            n: o.count(|t| t.class == c),
            color: theme::class_color(&p, c),
        })
        // Server errors are always listed, so that none is seen at a glance.
        .filter(|part| part.n > 0 || part.what == Class::ServerError)
        .collect()
}

pub fn content_parts(ui: &Ui, o: &Overview) -> Vec<Part<Content>> {
    let dark = ui.visuals().dark_mode;
    let p = theme::palette(ui);
    Content::ALL
        .into_iter()
        .map(|c| {
            let hue = match c {
                Content::Page => Some(243),
                Content::OtherHtml => Some(200),
                Content::Image => Some(300),
                Content::Css => Some(60),
                Content::Script => Some(105),
                Content::Pdf => Some(20),
                Content::Other => Some(345),
                Content::Unknown => None,
            };
            Part {
                what: c,
                name: views::content_name(c).into(),
                n: o.count(|t| t.content == c),
                color: hue.map_or(p.dim, |h| theme::with_accent(dark, Some(h)).accent),
            }
        })
        .filter(|part| part.n > 0)
        .collect()
}

/// Draw a ring of the parts, with a legend to the left. Pointing at a part, in the ring or the
/// legend, shows its number in the middle; `whole` names them all. Returns the part clicked.
pub fn ring<T: Copy>(ui: &mut Ui, id: &str, parts: &[Part<T>], whole: &str) -> Option<T> {
    let p = theme::palette(ui);
    let total: u64 = parts.iter().map(|part| part.n).sum();
    let remembered = ui.make_persistent_id(id);
    let mut pointed: Option<usize> = ui.data(|d| d.get_temp(remembered)).flatten();
    if pointed.is_some_and(|i| i >= parts.len()) {
        pointed = None;
    }
    let mut now = None;
    let mut clicked = None;
    let size = (ui.available_width() - 230.0).clamp(150.0, 210.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(210.0);
            ui.add_space(((size - parts.len() as f32 * 30.0) / 2.0).max(0.0));
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, part) in parts.iter().enumerate() {
                let (rect, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                let label = format!(
                    "{}: {} ({})",
                    part.name,
                    number(part.n),
                    percent(part.n, total)
                );
                response
                    .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
                let hot = response.hovered() || response.has_focus() || pointed == Some(i);
                if hot {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(5), p.tint);
                }
                let painter = ui.painter_at(rect);
                painter.circle_filled(pos2(rect.left() + 14.0, rect.center().y), 7.0, part.color);
                let font = TextStyle::Body.resolve(ui.style());
                // The number first, so that a long name is cut short before it.
                let figure = painter.layout_no_wrap(number(part.n), font.clone(), p.muted);
                let room = rect.width() - 30.0 - 8.0 - figure.size().x - 10.0;
                let mut job =
                    egui::text::LayoutJob::simple_singleline(part.name.clone(), font, p.text);
                job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(20.0));
                let name = painter.layout_job(job);
                let middle = |h: f32| rect.center().y - h / 2.0;
                let at = pos2(
                    rect.right() - 8.0 - figure.size().x,
                    middle(figure.size().y),
                );
                painter.galley(at, figure, p.muted);
                let at = pos2(rect.left() + 30.0, middle(name.size().y));
                painter.galley(at, name, p.text);
                if response.hovered() {
                    now = Some(i);
                }
                if response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    clicked = Some(part.what);
                }
            }
        });
        ui.add_space(16.0);
        let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, whole));
        let centre = rect.center();
        let (outer, inner) = (size / 2.0 - 6.0, size / 2.0 - 6.0 - (size * 0.15).max(22.0));
        // Which part the pointer is on, from its angle around the middle.
        if let Some(at) = response.hover_pos() {
            let off = at - centre;
            let distance = off.length();
            if distance >= inner && distance <= outer + 6.0 && total > 0 {
                let angle = (off.y.atan2(off.x) + FRAC_PI_2).rem_euclid(TAU);
                let mut start = 0.0;
                for (i, part) in parts.iter().enumerate() {
                    let end = start + TAU * part.n as f32 / total as f32;
                    if angle >= start && angle < end {
                        now = Some(i);
                    }
                    start = end;
                }
            }
        }
        let painter = ui.painter();
        if total == 0 {
            painter.circle_stroke(
                centre,
                (outer + inner) / 2.0,
                Stroke::new(outer - inner, p.line),
            );
        }
        // A thin gap between parts, unless there is only one.
        let gap = if parts.iter().filter(|part| part.n > 0).count() > 1 {
            0.025
        } else {
            0.0
        };
        let mut start = 0.0;
        for (i, part) in parts.iter().enumerate() {
            if part.n == 0 {
                continue;
            }
            let sweep = TAU * part.n as f32 / total.max(1) as f32;
            let lit = now.or(pointed) == Some(i);
            let reach = if lit { outer + 5.0 } else { outer };
            arc(
                painter,
                centre,
                inner,
                reach,
                start + gap / 2.0,
                (sweep - gap).max(0.004),
                part.color,
            );
            start += sweep;
        }
        let (title, figure) = match now.or(pointed).and_then(|i| parts.get(i)) {
            Some(part) => (
                part.name.to_string(),
                format!("{} ({})", number(part.n), percent(part.n, total)),
            ),
            None => (whole.to_string(), number(total)),
        };
        let line = (inner * 0.22).clamp(12.0, 17.0);
        painter.text(
            centre - vec2(0.0, line * 0.7),
            Align2::CENTER_CENTER,
            title,
            FontId::proportional(line * 0.85),
            p.muted,
        );
        painter.text(
            centre + vec2(0.0, line * 0.75),
            Align2::CENTER_CENTER,
            figure,
            FontId::proportional(line * 1.15),
            p.title,
        );
        if now.is_some() {
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.clicked() {
                clicked = now.map(|i| parts[i].what);
            }
        }
    });
    if now != pointed {
        ui.data_mut(|d| d.insert_temp(remembered, now));
        ui.ctx().request_repaint();
    }
    clicked
}

/// A part of a ring, as a band between two radii, starting at the top and going clockwise.
fn arc(
    painter: &egui::Painter,
    centre: Pos2,
    inner: f32,
    outer: f32,
    start: f32,
    sweep: f32,
    color: Color32,
) {
    let steps = ((sweep / TAU) * 180.0).ceil().max(2.0) as u32;
    let mut mesh = egui::Mesh::default();
    for s in 0..=steps {
        let angle = start + sweep * s as f32 / steps as f32 - FRAC_PI_2;
        let (sin, cos) = angle.sin_cos();
        mesh.colored_vertex(centre + vec2(cos, sin) * inner, color);
        mesh.colored_vertex(centre + vec2(cos, sin) * outer, color);
        if s > 0 {
            let n = s * 2;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}
