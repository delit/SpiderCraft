//! `spidercraft-cli`: crawl, resume and export from the command line.
//!
//! Exit codes (also in `docs/CLI.md`):
//! 0 finished · 1 usage or configuration error · 2 crawl could not start ·
//! 3 crawl stopped or interrupted (resumable) · 4 export failed · 5 crawl failed while running.

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;
use spidercraft_core::config::RobotsMode;
use spidercraft_core::rules::{self, AuditSummary, Lang};
use spidercraft_core::search::SearchRule;
use spidercraft_core::{CrawlConfig, CrawlInput, Crawler, Progress, Summary, files};
use spidercraft_export::{self as reports, Book, Keys, Report};
use spidercraft_store::{CrawlState, Store};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use url::Url;

const EXIT_OK: u8 = 0;
const EXIT_USAGE: u8 = 1;
const EXIT_START: u8 = 2;
const EXIT_STOPPED: u8 = 3;
const EXIT_EXPORT: u8 = 4;
const EXIT_RUN: u8 = 5;

#[derive(Parser)]
#[command(
    name = "spidercraft-cli",
    version,
    about = "SpiderCraft: crawl a website and audit it for SEO problems.",
    after_help = "Exit codes: 0 finished, 1 usage/config error, 2 could not start, 3 stopped (resumable), 4 export failed, 5 failed while running."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum, PartialEq, Eq)]
enum ProgressFormat {
    /// A status line every two seconds on stderr.
    Text,
    /// One JSON object per line on stderr (machine-readable).
    Json,
    /// No progress output.
    None,
}

#[derive(clap::Args)]
struct RunOpts {
    /// Crawl configuration (JSON). Defaults apply to anything not in the file.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Stop requesting new URLs after this many.
    #[arg(long)]
    max_urls: Option<u64>,
    /// Folder for the crawl database (default: SpiderCraft's data folder).
    #[arg(long)]
    out: Option<PathBuf>,
    /// How to treat robots.txt (overrides `robots.mode` in the config file).
    #[arg(long, value_enum)]
    robots: Option<RobotsArg>,
    /// Run the JavaScript of pages in a hidden Edge or Chrome (`javascript.run` in the config file).
    #[arg(long)]
    javascript: bool,
    /// Look for this word or phrase in the text of every page. Can be given several times; the
    /// `searches` in a configuration file have more choices.
    #[arg(long)]
    find: Vec<String>,
    #[arg(long, value_enum, default_value = "text")]
    progress: ProgressFormat,
}

#[derive(Clone, Copy, ValueEnum)]
enum RobotsArg {
    /// Obey robots.txt (default).
    Respect,
    /// Turn robots.txt off: it is not downloaded and nothing is blocked.
    Ignore,
    /// Crawl everything, but mark URLs that robots.txt would block.
    Report,
}

impl From<RobotsArg> for RobotsMode {
    fn from(a: RobotsArg) -> Self {
        match a {
            RobotsArg::Respect => RobotsMode::Respect,
            RobotsArg::Ignore => RobotsMode::Ignore,
            RobotsArg::Report => RobotsMode::Report,
        }
    }
}

#[derive(Subcommand)]
enum Command {
    /// Crawl a website starting from one URL (spider mode).
    Crawl {
        url: String,
        #[command(flatten)]
        opts: RunOpts,
    },
    /// Crawl a list of URLs from a text file (one URL per line) or an XML sitemap file.
    List {
        file: PathBuf,
        #[command(flatten)]
        opts: RunOpts,
    },
    /// Continue a stopped or interrupted crawl.
    Resume {
        /// Crawl id (or its first characters) or path to the crawl database.
        crawl: String,
        /// Folder to look for crawls in (default: SpiderCraft's data folder).
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "text")]
        progress: ProgressFormat,
    },
    /// Export a report from a crawl.
    Export {
        crawl: String,
        #[arg(long, value_enum, default_value = "urls")]
        report: ReportArg,
        #[arg(long, value_enum, default_value = "csv")]
        format: Format,
        /// Output file (default: standard output).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Only this check, e.g. title.missing (issues report).
        #[arg(long)]
        check: Option<String>,
        /// Language of names and explanations.
        #[arg(long, value_enum, default_value = "en")]
        lang: LangArg,
        /// Column separator. Excel with Swedish settings expects semicolon.
        #[arg(long, value_enum, default_value = "comma")]
        delimiter: Delimiter,
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Show what the checks found in a crawl, most important first.
    Issues {
        crawl: String,
        /// Show the addresses found by this check, with its explanation.
        #[arg(long)]
        check: Option<String>,
        #[arg(long, value_enum, default_value = "en")]
        lang: LangArg,
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Run the checks again on a stored crawl, for example with other settings.
    Analyse {
        crawl: String,
        /// Configuration whose `checks` section to use (default: the crawl's own).
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// List all checks, or explain one of them.
    Checks {
        /// Check id, e.g. title.missing.
        id: Option<String>,
        #[arg(long, value_enum, default_value = "en")]
        lang: LangArg,
    },
    /// List stored crawls.
    Crawls {
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Answer an AI assistant (Model Context Protocol) over standard input and output. The
    /// assistant starts this itself.
    Mcp {
        /// Configuration for its crawls.
        #[arg(long)]
        config: Option<PathBuf>,
        /// The only folder where it may save files (default: SpiderCraft in your documents).
        #[arg(long)]
        folder: Option<PathBuf>,
        /// The most addresses in one crawl.
        #[arg(long, default_value_t = 1_000)]
        max_addresses: u64,
        /// The longest reply, in bytes.
        #[arg(long, default_value_t = 100_000)]
        max_reply: usize,
        #[arg(long, value_enum, default_value = "en")]
        lang: LangArg,
        /// Folder for crawls (default: SpiderCraft's data folder).
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Print the default configuration as JSON (a starting point for --config).
    DefaultConfig,
}

#[derive(Clone, Copy, ValueEnum)]
enum ReportArg {
    /// Every URL with its response and page data.
    Urls,
    /// One row per finding, most important first.
    Issues,
    /// One row per check, with counts and explanations.
    Summary,
    /// Links that lead to a failed address, with the page they are on.
    BrokenLinks,
    /// Every redirect from its first address to its last.
    RedirectChains,
    /// Every link.
    Links,
    /// Every match of the crawl's searches with the text around it.
    Words,
    /// One row per page and one column per search, with how many times it was found.
    WordCounts,
}

impl From<ReportArg> for Report {
    fn from(r: ReportArg) -> Report {
        match r {
            ReportArg::Urls => Report::Urls,
            ReportArg::Issues => Report::Issues,
            ReportArg::Summary => Report::Summary,
            ReportArg::BrokenLinks => Report::BrokenLinks,
            ReportArg::RedirectChains => Report::RedirectChains,
            ReportArg::Links => Report::Links,
            ReportArg::Words => Report::Words,
            ReportArg::WordCounts => Report::WordCounts,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum LangArg {
    De,
    En,
    Es,
    Fr,
    Ja,
    Ko,
    Pt,
    Sv,
    Tr,
}

impl From<LangArg> for Lang {
    fn from(l: LangArg) -> Self {
        match l {
            LangArg::De => Lang::De,
            LangArg::En => Lang::En,
            LangArg::Es => Lang::Es,
            LangArg::Fr => Lang::Fr,
            LangArg::Ja => Lang::Ja,
            LangArg::Ko => Lang::Ko,
            LangArg::Pt => Lang::Pt,
            LangArg::Sv => Lang::Sv,
            LangArg::Tr => Lang::Tr,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Delimiter {
    Comma,
    Semicolon,
    Tab,
}

impl Delimiter {
    fn byte(self) -> u8 {
        match self {
            Delimiter::Comma => b',',
            Delimiter::Semicolon => b';',
            Delimiter::Tab => b'\t',
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Csv,
    /// An Excel file (.xlsx); needs --out.
    Excel,
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => {
            let code = if e.use_stderr() { EXIT_USAGE } else { EXIT_OK };
            let _ = e.print();
            return ExitCode::from(code);
        }
    };
    if let Command::Mcp {
        config,
        folder,
        max_addresses,
        max_reply,
        lang,
        dir,
    } = cli.command
    {
        let served = serve(config, folder, max_addresses, max_reply, lang.into(), dir);
        return match served {
            Ok(()) => ExitCode::from(EXIT_OK),
            Err(e) => {
                eprintln!("error: {e:#}");
                ExitCode::from(EXIT_START)
            }
        };
    }
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("error: could not start the async runtime: {e}");
            return ExitCode::from(EXIT_START);
        }
    };
    let code = rt.block_on(run(cli));
    ExitCode::from(code)
}

async fn run(cli: Cli) -> u8 {
    match cli.command {
        Command::Crawl { url, opts } => {
            let start = match Url::parse(url.trim()) {
                Ok(u) => u,
                Err(e) => {
                    eprintln!(
                        "error: '{url}' is not a valid URL ({e}). Include http:// or https://."
                    );
                    return EXIT_USAGE;
                }
            };
            start_crawl(CrawlInput::Spider(start), opts).await
        }
        Command::List { file, opts } => match read_url_list(&file) {
            Ok(urls) => start_crawl(CrawlInput::List(urls), opts).await,
            Err(e) => {
                eprintln!("error: {e:#}");
                EXIT_USAGE
            }
        },
        Command::Resume {
            crawl,
            dir,
            progress,
        } => {
            let path = match resolve_crawl(&crawl, dir.as_deref()) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("error: {e:#}");
                    return EXIT_USAGE;
                }
            };
            match Crawler::resume(&path) {
                Ok(c) => drive(c, progress).await,
                Err(e) => {
                    eprintln!("error: could not resume: {e:#}");
                    EXIT_START
                }
            }
        }
        Command::Issues {
            crawl,
            check,
            lang,
            dir,
        } => match show_issues(&crawl, dir.as_deref(), check.as_deref(), lang.into()) {
            Ok(()) => EXIT_OK,
            Err(e) => {
                eprintln!("error: {e:#}");
                EXIT_USAGE
            }
        },
        Command::Analyse { crawl, config, dir } => {
            match analyse(&crawl, dir.as_deref(), config.as_deref()) {
                Ok(()) => EXIT_OK,
                Err(e) => {
                    eprintln!("error: {e:#}");
                    EXIT_USAGE
                }
            }
        }
        Command::Checks { id, lang } => match show_checks(id.as_deref(), lang.into()) {
            Ok(()) => EXIT_OK,
            Err(e) => {
                eprintln!("error: {e:#}");
                EXIT_USAGE
            }
        },
        Command::Export {
            crawl,
            report,
            format,
            out,
            check,
            lang,
            delimiter,
            dir,
        } => match export(
            &crawl,
            dir.as_deref(),
            out.as_deref(),
            report.into(),
            check.as_deref(),
            lang.into(),
            delimiter,
            format,
        ) {
            Ok(n) => {
                if out.is_some() {
                    eprintln!("Exported {n} rows.");
                }
                EXIT_OK
            }
            Err(e) => {
                eprintln!("error: export failed: {e:#}");
                EXIT_EXPORT
            }
        },
        Command::Crawls { dir } => match list_crawls(dir.as_deref()) {
            Ok(()) => EXIT_OK,
            Err(e) => {
                eprintln!("error: {e:#}");
                EXIT_USAGE
            }
        },
        Command::Mcp { .. } => unreachable!("has its own runtime"),
        Command::DefaultConfig => {
            println!("{}", CrawlConfig::default().to_json_pretty());
            EXIT_OK
        }
    }
}

fn serve(
    config: Option<PathBuf>,
    folder: Option<PathBuf>,
    max_addresses: u64,
    reply_bytes: usize,
    lang: Lang,
    dir: Option<PathBuf>,
) -> Result<()> {
    let crawls = dir.map_or_else(files::crawls_dir, Ok)?;
    let folder = folder.unwrap_or_else(files::documents_dir);
    let options = move || {
        let config = match &config {
            Some(p) => CrawlConfig::load(p)?,
            None => CrawlConfig::default(),
        };
        Ok(spidercraft_mcp::Options {
            crawls: crawls.clone(),
            config,
            folder: folder.clone(),
            reply_bytes,
            max_addresses,
            lang,
            delimiter: b',',
        })
    };
    spidercraft_mcp::serve(options, std::io::stdin().lock(), std::io::stdout())
}

async fn start_crawl(input: CrawlInput, opts: RunOpts) -> u8 {
    let mut cfg = match &opts.config {
        Some(p) => match CrawlConfig::load(p) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("error: {e:#}");
                return EXIT_USAGE;
            }
        },
        None => CrawlConfig::default(),
    };
    if let Some(n) = opts.max_urls {
        cfg.limits.max_urls = Some(n);
    }
    if let Some(r) = opts.robots {
        cfg.robots.mode = r.into();
    }
    if opts.javascript {
        cfg.javascript.run = true;
    }
    cfg.searches.extend(opts.find.iter().map(|text| SearchRule {
        find: text.clone(),
        ..Default::default()
    }));
    let dir = match opts.out.clone().map(Ok).unwrap_or_else(files::crawls_dir) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: {e:#}");
            return EXIT_START;
        }
    };
    match Crawler::create(input, cfg, &files::new_crawl_path(&dir)) {
        Ok(c) => drive(c, opts.progress).await,
        Err(e) => {
            eprintln!("error: could not start the crawl: {e:#}");
            EXIT_START
        }
    }
}

async fn drive(crawler: Crawler, progress: ProgressFormat) -> u8 {
    let handle = crawler.handle();
    let db_hint = files::crawl_id(crawler.db_path());
    if progress == ProgressFormat::Text {
        eprintln!(
            "Crawl {db_hint} started. Press Ctrl+C to stop (the crawl can be resumed later)."
        );
    }
    let mut task = tokio::spawn(crawler.run());
    let mut ticker = tokio::time::interval(Duration::from_millis(match progress {
        ProgressFormat::Json => 500,
        _ => 2_000,
    }));
    let result = loop {
        tokio::select! {
            r = &mut task => break r,
            _ = tokio::signal::ctrl_c() => {
                if progress == ProgressFormat::Text {
                    eprintln!("Stopping… finished pages are saved.");
                }
                handle.stop();
            }
            _ = ticker.tick() => report_progress(&handle.progress(), progress),
        }
    };
    match result {
        Ok(Ok(summary)) => {
            report_summary(&summary, progress);
            if summary.state == CrawlState::Finished {
                EXIT_OK
            } else {
                EXIT_STOPPED
            }
        }
        Ok(Err(e)) => {
            eprintln!("error: the crawl failed: {e:#}");
            EXIT_RUN
        }
        Err(e) => {
            eprintln!("error: the crawl task ended unexpectedly: {e}");
            EXIT_RUN
        }
    }
}

fn report_progress(p: &Progress, fmt: ProgressFormat) {
    match fmt {
        ProgressFormat::None => {}
        ProgressFormat::Json => eprintln!(
            "{}",
            json!({
                "event": "progress",
                "state": p.state.as_str(),
                "crawled": p.crawled,
                "discovered": p.discovered,
                "remaining": p.remaining,
                "in_flight": p.in_flight,
                "avg_rate": (p.avg_rate * 100.0).round() / 100.0,
                "current_rate": (p.current_rate * 100.0).round() / 100.0,
                "throttled": p.throttled,
                "elapsed_secs": (p.elapsed_secs * 10.0).round() / 10.0,
                "limit_reached": p.limit_reached,
            })
        ),
        ProgressFormat::Text => {
            let pct = if p.crawled + p.remaining > 0 {
                100.0 * p.crawled as f64 / (p.crawled + p.remaining) as f64
            } else {
                0.0
            };
            eprintln!(
                "[{:>6.1}s] {} — crawled {} of {} ({pct:.1}%), {} remaining, {:.1} URL/s now, {:.1} avg{}",
                p.elapsed_secs,
                p.state.as_str(),
                p.crawled,
                p.crawled + p.remaining,
                p.remaining,
                p.current_rate,
                p.avg_rate,
                if p.throttled {
                    " — slowed down: the site is pushing back"
                } else {
                    ""
                }
            );
        }
    }
}

fn report_summary(s: &Summary, fmt: ProgressFormat) {
    let state = match s.state {
        CrawlState::Finished => "finished",
        _ => "stopped",
    };
    match fmt {
        ProgressFormat::Json => {
            eprintln!(
                "{}",
                json!({
                    "event": "finished",
                    "state": state,
                    "crawl": files::crawl_id(&s.db_path),
                    "database": s.db_path.display().to_string(),
                    "crawled": s.crawled,
                    "discovered": s.discovered,
                    "limit_reached": s.limit_reached,
                    "start_moved": s.start_moved.as_ref().map(|m| json!({
                        "to": m.to,
                        "followed": m.followed,
                    })),
                    "elapsed_secs": (s.elapsed.as_secs_f64() * 10.0).round() / 10.0,
                    "findings": s.audit.as_ref().ok().map(|a| a
                        .found
                        .iter()
                        .map(|c| json!({
                            "check": c.id,
                            "type": c.kind.as_str(),
                            "priority": c.priority.as_str(),
                            "urls": c.urls,
                        }))
                        .collect::<Vec<_>>()),
                    "checks_not_run": s.audit.as_ref().ok().map(|a| a
                        .not_run
                        .iter()
                        .map(|(id, why)| json!({"check": id, "reason": why}))
                        .collect::<Vec<_>>()),
                    "checks_error": s.audit.as_ref().err(),
                })
            );
            println!("{}", s.db_path.display());
        }
        _ => {
            println!(
                "Crawl {state}: {} URLs requested, {} URLs known, {:.1}s{}.",
                s.crawled,
                s.discovered,
                s.elapsed.as_secs_f64(),
                if s.limit_reached {
                    " (URL limit reached)"
                } else {
                    ""
                },
            );
            match &s.start_moved {
                Some(m) if m.followed => println!(
                    "The start address redirects to {}, so that address was crawled.",
                    m.to
                ),
                Some(m) => println!(
                    "The start address redirects to {}, which is outside this crawl. \
                     To crawl that site, start with its address.",
                    m.to
                ),
                None => {}
            }
            match &s.audit {
                Ok(a) => {
                    println!("{}", audit_line(a));
                    for (id, why) in &a.not_run {
                        println!("Not run: {id} ({why}).");
                    }
                    if !a.found.is_empty() {
                        println!(
                            "See them with: spidercraft-cli issues \"{}\"",
                            s.db_path.display()
                        );
                    }
                }
                Err(e) => eprintln!("error: the crawl is saved, but the checks failed: {e}"),
            }
            println!("Database: {}", s.db_path.display());
            if s.state != CrawlState::Finished {
                println!(
                    "Resume with: spidercraft-cli resume \"{}\"",
                    s.db_path.display()
                );
            }
        }
    }
}

/// Find a crawl database from a path, a full id or a unique id prefix.
fn resolve_crawl(arg: &str, dir: Option<&Path>) -> Result<PathBuf> {
    let p = PathBuf::from(arg);
    if p.is_file() {
        return Ok(p);
    }
    let dir = match dir {
        Some(d) => d.to_path_buf(),
        None => files::crawls_dir()?,
    };
    files::find_crawl(&dir, arg)
}

fn known_check(id: &str) -> Result<&'static rules::CheckDef> {
    rules::find(id).ok_or_else(|| {
        anyhow!("there is no check called '{id}'; run 'spidercraft-cli checks' to see them all")
    })
}

#[allow(clippy::too_many_arguments)]
fn export(
    crawl: &str,
    dir: Option<&Path>,
    out: Option<&Path>,
    report: Report,
    check: Option<&str>,
    lang: Lang,
    delimiter: Delimiter,
    format: Format,
) -> Result<u64> {
    if let Some(id) = check {
        known_check(id)?;
        if !matches!(report, Report::Issues) {
            bail!("--check only applies to the issues report");
        }
    }
    let path = resolve_crawl(crawl, dir)?;
    let store = Store::open(&path)?;
    let style = reports::Style {
        delimiter: delimiter.byte(),
        // Files are usually opened in Excel; other programs read standard output.
        bom: out.is_some(),
    };
    let write = |b: Book| report.write(&store, b, lang, check);
    let title = report.name();
    match out {
        Some(file) => {
            if let Some(parent) = file.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)?;
            }
            reports::replace_file(file, |f| {
                write(match format {
                    Format::Csv => Book::csv(Box::new(BufWriter::new(f)), style, &Keys)?,
                    Format::Excel => Book::excel(f, title, &Keys),
                })
            })
        }
        None if matches!(format, Format::Excel) => bail!("an Excel file needs --out <file.xlsx>"),
        None => write(Book::csv(Box::new(std::io::stdout().lock()), style, &Keys)?),
    }
}

/// Run the checks again on a stored crawl.
fn analyse(crawl: &str, dir: Option<&Path>, config: Option<&Path>) -> Result<()> {
    let path = resolve_crawl(crawl, dir)?;
    let own = CrawlConfig::from_json(&Store::open(&path)?.crawl_info()?.config_json)
        .context("the crawl's stored configuration is invalid")?;
    let checks = match config {
        Some(p) => CrawlConfig::load(p)?.checks,
        None => own.checks,
    };
    let audit = rules::analyse(&path, &checks, &own.robots.user_agent_token)?;
    println!("{}", audit_line(&audit));
    for (id, why) in &audit.not_run {
        println!("Not run: {id} ({why}).");
    }
    Ok(())
}

/// One-line result of the checks.
fn audit_line(a: &AuditSummary) -> String {
    if a.found.is_empty() {
        return "Checks: nothing found.".into();
    }
    let count = |p| a.found.iter().filter(|c| c.priority == p).count();
    format!(
        "Checks: {} kinds of findings ({} high, {} medium, {} low priority).",
        a.found.len(),
        count(rules::Priority::High),
        count(rules::Priority::Medium),
        count(rules::Priority::Low)
    )
}

fn show_issues(crawl: &str, dir: Option<&Path>, check: Option<&str>, lang: Lang) -> Result<()> {
    const SHOWN: usize = 50;
    let store = Store::open(&resolve_crawl(crawl, dir)?)?;
    if store.audit_info()?.is_none() {
        bail!("the checks haven't been run on this crawl yet; run the analyse command first");
    }
    if let Some(id) = check {
        explain(known_check(id)?, lang);
        println!();
        let mut n = 0;
        store.for_each_finding(Some(id), |f| {
            n += 1;
            if n <= SHOWN {
                match f.detail {
                    Some(d) => println!("{}\n    {d}", f.url),
                    None => println!("{}", f.url),
                }
            }
            Ok(())
        })?;
        match n {
            0 => println!(
                "{}",
                if lang == Lang::Sv {
                    "Inga fynd."
                } else {
                    "No findings."
                }
            ),
            n if n > SHOWN => println!("… {} / {n}; use export to get them all.", SHOWN),
            _ => {}
        }
        return Ok(());
    }
    let found: Vec<_> = store
        .check_summary()?
        .into_iter()
        .filter(|c| c.urls > 0)
        .collect();
    if found.is_empty() {
        println!(
            "{}",
            if lang == Lang::Sv {
                "Inga fynd."
            } else {
                "No findings."
            }
        );
        return Ok(());
    }
    for (level, en, sv) in [
        ("high", "HIGH PRIORITY", "HÖG PRIORITET"),
        ("medium", "MEDIUM PRIORITY", "MEDELHÖG PRIORITET"),
        ("low", "LOW PRIORITY", "LÅG PRIORITET"),
    ] {
        let mut rows: Vec<_> = found.iter().filter(|c| c.priority == level).collect();
        if rows.is_empty() {
            continue;
        }
        rows.sort_by_key(|c| std::cmp::Reverse(c.urls));
        println!("{}", if lang == Lang::Sv { sv } else { en });
        for c in rows {
            let name = rules::text(&c.check_id, lang).map_or(c.check_id.as_str(), |t| &t.name);
            println!("{:>7}  {name}  [{}]", c.urls, c.check_id);
        }
        println!();
    }
    println!(
        "{}",
        if lang == Lang::Sv {
            "Talen visar antal adresser. Lägg till --check <id> för att se dem."
        } else {
            "The numbers are addresses. Add --check <id> to see them."
        }
    );
    Ok(())
}

fn explain(def: &rules::CheckDef, lang: Lang) {
    let Some(t) = rules::text(def.id, lang) else {
        return;
    };
    let [what, why, fix] = match lang {
        Lang::Sv => ["Vad det är", "Varför det spelar roll", "Så åtgärdar du det"],
        // The check texts are translated; the few words of the command line are English.
        _ => ["What it is", "Why it matters", "How to fix it"],
    };
    println!("{}  [{}]", t.name, def.id);
    println!("{what}: {}\n{why}: {}\n{fix}: {}", t.what, t.why, t.fix);
}

fn show_checks(id: Option<&str>, lang: Lang) -> Result<()> {
    if let Some(id) = id {
        explain(known_check(id)?, lang);
        return Ok(());
    }
    for c in rules::CHECKS {
        println!(
            "{:<34} {:<11} {:<6}  {}",
            c.id,
            c.kind.as_str(),
            c.priority.as_str(),
            rules::text(c.id, lang).map_or("", |t| &t.name)
        );
    }
    Ok(())
}

fn list_crawls(dir: Option<&Path>) -> Result<()> {
    let dir = match dir {
        Some(d) => d.to_path_buf(),
        None => files::crawls_dir()?,
    };
    if !dir.is_dir() {
        println!("No crawls yet ({} does not exist).", dir.display());
        return Ok(());
    }
    let paths = files::stored_crawls(&dir)?;
    println!(
        "{:<36}  {:<9}  {:>7}  {:<20}  start",
        "crawl", "state", "urls", "started"
    );
    for p in paths {
        let id = files::crawl_id(&p);
        match Store::open(&p).and_then(|s| Ok((s.crawl_info()?, s.counts()?))) {
            Ok((info, counts)) => println!(
                "{id:<36}  {:<9}  {:>7}  {:<20}  {}",
                info.state.as_str(),
                counts.fetched,
                info.started_at,
                info.start
            ),
            Err(e) => println!("{id:<36}  unreadable: {e:#}"),
        }
    }
    println!("Folder: {}", dir.display());
    Ok(())
}

/// Read the URLs to crawl from a file; see [`files::parse_url_list`].
fn read_url_list(file: &Path) -> Result<Vec<Url>> {
    let text =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let (urls, rejected) = files::parse_url_list(&text)?;
    if !rejected.is_empty() {
        eprintln!(
            "warning: skipped {} line(s) that are not http(s) URLs, e.g. '{}'. Include http:// or https://.",
            rejected.len(),
            rejected[0]
        );
    }
    if urls.is_empty() {
        bail!("no URLs found in {}", file.display());
    }
    Ok(urls)
}
