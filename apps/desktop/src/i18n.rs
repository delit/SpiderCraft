//! Interface texts. The English text in the code is the key; `texts/<language>.json` holds
//! the translations. A test checks that every text used in the code has one in every language.

use serde::{Deserialize, Serialize};
use spidercraft_core::rules;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// The computer's language when there are texts for it, otherwise English.
    #[default]
    System,
    German,
    English,
    Spanish,
    French,
    Portuguese,
    Swedish,
    Turkish,
    Japanese,
    Korean,
}

impl Language {
    pub fn resolve(self) -> rules::Lang {
        static SYSTEM: OnceLock<rules::Lang> = OnceLock::new();
        match self {
            Language::German => rules::Lang::De,
            Language::English => rules::Lang::En,
            Language::Spanish => rules::Lang::Es,
            Language::French => rules::Lang::Fr,
            Language::Portuguese => rules::Lang::Pt,
            Language::Swedish => rules::Lang::Sv,
            Language::Turkish => rules::Lang::Tr,
            Language::Japanese => rules::Lang::Ja,
            Language::Korean => rules::Lang::Ko,
            Language::System => *SYSTEM.get_or_init(|| {
                sys_locale::get_locale()
                    .and_then(|l| rules::Lang::from_locale(&l))
                    .unwrap_or(rules::Lang::En)
            }),
        }
    }

    /// The choices in the order they are shown: the computer's language first, then by the
    /// language's own name in alphabetical order.
    pub const SHOWN: [Language; 10] = [
        Language::System,
        Language::German,
        Language::English,
        Language::Spanish,
        Language::French,
        Language::Portuguese,
        Language::Swedish,
        Language::Turkish,
        Language::Japanese,
        Language::Korean,
    ];

    /// The language's name in itself; never translated.
    pub fn native_name(self) -> &'static str {
        match self {
            Language::System => "",
            Language::German => "Deutsch",
            Language::English => "English",
            Language::Spanish => "Español",
            Language::French => "Français",
            Language::Portuguese => "Português (Brasil)",
            Language::Swedish => "Svenska",
            Language::Turkish => "Türkçe",
            Language::Japanese => "日本語",
            Language::Korean => "한국어",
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

type Texts = HashMap<String, String>;

/// The translations of a language; empty for English, the language of the code.
fn translations(lang: rules::Lang) -> &'static Texts {
    static TEXTS: [OnceLock<Texts>; 9] = [const { OnceLock::new() }; 9];
    let source = match lang {
        rules::Lang::En => return TEXTS[0].get_or_init(Texts::new),
        rules::Lang::De => include_str!("../texts/de.json"),
        rules::Lang::Es => include_str!("../texts/es.json"),
        rules::Lang::Fr => include_str!("../texts/fr.json"),
        rules::Lang::Ja => include_str!("../texts/ja.json"),
        rules::Lang::Ko => include_str!("../texts/ko.json"),
        rules::Lang::Pt => include_str!("../texts/pt.json"),
        rules::Lang::Sv => include_str!("../texts/sv.json"),
        rules::Lang::Tr => include_str!("../texts/tr.json"),
    };
    let i = rules::Lang::ALL
        .iter()
        .position(|l| *l == lang)
        .unwrap_or(0);
    TEXTS[i].get_or_init(|| {
        serde_json::from_str(source)
            .unwrap_or_else(|e| panic!("texts/{}.json is not valid: {e}", lang.code()))
    })
}

/// The text in the current language.
pub fn tr(text: &'static str) -> &'static str {
    let text = translations(current())
        .get(text)
        .map_or(text, String::as_str);
    if cfg!(target_os = "macos") {
        mac_keys(text)
    } else {
        text
    }
}

/// On a Mac the shortcuts are held with Command, not Control, so the texts that name the key
/// say so. Each such text is changed once and kept.
fn mac_keys(text: &'static str) -> &'static str {
    if !text.contains("Ctrl") && !text.contains("Strg") {
        return text;
    }
    static CHANGED: std::sync::Mutex<std::collections::BTreeMap<&'static str, &'static str>> =
        std::sync::Mutex::new(std::collections::BTreeMap::new());
    let mut changed = CHANGED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    changed
        .entry(text)
        .or_insert_with(|| Box::leak(command_keys(text).into_boxed_str()))
}

/// A text with the Control key named as the Command key.
fn command_keys(text: &str) -> String {
    text.replace("Ctrl", "Cmd").replace("Strg", "Cmd")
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
    let separator = current().thousands();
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
    if current().decimal_comma() {
        s.replace('.', ",")
    } else {
        s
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
    #[test]
    fn a_mac_names_the_command_key() {
        assert_eq!(
            super::command_keys("Speichern (Strg+E). Ctrl und Plus"),
            "Speichern (Cmd+E). Cmd und Plus"
        );
        assert_eq!(
            super::command_keys("Nothing to change"),
            "Nothing to change"
        );
    }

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
        let names = regex::Regex::new(r"\{\w+\}").unwrap();
        let of = |t: &str| -> BTreeSet<_> {
            names.find_iter(t).map(|m| m.as_str().to_string()).collect()
        };
        for lang in rules::Lang::ALL
            .into_iter()
            .filter(|l| *l != rules::Lang::En)
        {
            let texts = translations(lang);
            let have: BTreeSet<String> = texts.keys().cloned().collect();
            let missing: Vec<_> = used.difference(&have).collect();
            let unused: Vec<_> = have.difference(&used).collect();
            assert!(missing.is_empty(), "{lang:?}: no translation: {missing:#?}");
            assert!(
                unused.is_empty(),
                "{lang:?}: not used in the code: {unused:#?}"
            );
            for (en, other) in texts {
                assert_eq!(of(en), of(other), "{lang:?}: different values in: {en}");
                assert!(!other.trim().is_empty(), "{lang:?}: empty: {en}");
            }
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
        set_current(rules::Lang::De);
        assert_eq!(
            (number(12_345).as_str(), size(2_500_000).as_str()),
            ("12.345", "2,5 MB")
        );
        set_current(rules::Lang::Ja);
        assert_eq!(number(12_345), "12,345");
        set_current(rules::Lang::En);
    }
}
