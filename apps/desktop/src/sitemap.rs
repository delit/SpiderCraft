//! The sitemap tab: which pages belong in a sitemap, as a list or as the XML file itself, and a
//! way to save it.

use crate::app::{Action, App};
use crate::export::Report;
use crate::i18n::{fill, number, tr};
use crate::theme;
use crate::views;
use eframe::egui::{self, Ui};
use spidercraft_export::sitemap;

/// How many pages the XML shown on screen holds; the file holds them all.
const SHOWN_IN_XML: usize = 200;

#[derive(Default)]
pub struct State {
    /// Show the file itself instead of the list.
    pub xml: bool,
}

pub fn tab(app: &mut App, ui: &mut Ui) {
    app.want_site_map();
    let live = app.is_live();
    let exporting = app.exporting;
    let Some(open) = &app.open else { return };
    let Some(map) = open.site_map.clone() else {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(theme::muted(ui, tr("Reading the addresses…")));
        });
        return;
    };
    let pages: Vec<_> = map.sitemap_pages().collect();
    ui.add_space(4.0);
    let heading = fill(
        tr("{n} pages go in the sitemap"),
        &[("n", &number(pages.len() as u64))],
    );
    ui.label(theme::strong(heading).size(15.0));
    let why = theme::muted(
        ui,
        tr(
            "Pages on the website that answered 200, were read as HTML, can be indexed and don't name another address as the right one.",
        ),
    );
    ui.label(why.small());
    if live {
        ui.label(theme::muted(ui, tr("The list grows while the crawl goes on.")).small());
    }
    if pages.len() > sitemap::MAX_URLS {
        let text = fill(
            tr("A sitemap file holds at most {n} addresses, so the file has the first {n}."),
            &[("n", &number(sitemap::MAX_URLS as u64))],
        );
        ui.label(egui::RichText::new(text).color(theme::palette(ui).notice));
    }
    ui.add_space(8.0);
    let p = theme::palette(ui);
    let enabled = !pages.is_empty() && !exporting;
    let (back, color) = if enabled {
        (p.accent, p.on_accent)
    } else {
        (p.line, p.muted)
    };
    let text = theme::strong(tr("Export sitemap (XML)…"))
        .size(13.2)
        .color(color);
    let save = egui::Button::new((theme::save_sign(color), text))
        .fill(back)
        .stroke(egui::Stroke::NONE)
        .corner_radius(7)
        .min_size(egui::vec2(0.0, 37.0));
    if ui
        .add_enabled(enabled, save)
        .on_hover_text(tr("Save the sitemap as an XML file for search engines"))
        .clicked()
    {
        app.actions.push(Action::Export(Report::Sitemap));
    }
    ui.add_space(6.0);
    let state = &mut app.sitemap;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut state.xml, false, tr("Addresses"));
        ui.selectable_value(&mut state.xml, true, "XML");
    });
    ui.separator();
    if pages.is_empty() {
        theme::empty(ui, tr("No page can go in the sitemap yet."), "");
        return;
    }
    if state.xml {
        let shown = pages.len().min(SHOWN_IN_XML);
        let text = sitemap::xml(
            pages[..shown]
                .iter()
                .map(|n| (n.url.as_str(), n.last_modified.as_deref())),
        );
        if shown < pages.len() {
            let note = fill(
                tr("The first {n} are shown here. The file holds all of them."),
                &[("n", &number(shown as u64))],
            );
            ui.label(theme::muted(ui, note).small());
        }
        egui::ScrollArea::both()
            .id_salt("sitemap-xml")
            .auto_shrink(false)
            .show(ui, |ui| {
                let mut shown_text = text.as_str();
                ui.add(
                    egui::TextEdit::multiline(&mut shown_text)
                        .code_editor()
                        .desired_width(f32::INFINITY),
                )
                .accessible_name(tr("The sitemap as XML"));
            });
        return;
    }
    let row = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
    let actions = &mut app.actions;
    egui::ScrollArea::vertical()
        .id_salt("sitemap-list")
        .auto_shrink(false)
        .show_rows(ui, row, pages.len(), |ui, range| {
            for n in &pages[range] {
                let link = egui::Link::new(views::shorten(&n.url));
                ui.scope(|ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    if ui.add(link).on_hover_text(&n.url).clicked() {
                        actions.push(Action::GoTo(n.url.clone()));
                    }
                });
            }
        });
}
