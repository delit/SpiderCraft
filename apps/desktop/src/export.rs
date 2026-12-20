//! Saving what is on screen, and reports about the whole crawl, as Excel or CSV files.

use crate::app::{Action, App, Event};
use crate::detail;
use crate::findings;
use crate::i18n::{self, fill, tr};
use crate::prefs::{self, FileType};
use crate::reader::write_view;
use crate::views;
use anyhow::{Context, Result};
use eframe::egui::{self, Ui};
use spidercraft_core::rules::Lang;
use spidercraft_export::{self as reports, Book, Findings, InUse, Links, Names, Style};
use spidercraft_store::{Filter, Leave, LinkSide, Store, UrlCol};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

/// One kind of fact about addresses, as in the tabs below the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Findings,
    LinksIn,
    LinksOut,
    Images,
    Headers,
    Words,
}

impl Part {
    pub const ALL: [Part; 6] = [
        Part::LinksIn,
        Part::LinksOut,
        Part::Images,
        Part::Findings,
        Part::Headers,
        Part::Words,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Part::Findings => tr("Findings"),
            Part::LinksIn => tr("Inlinks"),
            Part::LinksOut => tr("Outlinks"),
            Part::Images => tr("Images"),
            Part::Headers => tr("Response headers"),
            Part::Words => tr("Words and phrases"),
        }
    }
}

/// The addresses a report is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    /// The one shown in the lower pane.
    This,
    Selected,
    /// Every address in the table on screen.
    View,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    /// The table on screen.
    View,
    /// The selected rows of the table on screen.
    Selection,
    Of {
        part: Part,
        whose: Whose,
        /// Only links whose target failed.
        broken_only: bool,
        /// Links out left out by where they sit on the page.
        leave: Leave,
    },
    /// The HTML of the address shown in the lower pane.
    Source,
    Findings,
    FindingSummary,
    BrokenLinks,
    RedirectChains,
    Links,
    Addresses,
    Words,
    WordCounts,
    /// The pages that belong in a sitemap, as XML.
    Sitemap,
    /// What changed since the crawl it was compared with.
    Changes,
}

impl Report {
    /// The reports about the whole crawl, for the menu.
    pub const WHOLE: [Report; 9] = [
        Report::Findings,
        Report::FindingSummary,
        Report::BrokenLinks,
        Report::RedirectChains,
        Report::Links,
        Report::Addresses,
        Report::Words,
        Report::WordCounts,
        Report::Sitemap,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Report::View => tr("This view"),
            Report::Selection => tr("Selected rows"),
            Report::Of { part, .. } => part.name(),
            Report::Source => tr("Source"),
            Report::Findings => tr("All findings"),
            Report::FindingSummary => tr("Summary of findings"),
            Report::BrokenLinks => tr("Broken links"),
            Report::RedirectChains => tr("Redirects"),
            Report::Links => tr("All links"),
            Report::Addresses => tr("All addresses with every column"),
            Report::Words => tr("Words and phrases with the text around them"),
            Report::WordCounts => tr("Words and phrases counted per page"),
            Report::Sitemap => tr("Sitemap (XML)"),
            Report::Changes => tr("Changes since the last crawl"),
        }
    }

    fn part(self) -> Option<Part> {
        match self {
            Report::Of { part, .. } => Some(part),
            Report::Findings | Report::FindingSummary => Some(Part::Findings),
            Report::BrokenLinks | Report::Links => Some(Part::LinksOut),
            Report::Words | Report::WordCounts => Some(Part::Words),
            _ => None,
        }
    }
}

/// What the open crawl has to export.
#[derive(Debug, Clone, Copy, Default)]
pub struct Has {
    pub checks: bool,
    pub words: bool,
}

impl Has {
    pub fn of(app: &App) -> Has {
        app.open.as_ref().map_or(Has::default(), |o| Has {
            checks: o.snapshot.audit.is_some(),
            words: !o.snapshot.overview.searches.is_empty(),
        })
    }

    pub fn can(self, r: Report) -> bool {
        match r.part() {
            Some(Part::Findings) => self.checks,
            Some(Part::Words) => self.words,
            _ => self.checks || r != Report::RedirectChains,
        }
    }
}

/// Menu entries for everything that can be exported about some addresses.
pub fn parts_menu(ui: &mut Ui, whose: Whose, has: Has, actions: &mut Vec<Action>) {
    for part in Part::ALL {
        let report = Report::Of {
            part,
            whose,
            broken_only: false,
            leave: Leave::default(),
        };
        if ui
            .add_enabled(has.can(report), egui::Button::new(part.name()))
            .clicked()
        {
            actions.push(Action::Export(report));
        }
    }
}

/// Everything needed to write a report without the window.
pub struct Job {
    pub crawl: PathBuf,
    pub report: Report,
    pub ids: Vec<i64>,
    /// What the table was filtered on.
    pub about: Filter,
    pub columns: Vec<UrlCol>,
    pub segments: std::sync::Arc<crate::segments::Matcher>,
    /// For files whose names don't tell.
    pub file_type: FileType,
    pub delimiter: u8,
    pub lang: Lang,
    pub title: String,
    /// For [`Report::Changes`]: the comparison on screen.
    pub changes: Option<crate::changes::Diff>,
}

/// Columns and words in the language of the window.
struct Shown(Report);

impl Names for Shown {
    fn column(&self, key: &str) -> String {
        let links = matches!(
            self.0.part(),
            Some(Part::LinksIn | Part::LinksOut | Part::Images)
        );
        if self.0 == Report::Addresses
            && let Some(c) = UrlCol::from_key(key)
        {
            return views::exported_name(c).into();
        }
        match key {
            "internal" => tr("Internal"),
            "check" => tr("Check"),
            "name" => tr("Finding"),
            "type" if links => tr("Kind"),
            "type" => tr("Type"),
            "priority" => tr("Priority"),
            "detail" => tr("What was found"),
            "how_to_fix" => tr("How to fix it"),
            "enabled" => tr("In use"),
            "urls" => tr("Addresses"),
            "findings" => tr("Findings"),
            "what_it_is" => tr("What it is"),
            "why_it_matters" => tr("Why it matters"),
            "source" => tr("On the page"),
            "target" => tr("Leads to"),
            "target_status" => tr("Code"),
            "target_outcome" => tr("Outcome"),
            "link_text" => tr("Link text"),
            "image_alt" => tr("Alternative text"),
            "target_attribute" => "target",
            "follow" => tr("Follow"),
            "position" => tr("Place"),
            "path_type" => tr("Kind of address"),
            "target_internal" => tr("Internal"),
            "label" => tr("Label"),
            "as_written" => tr("As written"),
            "start" => tr("Start address"),
            "redirects" => tr("Redirects"),
            "loop" => tr("Goes in a circle"),
            "final_address" => tr("Ends at"),
            "final_status" => tr("Code at the end"),
            "path" => tr("Every step"),
            "header" => tr("Response header"),
            "value" => tr("Value"),
            "search" => tr("Looked for"),
            "result" => tr("Result"),
            "match" => tr("Match"),
            "text_around" => tr("Text around it"),
            other => match UrlCol::from_key(other) {
                Some(c) => views::exported_name(c),
                None => other,
            },
        }
        .into()
    }

    fn code(&self, column: &str, value: &str) -> String {
        match column {
            "outcome" | "target_outcome" => views::outcome_name(value),
            "indexability_reason" => views::reason_name(value),
            "position" => detail::position_name(value),
            "priority" => findings::priority_name(value),
            "type" if self.0.part() == Some(Part::Findings) => findings::kind_name(value),
            "type" => detail::kind_name(value),
            "path_type" => match value {
                "absolute" => tr("Whole address"),
                "protocol_relative" => tr("Without http: or https:"),
                "root_relative" => tr("From the top of the website"),
                _ => tr("From the page it is on"),
            },
            "result" => match value {
                "missing" => tr("Not on the page"),
                _ => tr("Found"),
            },
            _ => value,
        }
        .into()
    }

    fn yes_no(&self, value: bool) -> String {
        views::yes_no(Some(value))
    }
}

/// Write the file. Its name decides the kind of file. Returns the number of rows.
pub fn write(job: &Job, file: &Path) -> Result<u64> {
    // Names of columns and checks follow the language of the window.
    i18n::set_current(job.lang);
    let store = Store::open(&job.crawl)?;
    if job.report == Report::Source {
        let id = job.ids.first().context("no address is selected")?;
        let html = store.source_of(*id)?.context("the source was not saved")?;
        return reports::replace_file(file, |mut f| {
            f.write_all(html.as_bytes())?;
            Ok(0)
        });
    }
    if job.report == Report::Sitemap {
        let map = store.site_map()?;
        let pages: Vec<_> = map.sitemap_pages().collect();
        let xml = reports::sitemap::xml(
            pages
                .iter()
                .map(|n| (n.url.as_str(), n.last_modified.as_deref())),
        );
        let n = pages.len().min(reports::sitemap::MAX_URLS) as u64;
        return reports::replace_file(file, |mut f| {
            f.write_all(xml.as_bytes())?;
            Ok(n)
        });
    }
    let names = Shown(job.report);
    reports::replace_file(file, |f| {
        let book = match FileType::of(file).unwrap_or(job.file_type) {
            FileType::Excel => Book::excel(f, &job.title, &names),
            FileType::Csv => {
                let style = Style {
                    delimiter: job.delimiter,
                    bom: true,
                };
                Book::csv(Box::new(BufWriter::new(f)), style, &names)?
            }
        };
        let (s, ids) = (&store, job.ids.as_slice());
        match job.report {
            Report::View | Report::Selection => {
                write_view(s, ids, &job.about, &job.columns, &job.segments, book)
            }
            Report::Of {
                part,
                broken_only,
                leave,
                ..
            } => {
                let links = |side, leave| Links::Of {
                    ids,
                    side,
                    broken_only,
                    leave,
                };
                let all = Leave::default();
                match part {
                    Part::Findings => reports::write_findings(s, book, job.lang, Findings::On(ids)),
                    Part::LinksIn => reports::write_links(s, book, links(LinkSide::To, all)),
                    Part::LinksOut => reports::write_links(s, book, links(LinkSide::From, leave)),
                    Part::Images => reports::write_links(s, book, links(LinkSide::Images, all)),
                    Part::Headers => reports::write_headers(s, book, ids),
                    Part::Words => reports::write_matches(s, book, Some(ids)),
                }
            }
            Report::Findings => reports::write_findings(s, book, job.lang, Findings::All),
            Report::FindingSummary => reports::write_summary(s, book, job.lang),
            Report::BrokenLinks => reports::write_links(s, book, Links::Broken),
            Report::RedirectChains => reports::write_redirect_chains(s, book),
            Report::Links => reports::write_links(s, book, Links::All),
            Report::Addresses => reports::write_urls(s, book),
            Report::Words => reports::write_matches(s, book, None),
            Report::WordCounts => reports::write_match_counts(s, book),
            Report::Changes => {
                let diff = job.changes.as_ref().context("nothing has been compared")?;
                crate::changes::write(diff, book)
            }
            Report::Source | Report::Sitemap => unreachable!("written above"),
        }
    })
}

pub fn job(app: &App, report: Report) -> Option<Job> {
    let open = app.open.as_ref()?;
    let lang = i18n::current();
    let t = &app.table;
    Some(Job {
        crawl: open.path.clone(),
        report,
        ids: match report {
            Report::View
            | Report::Of {
                whose: Whose::View, ..
            } => t.ids.clone(),
            Report::Selection
            | Report::Of {
                whose: Whose::Selected,
                ..
            } => t.selection(),
            Report::Source | Report::Of { .. } => t.cursor.into_iter().collect(),
            _ => Vec::new(),
        },
        about: t.about(),
        columns: t.columns(&app.prefs),
        segments: app.segments.clone(),
        file_type: app.prefs.file_type,
        delimiter: app.prefs.delimiter.byte(lang),
        lang,
        title: title(app, report),
        changes: match report {
            Report::Changes => Some(crate::changes::diff(app)?.clone()),
            _ => None,
        },
    })
}

/// What the file is about, for its suggested name and for the sheet in Excel.
fn title(app: &App, report: Report) -> String {
    let searches = app
        .open
        .as_ref()
        .map_or(&[][..], |o| &o.snapshot.overview.searches);
    let view = match &app.table.filter {
        Filter::None => app.table.view.name().to_string(),
        f => views::filter_name(f, searches, &app.segments),
    };
    match report {
        Report::View | Report::Selection if app.table.view.lists_addresses() => view,
        Report::Of {
            part,
            whose: Whose::View,
            ..
        } => format!("{} – {view}", part.name()),
        _ => report.name().to_string(),
    }
}

/// A file that was saved.
pub struct Saved {
    pub path: PathBuf,
    /// `None` for files that aren't tables.
    pub rows: Option<u64>,
}

/// Ask where to save the report, and save it.
pub fn start(app: &mut App, report: Report) {
    if app.exporting {
        return;
    }
    let Some(job) = job(app, report) else { return };
    let domain = app.open.as_ref().map(|o| o.domain()).unwrap_or_default();
    let extension = match report {
        Report::Source => "html",
        Report::Sitemap => "xml",
        _ => job.file_type.extension(),
    };
    let name = prefs::file_name(
        &app.prefs.file_pattern,
        &domain,
        &job.title,
        &i18n::local_now(),
        extension,
    );
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_title(tr("Export"))
        .set_file_name(name);
    if report == Report::Source {
        dialog = dialog.add_filter("HTML", &["html", "htm"]);
    } else if report == Report::Sitemap {
        dialog = dialog.add_filter("XML", &["xml"]);
    } else {
        // The first one is chosen from the start.
        let other = match job.file_type {
            FileType::Excel => FileType::Csv,
            FileType::Csv => FileType::Excel,
        };
        for t in [job.file_type, other] {
            dialog = dialog.add_filter(t.name(), &[t.extension()]);
        }
    }
    if let Some(folder) = app.prefs.last_folder.as_ref().filter(|f| f.is_dir()) {
        dialog = dialog.set_directory(folder);
    }
    app.exporting = true;
    app.jobs.with_file(dialog.save_file(), move |path| {
        Event::Exported(save(&job, with_extension(path, extension)))
    });
}

/// A name without an extension gets one, unless that would replace another file unasked.
fn with_extension(path: PathBuf, extension: &str) -> PathBuf {
    if path.extension().is_some_and(|e| {
        ["xlsx", "csv", "html", "htm", "txt", "tsv", "xml"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    }) {
        return path;
    }
    let mut named = path.as_os_str().to_os_string();
    named.push(".");
    named.push(extension);
    let named = PathBuf::from(named);
    if named.exists() { path } else { named }
}

fn save(job: &Job, path: PathBuf) -> Result<Saved, String> {
    match write(job, &path) {
        Ok(rows) => Ok(Saved {
            path,
            rows: (!matches!(job.report, Report::Source | Report::Sitemap)).then_some(rows),
        }),
        Err(e) if e.downcast_ref::<InUse>().is_some() => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            Err(fill(
                tr(
                    "{file} is open in another program, probably Excel. Close it there and export again, or choose another name.",
                ),
                &[("file", &name)],
            ))
        }
        Err(e) => Err(format!("{e:#}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completes_names() {
        let named = |p: &str| with_extension(p.into(), "xlsx").display().to_string();
        assert_eq!(named("a.CSV"), "a.CSV");
        assert_eq!(named("a.test 2026"), "a.test 2026.xlsx");
        // An existing file that nobody agreed to replace.
        let dir = std::env::temp_dir().join(format!("spidercraft-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("b.xlsx"), "x").unwrap();
        assert_eq!(with_extension(dir.join("b"), "xlsx"), dir.join("b"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
