//! Interface texts. The English text in the code is the key; `texts/sv.json` holds the
//! translations. A test checks that every text used in the code has one.

use serde::{Deserialize, Serialize};
use spidercraft_core::rules;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// Swedish on a Swedish computer, otherwise English.
    #[default]
    System,
    English,
    Swedish,
}

impl Language {
    pub fn resolve(self) -> rules::Lang {
        static SYSTEM: OnceLock<rules::Lang> = OnceLock::new();
        match self {
            Language::English => rules::Lang::En,
            Language::Swedish => rules::Lang::Sv,
            Language::System => *SYSTEM.get_or_init(|| match sys_locale::get_locale() {
                Some(l) if l.to_ascii_lowercase().starts_with("sv") => rules::Lang::Sv,
                _ => rules::Lang::En,
            }),
        }
    }
}

thread_local! {
    static CURRENT: Cell<rules::Lang> = const { Cell::new(rules::Lang::En) };
}

/// Set the language of the interface thread; called at the start of every frame.
pub fn set_current(lang: rules::Lang) {
    CURRENT.set(lang);
}

pub fn current() -> rules::Lang {
    CURRENT.get()
}

fn swedish() -> &'static HashMap<String, String> {
    static SV: OnceLock<HashMap<String, String>> = OnceLock::new();
    SV.get_or_init(|| {
        serde_json::from_str(include_str!("../texts/sv.json")).expect("texts/sv.json is valid")
    })
}

/// The text in the current language.
pub fn tr(text: &'static str) -> &'static str {
    match current() {
        rules::Lang::En => text,
        rules::Lang::Sv => swedish().get(text).map_or(text, String::as_str),
    }
}

/// Put values into a text: `fill(tr("{n} pages"), &[("n", "5")])`.
pub fn fill(text: &str, values: &[(&str, &str)]) -> String {
    let mut out = text.to_string();
    for (name, value) in values {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// A whole number with thousands separated the way the current language does it.
pub fn number(n: u64) -> String {
    let digits = n.to_string();
    let separator = match current() {
        rules::Lang::En => ',',
        rules::Lang::Sv => '\u{a0}',
    };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

/// A number with `places` decimals.
pub fn decimal(v: f64, places: usize) -> String {
    let s = format!("{v:.places$}");
    match current() {
        rules::Lang::En => s,
        rules::Lang::Sv => s.replace('.', ","),
    }
}

/// A size in B, kB or MB.
pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{} kB", decimal(bytes as f64 / 1e3, 1)),
        1_000_000..1_000_000_000 => format!("{} MB", decimal(bytes as f64 / 1e6, 1)),
        _ => format!("{} GB", decimal(bytes as f64 / 1e9, 2)),
    }
}

/// `part` of `whole` as a percentage.
pub fn percent(part: u64, whole: u64) -> String {
    if whole == 0 {
        return "–".into();
    }
    format!("{} %", decimal(part as f64 * 100.0 / whole as f64, 1))
}

pub fn duration(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The moment in the computer's time zone, or in UTC if that isn't known.
fn local(t: time::OffsetDateTime) -> time::OffsetDateTime {
    t.to_offset(time::UtcOffset::local_offset_at(t).unwrap_or(time::UtcOffset::UTC))
}

/// The time now in the computer's time zone, as `YYYY-MM-DDTHH:MM:SS`.
pub fn local_now() -> String {
    let t = local(time::OffsetDateTime::now_utc());
    format!(
        "{}T{:02}:{:02}:{:02}",
        t.date(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

fn moment(t: time::OffsetDateTime) -> String {
    let t = local(t);
    format!("{} {:02}:{:02}", t.date(), t.hour(), t.minute())
}

/// A stored time (RFC 3339) as `YYYY-MM-DD HH:MM` in the computer's time zone.
pub fn local_time(stored: &str) -> String {
    use time::format_description::well_known::Rfc3339;
    time::OffsetDateTime::parse(stored, &Rfc3339).map_or_else(|_| stored.to_string(), moment)
}

pub fn local_file_time(t: std::time::SystemTime) -> String {
    moment(t.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Every `tr("…")` in the source.
    fn used() -> BTreeSet<String> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        let call = regex::Regex::new(r#"\btr\(\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)"#).unwrap();
        let any = regex::Regex::new(r"\btr\(").unwrap();
        let continued = regex::Regex::new(r"\\\r?\n\s*").unwrap();
        let mut out = BTreeSet::new();
        for file in std::fs::read_dir(dir).unwrap() {
            let path = file.unwrap().path();
            if path.ends_with("i18n.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let found: Vec<_> = call.captures_iter(&text).collect();
            assert_eq!(
                found.len(),
                any.find_iter(&text).count(),
                "{}: tr() takes a text written out in the code",
                path.display()
            );
            out.extend(found.iter().map(|c| {
                continued
                    .replace_all(&c[1], "")
                    .replace("\\\"", "\"")
                    .replace("\\n", "\n")
                    .replace("\\\\", "\\")
            }));
        }
        out
    }

    #[test]
    fn every_text_is_translated_and_none_is_left_over() {
        let used = used();
        let have: BTreeSet<String> = swedish().keys().cloned().collect();
        let missing: Vec<_> = used.difference(&have).collect();
        let unused: Vec<_> = have.difference(&used).collect();
        assert!(missing.is_empty(), "no translation: {missing:#?}");
        assert!(unused.is_empty(), "not used in the code: {unused:#?}");
        let names = regex::Regex::new(r"\{\w+\}").unwrap();
        for (en, sv) in swedish() {
            let of =
                |t| -> BTreeSet<_> { names.find_iter(t).map(|m| m.as_str().to_string()).collect() };
            assert_eq!(of(en), of(sv), "different values in: {en}");
            assert!(!sv.trim().is_empty(), "empty: {en}");
        }
    }

    #[test]
    fn numbers_follow_the_language() {
        set_current(rules::Lang::En);
        assert_eq!(
            (number(1_234_567).as_str(), number(999).as_str()),
            ("1,234,567", "999")
        );
        assert_eq!(
            (size(1_500).as_str(), percent(1, 8).as_str()),
            ("1.5 kB", "12.5 %")
        );
        set_current(rules::Lang::Sv);
        assert_eq!(
            (number(12_345).as_str(), size(2_500_000).as_str()),
            ("12\u{a0}345", "2,5 MB")
        );
        assert_eq!(duration(3_725.4), "1:02:05");
        set_current(rules::Lang::En);
    }
}
