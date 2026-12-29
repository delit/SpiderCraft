//! Reads the crawl database on a thread of its own, so the window never waits for it.

use crate::i18n::{self, tr};
use crate::segments::{self, Matcher};
use crate::views;
use eframe::egui;
use regex::RegexBuilder;
use spidercraft_core::CrawlConfig;
use spidercraft_core::rules::Lang;
use spidercraft_core::search::SearchRule;
use spidercraft_export::{Book, Cell, Keys, Style};
use spidercraft_store::{
    AuditInfo, CheckRow, CrawlInfo, Filter, Highlights, LinkReportRow, LinkSide, OnPage, Overview,
    Side, SiteMap, Store, UrlCol, UrlQuery, UrlRow,
};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

/// Links shown per address in the lower pane; a menu link can have tens of thousands.
pub const MAX_LINKS: usize = 5_000;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Search {
    pub text: String,
    pub regex: bool,
    /// Empty: every text column.
    pub columns: Vec<UrlCol>,
}

pub enum Request {
    Open(PathBuf),
    /// The segments to count, filter on and write; kept until new ones come.
    Segments(Arc<Matcher>),
    Overview,
    Ids {
        key: u64,
        query: UrlQuery,
        search: Option<Search>,
    },
    Rows {
        key: u64,
        ids: Vec<i64>,
        about: Filter,
    },
    Detail(i64),
    /// The website's own addresses and the links between them.
    SiteMap,
    /// The id of an address.
    Find(String),
    /// Rows as text for the clipboard.
    Copy {
        ids: Vec<i64>,
        about: Filter,
        columns: Vec<UrlCol>,
        lang: Lang,
    },
}

/// Everything about the crawl as a whole.
pub struct Snapshot {
    pub info: CrawlInfo,
    pub audit: Option<AuditInfo>,
    pub overview: Overview,
    pub checks: Vec<CheckRow>,
    /// The searches this crawl was made with.
    pub searches: Vec<SearchRule>,
    /// The source of every page was saved, so it can be searched again.
    pub source_saved: bool,
    pub segments: segments::Facts,
    /// Addresses with findings of each accessibility level: the key, all of them and internal.
    pub levels: Vec<(String, u64, u64)>,
    /// The pages were read for language versions, sharing tags and structured data; `None`
    /// without pages.
    pub read_social: Option<bool>,
    /// The slowest pages and the most linked broken addresses, per [`Side`] in its order.
    pub highlights: [Highlights; 3],
    /// The health score, when the checks have run.
    pub health: Option<crate::insights::Health>,
    /// What the crawl read for AI services, judged.
    pub ai: spidercraft_core::rules::ai::Report,
}

pub struct Detail {
    pub row: UrlRow,
    pub findings: Vec<(String, Option<String>)>,
    pub links_in: (Vec<LinkReportRow>, u64),
    pub links_out: (Vec<LinkReportRow>, u64),
    /// How many links in and out there are of each kind and place, to count what is left out.
    pub kinds_in: Vec<(String, Option<String>, u64)>,
    pub kinds_out: Vec<(String, Option<String>, u64)>,
    pub images: (Vec<LinkReportRow>, u64),
    pub headers: Vec<(String, String)>,
    pub source: Option<String>,
    /// Every search with what it found here.
    pub words: OnPage,
    /// The whole page was searched.
    pub words_sure: bool,
}

pub enum Reply {
    /// A crawl that can't be opened. One that can is answered with its overview.
    NotOpened(String),
    Overview(Box<Snapshot>),
    Ids {
        key: u64,
        ids: Result<Vec<i64>, String>,
        took: Duration,
    },
    Rows {
        key: u64,
        rows: Vec<UrlRow>,
    },
    Detail(Option<Box<Detail>>),
    SiteMap(Arc<SiteMap>),
    Found(String, Option<i64>),
    Copied(String),
    Failed(String),
}

/// A stored crawl, for the list of crawls.
#[derive(Debug, Clone)]
pub struct CrawlEntry {
    pub path: PathBuf,
    pub info: Result<CrawlInfo, String>,
    pub requested: u64,
    pub waiting: u64,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// The window's end of the thread. Dropping it ends the thread.
pub struct Reader {
    requests: Sender<(u64, Request)>,
    replies: Receiver<(u64, Reply)>,
    /// Counts opened crawls, so that late replies about the previous one are ignored.
    epoch: u64,
}

impl Reader {
    pub fn spawn(ctx: egui::Context) -> Reader {
        let (requests, inbox) = channel();
        let (outbox, replies) = channel();
        std::thread::Builder::new()
            .name("spidercraft-reader".into())
            .spawn(move || serve(&inbox, &outbox, &ctx))
            .expect("start the reader thread");
        Reader {
            requests,
            replies,
            epoch: 0,
        }
    }

    pub fn open(&mut self, path: &Path) {
        self.epoch += 1;
        self.send(Request::Open(path.to_path_buf()));
    }

    /// Let go of the open crawl, so that its file can be deleted.
    pub fn close(&mut self) {
        self.open(Path::new(""));
        self.epoch += 1;
    }

    pub fn send(&self, r: Request) {
        // The thread only ends when this end is dropped, so this can't fail.
        let _ = self.requests.send((self.epoch, r));
    }

    pub fn next_reply(&self) -> Option<Reply> {
        loop {
            let (epoch, reply) = self.replies.try_recv().ok()?;
            if epoch == self.epoch {
                return Some(reply);
            }
        }
    }
}

/// True if a later request makes this one pointless.
fn outdated(r: &Request, rest: &VecDeque<(u64, Request)>) -> bool {
    rest.iter().any(|(_, later)| {
        matches!(
            (r, later),
            (_, Request::Open(_))
                | (Request::Overview, Request::Overview)
                | (Request::Detail(_), Request::Detail(_))
                | (Request::SiteMap, Request::SiteMap)
                | (
                    Request::Ids { .. } | Request::Rows { .. },
                    Request::Ids { .. }
                )
        )
    })
}

fn serve(inbox: &Receiver<(u64, Request)>, outbox: &Sender<(u64, Reply)>, ctx: &egui::Context) {
    let mut store: Option<Store> = None;
    let mut segs = Arc::new(Matcher::default());
    let mut queue = VecDeque::new();
    loop {
        if queue.is_empty() {
            match inbox.recv() {
                Ok(r) => queue.push_back(r),
                Err(_) => return,
            }
        }
        queue.extend(inbox.try_iter());
        let Some((epoch, request)) = queue.pop_front() else {
            continue;
        };
        if outdated(&request, &queue) {
            continue;
        }
        let reply = match request {
            Request::Segments(m) => {
                segs = m;
                continue;
            }
            Request::Open(path) => {
                drop(store.take());
                match Store::open(&path)
                    .and_then(|s| Ok((answer(&s, &segs, Request::Overview)?, s)))
                {
                    Ok((reply, s)) => {
                        store = Some(s);
                        reply
                    }
                    Err(e) => Reply::NotOpened(format!("{e:#}")),
                }
            }
            other => match &store {
                Some(s) => {
                    answer(s, &segs, other).unwrap_or_else(|e| Reply::Failed(format!("{e:#}")))
                }
                None => continue,
            },
        };
        if outbox.send((epoch, reply)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

fn answer(s: &Store, segs: &Arc<Matcher>, request: Request) -> anyhow::Result<Reply> {
    Ok(match request {
        Request::Open(_) | Request::Segments(_) => unreachable!("handled by the caller"),
        Request::Overview => {
            let info = s.crawl_info()?;
            let (pages, saved) = s.saved_pages()?;
            Reply::Overview(Box::new(Snapshot {
                searches: CrawlConfig::from_json(&info.config_json)
                    .map(|c| c.searches)
                    .unwrap_or_default(),
                info,
                audit: s.audit_info()?,
                health: crate::insights::health_of(s)?,
                ai: spidercraft_core::rules::ai::report(s)?,
                overview: s.overview()?,
                checks: s.check_summary()?,
                source_saved: pages > 0 && pages == saved,
                read_social: s.read_social()?,
                highlights: [
                    s.highlights(crate::insights::SHOWN, Side::Both)?,
                    s.highlights(crate::insights::SHOWN, Side::Internal)?,
                    s.highlights(crate::insights::SHOWN, Side::External)?,
                ],
                segments: segments::facts(s, segs)?,
                levels: spidercraft_core::rules::Wcag::ALL
                    .iter()
                    .map(|w| {
                        let ids: Vec<&str> = w.checks().collect();
                        let (all, internal) = s.urls_with_any(&ids)?;
                        Ok((w.key().to_string(), all, internal))
                    })
                    .collect::<anyhow::Result<_>>()?,
            }))
        }
        Request::Ids { key, query, search } => {
            let started = Instant::now();
            let ids = view_ids(s, &query, search.as_ref())
                .and_then(|ids| match query.filter {
                    Filter::Segment(n) => segments::keep(s, segs, n as usize, ids),
                    _ => Ok(ids),
                })
                .map_err(|e| format!("{e:#}"));
            Reply::Ids {
                key,
                ids,
                took: started.elapsed(),
            }
        }
        Request::Rows { key, ids, about } => Reply::Rows {
            key,
            rows: s.url_rows(&ids, &about)?,
        },
        Request::SiteMap => Reply::SiteMap(Arc::new(s.site_map()?)),
        Request::Detail(id) => {
            let Some(row) = s.url_rows(&[id], &Filter::None)?.pop() else {
                return Ok(Reply::Detail(None));
            };
            let (words, words_sure) = s.searches_on(id)?;
            Reply::Detail(Some(Box::new(Detail {
                row,
                findings: s.findings_of(id)?,
                links_in: s.links_of(id, LinkSide::To, MAX_LINKS)?,
                links_out: s.links_of(id, LinkSide::From, MAX_LINKS)?,
                kinds_in: s.link_kinds_of(id, LinkSide::To)?,
                kinds_out: s.link_kinds_of(id, LinkSide::From)?,
                images: s.links_of(id, LinkSide::Images, MAX_LINKS)?,
                headers: s.headers_by_id(id)?,
                source: s.source_of(id)?,
                words,
                words_sure,
            })))
        }
        Request::Find(url) => {
            let id = s.url_id(&url)?;
            Reply::Found(url, id)
        }
        Request::Copy {
            ids,
            about,
            columns,
            lang,
        } => {
            i18n::set_current(lang);
            let style = Style {
                delimiter: b'\t',
                bom: false,
            };
            let mut out = Vec::new();
            let book = Book::csv(Box::new(&mut out), style, &Keys)?;
            write_view(s, &ids, &about, &columns, segs, book)?;
            Reply::Copied(String::from_utf8(out)?)
        }
    })
}

pub fn view_ids(s: &Store, query: &UrlQuery, search: Option<&Search>) -> anyhow::Result<Vec<i64>> {
    let Some(search) = search.filter(|s| !s.text.is_empty()) else {
        return s.view_ids(query, None);
    };
    let pattern = if search.regex {
        search.text.clone()
    } else {
        regex::escape(&search.text)
    };
    let regex = RegexBuilder::new(&pattern).case_insensitive(true).build()?;
    let columns = if search.columns.is_empty() {
        UrlCol::ALL.into_iter().filter(|c| !c.is_number()).collect()
    } else {
        search.columns.clone()
    };
    s.view_ids(query, Some((&columns, &|text| regex.is_match(text))))
}

/// Write these rows with these columns: the texts shown on screen, but never shortened.
/// `about` is the filter of the view.
pub fn write_view(
    s: &Store,
    ids: &[i64],
    about: &Filter,
    columns: &[UrlCol],
    segs: &Matcher,
    mut book: Book,
) -> anyhow::Result<u64> {
    let mut header: Vec<String> = columns
        .iter()
        .map(|c| views::exported_name(*c).to_string())
        .collect();
    let filtered = matches!(about, Filter::Check(_) | Filter::Search(_));
    if filtered {
        header.insert(1, views::filter_name(about, &s.search_counts()?.0, segs));
    }
    // Segments come right after the address and what was found.
    let at = if filtered { 2 } else { 1 };
    let segmented = !segs.is_empty();
    if segmented {
        header.insert(at, tr("Segments").to_string());
    }
    book.header(header)?;
    for part in ids.chunks(500) {
        for row in s.url_rows(part, about)? {
            let mut cells: Vec<Cell> = columns.iter().map(|c| views::exported(*c, &row)).collect();
            if filtered {
                cells.insert(1, views::finding_text(&row, about).into());
            }
            if segmented {
                let names = segs.names(segs.of(&row.row)).join(", ");
                cells.insert(at, names.into());
            }
            book.row(cells)?;
        }
    }
    book.finish()
}

/// Describe every crawl in a folder, newest first.
pub fn list_crawls(dir: &Path) -> anyhow::Result<Vec<CrawlEntry>> {
    let mut paths = spidercraft_core::files::stored_crawls(dir)?;
    paths.reverse();
    Ok(paths
        .into_iter()
        .map(|path| {
            let meta = std::fs::metadata(&path).ok();
            let (info, requested, waiting) = match Store::peek(&path) {
                Ok((info, requested, waiting)) => (Ok(info), requested, waiting),
                Err(e) => (Err(format!("{e:#}")), 0, 0),
            };
            CrawlEntry {
                info,
                requested,
                waiting,
                // The latest results may still be in the journal beside the database.
                size: meta.as_ref().map_or(0, |m| m.len())
                    + std::fs::metadata(path.with_extension("sqlite-wal")).map_or(0, |m| m.len()),
                modified: meta.and_then(|m| m.modified().ok()),
                path,
            }
        })
        .collect())
}
