//! Whether AI services can read and cite the website: which AI crawlers robots.txt lets in,
//! whether the server answers them like a browser, llms.txt, pages built by JavaScript and
//! the meta tags that refuse AI use.
//!
//! The crawl stores robots.txt, llms.txt and the answers to the start page; the verdicts are
//! made here, so a crawl can be checked again with newer rules.

use crate::Sink;
use crate::page::PageCtx;
use spidercraft_parse::robots::{Robots, Verdict};
use spidercraft_store::{AuditUrl, BotProbe, SiteFile, Store};
use url::Url;

/// What an AI crawler reads pages for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Finds pages to show and cite in an AI service's answers.
    Search,
    /// Opens a page when someone asks the AI service about it.
    User,
    /// Collects text to train AI models.
    Training,
}

/// One AI crawler, by its robots.txt name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bot {
    pub token: &'static str,
    pub owner: &'static str,
    pub purpose: Purpose,
    /// What it sends as its user agent, when it is a crawler of its own. `None` for names that
    /// only say what pages fetched by another crawler may be used for, such as Google-Extended.
    pub user_agent: Option<&'static str>,
}

const fn bot(
    token: &'static str,
    owner: &'static str,
    purpose: Purpose,
    user_agent: Option<&'static str>,
) -> Bot {
    Bot {
        token,
        owner,
        purpose,
        user_agent,
    }
}

use Purpose::{Search, Training, User};

/// The AI crawlers the checks know, as their owners document them. Search crawlers first.
pub const BOTS: &[Bot] = &[
    bot(
        "OAI-SearchBot",
        "OpenAI",
        Search,
        Some(
            "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko); compatible; OAI-SearchBot/1.3; +https://openai.com/searchbot",
        ),
    ),
    bot(
        "Claude-SearchBot",
        "Anthropic",
        Search,
        Some(
            "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; Claude-SearchBot/1.0; +Claude-SearchBot@anthropic.com)",
        ),
    ),
    bot(
        "PerplexityBot",
        "Perplexity",
        Search,
        Some(
            "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; PerplexityBot/1.0; +https://perplexity.ai/perplexitybot)",
        ),
    ),
    bot(
        "ChatGPT-User",
        "OpenAI",
        User,
        Some(
            "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko); compatible; ChatGPT-User/1.0; +https://openai.com/bot",
        ),
    ),
    bot(
        "Claude-User",
        "Anthropic",
        User,
        Some(
            "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; Claude-User/1.0; +Claude-User@anthropic.com)",
        ),
    ),
    bot(
        "Perplexity-User",
        "Perplexity",
        User,
        Some(
            "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; Perplexity-User/1.0; +https://perplexity.ai/perplexity-user)",
        ),
    ),
    bot(
        "GPTBot",
        "OpenAI",
        Training,
        Some(
            "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko); compatible; GPTBot/1.3; +https://openai.com/gptbot",
        ),
    ),
    bot(
        "ClaudeBot",
        "Anthropic",
        Training,
        Some(
            "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; ClaudeBot/1.0; +claudebot@anthropic.com)",
        ),
    ),
    bot("Google-Extended", "Google", Training, None),
    bot("Applebot-Extended", "Apple", Training, None),
    bot(
        "CCBot",
        "Common Crawl",
        Training,
        Some("CCBot/2.0 (https://commoncrawl.org/faq/)"),
    ),
    bot(
        "meta-externalagent",
        "Meta",
        Training,
        Some(
            "meta-externalagent/1.1 (+https://developers.facebook.com/docs/sharing/webmasters/crawler)",
        ),
    ),
];

/// The user agent of the request made as a web browser, to compare the crawlers' answers with.
pub const BROWSER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// The name the browser's answer is stored under.
pub const BROWSER: &str = "browser";

/// Words in a page that mark it as a robot check rather than the page asked for.
const CHALLENGE_MARKS: &[&str] = &[
    "cf-chl",
    "challenge-platform",
    "cf-turnstile",
    "g-recaptcha",
    "h-captcha",
    "px-captcha",
    "_incapsula_resource",
    "ddos-guard",
    "verify you are human",
    "are you a robot",
];

/// The answer is a robot check page.
pub fn is_challenge(body: &[u8]) -> bool {
    let head = &body[..body.len().min(64 * 1024)];
    let text = String::from_utf8_lossy(head).to_ascii_lowercase();
    CHALLENGE_MARKS.iter().any(|m| text.contains(m))
}

/// Whether robots.txt lets a crawler read an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    /// The website has no robots.txt, so everything may be read.
    NoFile,
    /// robots.txt wasn't read: the crawl was set to ignore it.
    NotRead,
    Allowed,
    /// Blocked by this line (or, when there was no answer, why everything is).
    Blocked {
        line_no: usize,
        line: String,
    },
}

impl Access {
    pub fn blocked(&self) -> bool {
        matches!(self, Access::Blocked { .. })
    }

    fn describe(&self) -> String {
        match self {
            Access::Blocked { line_no: 0, line } => line.clone(),
            Access::Blocked { line_no, line } => format!("robots.txt line {line_no}: {line}"),
            Access::NoFile => "no robots.txt".into(),
            Access::NotRead => "robots.txt was not read".into(),
            Access::Allowed => "allowed".into(),
        }
    }
}

/// The rules of robots.txt as read, for each known crawler.
#[derive(Debug, Clone)]
pub struct RobotsRules {
    has_file: bool,
    rules: Vec<Robots>,
    /// The website the file belongs to, as [`site_key`] gives it.
    site: Option<String>,
}

/// The host without `www.`: robots.txt of `example.com` usually leads to that of
/// `www.example.com`, while another subdomain has a file of its own.
pub fn site_key(url: &Url) -> Option<String> {
    let host = url.host_str()?.to_ascii_lowercase();
    Some(host.strip_prefix("www.").unwrap_or(&host).to_string())
}

impl RobotsRules {
    /// The rules of the stored file; 4xx means no rules, no answer or 5xx means none may read
    /// (RFC 9309).
    pub fn of(file: &SiteFile) -> RobotsRules {
        let has_file = file.status.is_some_and(|s| (200..300).contains(&s));
        let rules = BOTS
            .iter()
            .map(|b| match (file.status, &file.body) {
                (Some(s), Some(body)) if (200..300).contains(&s) => Robots::parse(body, b.token),
                (Some(s), _) if (200..500).contains(&s) => Robots::AllowAll,
                (Some(s), _) => Robots::DisallowAll {
                    reason: format!("robots.txt answered {s}; treated as disallow all"),
                },
                (None, _) => Robots::DisallowAll {
                    reason: format!(
                        "robots.txt could not be read ({}); treated as disallow all",
                        file.note.as_deref().unwrap_or("no answer")
                    ),
                },
            })
            .collect();
        let site = Url::parse(&file.url).ok().as_ref().and_then(site_key);
        RobotsRules {
            has_file,
            rules,
            site,
        }
    }

    /// The file is the one that decides for this address. Other subdomains have their own.
    pub fn covers(&self, url: &Url) -> bool {
        self.site.is_some() && site_key(url) == self.site
    }

    /// Whether the crawler (by its place in [`BOTS`]) may read a path such as `/a?b`.
    pub fn access(&self, bot: usize, path_and_query: &str) -> Access {
        match self.rules[bot].check(path_and_query) {
            Verdict::Blocked { line_no, line } => Access::Blocked { line_no, line },
            Verdict::Allowed if self.has_file => Access::Allowed,
            Verdict::Allowed => Access::NoFile,
        }
    }
}

/// The path and query of an address, as robots.txt rules match them.
pub fn path_and_query(url: &Url) -> String {
    match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_string(),
    }
}

/// The browser got the page, so the crawlers' answers can be compared with it. A robot check
/// widget on the page itself, such as a contact form's reCAPTCHA, doesn't count against it.
pub fn browser_let_in(browser: &BotProbe) -> bool {
    browser.status.is_some_and(|s| s < 400)
}

/// Why a crawler's answer differs from the browser's in a way that keeps it out: a refusal,
/// a robot check the browser didn't get, or no answer. `None` when it was let in, or when the
/// browser wasn't either.
pub fn refused(browser: &BotProbe, probe: &BotProbe) -> Option<String> {
    let let_in = probe.status.is_some_and(|s| s < 400) && !(probe.challenge && !browser.challenge);
    if !browser_let_in(browser) || let_in {
        return None;
    }
    Some(match probe.status {
        None => format!("no answer ({})", probe.note.as_deref().unwrap_or("failed")),
        Some(s) if s >= 400 => format!(
            "answered {s}, a browser got {}",
            browser.status.unwrap_or(0)
        ),
        Some(_) => "answered with a robot check page".into(),
    })
}

/// One crawler's row in the overview.
#[derive(Debug, Clone)]
pub struct BotRow {
    pub bot: &'static Bot,
    /// For the start page.
    pub robots: Access,
    /// How the server answered it; `None` when it has no crawler of its own or wasn't tried.
    pub answer: Option<BotProbe>,
    /// Why the answer kept it out, if it did.
    pub refused: Option<String>,
}

/// What the crawl read for AI services, with the verdicts for the start page.
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// False for crawls made before SpiderCraft read files for AI services, and list crawls.
    pub read: bool,
    pub start: Option<String>,
    pub robots: Option<SiteFile>,
    pub llms: Option<SiteFile>,
    /// What is wrong with llms.txt, when it exists.
    pub llms_problem: Option<String>,
    pub browser: Option<BotProbe>,
    pub bots: Vec<BotRow>,
}

/// Read what the crawl stored and judge it.
pub fn report(store: &Store) -> anyhow::Result<Report> {
    let files = store.site_files()?;
    if files.is_empty() {
        return Ok(Report::default());
    }
    let probes = store.bot_probes()?;
    let robots = files.iter().find(|f| f.kind == "robots").cloned();
    let llms = files.iter().find(|f| f.kind == "llms").cloned();
    let start = files.first().and_then(|f| {
        let mut u = Url::parse(&f.url).ok()?;
        u.set_path("/");
        Some(u)
    });
    let start = probes
        .first()
        .and_then(|p| Url::parse(&p.url).ok())
        .or(start);
    let rules = robots.as_ref().map(RobotsRules::of);
    let browser = probes.iter().find(|p| p.bot == BROWSER).cloned();
    let path = start
        .as_ref()
        .map(path_and_query)
        .unwrap_or_else(|| "/".into());
    let bots = BOTS
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let answer = probes.iter().find(|p| p.bot == b.token).cloned();
            let refused = match (&browser, &answer) {
                (Some(br), Some(a)) => refused(br, a),
                _ => None,
            };
            BotRow {
                bot: b,
                robots: rules
                    .as_ref()
                    .map_or(Access::NotRead, |r| r.access(i, &path)),
                answer,
                refused,
            }
        })
        .collect();
    Ok(Report {
        read: true,
        start: start.map(|s| s.to_string()),
        llms_problem: llms.as_ref().and_then(llms_problem),
        robots,
        llms,
        browser,
        bots,
    })
}

/// The address answered with a web page, as many websites do for any address they don't have.
fn is_web_page(f: &SiteFile) -> bool {
    let kind = f.content_type.as_deref().unwrap_or("").to_ascii_lowercase();
    let body = f.body.as_deref().unwrap_or("");
    kind.contains("html")
        || body
            .trim_start_matches('\u{feff}')
            .trim_start()
            .starts_with('<')
}

/// The website has an llms.txt: it answered 2xx with something other than a web page.
pub fn llms_found(f: &SiteFile) -> bool {
    f.status.is_some_and(|s| (200..300).contains(&s)) && !is_web_page(f)
}

/// What is wrong with an llms.txt that was found, if anything. `None` also when there is none.
pub fn llms_problem(f: &SiteFile) -> Option<String> {
    if !llms_found(f) {
        return None;
    }
    let body = f.body.as_deref().unwrap_or("");
    let start = body.trim_start_matches('\u{feff}').trim_start();
    if start.is_empty() {
        return Some("the file is empty".into());
    }
    if !start.starts_with("# ") {
        return Some("it doesn't start with a heading (# Name of the website)".into());
    }
    if !body.contains("](") {
        return Some("it has no links to the website's pages".into());
    }
    None
}

/// The checks of each page.
pub(crate) fn page(c: &PageCtx, rules: Option<&RobotsRules>, s: &mut Sink) {
    let f = c.facts;
    if let Some(rules) = rules
        && c.indexable
        && rules.covers(c.url)
    {
        let path = path_and_query(c.url);
        for (purpose, check) in [
            (Search, "ai.search_bot_blocked"),
            (User, "ai.user_bot_blocked"),
        ] {
            let blocked: Vec<String> = BOTS
                .iter()
                .enumerate()
                .filter(|(_, b)| b.purpose == purpose)
                .filter_map(|(i, b)| match rules.access(i, &path) {
                    a @ Access::Blocked { .. } => Some(format!("{} ({})", b.token, a.describe())),
                    _ => None,
                })
                .collect();
            if !blocked.is_empty() {
                s.add(check, c.page.id, blocked.join("; "));
            }
        }
    }
    let mut refusals: Vec<String> = f
        .robots
        .iter()
        .filter(|r| refuses_ai(&r.content))
        .map(|r| format!("<meta name=\"{}\" content=\"{}\">", r.name, r.content))
        .collect();
    refusals.extend(
        c.headers
            .iter()
            .filter(|(n, v)| n.eq_ignore_ascii_case("x-robots-tag") && refuses_ai(v))
            .map(|(_, v)| format!("X-Robots-Tag: {v}")),
    );
    if !refusals.is_empty() {
        s.add("ai.noai_directive", c.page.id, refusals.join("; "));
    }
    if !f.read_ai {
        return;
    }
    if let Some(why) = &f.app_shell {
        s.add("ai.js_only_content", c.page.id, why.clone());
    }
    let missing: Vec<&str> = f
        .structured
        .iter()
        .flat_map(|d| d.missing.iter().map(String::as_str))
        .collect();
    if !missing.is_empty() {
        s.add("structured.incomplete", c.page.id, missing.join("; "));
    }
}

/// The directive asks AI services not to use the page: `noai` or `noimageai`.
fn refuses_ai(content: &str) -> bool {
    content
        .split([',', ' ', ';', ':'])
        .any(|d| d.eq_ignore_ascii_case("noai") || d.eq_ignore_ascii_case("noimageai"))
}

/// Types that say who stands behind a website.
pub(crate) fn is_entity(t: &str) -> bool {
    spidercraft_parse::is_entity_type(t)
}

/// The checks of the website as a whole, reported on its start page.
pub(crate) fn site(r: &Report, start: &AuditUrl, s: &mut Sink) {
    let training: Vec<&str> = r
        .bots
        .iter()
        .filter(|b| b.bot.purpose == Training && b.robots.blocked())
        .map(|b| b.bot.token)
        .collect();
    if !training.is_empty() {
        s.add("ai.training_bot_blocked", start.id, training.join(", "));
    }
    let refused: Vec<String> = r
        .bots
        .iter()
        .filter_map(|b| Some(format!("{}: {}", b.bot.token, b.refused.as_ref()?)))
        .collect();
    if !refused.is_empty() {
        s.add("ai.firewall_blocked", start.id, refused.join("; "));
    }
    if let Some(llms) = &r.llms {
        if !llms_found(llms) {
            let why = match llms.status {
                Some(code) if (200..300).contains(&code) => {
                    format!("{} answers with a web page, not a text file", llms.url)
                }
                Some(code) => format!("{} answered {code}", llms.url),
                None => format!(
                    "{}: {}",
                    llms.url,
                    llms.note.as_deref().unwrap_or("no answer")
                ),
            };
            s.add("ai.llms_txt_missing", start.id, why);
        } else if let Some(p) = &r.llms_problem {
            s.add("ai.llms_txt_invalid", start.id, p.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(status: Option<u16>, body: &str) -> SiteFile {
        SiteFile {
            url: "https://site.test/robots.txt".into(),
            kind: "robots".into(),
            status,
            body: Some(body.into()),
            ..Default::default()
        }
    }

    fn index(token: &str) -> usize {
        BOTS.iter().position(|b| b.token == token).unwrap()
    }

    #[test]
    fn each_crawler_gets_its_own_group_or_the_star() {
        let r = RobotsRules::of(&file(
            Some(200),
            "User-agent: GPTBot\nDisallow: /\n\nUser-agent: *\nDisallow: /private\n",
        ));
        assert!(r.access(index("GPTBot"), "/").blocked());
        assert_eq!(r.access(index("OAI-SearchBot"), "/"), Access::Allowed);
        assert!(r.access(index("OAI-SearchBot"), "/private/x").blocked());
        // No file: everything may be read; no answer: nothing may.
        let none = RobotsRules::of(&file(Some(404), ""));
        assert_eq!(none.access(0, "/"), Access::NoFile);
        assert!(
            RobotsRules::of(&file(Some(503), ""))
                .access(0, "/")
                .blocked()
        );
        assert!(RobotsRules::of(&file(None, "")).access(0, "/").blocked());
        // The file decides for its own website, with or without www, not for other subdomains.
        let at = |u: &str| r.covers(&Url::parse(u).unwrap());
        assert!(at("https://site.test/a") && at("http://www.site.test/"));
        assert!(!at("https://blog.site.test/"));
    }

    #[test]
    fn a_crawler_kept_out_by_the_server_is_told_apart() {
        let p = |status: Option<u16>, challenge: bool| BotProbe {
            status,
            challenge,
            ..Default::default()
        };
        assert_eq!(refused(&p(Some(200), false), &p(Some(200), false)), None);
        assert!(refused(&p(Some(200), false), &p(Some(403), false)).is_some());
        assert!(refused(&p(Some(200), false), &p(Some(200), true)).is_some());
        // A robot check widget on the page itself, such as a form's reCAPTCHA, is no refusal.
        assert_eq!(refused(&p(Some(200), true), &p(Some(200), true)), None);
        assert!(refused(&p(Some(200), true), &p(Some(403), true)).is_some());
        assert!(refused(&p(Some(200), false), &p(None, false)).is_some());
        // When the browser was kept out too, the crawler's answer says nothing.
        assert_eq!(refused(&p(Some(403), false), &p(Some(403), false)), None);
        assert!(is_challenge(b"<div class=\"cf-turnstile\"></div>"));
        assert!(!is_challenge(b"<h1>Welcome</h1>"));
    }

    #[test]
    fn llms_txt_is_judged() {
        let f = |kind: &str, body: &str| SiteFile {
            status: Some(200),
            content_type: Some(kind.into()),
            body: Some(body.into()),
            ..Default::default()
        };
        let good = "# Site\n\n> About it\n\n## Docs\n- [Start](https://site.test/): the start\n";
        assert_eq!(llms_problem(&f("text/plain", good)), None);
        // Many websites answer any address with a web page: that is no llms.txt at all.
        assert!(!llms_found(&f("text/html", "<!doctype html>")));
        assert_eq!(llms_problem(&f("text/html", "<!doctype html>")), None);
        assert!(llms_problem(&f("text/plain", "Site\n")).is_some());
        assert!(llms_problem(&f("text/plain", "# Site\n\nNo links.")).is_some());
        assert!(refuses_ai("noindex, noai"));
        assert!(!refuses_ai("noindex, nofollow"));
    }
}
