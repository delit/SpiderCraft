//! Reading a website's own sitemaps: where robots.txt says they are, and what they list.
//!
//! Sitemaps are untrusted text. They are only searched for addresses, never run, and the
//! number of files and addresses read is limited.

/// At most this many sitemap files are read in one crawl, counting those an index names.
pub(crate) const MAX_FILES: usize = 50;
/// At most this many addresses are kept from one file; the format allows 50,000.
pub(crate) const MAX_LISTED: usize = 50_000;

/// What a sitemap file turned out to be.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Sitemap {
    /// A list of other sitemaps.
    Index(Vec<String>),
    /// A list of pages.
    Urls(Vec<String>),
    /// Neither: not a sitemap.
    Other,
}

/// The sitemaps named in a robots.txt, as written there.
pub(crate) fn named_in_robots(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let l = l.split('#').next().unwrap_or("").trim();
            let (key, value) = l.split_once(':')?;
            key.trim()
                .eq_ignore_ascii_case("sitemap")
                .then(|| value.trim().to_string())
        })
        .filter(|v| !v.is_empty())
        .take(MAX_FILES)
        .collect()
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The namespace prefix of the root element `root`, such as `sm:` in `<sm:urlset>`, or `""`.
fn prefix_of(head: &str, root: &str) -> Option<String> {
    let at = head
        .find(&format!("{root} "))
        .or_else(|| head.find(&format!("{root}>")))?;
    let before = &head[..at];
    let prefix = &before[before.rfind('<')? + 1..];
    (prefix.is_empty() || (prefix.ends_with(':') && !prefix.contains(char::is_whitespace)))
        .then(|| prefix.to_string())
}

/// The addresses in the `<loc>` elements of the sitemap's own namespace; those of extensions,
/// such as `<image:loc>`, are not pages.
fn locs(text: &str, prefix: &str, max: usize) -> Vec<String> {
    let open = format!("<{prefix}loc>");
    text.split(open.as_str())
        .skip(1)
        .filter_map(|s| {
            let value = unescape(s.split("</").next()?.trim());
            let value = value
                .trim_start_matches("<![CDATA[")
                .trim_end_matches("]]>")
                .trim()
                .to_string();
            (!value.is_empty()).then_some(value)
        })
        .take(max)
        .collect()
}

pub(crate) fn read(text: &str) -> Sitemap {
    let head = &text[..text.floor_char_boundary(4096)];
    if let Some(prefix) = prefix_of(head, "sitemapindex") {
        Sitemap::Index(locs(text, &prefix, MAX_FILES))
    } else if let Some(prefix) = prefix_of(head, "urlset") {
        Sitemap::Urls(locs(text, &prefix, MAX_LISTED))
    } else {
        Sitemap::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_sitemaps_in_robots_txt() {
        let robots = "User-agent: *\nDisallow: /x\nSitemap: https://a.test/s1.xml # main\n\
                      sitemap:https://a.test/s2.xml\nSitemap:\n";
        assert_eq!(
            named_in_robots(robots),
            ["https://a.test/s1.xml", "https://a.test/s2.xml"]
        );
    }

    #[test]
    fn reads_lists_and_indexes() {
        let list = r#"<?xml version="1.0"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
            <url><loc> https://a.test/?a=1&amp;b=2 </loc><lastmod>2026-01-01</lastmod></url>
            <url><loc><![CDATA[https://a.test/c]]></loc></url></urlset>"#;
        assert_eq!(
            read(list),
            Sitemap::Urls(vec![
                "https://a.test/?a=1&b=2".into(),
                "https://a.test/c".into()
            ])
        );
        let index = "<sm:sitemapindex xmlns:sm='x'><sm:sitemap><sm:loc>https://a.test/s.xml</sm:loc></sm:sitemap></sm:sitemapindex>";
        assert_eq!(
            read(index),
            Sitemap::Index(vec!["https://a.test/s.xml".into()])
        );
        assert_eq!(read("<html><body>no</body></html>"), Sitemap::Other);
        // An image extension's own location tag is not a page.
        let images = "<urlset><url><loc>https://a.test/p</loc><image:image><image:loc>https://a.test/i.png</image:loc></image:image></url></urlset>";
        assert_eq!(read(images), Sitemap::Urls(vec!["https://a.test/p".into()]));
    }
}
