//! Sliding the panels beside and below the table out of the way and back: a small button with
//! two arrows on each panel, and a thin strip with arrows that bring a hidden panel back.

use crate::theme;
use eframe::egui::{self, Align, Layout, Ui, vec2};

/// Which way the arrows point.
#[derive(Clone, Copy)]
pub enum Toward {
    Left,
    Right,
    Up,
    Down,
}

/// How wide or tall a hidden panel's strip is.
pub const STRIP: f32 = 32.0;

/// A button that is only two arrows; `label` is shown on hover and read by screen readers.
pub fn button(ui: &mut Ui, toward: Toward, label: &str) -> egui::Response {
    let p = theme::palette(ui);
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    let hot = enabled && (response.hovered() || response.has_focus());
    let painter = ui.painter();
    if hot {
        painter.rect_filled(rect, 5, p.tint);
    }
    let color = if hot { p.text } else { p.muted };
    // Drawn pointing left, then turned.
    let turn = |x: f32, y: f32| match toward {
        Toward::Left => vec2(x, y),
        Toward::Right => vec2(-x, y),
        Toward::Up => vec2(y, x),
        Toward::Down => vec2(y, -x),
    };
    let c = rect.center();
    for shift in [-3.0, 3.0] {
        let line = [(shift + 2.5, -4.5), (shift - 2.0, 0.0), (shift + 2.5, 4.5)]
            .map(|(x, y)| c + turn(x, y))
            .to_vec();
        painter.add(egui::Shape::line(line, egui::Stroke::new(1.6, color)));
    }
    response
        .on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The panel a hidden panel becomes: a strip with only the button that brings it back.
pub fn strip(panel: egui::Panel, ui: &Ui, across: bool) -> egui::Panel {
    let margin = if across {
        egui::Margin::symmetric(10, 4)
    } else {
        egui::Margin::symmetric(4, 8)
    };
    panel
        .resizable(false)
        .exact_size(STRIP)
        .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(margin))
}

/// Draws the button of a hidden panel. Returns true when it is pressed.
pub fn show_again(ui: &mut Ui, toward: Toward, label: &str) -> bool {
    match toward {
        Toward::Up | Toward::Down => {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                button(ui, toward, label).clicked()
            })
            .inner
        }
        Toward::Left | Toward::Right => {
            ui.vertical_centered(|ui| button(ui, toward, label).clicked())
                .inner
        }
    }
}
