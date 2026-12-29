//! The user's choices, kept in a JSON file between sessions. Passwords are never part of it.

use crate::i18n::Language;
use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use spidercraft_core::{CrawlConfig, rules::Lang};
use spidercraft_store::Side;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// What AI assistants that are connected to the program may do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Assistant {
    /// The only folder where they may save files; none is the standard one.
    pub folder: Option<PathBuf>,
    /// The longest reply they get, in thousands of bytes.
    pub reply_kb: u32,
    /// The most addresses in one of their crawls.
    pub max_addresses: u64,
}

impl Default for Assistant {
    fn default() -> Self {
        Assistant {
            folder: None,
            reply_kb: 100,
            max_addresses: 1_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Delimiter {
    /// Semicolon in Swedish, as Swedish Excel expects; otherwise comma.
    #[default]
    ByLanguage,
    Comma,
    Semicolon,
    Tab,
}

/// The kind of file that tables are saved as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FileType {
    #[default]
    Excel,
    Csv,
}

impl FileType {
    pub fn extension(self) -> &'static str {
        match self {
            FileType::Excel => "xlsx",
            FileType::Csv => "csv",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FileType::Excel => "Excel",
            FileType::Csv => "CSV",
        }
    }

    /// The kind a file's name says it is.
    pub fn of(file: &Path) -> Option<FileType> {
        let e = file.extension()?.to_str()?.to_ascii_lowercase();
        match e.as_str() {
            "xlsx" => Some(FileType::Excel),
            "csv" | "txt" | "tsv" => Some(FileType::Csv),
            _ => None,
        }
    }
}

impl Delimiter {
    pub fn byte(self, lang: Lang) -> u8 {
        match (self, lang) {
            (Delimiter::Comma, _) => b',',
            (Delimiter::Semicolon, _) => b';',
            // Where the decimal sign is a comma, spreadsheets expect semicolons.
            (Delimiter::ByLanguage, lang) if lang.decimal_comma() => b';',
            (Delimiter::ByLanguage, _) => b',',
            (Delimiter::Tab, _) => b'\t',
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub language: Language,
    pub theme: Theme,
    /// The accent colour as a hue in degrees; none is the standard colour.
    pub accent: Option<u16>,
    /// Size of everything in the window; 1 is normal.
    pub zoom: f32,
    /// Start addresses used before, newest first.
    pub recent: Vec<String>,
    pub hidden_views: BTreeSet<String>,
    pub hidden_details: BTreeSet<String>,
    /// Chosen columns per view, in order. Views that aren't listed use their standard columns.
    pub columns: BTreeMap<String, Vec<String>>,
    pub show_views: bool,
    /// Every view lists only addresses on the crawled website.
    pub only_internal: bool,
    /// Every view lists only addresses on other websites. Not together with the one above.
    pub only_external: bool,
    /// Named groups of addresses; see [`crate::segments`].
    pub segments: Vec<crate::segments::Segment>,
    pub show_findings: bool,
    pub show_details: bool,
    pub file_type: FileType,
    pub delimiter: Delimiter,
    /// Suggested name of exported files; see [`file_name`].
    pub file_pattern: String,
    pub last_folder: Option<PathBuf>,
    pub assistant: Assistant,
    /// Settings for the next crawl.
    pub crawl: CrawlConfig,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            language: Language::System,
            theme: Theme::System,
            accent: None,
            zoom: 1.0,
            recent: Vec::new(),
            hidden_views: BTreeSet::new(),
            hidden_details: BTreeSet::new(),
            columns: BTreeMap::new(),
            show_views: true,
            only_internal: false,
            only_external: false,
            segments: Vec::new(),
            show_findings: true,
            show_details: true,
            file_type: FileType::Excel,
            delimiter: Delimiter::ByLanguage,
            file_pattern: DEFAULT_PATTERN.into(),
            last_folder: None,
            assistant: Assistant::default(),
            crawl: crate::phrases::standard(Language::System),
        }
    }
}

pub const DEFAULT_PATTERN: &str = "{domain} {report} {date}";
const MAX_RECENT: usize = 15;

impl Prefs {
    pub fn default_file() -> Result<PathBuf> {
        let dirs = directories::ProjectDirs::from("", "", "SpiderCraft")
            .ok_or_else(|| anyhow!("could not determine the user's settings folder"))?;
        Ok(dirs.config_dir().join("desktop.json"))
    }

    /// The addresses every view keeps to.
    pub fn side(&self) -> Side {
        match (self.only_internal, self.only_external) {
            (true, _) => Side::Internal,
            (_, true) => Side::External,
            _ => Side::Both,
        }
    }

    pub fn keep_to(&mut self, side: Side) {
        self.only_internal = side == Side::Internal;
        self.only_external = side == Side::External;
    }

    fn parse(text: &str) -> Result<Prefs> {
        let mut p: Prefs = serde_json::from_str(text)?;
        p.crawl.validate()?;
        // Limits that still have an older standard value get the new one (2026-12-19). A limit
        // someone has chosen is kept.
        let t = &mut p.crawl.checks.thresholds;
        let standard = spidercraft_core::rules::Thresholds::default();
        if t.heading_max_chars == 70 {
            t.heading_max_chars = standard.heading_max_chars;
        }
        if t.alt_max_chars == 100 {
            t.alt_max_chars = standard.alt_max_chars;
        }
        if t.max_image_bytes == 100 * 1024 {
            t.max_image_bytes = standard.max_image_bytes;
        }
        crate::phrases::update(&mut p.crawl, p.language);
        // SpiderCraft's own name carries its version, which is that of now.
        let agent = &mut p.crawl.request.user_agent;
        let version = agent
            .strip_prefix("Mozilla/5.0 (compatible; SpiderCraft/")
            .and_then(|rest| rest.strip_suffix(')'));
        if version.is_some_and(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.')) {
            *agent = spidercraft_core::config::RequestConfig::default().user_agent;
        }
        // Earlier versions kept a password that was written in an address.
        for address in &mut p.recent {
            if let Ok(mut url) = url::Url::parse(address)
                && spidercraft_core::login::take_from(&mut url).is_some()
            {
                *address = url.into();
            }
        }
        p.zoom = p.zoom.clamp(0.5, 3.0);
        p.accent = p.accent.map(|hue| hue % 360);
        Ok(p)
    }

    /// The choices, for a reader that leaves the file as it is.
    pub fn read(file: &Path) -> Result<Prefs> {
        match std::fs::read_to_string(file) {
            Ok(text) => Prefs::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Prefs::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Read the file. One that can't be understood is kept under another name, and the standard
    /// choices are used; the second value says so.
    pub fn load(file: &Path) -> (Prefs, Option<String>) {
        let Ok(text) = std::fs::read_to_string(file) else {
            return (Prefs::default(), None);
        };
        match Prefs::parse(&text) {
            Ok(p) => (p, None),
            Err(e) => {
                let _ = std::fs::rename(file, file.with_extension("unreadable.json"));
                (Prefs::default(), Some(format!("{e:#}")))
            }
        }
    }

    pub fn save(&self, file: &Path) -> Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Written beside and then swapped in, so a crash can't leave half a file.
        let beside = file.with_extension("new");
        std::fs::write(&beside, serde_json::to_string_pretty(self)?)
            .and_then(|()| std::fs::rename(&beside, file))
            .with_context(|| format!("saving {}", file.display()))
    }

    pub fn remember(&mut self, address: &str) {
        self.recent.retain(|r| r != address);
        self.recent.insert(0, address.to_string());
        self.recent.truncate(MAX_RECENT);
    }
}

/// The suggested name of an exported file. `{domain}`, `{report}`, `{date}` and `{time}` in the
/// pattern are replaced, and characters not allowed in file names are left out.
pub fn file_name(pattern: &str, domain: &str, report: &str, now: &str, extension: &str) -> String {
    let (date, time) = now.split_once('T').unwrap_or((now, ""));
    let name = pattern
        .replace("{domain}", domain)
        .replace("{report}", report)
        .replace("{date}", date)
        .replace(
            "{time}",
            &time.trim_end_matches('Z').replace(':', ".")[..time.len().min(5)],
        );
    let clean: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .take(120)
        .collect();
    let clean = clean.trim().trim_end_matches('.');
    if clean.is_empty() {
        return format!("export.{extension}");
    }
    format!("{clean}.{extension}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_files() {
        let name = |p| {
            file_name(
                p,
                "a.test:8080",
                "Broken links",
                "2026-12-17T09:05:33Z",
                "csv",
            )
        };
        assert_eq!(
            name(DEFAULT_PATTERN),
            "a.test-8080 Broken links 2026-12-17.csv"
        );
        assert_eq!(name("{time}/../x"), "09.05-..-x.csv");
        assert_eq!(name("  "), "export.csv");
    }

    #[test]
    fn saves_loads_and_sets_aside_broken_files() {
        let dir = std::env::temp_dir().join(format!("spidercraft-prefs-{}", std::process::id()));
        let file = dir.join("desktop.json");
        assert_eq!(Prefs::load(&file), (Prefs::default(), None));
        let mut p = Prefs::default();
        for i in 0..20 {
            p.remember(&format!("https://a.test/{i}"));
        }
        p.remember("https://a.test/10");
        assert_eq!(
            (p.recent.len(), p.recent[0].as_str()),
            (15, "https://a.test/10")
        );
        for side in [Side::Internal, Side::External, Side::Both] {
            p.keep_to(side);
            assert_eq!(p.side(), side);
        }
        p.crawl.speed.concurrency = 2;
        p.save(&file).unwrap();
        assert_eq!(Prefs::load(&file), (p, None));
        std::fs::write(&file, "{ nonsense").unwrap();
        let (p, problem) = Prefs::load(&file);
        assert!(p == Prefs::default() && problem.is_some());
        assert!(file.with_extension("unreadable.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_standard_limits_get_the_new_ones() {
        let mut p = Prefs::default();
        let t = &mut p.crawl.checks.thresholds;
        (t.heading_max_chars, t.alt_max_chars, t.max_image_bytes) = (70, 90, 100 * 1024);
        let now = p.crawl.request.user_agent.clone();
        p.crawl.request.user_agent = "Mozilla/5.0 (compatible; SpiderCraft/0.1.0)".into();
        p.recent = vec!["https://me:hidden@example.com/".into()];
        let read = Prefs::parse(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(read.recent, ["https://example.com/"]);
        assert_eq!(read.crawl.request.user_agent, now);
        let t = &read.crawl.checks.thresholds;
        // Old standards move; a limit someone chose stays.
        assert_eq!(
            (t.heading_max_chars, t.alt_max_chars, t.max_image_bytes),
            (100, 90, 450 * 1024)
        );
    }
}
