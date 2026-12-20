//! robots.txt parsing and matching per RFC 9309 (Robots Exclusion Protocol).
//!
//! * The group whose `user-agent` matches our product token (case-insensitive) is used; if
//!   several groups match, their rules are combined. Without a match, the `*` groups apply.
//! * The most specific (longest) matching rule wins; on a tie, `allow` wins.
//! * `*` matches any sequence of characters, `$` anchors the end of the pattern.
//! * Only the first 500 KiB are parsed (the RFC's minimum).

/// Maximum robots.txt size we parse.
pub const MAX_ROBOTS_BYTES: usize = 500 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub allow: bool,
    /// Pattern, percent-encoded for comparison.
    pub pattern: String,
    pub line_no: usize,
    /// The original line, shown to users as the reason a URL is blocked.
    pub line: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Robots {
    /// No robots.txt, or 4xx: everything allowed.
    AllowAll,
    /// robots.txt unreachable (5xx or network error): RFC 9309 says assume full disallow.
    DisallowAll {
        reason: String,
    },
    Rules(Vec<Rule>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allowed,
    Blocked { line_no: usize, line: String },
}

impl Robots {
    /// Parse a robots.txt body for the given product token.
    pub fn parse(body: &str, token: &str) -> Robots {
        let body = truncate_utf8(body, MAX_ROBOTS_BYTES);
        let token = token.trim().to_ascii_lowercase();
        // (agents, rules) per group.
        let mut groups: Vec<(Vec<String>, Vec<Rule>)> = Vec::new();
        let mut last_was_agent = false;
        for (i, raw) in body.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            match key.as_str() {
                "user-agent" => {
                    if !last_was_agent || groups.is_empty() {
                        groups.push((Vec::new(), Vec::new()));
                    }
                    let agent: String = value
                        .split(['/', ' '])
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    groups.last_mut().unwrap().0.push(agent);
                    last_was_agent = true;
                }
                "allow" | "disallow" => {
                    last_was_agent = false;
                    let Some(group) = groups.last_mut() else {
                        continue; // rules before any user-agent line are ignored
                    };
                    if value.is_empty() {
                        continue; // an empty rule matches nothing
                    }
                    group.1.push(Rule {
                        allow: key == "allow",
                        pattern: encode_pattern(value),
                        line_no: i + 1,
                        line: raw.trim().to_string(),
                    });
                }
                _ => {
                    // sitemap, crawl-delay and other records don't end a group's agent list
                    // but are otherwise ignored here.
                }
            }
        }
        let pick = |want: &str| -> Option<Vec<Rule>> {
            let matched: Vec<Rule> = groups
                .iter()
                .filter(|(agents, _)| agents.iter().any(|a| a == want))
                .flat_map(|(_, rules)| rules.iter().cloned())
                .collect();
            groups
                .iter()
                .any(|(agents, _)| agents.iter().any(|a| a == want))
                .then_some(matched)
        };
        match pick(&token).or_else(|| pick("*")) {
            Some(rules) => Robots::Rules(rules),
            None => Robots::AllowAll,
        }
    }

    /// Check a URL's path and query (e.g. `/a/b?x=1`).
    pub fn check(&self, path_and_query: &str) -> Verdict {
        match self {
            Robots::AllowAll => Verdict::Allowed,
            Robots::DisallowAll { reason } => Verdict::Blocked {
                line_no: 0,
                line: reason.clone(),
            },
            Robots::Rules(rules) => {
                if path_and_query == "/robots.txt" {
                    return Verdict::Allowed;
                }
                let mut best: Option<&Rule> = None;
                for r in rules {
                    if pattern_matches(&r.pattern, path_and_query) {
                        let better = match best {
                            None => true,
                            Some(b) => {
                                r.pattern.len() > b.pattern.len()
                                    || (r.pattern.len() == b.pattern.len() && r.allow && !b.allow)
                            }
                        };
                        if better {
                            best = Some(r);
                        }
                    }
                }
                match best {
                    Some(r) if !r.allow => Verdict::Blocked {
                        line_no: r.line_no,
                        line: r.line.clone(),
                    },
                    _ => Verdict::Allowed,
                }
            }
        }
    }
}

fn truncate_utf8(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Percent-encode characters that the URL parser would encode, so patterns compare equal to
/// paths as we request them. Existing `%xx` escapes are upper-cased.
fn encode_pattern(p: &str) -> String {
    let mut out = String::with_capacity(p.len());
    let bytes = p.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            out.push('%');
            out.push(bytes[i + 1].to_ascii_uppercase() as char);
            out.push(bytes[i + 2].to_ascii_uppercase() as char);
            i += 3;
            continue;
        }
        if b.is_ascii_graphic() {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
        i += 1;
    }
    out
}

/// Match a robots pattern (`*` wildcard, trailing `$` anchor) against the start of `path`.
fn pattern_matches(pattern: &str, path: &str) -> bool {
    let (pat, anchored) = match pattern.strip_suffix('$') {
        Some(p) => (p, true),
        None => (pattern, false),
    };
    let p = pat.as_bytes();
    let s = path.as_bytes();
    // Iterative wildcard matching with backtracking to the last '*'.
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    loop {
        if pi == p.len() {
            if !anchored || si == s.len() {
                return true;
            }
        } else if p[pi] == b'*' {
            star = Some((pi, si));
            pi += 1;
            continue;
        } else if si < s.len() && p[pi] == s[si] {
            pi += 1;
            si += 1;
            continue;
        }
        // Mismatch (or anchored end not reached): backtrack.
        match star {
            Some((sp, ss)) if ss < s.len() => {
                star = Some((sp, ss + 1));
                pi = sp + 1;
                si = ss + 1;
            }
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocked(r: &Robots, path: &str) -> bool {
        matches!(r.check(path), Verdict::Blocked { .. })
    }

    #[test]
    fn picks_own_group_over_star() {
        let txt = "User-agent: *\nDisallow: /private/\n\nUser-agent: SpiderCraft/1.0\nDisallow: /only-us/\n";
        let r = Robots::parse(txt, "spidercraft");
        assert!(blocked(&r, "/only-us/x"));
        assert!(
            !blocked(&r, "/private/x"),
            "the * group must not apply when our group exists"
        );
        let other = Robots::parse(txt, "otherbot");
        assert!(blocked(&other, "/private/x"));
        assert!(!blocked(&other, "/only-us/x"));
    }

    #[test]
    fn groups_with_several_agents_and_merged_groups() {
        let txt = "user-agent: a\nuser-agent: spidercraft\ndisallow: /x\n\nuser-agent: spidercraft\ndisallow: /y\n";
        let r = Robots::parse(txt, "SpiderCraft");
        assert!(blocked(&r, "/x"));
        assert!(blocked(&r, "/y"));
    }

    #[test]
    fn longest_match_and_allow_wins_ties() {
        let r = Robots::parse(
            "User-agent: *\nDisallow: /folder/\nAllow: /folder/page.html\nDisallow: /tie\nAllow: /tie\n",
            "x",
        );
        assert!(blocked(&r, "/folder/other"));
        assert!(!blocked(&r, "/folder/page.html"));
        assert!(!blocked(&r, "/tie"));
        match r.check("/folder/other") {
            Verdict::Blocked { line_no, line } => {
                assert_eq!(line_no, 2);
                assert_eq!(line, "Disallow: /folder/");
            }
            v => panic!("{v:?}"),
        }
    }

    #[test]
    fn wildcards_anchors_and_encoding() {
        let r = Robots::parse(
            "User-agent: *\nDisallow: /*.pdf$\nDisallow: /search*q=\nDisallow: /å\nDisallow:\n",
            "x",
        );
        assert!(blocked(&r, "/docs/a.pdf"));
        assert!(!blocked(&r, "/docs/a.pdf?x=1"));
        assert!(blocked(&r, "/search/results?q=shoes"));
        assert!(blocked(&r, "/%C3%A5ngest"));
        assert!(!blocked(&r, "/anything-else"));
        assert!(!blocked(&r, "/robots.txt"));
    }

    #[test]
    fn empty_or_missing_rules_allow_everything() {
        assert_eq!(Robots::parse("", "x"), Robots::AllowAll);
        assert_eq!(
            Robots::parse("# just a comment\nSitemap: /s.xml", "x"),
            Robots::AllowAll
        );
        let r = Robots::parse("User-agent: *\nDisallow:", "x");
        assert!(!blocked(&r, "/"));
        let d = Robots::DisallowAll {
            reason: "robots.txt unreachable".into(),
        };
        assert!(blocked(&d, "/"));
    }
}
