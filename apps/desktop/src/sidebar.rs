//! The left column: every view with its number of addresses. The current view is unfolded and
//! shows its filters.

use crate::app::{Action, App};
use crate::fold::{self, Toward};
use crate::i18n::{number, tr};
use crate::segments;
use crate::theme;
use crate::views::{self, View};
use eframe::egui::{self, Align, IntoAtoms as _, Layout, RichText, Ui, vec2};
use spidercraft_store::{Class, Filter, Side};

pub fn show(app: &mut App, ui: &mut Ui) {
    let mut open = app.prefs.show_views;
    let mut flip = false;
    let hidden = fold::strip(egui::Panel::left("views-hidden"), ui, false);
    let shown = egui::Panel::left("views")
        .resizable(true)
        .default_size(236.0)
        .size_range(230.0..=420.0);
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
                    sides(app, ui);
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

/// Two switches of which at most one is on: every view then keeps to the website's own addresses,
/// or to those on other websites.
fn sides(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.x = 4.0;
    let now = app.prefs.side();
    for (side, name, hover) in [
        (
            Side::Internal,
            tr("Internal"),
            tr("Every view shows only addresses on the crawled website."),
        ),
        (
            Side::External,
            tr("External"),
            tr("Every view shows only addresses on other websites, and what is wrong with them."),
        ),
    ] {
        let mut on = now == side;
        let response = ui.toggle_value(&mut on, name).on_hover_text(hover);
        if response.clicked() {
            let side = if on { side } else { Side::Both };
            app.prefs.keep_to(side);
            // A view of pages has nothing from other websites.
            if !app.table.view.fits(side) {
                app.actions.push(Action::Show(View::All, Filter::None));
            }
        }
    }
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
    let word_hues = app.word_hues();
    let Some(open) = &app.open else { return };
    let p = theme::palette(ui);
    let overview = &open.snapshot.overview;
    let current = app.table.view;
    let side = app.prefs.side();
    let counts = &open.counts[side as usize];
    let segs = &open.snapshot.segments;
    for v in View::ALL {
        let hidden = app.prefs.hidden_views.contains(v.key()) || !v.fits(side);
        if v != current && hidden {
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
            .then(|| views::filter_count(v, &Filter::None, overview, counts, side, segs))
            .flatten()
            .map(number)
            .unwrap_or_default();
        // The summary has no number to tell that it is about a part of the addresses.
        let part = match side {
            Side::Internal => Some(tr("Internal")),
            Side::External => Some(tr("External")),
            Side::Both => None,
        };
        let name: egui::Atoms = match part.filter(|_| v == View::Summary) {
            Some(part) => {
                let part = theme::muted(ui, format!("({part})")).small();
                (name, part).into_atoms()
            }
            None => name.into_atoms(),
        };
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
                let word = match &f {
                    Filter::Search(n) => {
                        word_hues.get(*n as usize).map(|h| segments::color(ui, *h))
                    }
                    _ => None,
                };
                let count = views::filter_count(v, &f, overview, counts, side, segs);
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
                        Filter::Search(_) => word.unwrap_or(p.text),
                        Filter::Segment(n) => segments::color(ui, app.segments.hue(*n as usize)),
                        _ => p.text,
                    };
                    number.color(color)
                };
                // Room for the word's dot.
                let name = match word {
                    Some(_) => theme::indented(ui, &text, empty.then_some(p.muted), 14.0),
                    None => name.into(),
                };
                let button = egui::Button::selectable(app.table.filter == f, name)
                    .right_text(number)
                    .truncate()
                    .min_size(vec2(ui.available_width(), 23.0));
                let response = ui.add(button);
                if let Some(color) = word {
                    let x = response.rect.left() + ui.spacing().button_padding.x + 4.0;
                    let at = egui::pos2(x, response.rect.center().y);
                    ui.painter().circle_filled(at, 4.0, color);
                }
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
                let codes = views::codes_of(v, class, overview, side);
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
