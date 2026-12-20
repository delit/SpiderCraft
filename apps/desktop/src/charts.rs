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
/// The thickness of a bar, and the rounding of its ends: half of it, so that the ends are round.
const BAR: f32 = 10.0;
const ROUND: u8 = 5;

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
    let left = rect.left() + name_width;
    let top = rect.center().y - BAR / 2.0;
    painter.rect_filled(
        Rect::from_min_size(pos2(left, top), vec2(space, BAR)),
        CornerRadius::same(ROUND),
        p.line.gamma_multiply(0.5),
    );
    // One bar made of parts: only its two ends are round, and the parts meet edge to edge on
    // whole pixels, so that no seam or notch shows between them.
    let shown: Vec<_> = parts.iter().filter(|(n, _)| *n > 0).collect();
    let ppp = ui.ctx().pixels_per_point();
    let snap = |x: f32| (x * ppp).round() / ppp;
    let mut sum = 0;
    let mut x = left;
    for (i, (n, color)) in shown.iter().enumerate() {
        sum += *n;
        // A part is never thinner than two pixels, so that a small number still shows.
        let end = snap(left + space * sum as f32 / max.max(1) as f32).max(x + 2.0 / ppp);
        let (first, last) = (i == 0, i + 1 == shown.len());
        let r = (ROUND as f32).min((end - left) / 2.0) as u8;
        let corners = CornerRadius {
            nw: if first { r } else { 0 },
            sw: if first { r } else { 0 },
            ne: if last { r } else { 0 },
            se: if last { r } else { 0 },
        };
        painter.rect_filled(
            Rect::from_min_max(pos2(x, top), pos2(end, top + BAR)),
            corners,
            *color,
        );
        x = end;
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

/// Draw a ring of the parts, with a legend beside it, or under it where there is no room
/// beside. Pointing at a part, in the ring or the legend, shows its number in the middle;
/// `whole` names them all. Returns the part clicked.
pub fn ring<T: Copy>(ui: &mut Ui, id: &str, parts: &[Part<T>], whole: &str) -> Option<T> {
    let total: u64 = parts.iter().map(|part| part.n).sum();
    let remembered = ui.make_persistent_id(id);
    let mut pointed: Option<usize> = ui.data(|d| d.get_temp(remembered)).flatten();
    if pointed.is_some_and(|i| i >= parts.len()) {
        pointed = None;
    }
    let mut now = None;
    let mut clicked = None;
    let width = ui.available_width();
    // The legend wants about 200 points and the ring at least 150.
    if width >= 380.0 {
        let size = (width - 220.0).clamp(150.0, 200.0);
        let legend_width = (width - size - 20.0).min(240.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(legend_width);
                ui.add_space(((size - parts.len() as f32 * 30.0) / 2.0).max(0.0));
                legend(ui, parts, total, pointed, &mut now, &mut clicked);
            });
            ui.add_space((width - legend_width - size - 8.0).clamp(12.0, 40.0));
            donut(
                ui,
                size,
                parts,
                total,
                whole,
                pointed,
                &mut now,
                &mut clicked,
            );
        });
    } else {
        let size = width.clamp(120.0, 190.0);
        ui.vertical_centered(|ui| {
            donut(
                ui,
                size,
                parts,
                total,
                whole,
                pointed,
                &mut now,
                &mut clicked,
            );
        });
        ui.add_space(8.0);
        legend(ui, parts, total, pointed, &mut now, &mut clicked);
    }
    if now != pointed {
        ui.data_mut(|d| d.insert_temp(remembered, now));
        ui.ctx().request_repaint();
    }
    clicked
}

/// The names of the parts with their colours and numbers, one row each.
fn legend<T: Copy>(
    ui: &mut Ui,
    parts: &[Part<T>],
    total: u64,
    pointed: Option<usize>,
    now: &mut Option<usize>,
    clicked: &mut Option<T>,
) {
    let p = theme::palette(ui);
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
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        let hot = response.hovered() || response.has_focus() || pointed == Some(i);
        if hot {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(5), p.tint);
        }
        let painter = ui.painter_at(rect);
        painter.circle_filled(pos2(rect.left() + 14.0, rect.center().y), 6.0, part.color);
        let font = TextStyle::Body.resolve(ui.style());
        // The number first, so that a long name is cut short before it.
        let figure = painter.layout_no_wrap(number(part.n), font.clone(), p.muted);
        let room = rect.width() - 30.0 - 8.0 - figure.size().x - 10.0;
        let mut job = egui::text::LayoutJob::simple_singleline(part.name.clone(), font, p.text);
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
            *now = Some(i);
        }
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            *clicked = Some(part.what);
        }
    }
}

/// The ring itself, with the number of what is pointed at, or of the whole, in the middle.
#[allow(clippy::too_many_arguments)]
fn donut<T: Copy>(
    ui: &mut Ui,
    size: f32,
    parts: &[Part<T>],
    total: u64,
    whole: &str,
    pointed: Option<usize>,
    now: &mut Option<usize>,
    clicked: &mut Option<T>,
) {
    let p = theme::palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, whole));
    let centre = rect.center();
    let (outer, inner) = (size / 2.0 - 6.0, size / 2.0 - 6.0 - (size * 0.15).max(20.0));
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
                    *now = Some(i);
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
    // The name is cut short to the hole in the middle.
    let mut job =
        egui::text::LayoutJob::simple_singleline(title, FontId::proportional(line * 0.85), p.muted);
    job.wrap = egui::text::TextWrapping::truncate_at_width(inner * 1.7);
    let title = painter.layout_job(job);
    painter.galley(
        centre - vec2(title.size().x / 2.0, line * 0.7 + title.size().y / 2.0),
        title,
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
            *clicked = now.map(|i| parts[i].what);
        }
    }
}

/// A part of a ring, as a band between two radii, starting at the top and going clockwise.
///
/// The band is a mesh with a soft edge all round: one pixel that fades from the colour to
/// nothing, as egui does for its own shapes, so that the curves and the ends are smooth and not
/// stepped.
pub(crate) fn arc(
    painter: &egui::Painter,
    centre: Pos2,
    inner: f32,
    outer: f32,
    start: f32,
    sweep: f32,
    color: Color32,
) {
    let feather = 1.0 / painter.ctx().pixels_per_point();
    let clear = Color32::TRANSPARENT;
    // Enough steps that every step is a few pixels long at the outer edge.
    let steps = ((sweep * outer / 3.0).ceil() as u32).clamp(2, 720);
    // Across the band: fading in, the colour, the colour, fading out.
    let radii = [
        (inner - feather / 2.0).max(0.0),
        inner + feather / 2.0,
        outer - feather / 2.0,
        outer + feather / 2.0,
    ];
    let colors = [clear, color, color, clear];
    let mut mesh = egui::Mesh::default();
    let point = |angle: f32, r: f32| {
        let (sin, cos) = (angle - FRAC_PI_2).sin_cos();
        centre + vec2(cos, sin) * r
    };
    // A row of four points at each step, and one more at each end that is pushed out along the
    // ring by the feather and is clear, which softens the straight ends.
    let mut rows: Vec<(f32, bool)> = Vec::with_capacity(steps as usize + 3);
    rows.push((start, true));
    for s in 0..=steps {
        rows.push((start + sweep * s as f32 / steps as f32, false));
    }
    rows.push((start + sweep, true));
    for (k, (angle, end)) in rows.iter().enumerate() {
        let along = if *end {
            let sign = if k == 0 { -1.0 } else { 1.0 };
            let (sin, cos) = (angle - FRAC_PI_2).sin_cos();
            vec2(-sin, cos) * feather * sign
        } else {
            vec2(0.0, 0.0)
        };
        for (r, c) in radii.iter().zip(colors) {
            let c = if *end { clear } else { c };
            mesh.colored_vertex(point(*angle, *r) + along, c);
        }
        if k > 0 {
            let (a, b) = ((k as u32 - 1) * 4, k as u32 * 4);
            for j in 0..3 {
                mesh.add_triangle(a + j, a + j + 1, b + j);
                mesh.add_triangle(a + j + 1, b + j + 1, b + j);
            }
        }
    }
    painter.add(Shape::mesh(mesh));
}
