//! A sitemap in the XML format that search engines read (sitemaps.org, version 0.9).

/// The most addresses one sitemap file may hold.
pub const MAX_URLS: usize = 50_000;

/// The file for these addresses, each with the date it last changed if known. Addresses after the
/// first [`MAX_URLS`] are left out.
pub fn xml<'a>(pages: impl IntoIterator<Item = (&'a str, Option<&'a str>)>) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for (url, modified) in pages.into_iter().take(MAX_URLS) {
        out += "  <url>\n    <loc>";
        out += &escape(url);
        out += "</loc>\n";
        if let Some(date) = modified.and_then(w3c_date) {
            out += "    <lastmod>";
            out += &date;
            out += "</lastmod>\n";
        }
        out += "  </url>\n";
    }
    out += "</urlset>\n";
    out
}

/// Characters that have a meaning in XML, written as entities.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&apos;",
            // Not allowed in XML 1.0 at all.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// A Last-Modified header such as "Wed, 21 Oct 2015 07:28:00 GMT" as "2015-10-21".
pub fn w3c_date(header: &str) -> Option<String> {
    let mut parts = header.split_whitespace();
    parts.next()?;
    let day: u32 = parts.next()?.parse().ok()?;
    let month = match parts.next()?.to_ascii_lowercase().as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    let year: u32 = parts.next()?.parse().ok()?;
    ((1..=31).contains(&day) && (1990..=9999).contains(&year))
        .then(|| format!("{year:04}-{month:02}-{day:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_escaped_addresses_and_dates() {
        let x = xml([
            (
                "https://example.com/a?x=1&y=<2>",
                Some("Wed, 21 Oct 2015 07:28:00 GMT"),
            ),
            ("https://example.com/b", Some("not a date")),
        ]);
        assert!(x.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(x.contains("<loc>https://example.com/a?x=1&amp;y=&lt;2&gt;</loc>"));
        assert!(x.contains("<lastmod>2015-10-21</lastmod>"));
        assert_eq!(x.matches("<lastmod>").count(), 1);
        assert_eq!(x.matches("<url>").count(), 2);
        assert!(x.trim_end().ends_with("</urlset>"));
    }

    #[test]
    fn holds_at_most_the_allowed_number() {
        let urls: Vec<String> = (0..MAX_URLS + 3)
            .map(|i| format!("https://e.com/{i}"))
            .collect();
        let x = xml(urls.iter().map(|u| (u.as_str(), None)));
        assert_eq!(x.matches("<loc>").count(), MAX_URLS);
    }
}
