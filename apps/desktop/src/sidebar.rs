//! The left column: every view with its number of addresses. The current view is unfolded and
//! shows its filters.

use crate::app::{Action, App};
use crate::fold::{self, Toward};
use crate::i18n::{number, tr};
use crate::segments;
use crate::theme;
use crate::views::{self, View};
use eframe::egui::{self, Align, Layout, RichText, Ui, vec2};
use spidercraft_store::{Class, Filter};

pub fn show(app: &mut App, ui: &mut Ui) {
    let mut open = app.prefs.show_views;
    let mut flip = false;
    let hidden = fold::strip(egui::Panel::left("views-hidden"), ui, false);
    let shown = egui::Panel::left("views")
        .resizable(true)
        .default_size(236.0)
        .size_range(170.0..=420.0);
    egui::Panel::show_switched(ui, &mut open, hidden, shown, |ui, expanded| {
        if !expanded {
            // At the bottom, where the button that hid the panel was.
            flip = ui
                .with_layout(Layout::bottom_up(Align::Center), |ui| {
                    fold::button(ui, Toward::Right, tr("Show the views")).clicked()
                })
                .inner;
            return;
        }
        egui::Panel::bottom("views-foot")
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 6)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    choose(app, ui);
                    let only = &mut app.prefs.only_internal;
                    ui.toggle_value(only, tr("Only internal")).on_hover_text(tr(
                        "Every view shows only addresses on the crawled website.",
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        flip = fold::button(ui, Toward::Left, tr("Hide the views")).clicked();
                    });
                });
            });
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space(6.0);
                list(app, ui);
                ui.add_space(6.0);
            });
    });
    app.prefs.show_views = open != flip;
}

fn choose(app: &mut App, ui: &mut Ui) {
    let menu = egui::containers::menu::MenuButton::new(theme::list_sign()).config(
        egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
    );
    let (response, _) = menu.ui(ui, |ui| {
        if ui
            .add_enabled(
                !app.prefs.hidden_views.is_empty(),
                egui::Button::new(tr("Show all")),
            )
            .clicked()
        {
            app.prefs.hidden_views.clear();
        }
        ui.separator();
        for v in View::ALL {
            let mut on = !app.prefs.hidden_views.contains(v.key());
            if ui
                .add_enabled(v != app.table.view, egui::Checkbox::new(&mut on, v.name()))
                .changed()
            {
                if on {
                    app.prefs.hidden_views.remove(v.key());
                } else {
                    app.prefs.hidden_views.insert(v.key().into());
                }
            }
        }
    });
    response
        .accessible_name(tr("Choose views"))
        .on_hover_text(tr("Choose views"));
}

fn list(app: &mut App, ui: &mut Ui) {
    let Some(open) = &app.open else { return };
    let p = theme::palette(ui);
    let overview = &open.snapshot.overview;
    let current = app.table.view;
    let internal = app.prefs.only_internal;
    let counts = if internal {
        &open.internal_counts
    } else {
        &open.counts
    };
    let segs = &open.snapshot.segments;
    for v in View::ALL {
        if v != current && app.prefs.hidden_views.contains(v.key()) {
            continue;
        }
        // Segments are listed once there are some.
        if v == View::Segments && v != current && app.segments.is_empty() {
            continue;
        }
        let selected = v == current && app.table.filter == Filter::None;
        let name = if v == current {
            theme::strong(v.name())
        } else {
            RichText::new(v.name())
        };
        // A view that opens on an overview has no list to count.
        let count = (!v.is_overview(&Filter::None))
            .then(|| views::filter_count(v, &Filter::None, overview, counts, internal, segs))
            .flatten()
            .map(number)
            .unwrap_or_default();
        let button = egui::Button::selectable(selected, name)
            .right_text(RichText::new(&count).color(p.muted))
            .truncate()
            .min_size(vec2(ui.available_width(), 25.0));
        let response = ui.add(button);
        if theme::whole_on_hover(ui, response, v.name(), &count).clicked() {
            app.actions.push(Action::Show(v, Filter::None));
        }
        if v != current {
            continue;
        }
        ui.indent(("filters", v.key()), |ui| {
            for f in v.filters(overview, app.segments.len()) {
                let count = views::filter_count(v, &f, overview, counts, internal, segs);
                let off = matches!(&f, Filter::Check(id)
                    if open.snapshot.checks.iter().any(|c| c.check_id == *id && !c.enabled));
                let empty = count == Some(0);
                let text = views::filter_name(&f, &overview.searches, &app.segments);
                let mut name = RichText::new(&text);
                if empty {
                    name = name.color(p.muted);
                }
                let right = if off {
                    tr("off").to_string()
                } else {
                    count.map(number).unwrap_or_default()
                };
                let number = if off {
                    RichText::new(&right).color(p.muted)
                } else {
                    let number = RichText::new(&right);
                    let color = match &f {
                        _ if empty => p.muted,
                        Filter::Class(c) if *c != Class::Ok => theme::class_color(&p, *c),
                        Filter::Segment(n) => segments::color(ui, app.segments.hue(*n as usize)),
                        _ => p.text,
                    };
                    number.color(color)
                };
                let button = egui::Button::selectable(app.table.filter == f, name)
                    .right_text(number)
                    .truncate()
                    .min_size(vec2(ui.available_width(), 23.0));
                let response = ui.add(button);
                if theme::whole_on_hover(ui, response, &text, &right).clicked() {
                    app.actions.push(Action::Show(v, f.clone()));
                }
                // The kind of answer that is shown opens into its response codes, such as 404.
                let Filter::Class(class) = f else { continue };
                let chosen = match &app.table.filter {
                    Filter::Class(c) => *c == class,
                    Filter::Code(code) => Class::of_code(*code) == class,
                    _ => false,
                };
                let codes = views::codes_of(v, class, overview, internal);
                if !chosen || codes.is_empty() {
                    continue;
                }
                ui.indent(("codes", class as u8), |ui| {
                    for (code, n) in codes {
                        let name = views::code_name(code, &overview.codes);
                        let right = crate::i18n::number(n);
                        let button = egui::Button::selectable(
                            app.table.filter == Filter::Code(code),
                            name.as_str(),
                        )
                        .right_text(RichText::new(&right).color(p.muted))
                        .truncate()
                        .min_size(vec2(ui.available_width(), 23.0));
                        let response = ui.add(button);
                        if theme::whole_on_hover(ui, response, &name, &right).clicked() {
                            app.actions.push(Action::Show(v, Filter::Code(code)));
                        }
                    }
                });
            }
        });
        ui.add_space(4.0);
    }
}
