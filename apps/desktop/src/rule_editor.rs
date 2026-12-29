//! The rules of a segment, in the settings: groups of rules, where an address is in the segment
//! when every rule of one group holds. Each rule looks at one fact about the address, such as its
//! title or its response code.

use crate::i18n::tr;
use crate::segments::{Field, Kind, Op, Rule};
use crate::settings::remove_button;
use crate::theme;
use eframe::egui::{self, Align, Layout, Ui};

/// The rules of one segment, below its other fields.
pub fn rules(ui: &mut Ui, groups: &mut Vec<Vec<Rule>>) {
    let p = theme::palette(ui);
    if groups.is_empty() {
        groups.push(vec![Rule::default()]);
    }
    let help = theme::muted(
        ui,
        tr("An address belongs to the segment when every rule in one of the groups holds."),
    );
    ui.label(help.small());
    ui.add_space(4.0);
    let mut remove_group = None;
    let many = groups.len() > 1;
    for (g, group) in groups.iter_mut().enumerate() {
        if g > 0 {
            ui.label(theme::strong(tr("or")).color(p.muted));
        }
        ui.push_id(("group", g), |ui| {
            egui::Frame::new()
                .fill(p.panel)
                .stroke(egui::Stroke::new(1.0, p.line))
                .corner_radius(8)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let mut remove = None;
                    for (i, rule) in group.iter_mut().enumerate() {
                        if i > 0 {
                            let and = theme::muted(ui, tr("and"));
                            ui.label(and.small());
                        }
                        ui.push_id(i, |ui| {
                            if one_rule(ui, rule) {
                                remove = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove {
                        group.remove(i);
                    }
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button(tr("Add a rule"))
                            .on_hover_text(tr("Another rule that must hold as well"))
                            .clicked()
                        {
                            group.push(Rule::default());
                        }
                        if many {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button(tr("Remove the group")).clicked() {
                                    remove_group = Some(g);
                                }
                            });
                        }
                    });
                });
        });
    }
    if let Some(g) = remove_group {
        groups.remove(g);
    }
    // A group whose last rule was removed goes too; one empty rule is always left to fill in.
    groups.retain(|g| !g.is_empty());
    if groups.is_empty() {
        groups.push(vec![Rule::default()]);
    }
    ui.add_space(6.0);
    if ui
        .button(tr("Add another group"))
        .on_hover_text(tr(
            "An address that meets all the rules of either group is in the segment",
        ))
        .clicked()
    {
        groups.push(vec![Rule::default()]);
    }
}

/// One rule on a line: what it looks at, how it compares, the value, capital letters and
/// removing it. Returns true if it should be removed.
fn one_rule(ui: &mut Ui, r: &mut Rule) -> bool {
    let mut remove = false;
    ui.horizontal(|ui| {
        field_choice(ui, &mut r.field);
        let kind = r.field.kind();
        let ops = Op::for_kind(kind);
        if !ops.contains(&r.op) {
            r.op = ops[0];
        }
        egui::ComboBox::from_id_salt("op")
            .selected_text(r.op.name())
            .width(180.0)
            .height(320.0)
            .show_ui(ui, |ui| {
                for op in ops {
                    ui.selectable_value(&mut r.op, *op, op.name());
                }
            })
            .response
            .accessible_name(tr("How to compare"));
        let valued = !matches!(r.op, Op::Empty | Op::NotEmpty);
        match kind {
            Kind::YesNo => {
                if r.value != "yes" && r.value != "no" {
                    r.value = "yes".into();
                }
                ui.spacing_mut().item_spacing.x = 2.0;
                for (value, name) in [("yes", tr("Yes")), ("no", tr("No"))] {
                    if ui
                        .add(egui::Button::selectable(r.value == value, name))
                        .clicked()
                    {
                        r.value = value.into();
                    }
                }
            }
            _ if valued => {
                let width = (ui.available_width() - 76.0).clamp(100.0, 360.0);
                let hint = if kind == Kind::Number {
                    tr("A number")
                } else {
                    tr("Value")
                };
                ui.add(
                    egui::TextEdit::singleline(&mut r.value)
                        .id_salt("value")
                        .hint_text(hint)
                        .desired_width(width),
                )
                .accessible_name(tr("Value"));
            }
            _ => {}
        }
        if kind == Kind::Text && valued {
            let hint = if r.case {
                tr("Capital letters must be the same")
            } else {
                tr("Capital letters don't matter")
            };
            if ui
                .add(egui::Button::selectable(r.case, "Aa"))
                .on_hover_text(hint)
                .accessible_name(tr("Same capital letters"))
                .clicked()
            {
                r.case = !r.case;
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            remove = remove_button(ui);
        });
    });
    remove
}

/// The fact a rule looks at, from a list that can be searched.
fn field_choice(ui: &mut Ui, field: &mut Field) {
    let id = ui.make_persistent_id("field-search");
    let mut find: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let opened: bool = ui.data(|d| d.get_temp(id.with("open"))).unwrap_or(false);
    let inner = egui::ComboBox::from_id_salt("field")
        .selected_text(field.name())
        .width(200.0)
        .height(340.0)
        .show_ui(ui, |ui| {
            let search = ui
                .add(
                    egui::TextEdit::singleline(&mut find)
                        .id_salt("find-fact")
                        .hint_text(tr("Find a fact"))
                        .prefix(theme::search_sign())
                        .desired_width(f32::INFINITY),
                )
                .accessible_name(tr("Find a fact"));
            if !opened {
                search.request_focus();
            }
            ui.add_space(4.0);
            let want = find.trim().to_lowercase();
            for f in Field::ALL {
                if want.is_empty() || f.name().to_lowercase().contains(&want) {
                    ui.selectable_value(field, f, f.name());
                }
            }
        });
    let open = inner.inner.is_some();
    ui.data_mut(|d| {
        d.insert_temp(id.with("open"), open);
        // The search starts empty each time the list opens.
        d.insert_temp(id, if open { find } else { String::new() });
    });
    inner.response.accessible_name(tr("What the rule looks at"));
}
