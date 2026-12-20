//! A table being written as CSV or as an Excel file. Every report goes through [`Book`], so
//! crawled text can never end up as a formula in either of them.

use anyhow::{Context, Result};
use rust_xlsxwriter::{Format, Workbook};
use std::borrow::Cow;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Prefix a cell that a spreadsheet could interpret as a formula with an apostrophe
/// (OWASP CSV-injection guidance): `=`, `+`, `-`, `@`, tab, carriage return.
pub fn neutralise(cell: &str) -> Cow<'_, str> {
    match cell.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => Cow::Owned(format!("'{cell}")),
        _ => Cow::Borrowed(cell),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub delimiter: u8,
    /// Start with a UTF-8 marker, without which Excel garbles letters such as å, ä and ö.
    pub bom: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Empty,
    Text(String),
    /// One of SpiderCraft's own words, such as `hyperlink`, which can be translated.
    Code(String),
    Number(u64),
    YesNo(bool),
}

pub(crate) fn code(v: impl Into<String>) -> Cell {
    Cell::Code(v.into())
}

impl From<String> for Cell {
    fn from(v: String) -> Cell {
        Cell::Text(v)
    }
}
impl From<&str> for Cell {
    fn from(v: &str) -> Cell {
        Cell::Text(v.into())
    }
}
impl From<u64> for Cell {
    fn from(v: u64) -> Cell {
        Cell::Number(v)
    }
}
impl From<u32> for Cell {
    fn from(v: u32) -> Cell {
        Cell::Number(v.into())
    }
}
impl From<u16> for Cell {
    fn from(v: u16) -> Cell {
        Cell::Number(v.into())
    }
}
impl From<bool> for Cell {
    fn from(v: bool) -> Cell {
        Cell::YesNo(v)
    }
}
impl<T: Into<Cell>> From<Option<T>> for Cell {
    fn from(v: Option<T>) -> Cell {
        v.map_or(Cell::Empty, Into::into)
    }
}

/// Words for people instead of the stable keys. The defaults keep the keys, for scripts.
pub trait Names {
    fn column(&self, key: &str) -> String {
        key.to_string()
    }
    fn code(&self, _column: &str, value: &str) -> String {
        value.to_string()
    }
    fn yes_no(&self, value: bool) -> String {
        value.to_string()
    }
}

/// Columns and words as they are called in `docs/CLI.md`.
pub struct Keys;
impl Names for Keys {}

/// Rows per sheet in Excel, with the header.
const SHEET_ROWS: u32 = 1_048_576;
/// Excel's limit for one cell, in UTF-16 units.
const CELL_UNITS: usize = 32_767;

struct Excel {
    book: Workbook,
    file: File,
    title: String,
    header: Vec<String>,
    sheets: usize,
    /// Next row on the current sheet.
    row: u32,
    /// Longest text per column so far.
    widths: Vec<usize>,
    last_row: u32,
}

impl Excel {
    /// Close the current sheet, if any: what depends on all of its rows.
    fn close_sheet(&mut self) -> Result<()> {
        if self.sheets == 0 || self.header.is_empty() {
            return Ok(());
        }
        let last = self.header.len() as u16 - 1;
        let sheet = self.book.worksheet_from_index(self.sheets - 1)?;
        sheet.autofilter(0, 0, self.row.max(1) - 1, last)?;
        for (i, w) in self.widths.iter().enumerate() {
            // Some room for the filter button.
            sheet.set_column_width(i as u16, (*w as f64 + 3.0).clamp(8.0, 70.0))?;
        }
        Ok(())
    }

    fn open_sheet(&mut self) -> Result<()> {
        self.close_sheet()?;
        self.sheets += 1;
        self.row = 1;
        self.widths = self.header.iter().map(|h| h.chars().count()).collect();
        let name = sheet_name(&self.title, self.sheets);
        let bold = Format::new().set_bold();
        // Rows go to a temporary file as they come, so the size of a report doesn't matter.
        let sheet = self.book.add_worksheet_with_constant_memory()?;
        sheet.set_name(name)?;
        sheet.set_freeze_panes(1, 0)?;
        for (i, h) in self.header.iter().enumerate() {
            sheet.write_string_with_format(0, i as u16, fitting(h), &bold)?;
        }
        Ok(())
    }

    fn row(&mut self, cells: Vec<Shown>) -> Result<()> {
        if self.row >= self.last_row {
            self.open_sheet()?;
        }
        let sheet = self.book.worksheet_from_index(self.sheets - 1)?;
        for (i, c) in cells.into_iter().enumerate() {
            let width = match c {
                Shown::Nothing => continue,
                Shown::Number(n) => {
                    sheet.write_number(self.row, i as u16, n as f64)?;
                    n.max(1).ilog10() as usize + 1
                }
                // Written as text, never as a formula or a link, whatever it looks like.
                Shown::Text(t) => {
                    let width = t.chars().take(70).count();
                    sheet.write_string(self.row, i as u16, fitting(&t))?;
                    width
                }
            };
            if let Some(w) = self.widths.get_mut(i) {
                *w = (*w).max(width);
            }
        }
        self.row += 1;
        Ok(())
    }
}

/// A text as a cell in Excel can hold it; a longer one is cut and ends in `…`.
fn fitting(text: &str) -> Cow<'_, str> {
    if text.len() <= CELL_UNITS || text.encode_utf16().count() <= CELL_UNITS {
        return text.into();
    }
    let mut units = 1;
    let end = text.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > CELL_UNITS
    });
    let end = end.map_or(text.len(), |(i, _)| i);
    format!("{}…", &text[..end]).into()
}

/// A name that Excel accepts: at most 31 characters and none of `[]:*?/\`.
fn sheet_name(title: &str, number: usize) -> String {
    let end = if number > 1 {
        format!(" {number}")
    } else {
        String::new()
    };
    let name: String = title
        .chars()
        .map(|c| {
            if "[]:*?/\\".contains(c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .take(31 - end.len())
        .collect();
    let name = name.trim().trim_matches('\'').trim();
    let name = if name.is_empty() { "SpiderCraft" } else { name };
    format!("{name}{end}")
}

enum Shown {
    Nothing,
    Number(u64),
    Text(String),
}

enum Out<'a> {
    Csv(Box<csv::Writer<Box<dyn Write + 'a>>>),
    Excel(Box<Excel>),
}

pub struct Book<'a> {
    out: Out<'a>,
    names: &'a dyn Names,
    keys: &'static [&'static str],
    rows: u64,
}

impl<'a> Book<'a> {
    pub fn csv(mut out: Box<dyn Write + 'a>, style: Style, names: &'a dyn Names) -> Result<Self> {
        if style.bom {
            out.write_all(b"\xef\xbb\xbf")?;
        }
        let csv = csv::WriterBuilder::new()
            .delimiter(style.delimiter)
            .from_writer(out);
        Ok(Book {
            out: Out::Csv(Box::new(csv)),
            names,
            keys: &[],
            rows: 0,
        })
    }

    /// An Excel file; `title` is the name of its sheet.
    pub fn excel(file: File, title: &str, names: &'a dyn Names) -> Book<'a> {
        Book {
            out: Out::Excel(Box::new(Excel {
                book: Workbook::new(),
                file,
                title: title.to_string(),
                header: Vec::new(),
                sheets: 0,
                row: 0,
                widths: Vec::new(),
                last_row: SHEET_ROWS,
            })),
            names,
            keys: &[],
            rows: 0,
        }
    }

    pub fn column_name(&self, key: &str) -> String {
        self.names.column(key)
    }

    /// The first row, as it should read. Comes before any other.
    pub fn header(&mut self, names: Vec<String>) -> Result<()> {
        match &mut self.out {
            Out::Csv(csv) => {
                csv.write_record(names.iter().map(|c| neutralise(c).into_owned()))?;
                Ok(())
            }
            Out::Excel(x) => {
                x.header = names;
                x.open_sheet()
            }
        }
    }

    /// The first row, by the keys of the columns.
    pub(crate) fn columns(&mut self, keys: &'static [&'static str]) -> Result<()> {
        self.keys = keys;
        self.header(keys.iter().map(|k| self.names.column(k)).collect())
    }

    pub fn row(&mut self, cells: Vec<Cell>) -> Result<()> {
        let mut shown = cells.into_iter().enumerate().map(|(i, c)| match c {
            Cell::Empty => Shown::Nothing,
            Cell::Text(t) => Shown::Text(t),
            Cell::Code(c) => {
                Shown::Text(self.names.code(self.keys.get(i).copied().unwrap_or(""), &c))
            }
            Cell::Number(n) => Shown::Number(n),
            Cell::YesNo(b) => Shown::Text(self.names.yes_no(b)),
        });
        match &mut self.out {
            Out::Csv(csv) => csv.write_record(shown.by_ref().map(|c| match c {
                Shown::Nothing => String::new(),
                Shown::Number(n) => n.to_string(),
                Shown::Text(t) => neutralise(&t).into_owned(),
            }))?,
            Out::Excel(x) => x.row(shown.collect())?,
        }
        self.rows += 1;
        Ok(())
    }

    /// Finish the file. Returns the number of rows without the header.
    pub fn finish(self) -> Result<u64> {
        match self.out {
            Out::Csv(mut csv) => csv.flush()?,
            Out::Excel(mut x) => {
                x.close_sheet()?;
                x.book.save_to_writer(x.file)?;
            }
        }
        Ok(self.rows)
    }
}

/// The file can't be replaced because another program, usually Excel, has it open.
#[derive(Debug)]
pub struct InUse(pub PathBuf);

impl std::fmt::Display for InUse {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(
            f,
            "{} is open in another program; close it there or choose another name",
            self.0.display()
        )
    }
}
impl std::error::Error for InUse {}

fn explain(e: std::io::Error, path: &Path) -> anyhow::Error {
    // Windows: "being used by another process", and what replacing such a file answers.
    let in_use = cfg!(windows) && path.exists() && matches!(e.raw_os_error(), Some(5 | 32 | 33));
    if in_use {
        InUse(path.to_path_buf()).into()
    } else {
        anyhow::Error::new(e).context(format!("writing {}", path.display()))
    }
}

/// Write a file beside its final name and swap it in when it is complete, so a failed export
/// never leaves half a file or destroys an earlier one.
pub fn replace_file<T>(path: &Path, write: impl FnOnce(File) -> Result<T>) -> Result<T> {
    if path.exists() {
        // Find out before the work, not after it.
        File::options()
            .write(true)
            .open(path)
            .map_err(|e| explain(e, path))?;
    }
    let mut beside = path.as_os_str().to_os_string();
    beside.push(".part");
    let beside = PathBuf::from(beside);
    let file = File::create(&beside).with_context(|| format!("writing {}", path.display()))?;
    let result = write(file).and_then(|done| match std::fs::rename(&beside, path) {
        Ok(()) => Ok(done),
        Err(e) => Err(explain(e, path)),
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{Data, Reader, Xlsx, open_workbook};

    #[test]
    fn neutralises_formula_cells() {
        assert_eq!(neutralise("=HYPERLINK(\"x\")"), "'=HYPERLINK(\"x\")");
        assert_eq!(neutralise("+1"), "'+1");
        assert_eq!(neutralise("-cmd"), "'-cmd");
        assert_eq!(neutralise("@SUM(A1)"), "'@SUM(A1)");
        assert_eq!(neutralise("\tx"), "'\tx");
        assert_eq!(neutralise("https://x.test/"), "https://x.test/");
        assert_eq!(neutralise(""), "");
    }

    #[test]
    fn names_sheets() {
        assert_eq!(sheet_name("Broken links", 1), "Broken links");
        assert_eq!(sheet_name("a/b [c]: 4*x?", 2), "a b  c   4 x 2");
        assert_eq!(sheet_name("'", 1), "SpiderCraft");
        assert_eq!(sheet_name(&"å".repeat(50), 12).chars().count(), 31);
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("spidercraft-book-{name}-{}", std::process::id()))
    }

    #[test]
    fn excel_files_hold_the_same_cells() {
        let path = temp("cells.xlsx");
        let awkward = [
            "=1+1",
            "https://x.test/",
            "Räksmörgås 🕷",
            "two\nlines",
            "bell \u{7}",
            "00123",
        ];
        let long = "🕷".repeat(20_000);
        let rows = replace_file(&path, |file| {
            let mut b = Book::excel(file, "Test: a/b", &Keys);
            if let Out::Excel(x) = &mut b.out {
                x.last_row = 5;
            }
            b.header(vec!["Text".into(), "Number".into(), "Yes".into()])?;
            for (i, t) in awkward.iter().enumerate() {
                b.row(vec![(*t).into(), (i as u64 * 1_000).into(), true.into()])?;
            }
            b.row(vec![long.as_str().into(), Cell::Empty, false.into()])?;
            b.finish()
        })
        .unwrap();
        assert_eq!(rows, 7);

        let mut x: Xlsx<_> = open_workbook(&path).unwrap();
        assert_eq!(x.sheet_names(), ["Test  a b", "Test  a b 2"]);
        let mut read = Vec::new();
        for s in x.sheet_names() {
            let range = x.worksheet_range(&s).unwrap();
            let mut rows = range.rows();
            let head: Vec<_> = rows.next().unwrap().iter().map(|c| c.to_string()).collect();
            assert_eq!(head, ["Text", "Number", "Yes"], "on every sheet");
            read.extend(rows.map(<[Data]>::to_vec));
            assert!(
                x.worksheet_formula(&s)
                    .unwrap()
                    .used_cells()
                    .next()
                    .is_none(),
                "nothing is a formula"
            );
        }
        assert_eq!(read.len(), 7);
        for (i, t) in awkward.iter().enumerate() {
            assert_eq!(read[i][0].to_string().replace("_x0007_", "\u{7}"), *t);
            assert_eq!(read[i][1], Data::Float(i as f64 * 1_000.0));
            assert_eq!(read[i][2], Data::String("true".into()));
        }
        let kept = read[6][0].to_string();
        assert_eq!(kept.encode_utf16().count(), 32_767);
        assert!(long.starts_with(kept.strip_suffix('…').unwrap()));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_failed_export_keeps_the_earlier_file() {
        let path = temp("kept.csv");
        std::fs::write(&path, "earlier").unwrap();
        let failed = replace_file(&path, |mut f| {
            f.write_all(b"half")?;
            anyhow::bail!("the disk is full") as Result<()>
        });
        assert!(failed.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "earlier");
        assert!(!temp("kept.csv.part").exists());
        replace_file(&path, |mut f| Ok(f.write_all(b"new")?)).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        std::fs::remove_file(&path).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_file_open_in_excel_is_explained() {
        use std::os::windows::fs::OpenOptionsExt;
        let path = temp("open.csv");
        std::fs::write(&path, "x").unwrap();
        // Excel lets others read the file but not write it.
        let held = File::options()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        let e = replace_file(&path, |_| Ok(())).unwrap_err();
        assert!(e.downcast_ref::<InUse>().is_some(), "{e:#}");
        drop(held);
        std::fs::remove_file(&path).unwrap();
    }
}
