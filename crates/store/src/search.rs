//! Words and phrases that were searched for, and where they were found.

use crate::{Store, view};
use anyhow::Result;
use rusqlite::{CachedStatement, OptionalExtension, Transaction, params};

/// A search, stored in the order of the settings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchRow {
    pub name: String,
    /// It reports the pages without a match.
    pub missing: bool,
    pub rule_json: String,
}

/// One match with the text around it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchRow {
    pub before: String,
    pub text: String,
    pub after: String,
}

/// What one search found on one page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageHits {
    /// The search's place in the list.
    pub search: u32,
    pub hits: u32,
    /// The first matches; there can be more than these.
    pub kept: Vec<MatchRow>,
}

/// Every search of a crawl, with what it found on one page.
pub type OnPage = Vec<(SearchRow, Option<PageHits>)>;

/// A search with its totals.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchCounts {
    pub search: SearchRow,
    /// Pages it reports.
    pub pages: u64,
    /// Matches on all pages.
    pub hits: u64,
}

/// SQL that is true when search `s` reports page `p`; `h` is its row in `search_hits`, if any.
/// A page that was not read to its end is never said to lack something.
macro_rules! reported {
    () => {
        "(CASE s.missing WHEN 0 THEN h.hits IS NOT NULL ELSE h.hits IS NULL AND p.searched = 1 END)"
    };
}
/// The searches `s` that report page `p`.
macro_rules! reporting {
    () => {
        concat!(
            "searches s LEFT JOIN search_hits h ON h.search = s.ord AND h.url_id = p.url_id WHERE ",
            reported!()
        )
    };
}
/// True when at least one search reports page `p`.
pub(crate) const REPORTED_BY_ANY: &str = concat!("EXISTS (SELECT 1 FROM ", reporting!(), ")");
/// The names of the searches that report page `p`.
pub(crate) const REPORTED_NAMES: &str = concat!(
    "(SELECT group_concat(s.name, ', ' ORDER BY s.ord) FROM ",
    reporting!(),
    ")"
);
pub(crate) const REPORTING_PAGE: &str = concat!(
    "SELECT s.name, s.missing, COALESCE(h.hits, 0), s.ord FROM pages p JOIN ",
    "searches s LEFT JOIN search_hits h ON h.search = s.ord AND h.url_id = p.url_id ",
    "WHERE p.url_id = ?1 AND ",
    reported!(),
    " ORDER BY s.ord"
);

/// Writes the results of pages inside a transaction.
pub(crate) struct FoundWriter<'t> {
    clear_hits: CachedStatement<'t>,
    clear_matches: CachedStatement<'t>,
    hits: CachedStatement<'t>,
    matches: CachedStatement<'t>,
}

impl<'t> FoundWriter<'t> {
    pub(crate) fn new(tx: &'t Transaction) -> rusqlite::Result<FoundWriter<'t>> {
        Ok(FoundWriter {
            clear_hits: tx.prepare_cached("DELETE FROM search_hits WHERE url_id = ?1")?,
            clear_matches: tx.prepare_cached("DELETE FROM search_matches WHERE url_id = ?1")?,
            hits: tx.prepare_cached(
                "INSERT INTO search_hits (search, url_id, hits) VALUES (?1, ?2, ?3)",
            )?,
            matches: tx.prepare_cached(
                "INSERT INTO search_matches (url_id, search, ord, before, text, after)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?,
        })
    }

    pub(crate) fn clear(&mut self, url_id: i64) -> rusqlite::Result<()> {
        self.clear_hits.execute([url_id])?;
        self.clear_matches.execute([url_id])?;
        Ok(())
    }

    pub(crate) fn write(&mut self, url_id: i64, found: &[PageHits]) -> rusqlite::Result<()> {
        for f in found {
            self.hits.execute(params![f.search, url_id, f.hits])?;
            for (i, m) in f.kept.iter().enumerate() {
                self.matches.execute(params![
                    url_id, f.search, i as i64, m.before, m.text, m.after
                ])?;
            }
        }
        Ok(())
    }
}

fn write_searches(tx: &Transaction, searches: &[SearchRow]) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM searches", [])?;
    let mut stmt =
        tx.prepare("INSERT INTO searches (ord, name, missing, rule_json) VALUES (?1, ?2, ?3, ?4)")?;
    for (i, s) in searches.iter().enumerate() {
        stmt.execute(params![i as i64, s.name, s.missing, s.rule_json])?;
    }
    Ok(())
}

impl Store {
    /// Store what the crawl looks for; done once, before any page is written.
    pub fn set_searches(&mut self, searches: &[SearchRow]) -> Result<()> {
        let tx = self.conn.transaction()?;
        write_searches(&tx, searches)?;
        tx.commit()?;
        Ok(())
    }

    /// Every search with its totals, and the number of pages that at least one of them reports.
    pub fn search_counts(&self) -> Result<(Vec<SearchCounts>, u64)> {
        let mut stmt = self.conn.prepare(
            "SELECT s.name, s.missing, s.rule_json,
                    CASE s.missing WHEN 0 THEN COUNT(h.url_id) ELSE
                        (SELECT COUNT(*) FROM pages p WHERE p.searched = 1 AND NOT EXISTS
                            (SELECT 1 FROM search_hits x WHERE x.search = s.ord AND x.url_id = p.url_id))
                    END,
                    COALESCE(SUM(h.hits), 0)
             FROM searches s LEFT JOIN search_hits h ON h.search = s.ord
             GROUP BY s.ord ORDER BY s.ord",
        )?;
        let counts = stmt
            .query_map([], |r| {
                Ok(SearchCounts {
                    search: SearchRow {
                        name: r.get(0)?,
                        missing: r.get(1)?,
                        rule_json: r.get(2)?,
                    },
                    pages: r.get::<_, i64>(3)? as u64,
                    hits: r.get::<_, i64>(4)? as u64,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if counts.is_empty() {
            return Ok((counts, 0));
        }
        let any: i64 = self.conn.query_row(
            &format!("SELECT COUNT(*) FROM pages p WHERE {REPORTED_BY_ANY}"),
            [],
            |r| r.get(0),
        )?;
        Ok((counts, any as u64))
    }

    /// The results of one page, for the searches that found something on it.
    pub fn found_on(&self, url_id: i64) -> Result<Vec<PageHits>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT search, hits FROM search_hits WHERE url_id = ?1 ORDER BY 1")?;
        let mut out = stmt
            .query_map([url_id], |r| {
                Ok(PageHits {
                    search: r.get(0)?,
                    hits: r.get(1)?,
                    kept: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut stmt = self.conn.prepare_cached(
            "SELECT before, text, after FROM search_matches
             WHERE url_id = ?1 AND search = ?2 ORDER BY ord",
        )?;
        for h in &mut out {
            h.kept = stmt
                .query_map(params![url_id, h.search], |r| {
                    Ok(MatchRow {
                        before: r.get(0)?,
                        text: r.get(1)?,
                        after: r.get(2)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
        }
        Ok(out)
    }

    /// Every search with what it found on one page, and whether the whole page was searched.
    /// Empty if the address isn't a page.
    pub fn searches_on(&self, url_id: i64) -> Result<(OnPage, bool)> {
        let whole = self
            .conn
            .prepare_cached("SELECT searched FROM pages WHERE url_id = ?1")?
            .query_row([url_id], |r| r.get(0))
            .optional()?;
        let Some(whole) = whole else {
            return Ok((Vec::new(), false));
        };
        let mut found = self.found_on(url_id)?.into_iter().peekable();
        let mut stmt = self
            .conn
            .prepare_cached("SELECT ord, name, missing, rule_json FROM searches ORDER BY ord")?;
        let rows = stmt.query_map([], |r| {
            let search = SearchRow {
                name: r.get(1)?,
                missing: r.get(2)?,
                rule_json: r.get(3)?,
            };
            Ok((r.get::<_, u32>(0)?, search))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (ord, search) = row?;
            out.push((search, found.next_if(|f| f.search == ord)));
        }
        Ok((out, whole))
    }

    /// Pages that the searches can have looked through, in the order they were found:
    /// id, address, and whether the whole page was searched.
    pub fn searched_pages(&self) -> Result<Vec<(i64, String, bool)>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.url_id, u.url, p.searched FROM pages p JOIN urls u ON u.id = p.url_id
             ORDER BY p.url_id",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Number of pages, and of those with a saved source.
    pub fn saved_pages(&self) -> Result<(u64, u64)> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*), COUNT(s.url_id) FROM pages p LEFT JOIN page_source s ON s.url_id = p.url_id",
            [],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)),
        )?)
    }

    /// Replace the searches and their results by what `look` finds in each saved page. It returns
    /// whether the page was whole, or `None` for one that can't be searched. Either everything is
    /// replaced or nothing.
    pub fn search_saved(
        &mut self,
        searches: &[SearchRow],
        config_json: &str,
        mut look: impl FnMut(&str) -> Option<(bool, Vec<PageHits>)>,
    ) -> Result<u64> {
        let tx = self.conn.transaction()?;
        write_searches(&tx, searches)?;
        tx.execute("UPDATE crawl SET config_json = ?1", [config_json])?;
        tx.execute_batch(
            "DELETE FROM search_hits; DELETE FROM search_matches; UPDATE pages SET searched = 0;",
        )?;
        let mut done = 0;
        {
            let mut writer = FoundWriter::new(&tx)?;
            let mut searched =
                tx.prepare_cached("UPDATE pages SET searched = ?2 WHERE url_id = ?1")?;
            let mut pages = tx.prepare(
                "SELECT p.url_id, s.html FROM pages p JOIN page_source s ON s.url_id = p.url_id",
            )?;
            let mut rows = pages.query([])?;
            while let Some(row) = rows.next()? {
                let id: i64 = row.get(0)?;
                let html = view::unpack(row.get_ref(1)?.as_blob()?)?;
                if let Some((whole, found)) = look(&html) {
                    writer.write(id, &found)?;
                    searched.execute(params![id, whole])?;
                    done += 1;
                }
            }
        }
        tx.commit()?;
        Ok(done)
    }
}
