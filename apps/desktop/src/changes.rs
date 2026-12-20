//! "Changes since the last crawl": the open crawl compared with an earlier crawl of the same
//! website, read in the background.

use crate::app::{Action, App, Event};
use crate::dashboard;
use crate::i18n::{fill, number, tr};
use crate::theme;
use crate::views;
use eframe::egui::{self, Ui};
use spidercraft_export::{Book, Cell};
use spidercraft_store::{CrawlInfo, CrawlState, Store};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use url::Url;

/// Rows shown in one list; the rest are counted.
const MAX_SHOWN: usize = 300;

/// An earlier crawl of the same website.
#[derive(Debug, Clone, PartialEq)]
pub struct Earlier {
    pub path: PathBuf,
    pub started_at: String,
    pub finished: bool,
}

/// An address whose answer, title or indexing changed: before and now.
#[derive(Debug, Clone, PartialEq)]
pub struct Changed {
    pub url: String,
    pub before: String,
    pub now: String,
}

/// One check whose findings changed.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckChange {
    pub id: String,
    pub new: Vec<String>,
    pub fixed: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Diff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub code: Vec<Changed>,
    pub title: Vec<Changed>,
    pub indexable: Vec<Changed>,
    /// `None` when either crawl hasn't been checked.
    pub checks: Option<Vec<CheckChange>>,
}

/// What the background work found.
#[derive(Debug, Clone)]
pub struct Found {
    /// The open crawl it is about.
    pub of: PathBuf,
    pub earlier: Vec<Earlier>,
    /// Compared with the first of `earlier`, or the one chosen.
    pub against: Option<PathBuf>,
    pub diff: Option<Diff>,
}

#[derive(Default)]
pub struct State {
    /// The crawl chosen to compare with; the latest earlier one when `None`.
    pub chosen: Option<PathBuf>,
    asked: Option<(PathBuf, Option<PathBuf>, String)>,
    pub busy: bool,
    pub found: Option<Result<Found, String>>,
    /// The list a click on its card asked to open, for the next frame.
    pub unfold: Option<&'static str>,
}

/// The website a crawl is of: its host and port.
fn site_of(start: &str) -> Option<String> {
    let u = Url::parse(start).ok()?;
    Some(format!("{}:{}", u.host_str()?, u.port_or_known_default()?))
}

/// Earlier crawls of the same website, newest first.
pub(crate) fn earlier_crawls(dir: &Path, now: &CrawlInfo, path: &Path) -> Vec<Earlier> {
    let site = site_of(&now.start);
    let mut out: Vec<Earlier> = spidercraft_core::files::stored_crawls(dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p != path)
        .filter_map(|p| {
            let (info, _, _) = Store::peek(&p).ok()?;
            (info.mode == now.mode
                && site_of(&info.start) == site
                && info.started_at < now.started_at)
                .then(|| Earlier {
                    path: p,
                    started_at: info.started_at,
                    finished: info.state == CrawlState::Finished,
                })
        })
        .collect();
    out.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    out
}

struct Facts {
    rows: BTreeMap<String, (String, Option<String>, Option<bool>)>,
    findings: Option<BTreeMap<String, BTreeSet<String>>>,
}

fn facts_of(path: &Path) -> anyhow::Result<Facts> {
    let store = Store::open(path)?;
    let rows = store
        .url_report()?
        .into_iter()
        .map(|r| {
            let answer = match r.status {
                Some(s) => s.to_string(),
                None => views::outcome_name(&r.outcome).to_string(),
            };
            (r.url, (answer, r.title, r.indexable))
        })
        .collect();
    let findings = match store.audit_info()? {
        None => None,
        Some(_) => {
            let mut all: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            store.for_each_finding(None, |f| {
                all.entry(f.check_id).or_default().insert(f.url);
                Ok(())
            })?;
            Some(all)
        }
    };
    Ok(Facts { rows, findings })
}

fn yes_no(v: Option<bool>) -> String {
    match v {
        Some(true) => tr("Yes").into(),
        Some(false) => tr("No").into(),
        None => "–".into(),
    }
}

/// What changed from `before` to `now`.
pub fn compare(now: &Path, before: &Path) -> anyhow::Result<Diff> {
    let (a, b) = (facts_of(before)?, facts_of(now)?);
    let mut d = Diff::default();
    for (url, (answer, title, indexable)) in &b.rows {
        let Some((was, old_title, old_indexable)) = a.rows.get(url) else {
            d.added.push(url.clone());
            continue;
        };
        let change = |before: String, now: String| Changed {
            url: url.clone(),
            before,
            now,
        };
        if was != answer {
            d.code.push(change(was.clone(), answer.clone()));
        }
        if old_title != title {
            let text = |t: &Option<String>| t.clone().unwrap_or_else(|| "–".into());
            d.title.push(change(text(old_title), text(title)));
        }
        if old_indexable != indexable {
            d.indexable
                .push(change(yes_no(*old_indexable), yes_no(*indexable)));
        }
    }
    d.removed = a
        .rows
        .keys()
        .filter(|u| !b.rows.contains_key(*u))
        .cloned()
        .collect();
    if let (Some(fa), Some(fb)) = (&a.findings, &b.findings) {
        let empty = BTreeSet::new();
        let ids: BTreeSet<&String> = fa.keys().chain(fb.keys()).collect();
        let mut checks = Vec::new();
        for id in ids {
            let (was, is) = (fa.get(id).unwrap_or(&empty), fb.get(id).unwrap_or(&empty));
            // A page that is gone has not been fixed; it is just not there.
            let new: Vec<String> = is.difference(was).cloned().collect();
            let fixed: Vec<String> = was
                .difference(is)
                .filter(|u| b.rows.contains_key(*u))
                .cloned()
                .collect();
            if !new.is_empty() || !fixed.is_empty() {
                checks.push(CheckChange {
                    id: id.clone(),
                    new,
                    fixed,
                });
            }
        }
        d.checks = Some(checks);
    }
    Ok(d)
}

/// Ask for the comparison when what is open, chosen or checked has changed.
fn want(app: &mut App) {
    let Some(open) = &app.open else { return };
    let ran = open
        .snapshot
        .audit
        .as_ref()
        .map_or(String::new(), |a| a.ran_at.clone());
    let key = (open.path.clone(), app.changes.chosen.clone(), ran);
    if app.changes.busy || app.changes.asked.as_ref() == Some(&key) || app.is_live() {
        return;
    }
    app.changes.asked = Some(key);
    app.changes.busy = true;
    let (path, info) = (open.path.clone(), open.snapshot.info.clone());
    let (dir, chosen) = (app.paths.crawls.clone(), app.changes.chosen.clone());
    app.jobs.run(move || {
        let earlier = earlier_crawls(&dir, &info, &path);
        let against = chosen
            .filter(|c| earlier.iter().any(|e| &e.path == c))
            .or_else(|| earlier.first().map(|e| e.path.clone()));
        let diff = match &against {
            Some(b) => match compare(&path, b) {
                Ok(d) => Some(d),
                Err(e) => return Event::Changes(Err(format!("{e:#}"))),
            },
            None => None,
        };
        Event::Changes(Ok(Found {
            of: path,
            earlier,
            against,
            diff,
        }))
    });
}

fn date(started_at: &str) -> String {
    started_at
        .replace('T', " ")
        .trim_end_matches('Z')
        .to_string()
}

pub fn show(app: &mut App, ui: &mut Ui) {
    want(app);
    egui::CentralPanel::default_margins().show(ui, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let room = egui::Margin {
                    left: 10,
                    right: 22,
                    top: 4,
                    bottom: 12,
                };
                egui::Frame::new()
                    .inner_margin(room)
                    .show(ui, |ui| body(app, ui));
            });
    });
}

fn body(app: &mut App, ui: &mut Ui) {
    let title = theme::palette(ui).title;
    ui.label(
        theme::strong(tr("Changes since the last crawl"))
            .size(20.0)
            .color(title),
    );
    ui.add_space(6.0);
    if app.is_live() {
        ui.label(tr("The comparison is made when the crawl is done."));
        return;
    }
    let found = match &app.changes.found {
        Some(Ok(f)) if app.open.as_ref().is_some_and(|o| o.path == f.of) => f.clone(),
        Some(Err(why)) if !app.changes.busy => {
            ui.label(fill(
                tr("The crawls could not be compared: {why}"),
                &[("why", why)],
            ));
            return;
        }
        _ => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Comparing with the last crawl…"));
            });
            return;
        }
    };
    let (Some(against), Some(diff)) = (&found.against, &found.diff) else {
        ui.label(tr(
            "There is no earlier crawl of this website to compare with. Crawl it again later to see what has changed.",
        ));
        return;
    };
    ui.horizontal(|ui| {
        choose(app, ui, &found, against);
        ui.add_space(12.0);
        let export = egui::Button::new((crate::bar::export_sign(), tr("Export…")));
        if ui
            .add_enabled(!app.exporting, export)
            .on_hover_text(tr("Save every change as a file for spreadsheets (Ctrl+E)"))
            .clicked()
        {
            app.actions
                .push(Action::Export(crate::export::Report::Changes));
        }
    });
    ui.add_space(10.0);
    if let Some(id) = figures(ui, diff) {
        app.changes.unfold = Some(id);
    }
    lists(app, ui, diff);
}

/// The earlier crawl to compare with.
fn choose(app: &mut App, ui: &mut Ui, found: &Found, against: &Path) {
    let name = |e: &Earlier| {
        if e.finished {
            date(&e.started_at)
        } else {
            fill(
                tr("{date} (not finished)"),
                &[("date", &date(&e.started_at))],
            )
        }
    };
    let current = found
        .earlier
        .iter()
        .find(|e| e.path == against)
        .map(name)
        .unwrap_or_default();
    ui.label(tr("Compared with the crawl from"));
    egui::ComboBox::from_id_salt("changes-against")
        .selected_text(current)
        .show_ui(ui, |ui| {
            for e in &found.earlier {
                if ui.selectable_label(e.path == against, name(e)).clicked() {
                    app.changes.chosen = Some(e.path.clone());
                }
            }
        });
}

/// The cards of the changes; a click on one opens its list below. Returns the list to open.
fn figures(ui: &mut Ui, d: &Diff) -> Option<&'static str> {
    let p = theme::palette(ui);
    let (new, fixed) = d.checks.as_ref().map_or((0, 0), |c| {
        (
            c.iter().map(|c| c.new.len()).sum::<usize>(),
            c.iter().map(|c| c.fixed.len()).sum::<usize>(),
        )
    });
    let cards: [(usize, &str, egui::Color32, &'static str); 7] = [
        (d.added.len(), tr("New addresses"), p.title, "added"),
        (d.removed.len(), tr("Addresses gone"), p.title, "removed"),
        (d.code.len(), tr("Answer changed"), p.title, "code"),
        (d.title.len(), tr("Title changed"), p.title, "title"),
        (
            d.indexable.len(),
            tr("Indexing changed"),
            p.title,
            "indexable",
        ),
        (new, tr("New findings"), p.bad, "checks"),
        (fixed, tr("Findings fixed"), p.good, "checks"),
    ];
    let width = 170.0;
    let mut open = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
        for (n, name, color, id) in cards {
            if dashboard::plain_card(ui, width, &number(n as u64), name, color) && n > 0 {
                open = Some(id);
            }
        }
    });
    open
}

fn address(app: &mut App, ui: &mut Ui, url: &str, here: bool) {
    if here {
        if ui.link(url).clicked() {
            app.actions.push(Action::GoTo(url.to_string()));
        }
    } else {
        ui.label(url);
    }
}

fn more(ui: &mut Ui, total: usize) {
    if total > MAX_SHOWN {
        ui.label(theme::muted(
            ui,
            fill(
                tr("and {n} more"),
                &[("n", &number((total - MAX_SHOWN) as u64))],
            ),
        ));
    }
}

/// A list that can be opened and closed; `unfold` opens it and brings it into view.
fn section(
    ui: &mut Ui,
    id: &str,
    unfold: Option<&str>,
    title: &str,
    n: usize,
    add: impl FnOnce(&mut Ui),
) {
    if n == 0 {
        return;
    }
    ui.add_space(8.0);
    let asked = unfold == Some(id);
    let shown =
        egui::CollapsingHeader::new(theme::strong(format!("{title} ({})", number(n as u64))))
            .id_salt(id)
            .open(asked.then_some(true))
            .show(ui, add);
    if asked {
        shown.header_response.scroll_to_me(Some(egui::Align::TOP));
    }
}

fn lists(app: &mut App, ui: &mut Ui, d: &Diff) {
    let unfold = app.changes.unfold.take();
    section(
        ui,
        "added",
        unfold,
        tr("New addresses"),
        d.added.len(),
        |ui| {
            for u in d.added.iter().take(MAX_SHOWN) {
                address(app, ui, u, true);
            }
            more(ui, d.added.len());
        },
    );
    section(
        ui,
        "removed",
        unfold,
        tr("Addresses gone"),
        d.removed.len(),
        |ui| {
            for u in d.removed.iter().take(MAX_SHOWN) {
                address(app, ui, u, false);
            }
            more(ui, d.removed.len());
        },
    );
    for (id, title, list) in [
        ("code", tr("Answer changed"), &d.code),
        ("title", tr("Title changed"), &d.title),
        ("indexable", tr("Indexing changed"), &d.indexable),
    ] {
        section(ui, id, unfold, title, list.len(), |ui| {
            egui::Grid::new(format!("changes-{id}"))
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    for c in list.iter().take(MAX_SHOWN) {
                        address(app, ui, &c.url, true);
                        ui.label(format!("{} → {}", c.before, c.now));
                        ui.end_row();
                    }
                });
            more(ui, list.len());
        });
    }
    match &d.checks {
        None => {
            ui.add_space(8.0);
            ui.label(theme::muted(
                ui,
                tr("Findings are compared once both crawls have been checked."),
            ));
        }
        Some(checks) => {
            let total = checks.len();
            section(ui, "checks", unfold, tr("Findings"), total, |ui| {
                for c in checks {
                    let name = views::check_name(&c.id);
                    let head = fill(
                        tr("{name}: {new} new, {fixed} fixed"),
                        &[
                            ("name", name),
                            ("new", &number(c.new.len() as u64)),
                            ("fixed", &number(c.fixed.len() as u64)),
                        ],
                    );
                    egui::CollapsingHeader::new(head)
                        .id_salt(("changes-check", &c.id))
                        .show(ui, |ui| {
                            for (label, list) in [(tr("New"), &c.new), (tr("Fixed"), &c.fixed)] {
                                if list.is_empty() {
                                    continue;
                                }
                                ui.label(theme::strong(label));
                                for u in list.iter().take(MAX_SHOWN) {
                                    address(app, ui, u, true);
                                }
                                more(ui, list.len());
                            }
                        });
                }
            });
        }
    }
}

/// The comparison for the open crawl, once it is ready.
pub fn diff(app: &App) -> Option<&Diff> {
    match &app.changes.found {
        Some(Ok(f)) if app.open.as_ref().is_some_and(|o| o.path == f.of) => f.diff.as_ref(),
        _ => None,
    }
}

/// Every change as a row of a table, for the export. Returns the number of rows.
pub fn write(d: &Diff, mut book: Book) -> anyhow::Result<u64> {
    let header = [
        tr("Change"),
        tr("Address"),
        tr("Check"),
        tr("Before"),
        tr("Now"),
    ];
    book.header(header.iter().map(|h| h.to_string()).collect())?;
    let cell = |s: &str| {
        if s.is_empty() {
            Cell::Empty
        } else {
            Cell::Text(s.to_string())
        }
    };
    let mut row = |kind: &str, url: &str, check: &str, before: &str, now: &str| {
        book.row(vec![
            cell(kind),
            cell(url),
            cell(check),
            cell(before),
            cell(now),
        ])
    };
    for u in &d.added {
        row(tr("New address"), u, "", "", "")?;
    }
    for u in &d.removed {
        row(tr("Address gone"), u, "", "", "")?;
    }
    for (kind, list) in [
        (tr("Answer changed"), &d.code),
        (tr("Title changed"), &d.title),
        (tr("Indexing changed"), &d.indexable),
    ] {
        for c in list {
            row(kind, &c.url, "", &c.before, &c.now)?;
        }
    }
    for c in d.checks.iter().flatten() {
        let name = views::check_name(&c.id);
        for u in &c.new {
            row(tr("New finding"), u, name, "", "")?;
        }
        for u in &c.fixed {
            row(tr("Finding fixed"), u, name, "", "")?;
        }
    }
    book.finish()
}

/// Note what came back from the background.
pub fn take(app: &mut App, found: Result<Found, String>) {
    app.changes.busy = false;
    app.changes.found = Some(found);
}

#[cfg(test)]
mod tests {
    use super::site_of;

    #[test]
    fn the_same_website_is_the_same_host_and_port() {
        assert_eq!(site_of("https://a.test/x/"), site_of("https://a.test/"));
        assert_ne!(site_of("https://a.test/"), site_of("http://a.test/"));
        assert_ne!(site_of("https://a.test/"), site_of("https://b.a.test/"));
    }
}
