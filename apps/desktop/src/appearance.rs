//! The controls for choosing colours: small pictures of the window, round samples and a strip
//! with every hue.

use crate::i18n::tr;
use crate::prefs::Theme;
use crate::theme::{self, Palette, STANDARD_HUE};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, EventFilter, Key, Painter, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextStyle, Ui, pos2, vec2,
};

/// Chosen by clicking a picture of the window.
pub fn themes(ui: &mut Ui, chosen: &mut Theme, accent: Option<u16>) {
    let p = theme::palette(ui);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        for (theme, name) in [
            (Theme::System, tr("Same as the computer")),
            (Theme::Light, tr("Light")),
            (Theme::Dark, tr("Dark")),
        ] {
            let on = *chosen == theme;
            let (rect, response) = ui.allocate_exact_size(vec2(164.0, 130.0), Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name)
            });
            let picture = Rect::from_min_size(rect.min, vec2(rect.width(), 100.0)).shrink(3.0);
            let (light, dark) = (
                theme::with_accent(false, accent),
                theme::with_accent(true, accent),
            );
            let painter = ui.painter();
            match theme {
                Theme::Light => small_window(painter, picture, &light),
                Theme::Dark => small_window(painter, picture, &dark),
                Theme::System => {
                    small_window(painter, picture, &light);
                    let half = Rect::from_min_max(picture.center_top(), picture.max);
                    small_window(&painter.with_clip_rect(half), picture, &dark);
                }
            }
            let hot = response.hovered() || response.has_focus();
            let edge = if on {
                Stroke::new(2.5, p.accent)
            } else {
                Stroke::new(1.0, if hot { p.accent } else { p.line })
            };
            painter.rect_stroke(picture, CornerRadius::same(7), edge, StrokeKind::Outside);
            painter.text(
                pos2(rect.center().x, rect.bottom() - 13.0),
                Align2::CENTER_CENTER,
                name,
                TextStyle::Body.resolve(ui.style()),
                if on { p.title } else { p.muted },
            );
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *chosen = theme;
            }
        }
    });
}

/// SpiderCraft's window in a few strokes.
fn small_window(painter: &Painter, rect: Rect, p: &Palette) {
    let block = |x: f32, y: f32, w: f32, h: f32, round: u8, color: Color32| {
        let at = rect.min + vec2(x, y);
        painter.rect_filled(
            Rect::from_min_size(at, vec2(w, h)),
            CornerRadius::same(round),
            color,
        );
    };
    let (w, h) = (rect.width(), rect.height());
    painter.rect_filled(rect, CornerRadius::same(7), p.panel);
    block(8.0, 7.0, w - 60.0, 9.0, 3, p.sheet);
    block(w - 46.0, 7.0, 38.0, 9.0, 3, p.accent);
    block(0.0, 22.0, w, 1.0, 0, p.line);
    block(6.0, 28.0, 36.0, 9.0, 3, p.tint);
    for (i, width) in [24.0, 29.0, 20.0, 26.0].into_iter().enumerate() {
        block(10.0, 42.0 + 11.0 * i as f32, width, 4.0, 2, p.dim);
    }
    let bottom = h - 30.0;
    painter.rect_filled(
        Rect::from_min_size(rect.min + vec2(48.0, 28.0), vec2(w - 55.0, bottom)),
        CornerRadius::same(4),
        p.sheet,
    );
    block(54.0, 34.0, 44.0, 5.0, 2, p.title);
    for (i, (width, color)) in [
        (82.0, p.accent),
        (56.0, p.good),
        (34.0, p.notice),
        (18.0, p.bad),
    ]
    .into_iter()
    .enumerate()
    {
        block(54.0, 46.0 + 11.0 * i as f32, width, 5.0, 2, color);
    }
}

/// Round samples, a strip with every hue, and the way back.
pub fn accents(ui: &mut Ui, hue: &mut Option<u16>) {
    let p = theme::palette(ui);
    let dark = ui.visuals().dark_mode;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for (name, sample) in [
            (tr("Blue (standard)"), None),
            (tr("Turquoise"), Some(195)),
            (tr("Green"), Some(150)),
            (tr("Yellow"), Some(100)),
            (tr("Orange"), Some(60)),
            (tr("Red"), Some(25)),
            (tr("Pink"), Some(350)),
            (tr("Purple"), Some(300)),
        ] {
            let on = *hue == sample;
            let (rect, response) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name)
            });
            let (centre, painter) = (rect.center(), ui.painter());
            painter.circle_filled(centre, 11.0, theme::with_accent(dark, sample).accent);
            if on {
                painter.circle_stroke(centre, 14.5, Stroke::new(2.0, p.title));
            } else if response.hovered() || response.has_focus() {
                painter.circle_stroke(centre, 14.5, Stroke::new(1.0, p.muted));
            }
            if response.on_hover_text(name).clicked() {
                *hue = sample;
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        hue_strip(ui, hue, dark);
        ui.add_space(6.0);
        let back = egui::Button::new(tr("Use the standard colour"));
        if ui.add_enabled(hue.is_some(), back).clicked() {
            *hue = None;
        }
    });
}

/// A strip with every hue, to choose any colour.
pub(crate) fn hue_strip(ui: &mut Ui, hue: &mut Option<u16>, dark: bool) {
    let p = theme::palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(340.0, 26.0), Sense::click_and_drag());
    let mut now = hue.unwrap_or(STANDARD_HUE);
    if let Some(at) = response.interact_pointer_pos() {
        let part = ((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        now = (part * 359.0).round() as u16;
        *hue = Some(now);
    }
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    if response.has_focus() {
        // The arrows move the mark instead of going to the next control.
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        let step = ui.input(|i| {
            i.num_presses(Key::ArrowRight) as i32 - i.num_presses(Key::ArrowLeft) as i32
        });
        if step != 0 {
            now = (i32::from(now) + 3 * step).clamp(0, 359) as u16;
            *hue = Some(now);
        }
    }
    let about = tr("Any other colour");
    response.widget_info(|| egui::WidgetInfo::slider(true, f64::from(now), about));

    let strip = rect.shrink2(vec2(0.0, 7.0));
    let painter = ui.painter();
    // Two degrees a step; one shape each would show thin lines between them.
    let mut mesh = egui::Mesh::default();
    for i in 0..=180u16 {
        let color = theme::with_accent(dark, Some((i * 2).min(359))).accent;
        let x = strip.left() + strip.width() * f32::from(i) / 180.0;
        mesh.colored_vertex(pos2(x, strip.top()), color);
        mesh.colored_vertex(pos2(x, strip.bottom()), color);
        if i > 0 {
            let n = u32::from(i) * 2;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    painter.add(mesh);
    let edge = if response.has_focus() || response.hovered() {
        p.muted
    } else {
        p.line
    };
    painter.rect_stroke(
        strip,
        CornerRadius::ZERO,
        Stroke::new(1.0, edge),
        StrokeKind::Outside,
    );
    let x = strip.left() + strip.width() * f32::from(now) / 359.0;
    let mark: Pos2 = pos2(x, strip.center().y);
    painter.circle(
        mark,
        9.0,
        theme::with_accent(dark, Some(now)).accent,
        Stroke::new(2.5, p.title),
    );
    response
        .on_hover_text(about)
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
}
