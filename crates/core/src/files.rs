//! Where crawls are stored, and reading lists of URLs. Shared by the command line and the
//! desktop app, so both see the same crawls.

use anyhow::{Context, Result, anyhow, bail};
use std::collections::HashSet;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use url::Url;

/// The user's folder for stored crawls.
pub fn crawls_dir() -> Result<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "SpiderCraft")
        .ok_or_else(|| anyhow!("could not determine the user's data folder"))?;
    Ok(dirs.data_dir().join("crawls"))
}

/// The folder in the user's documents for files that nobody chose a place for.
pub fn documents_dir() -> PathBuf {
    let user = directories::UserDirs::new();
    user.and_then(|u| u.document_dir().map(Path::to_path_buf))
        .unwrap_or_else(std::env::temp_dir)
        .join("SpiderCraft")
}

/// The id people type for a crawl: its file name without the ending.
pub fn crawl_id(db: &Path) -> String {
    db.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The stored crawl in `dir` with this id, or the only one whose id starts with it.
pub fn find_crawl(dir: &Path, id: &str) -> Result<PathBuf> {
    let mut found: Vec<_> = stored_crawls(dir)?
        .into_iter()
        .filter(|p| crawl_id(p).starts_with(id))
        .collect();
    if let Some(i) = found.iter().position(|p| crawl_id(p) == id) {
        return Ok(found.swap_remove(i));
    }
    match found.len() {
        1 => Ok(found.swap_remove(0)),
        0 => bail!("no crawl '{id}' found in {}", dir.display()),
        n => bail!("'{id}' matches {n} crawls; give more characters"),
    }
}

/// A new database file in `dir`: a timestamp plus a random suffix, sortable by date.
pub fn new_crawl_path(dir: &Path) -> PathBuf {
    let now = spidercraft_store::now_rfc3339().replace([':', '-'], "");
    let rand = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    dir.join(format!(
        "crawl-{}-{:08x}.sqlite",
        now.trim_end_matches('Z'),
        rand ^ std::process::id()
    ))
}

/// Every crawl database in `dir`, oldest first. A missing folder has no crawls.
pub fn stored_crawls(dir: &Path) -> Result<Vec<PathBuf>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "sqlite"))
        .collect();
    paths.sort();
    Ok(paths)
}

/// Delete a stored crawl and its side files. Refused while the crawl is running.
pub fn delete_crawl(db: &Path) -> Result<()> {
    if db.extension().is_none_or(|e| e != "sqlite") {
        bail!("not a crawl database: {}", db.display());
    }
    let lock = CrawlLock::take(db)?;
    std::fs::remove_file(db).with_context(|| format!("deleting {}", db.display()))?;
    for side in ["sqlite-wal", "sqlite-shm"] {
        let _ = std::fs::remove_file(db.with_extension(side));
    }
    drop(lock);
    Ok(())
}

/// Held while a crawl runs, so that no other program writes to the same database. The operating
/// system releases it if the program crashes.
#[derive(Debug)]
pub struct CrawlLock {
    file: Option<File>,
    path: PathBuf,
}

impl CrawlLock {
    pub fn take(db: &Path) -> Result<CrawlLock> {
        let path = db.with_extension("lock");
        let file = File::create(&path).with_context(|| format!("creating {}", path.display()))?;
        match file.try_lock() {
            Ok(()) => Ok(CrawlLock {
                file: Some(file),
                path,
            }),
            Err(TryLockError::WouldBlock) => {
                bail!("this crawl is already running in another window")
            }
            Err(TryLockError::Error(e)) => {
                Err(e).with_context(|| format!("locking {}", path.display()))
            }
        }
    }
}

impl Drop for CrawlLock {
    fn drop(&mut self) {
        drop(self.file.take());
        let _ = std::fs::remove_file(&self.path);
    }
}

/// URLs from a text (one per line; `#` comments allowed; the first column of a table) or an XML
/// sitemap (`<urlset>` with `<loc>` entries). URLs must include http:// or https://. Returns
/// the URLs without repeats, and the entries that aren't URLs.
pub fn parse_url_list(text: &str) -> Result<(Vec<Url>, Vec<String>)> {
    if text.contains("<sitemapindex") {
        bail!("sitemap index files are not supported yet; list the child sitemaps' URLs instead");
    }
    let candidates: Vec<String> = if text.contains("<urlset") {
        text.split("<loc>")
            .skip(1)
            .filter_map(|s| s.split("</loc>").next())
            .map(|s| xml_unescape(s.trim()))
            .collect()
    } else {
        text.trim_start_matches('\u{feff}')
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| {
                l.split([',', '\t', ';'])
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches('"')
                    .to_string()
            })
            .collect()
    };
    let mut seen = HashSet::new();
    let mut urls = Vec::new();
    let mut rejected = Vec::new();
    for c in candidates {
        match Url::parse(&c) {
            Ok(u) if matches!(u.scheme(), "http" | "https") => {
                if seen.insert(u.clone()) {
                    urls.push(u);
                }
            }
            _ => rejected.push(c),
        }
    }
    Ok((urls, rejected))
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_text_tables_and_sitemaps() {
        let (urls, rejected) = parse_url_list(
            "\u{feff}https://a.test/\n# a comment\n\nhttps://a.test/b;200;OK\nhttps://a.test/\na.test/no-scheme\n",
        )
        .unwrap();
        let urls: Vec<_> = urls.iter().map(Url::as_str).collect();
        assert_eq!(urls, ["https://a.test/", "https://a.test/b"]);
        assert_eq!(rejected, ["a.test/no-scheme"]);
        let (urls, _) =
            parse_url_list("<urlset><url><loc> https://a.test/?a=1&amp;b=2 </loc></url></urlset>")
                .unwrap();
        assert_eq!(urls[0].as_str(), "https://a.test/?a=1&b=2");
        assert!(parse_url_list("<sitemapindex>").is_err());
    }

    #[test]
    fn a_crawl_is_locked_while_in_use_and_can_be_deleted_after() {
        let dir = std::env::temp_dir().join(format!("spidercraft-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = new_crawl_path(&dir);
        std::fs::write(&db, "x").unwrap();
        assert_eq!(stored_crawls(&dir).unwrap(), std::slice::from_ref(&db));
        let lock = CrawlLock::take(&db).unwrap();
        assert!(CrawlLock::take(&db).is_err());
        assert!(delete_crawl(&db).is_err() && db.exists());
        drop(lock);
        delete_crawl(&db).unwrap();
        assert!(!db.exists());
        assert!(delete_crawl(&dir).is_err(), "only crawl databases");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir(&dir).unwrap();
    }
}
