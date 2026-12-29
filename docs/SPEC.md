# SpiderCraft — requirements specification

Status: approved; updated through Phase 3 (what is built: see `STATUS.md`). Requirements restated in our own words.
Every requirement has an ID; sources are in `PROVENANCE.md`. "Must" = required for the phase
named; "Later" = phase 6+. Where the brief and a web standard disagree with the original
tool's documented behaviour, the standard wins and the difference is logged in `DECISIONS.md`.

---

## 1. Product (GEN)

| ID | Requirement |
|---|---|
| GEN-01 | SpiderCraft is an open-source SEO crawler and site auditor written in Rust, licensed MIT OR Apache-2.0. |
| GEN-02 | One shared core library serves a desktop GUI, a CLI and an Android app. No GUI code in library crates. |
| GEN-03 | Runs on Windows and macOS (desktop) and Android. Local-first: all data stays on the device; no telemetry, no accounts. |
| GEN-04 | All code, text, icons, check explanations, UI layout and export formats are original. The product states it is independent and not affiliated with Screaming Frog or ArtCraft. |
| GEN-05 | UI text in English and Swedish via translation files; English is the source language. |
| GEN-06 | Projects group crawls of the same site and carry per-project settings (check overrides, thresholds). |

## 2. Crawling (CR)

### Modes and lifecycle
| ID | Requirement |
|---|---|
| CR-01 | **Spider mode**: start from one URL and follow discovered links within scope. |
| CR-02 | **List mode**: crawl a given set of URLs from pasted text, a text/CSV file, or an XML sitemap (incl. sitemap index and gzip). URLs without a scheme are rejected with a clear message; the list is normalised and de-duplicated. By default list mode crawls depth 0 (the listed URLs only) plus their resources' status. |
| CR-03 | Start, pause, resume and stop a crawl. Pause stops issuing new requests and lets in-flight requests finish. |
| CR-04 | Results are written to disk continuously. After a crash or forced quit, the crawl can be resumed from the stored frontier with no loss of completed URLs (in-flight URLs are re-queued). |
| CR-05 | In spider mode the website's own sitemaps are read once, when the crawl first runs: those named in robots.txt, else `/sitemap.xml`, and those a sitemap index lists (at most 50 files and 50,000 addresses each; gzip not yet). A sitemap that answers is stored as an address of the crawl; the addresses it lists are stored for comparison and not crawled (D-118). |

### Scope
| ID | Requirement |
|---|---|
| CR-10 | Default scope: same scheme-insensitive host as the start URL **and** at or below the start URL's folder. If the start URL redirects to another host of the same registrable domain (such as with or without `www`), that host is crawled too, with the same start folder; if it redirects to another site, the summary says so and nothing more is crawled there. |
| CR-11 | Option: whole host (ignore start folder). Option: all subdomains of the start URL's registrable domain (using the Public Suffix List). Option: extra hosts treated as internal (e.g. a CDN). |
| CR-12 | Out-of-scope and external URLs are requested once to record status (if "check external" is on), never parsed for further links. |
| CR-13 | Discovery sources, each with independent **store** and **crawl** switches: hyperlinks `<a href>`/`<area href>`, images (`img src`, optionally `srcset`), CSS, scripts, canonicals (HTML and HTTP `Link`), pagination `rel=next/prev`, hreflang, meta refresh, iframes. Defaults: all on except pagination-crawl and hreflang-crawl (store only). |
| CR-14 | Robots.txt respected by default, per RFC 9309 (own product token group, else `*`; longest match wins; allow wins a tie; 5xx/unreachable → treat as disallow-all temporarily; 4xx → allow all; parse at least 500 KiB). Modes: respect / ignore / ignore-but-report, available in the config file and as CLI `--robots respect\|ignore\|report`; the desktop settings show it as a visible choice so robots.txt can be turned off (owner request, 2026-12-16). Blocked URLs are recorded with status "blocked by robots.txt" and the matching rule line. |
| CR-15 | Links with `rel` containing `nofollow`, `sponsored` or `ugc`, and links on pages with a page-level nofollow (meta robots or `X-Robots-Tag`), are recorded but not followed by default. Separate options to follow internal/external nofollow. |
| CR-16 | Syntactically invalid hrefs and non-crawlable schemes (`javascript:`, `mailto:`, `tel:`, `data:`) are not crawled; invalid ones may be stored as "malformed" for reporting. |

### Limits
| ID | Requirement | Default |
|---|---|---|
| CR-20 | Max crawl depth | unlimited |
| CR-21 | Max total URLs | unlimited (desktop), 10,000 warning threshold on Android |
| CR-22 | Max URL length | 10,000 chars |
| CR-23 | Max links followed per page | 10,000 |
| CR-24 | Max page (body) size read | 50 MB; body truncated beyond, flagged |
| CR-25 | Response timeout | 20 s |
| CR-26 | Max redirects followed per chain | 10 |
| CR-27 | Max query parameters per URL (optional) | off |

### Rate, retries, back-off
| ID | Requirement |
|---|---|
| CR-30 | Concurrency limit (default 5 simultaneous requests) and optional max requests per second. |
| CR-31 | Automatic back-off per host on 429, 503 and dropped/refused connections: halve the effective rate, honour `Retry-After` (seconds or HTTP date, capped), then recover gradually (additive increase) after a run of successful responses. The current throttle state is visible to the UI and CLI. |
| CR-32 | If a host stops responding entirely (N consecutive connection failures), the crawl pauses itself and reports why. |
| CR-33 | Retries: 5xx (default 1 retry) and connection failures/timeouts (default 1 retry), separate from rate-limit retries (default 3). Exponential back-off with jitter. |

### URL handling
| ID | Requirement |
|---|---|
| CR-40 | URL normalisation following the WHATWG URL Standard: lowercase scheme/host, IDNA, default port removal, dot-segment removal, consistent percent-encoding. The fragment is removed by default (option to keep it). |
| CR-41 | Include and exclude lists (regular expressions, matched against the normalised, percent-encoded URL). Excludes apply to discovered URLs, not to the start URL or list input. |
| CR-42 | URL rewriting: remove named query parameters; ordered regex replace rules; optional lowercase, force HTTPS, add/remove `www`, add/remove trailing slash. Rewriting applies to discovered URLs only; a "test URL" helper shows the result. |

### Requests
| ID | Requirement |
|---|---|
| CR-50 | User-agent presets (SpiderCraft default, major search-engine bots, common browsers) and a custom value. The robots.txt token is configurable separately. |
| CR-51 | Custom request headers. |
| CR-52 | HTTP basic authentication per host. Credentials are never written to logs, config files or exports (stored in the OS keychain on desktop; held in memory only on CLI unless supplied via environment variable). |
| CR-53 | Cookies: session-only by default (kept for one URL's request/redirect chain, then discarded). Options: persistent for the crawl, or none. |
| CR-54 | HTTP/1.1 and HTTP/2 via TLS (rustls). Compressed responses (gzip, deflate, br) are decoded; both transferred and decoded sizes recorded. |

### Configuration
| ID | Requirement |
|---|---|
| CR-60 | All crawl settings live in one documented, versioned JSON file (with a JSON Schema). Hand-editable; unknown keys rejected with a clear error; missing keys take defaults. |
| CR-61 | A snapshot of the effective configuration is stored with every crawl. |

## 3. Data collected per URL (DATA)

| ID | Data |
|---|---|
| DATA-01 | Address (as found and as requested, percent-encoded), internal/external, discovery source, crawl depth. |
| DATA-02 | Status code and reason, or a no-response reason (DNS failure, timeout, refused, TLS error, reset, blocked by robots, malformed). |
| DATA-03 | Content type (header) and sniffed type, size (decoded bytes), transferred bytes, response time, HTTP version, `Last-Modified`. |
| DATA-04 | All response headers. |
| DATA-05 | Redirect target, redirect type (HTTP 3xx, HTTP `Refresh` header, meta refresh), full redirect chain with loop flag. |
| DATA-06 | Indexability (indexable / non-indexable) and the reason (non-200, blocked, noindex, canonicalised, redirect, …). |
| DATA-07 | Titles: every `<title>` (count; first two stored in full), length in characters and estimated pixel width; position (in/out of `<head>`). |
| DATA-08 | Meta descriptions likewise; meta keywords. |
| DATA-09 | H1s and H2s: count, first two texts and lengths, heading order (sequence of h1–h6 levels), whether an H1's text comes only from image alt text. |
| DATA-10 | Canonicals from HTML (all, with position and raw href) and HTTP `Link`. |
| DATA-11 | Meta robots (all, incl. bot-specific names) and `X-Robots-Tag` (all, incl. bot-prefixed); `rel=next/prev` (HTML and HTTP). |
| DATA-12 | Word count of the configured content area (default: `<body>` minus `nav` and `footer`; configurable include/exclude by element, class, id). |
| DATA-13 | Content hash of the normalised content (exact-duplicate detection). |
| DATA-14 | Inlinks, unique inlinks, outlinks (internal) total and unique, external outlinks total and unique. |
| DATA-15 | Links table: source, target, type (hyperlink, image, CSS, JS, canonical, pagination, hreflang, refresh, iframe), anchor text, alt text (for linked images), `rel`, `target`, follow flag, path type (absolute, protocol-relative, root-relative, relative), link position (head, header, nav, content, aside, footer), element path. |
| DATA-16 | Images: source page, image URL, alt attribute state (missing / empty / text), alt length, `width`/`height` attributes, image size (from its own response). |
| DATA-17 | Head/body structure facts for validation (from the raw token stream, see ARCHITECTURE §4.2). |

## 4. Checks (CHK)

### Framework
| ID | Requirement |
|---|---|
| CHK-01 | Each check has: stable ID (`category.name`), category, type (issue / warning / opportunity), priority (high / medium / low), optional thresholds, and an original explanation in English and Swedish with three parts: *what it is*, *why it matters*, *how to fix it*. |
| CHK-02 | Checks are small functions grouped by category. All run in an analysis step after the crawl that can be re-run without requests (D-023). Every check has a planted fault on the test site; HTTPS-only checks have unit tests instead, as the test site has no HTTPS. |
| CHK-03 | Per project, users can disable a check and override its type, priority and thresholds. |
| CHK-04 | An occurrence records the URL, the check ID and optional detail (e.g. the offending link or value). |
| CHK-05 | Option (default on): content checks (title, description, headings, low content, deep pages) only apply to indexable HTML pages with status 200. |
| CHK-06 | Word lists (non-descriptive anchors, soft-404 phrases, lorem ipsum markers) and pixel limits are editable and provided for nine languages (D-149). The font width table covers Swedish letters but is built in (D-025). |

### Version 0.1 check catalogue
Defaults for type/priority are our own proposal; thresholds follow the brief.

| Check ID | What it finds | Type | Pri |
|---|---|---|---|
| response.no_response | No HTTP response (DNS, timeout, refused, TLS, reset) | issue | high |
| response.redirect_3xx | Internal URL answers with a 3xx redirect | warning | low |
| response.client_error | Internal URL answers 4xx | issue | high |
| response.server_error | Internal URL answers 5xx | issue | high |
| response.blocked_robots | Internal URL disallowed by robots.txt | warning | high |
| response.refresh_redirect | Meta refresh or `Refresh` header redirect | warning | medium |
| response.redirect_chain | More than one redirect hop before the final URL | warning | medium |
| response.redirect_loop | Redirect chain returns to an earlier URL | issue | high |
| response.external_error | Linked external URL returns 4xx/5xx/no response | issue | medium |
| title.missing | No title, or empty/whitespace | issue | high |
| title.duplicate | Same title as another indexable page | opportunity | medium |
| title.multiple | More than one `<title>` | issue | medium |
| title.too_long | Over 60 chars (threshold) / over N px | opportunity | medium |
| title.too_short | Under 30 chars (threshold) / under N px | opportunity | low |
| title.same_as_h1 | Title text identical to the first H1 | opportunity | low |
| title.outside_head | A `<title>` ends up outside `<head>` | issue | high |
| description.missing | No meta description, or empty | opportunity | low |
| description.duplicate | Same as another indexable page | opportunity | low |
| description.multiple | More than one | issue | medium |
| description.too_long | Over 155 chars / N px | opportunity | low |
| description.too_short | Under 70 chars / N px | opportunity | low |
| description.outside_head | Outside `<head>` | issue | high |
| h1.missing / h2.missing | No (non-empty) H1 / H2 | issue / warning | medium / low |
| h1.duplicate / h2.duplicate | Same text as another page | opportunity | low |
| h1.multiple / h2.multiple | More than one | warning / opportunity | low |
| h1.too_long / h2.too_long | Over 100 chars (default; set in Limits for the checks) | opportunity | low |
| h1.non_sequential | First heading on page is not H1 | warning | low |
| h2.non_sequential | First H2-level step skips a level (e.g. H1 → H3 before any H2) | warning | low |
| h3.missing / h4.missing | No (non-empty) H3 / H4 | opportunity | low |
| h3.duplicate / h4.duplicate | Same first H3 / H4 as another page | opportunity | low |
| h3.too_long / h4.too_long | Over 100 chars (default) | opportunity | low |
| h1.alt_text_only | H1 text comes only from image alt text | warning | low |
| url.too_long | Over 115 characters | opportunity | low |
| url.non_ascii | Non-ASCII characters before encoding | warning | low |
| url.underscores | Underscore in path | opportunity | low |
| url.uppercase | Uppercase in path | opportunity | low |
| url.space | Space (raw or `%20`) | warning | low |
| url.multiple_slashes | `//` in path | warning | low |
| url.repeated_segment | Same path segment appears more than once | opportunity | low |
| url.parameters | Query string present | opportunity | low |
| url.tracking_parameters | `utm_*`, `gclid`, `fbclid`, `_ga`, `_gl`, `msclkid` (editable list) | warning | medium |
| content.exact_duplicate | Same content hash as another page | issue | high |
| content.low_word_count | Under 200 words in content area | opportunity | medium |
| content.lorem_ipsum | Placeholder text found | issue | medium |
| content.soft_404 | 200 response that looks like a "not found" page (configurable phrases, EN+SV) | warning | high |
| response.external_not_found | A page on another website that answers 200 but is a "not found" page (D-143) | issue | medium |
| javascript.content, .links, .tags_changed, .directives_changed, .redirect, .failed | What JavaScript adds or changes, when it is run (D-142) | warning / opportunity | high – low |
| image.too_large | Image over 450 KB (default) | opportunity | medium |
| image.alt_missing | `<img>` without an `alt` attribute | issue | low |
| image.alt_empty | `alt=""` (flagged as warning only, as it is valid for decorative images) | warning | low |
| image.alt_too_long | Alt over 125 chars (default) | opportunity | low |
| image.missing_dimensions | No `width` and/or `height` attribute | opportunity | low |
| canonical.missing | No canonical (HTML or HTTP) | warning | medium |
| canonical.multiple | More than one canonical | warning | medium |
| canonical.conflicting | Several canonicals with different targets | issue | high |
| canonical.relative | Canonical href is relative | warning | low |
| canonical.fragment | Canonical contains `#` | warning | low |
| canonical.outside_head | Canonical link outside `<head>` | issue | high |
| canonical.non_indexable_target | Canonical target is blocked, non-200, redirect or noindex | issue | high |
| canonical.unlinked | Canonical target not reachable by any hyperlink | warning | low |
| directive.noindex / directive.nofollow / directive.none | Robots directives from meta or header | warning | high / medium / high |
| directive.other | noarchive, nosnippet, max-*, noimageindex, notranslate, unavailable_after (informational list) | opportunity | low |
| directive.outside_head | Meta robots outside `<head>` | issue | medium |
| link.deep_page | Crawl depth over threshold (default 4) | opportunity | low |
| link.no_internal_outlinks | Page has no internal hyperlinks | warning | medium |
| link.many_internal_outlinks | Over threshold (default 1,000) | warning | low |
| link.many_external_outlinks | Over threshold (default 100) | warning | low |
| link.empty_anchor | Internal link with no text, no image alt and no label (`aria-label`, `aria-labelledby`, `title`) | warning | low |
| link.non_descriptive_anchor | Anchor in editable EN/SV list ("click here", "läs mer", …) | opportunity | low |
| link.internal_nofollow | Internal outlink marked nofollow | warning | low |
| link.localhost | Link to `localhost`, `127.0.0.0/8`, `::1` | issue | high |
| security.http_url | Internal page served over HTTP | issue | high |
| security.mixed_content | HTTPS page loads HTTP image/script/CSS/iframe | issue | high |
| security.insecure_form | Form action over HTTP, or form on an HTTP page | issue | high |
| security.unsafe_blank_target | External `target=_blank` link without `noopener`/`noreferrer` | warning | low |
| security.protocol_relative | Resource/link using `//host/…` | warning | low |
| security.missing_hsts | HTTPS page without `Strict-Transport-Security` | warning | medium |
| security.missing_csp | No `Content-Security-Policy` | warning | low |
| security.missing_nosniff | `X-Content-Type-Options` not `nosniff` | warning | low |
| security.missing_frame_options | No `X-Frame-Options` (DENY/SAMEORIGIN) and no CSP `frame-ancestors` | warning | low |
| security.weak_referrer_policy | No safe `Referrer-Policy` value | warning | low |
| security.bad_content_type | Missing/invalid MIME type, or header disagrees with sniffed content | warning | medium |
| validation.invalid_head_element | Element not allowed in `<head>` appears there (ends the head early) | issue | high |
| validation.missing_head / validation.multiple_head | No `<head>` tag / more than one | warning / issue | medium / high |
| validation.missing_body / validation.multiple_body | Same for `<body>` | warning / issue | medium / high |
| validation.element_order | `<body>` content before `<html>`, or `<head>` not first in `<html>` | issue | high |
| validation.document_too_large | HTML document over 2 MB (decoded) | warning | medium |
| h3.non_sequential / h4.non_sequential | An H2 followed by an H4 or lower before any H3 / an H3 followed by an H5 or lower before any H4 | warning | low |
| a11y.* (70 checks, D-079) | Accessibility from the HTML: text alternatives, names of controls, valid ARIA, language, lists, tables, landmarks, zoom, timing; each tied to a WCAG 2.x level or good practice (`rules::wcag`) | issue / warning / opportunity | medium / low (aria_hidden_body high) |
| hreflang.invalid_code / hreflang.outside_head | A language code that isn't a language (with an optional script and region) or x-default / a hreflang link in the body | issue | medium |
| hreflang.no_self / hreflang.no_return / hreflang.bad_target | The page's versions leave out itself / a named version doesn't name the page back / a named version fails, redirects or can't be indexed | warning / issue / issue | low / medium / medium |
| social.og_missing / social.og_incomplete | No Open Graph tags / not all of og:title, og:type, og:image, og:url | opportunity | low |
| structured.missing / structured.invalid_json / structured.no_type | No JSON-LD, microdata or RDFa / a JSON-LD block that isn't valid JSON / an item without a type | opportunity / issue / warning | low / medium / low |
| sitemap.none / sitemap.unlinked / sitemap.non_indexable | No sitemap could be read / a listed address no link leads to (reported on the sitemap) / a listed page that can't be indexed | opportunity / warning / issue | low / medium / medium |

Later (phase 6+, one item at a time): pagination, gzip sitemaps, sitemap lastmod and images,
near duplicates, spelling/grammar, readability, accessibility that needs a drawn page (contrast, focus), PageSpeed,
Search Console/Analytics, custom extraction, comparison, segments, scheduling,
visualisations, custom dashboard. AMP and Flash are out of scope.

## 5. User interface (UI)

| ID | Requirement |
|---|---|
| UI-01 | First page without a bar: the address and start, half as large again as in the bar (D-082), three large buttons to the crawl settings, stored crawls and appearance, and a line about the program (D-080). The program file carries the icon (D-083). Top bar: URL field, mode selector, start/pause/resume/stop, progress (crawled / discovered), current rate, a visible notice when throttled. |
| UI-02 | A column of views by category; each view offers its own filters (one per check plus "all"). Views can be hidden. See D-033. The column of views, the findings panel and the lower pane each slide away with a small arrow button and come back from a thin strip; the app remembers this (D-053). The kind of answer that is shown opens into its response codes, such as 404, each a filter of its own (D-056). Names that are cut short show in full at once on hover. Views are chosen with an icon, and a switch beside it keeps every view and its numbers to internal addresses (D-059). Segments, named and coloured groups of addresses, chosen by their address or by rules on what was found about them (D-096), show as labels in a column of every view, as and as a Segments view with a filter each (D-060). When hidden, the column's arrow stays at the bottom (D-062). Views of headings list only pages with that heading (D-076). Accessibility is the last view, with a filter per WCAG level (D-079). Views for sitemaps, language versions, sharing (Open Graph) and structured data (D-118, D-119); "Changes since the last crawl" is the last view (D-120) and can be exported (D-122). Sharing, Structured data and Language versions show the tags, types and language codes in columns and explain themselves; a crawl made before they were read says so (D-121). Lists of files that aren't pages have their own standard columns, Images with alt text (D-117). |
| UI-03 | Table: virtualised (only visible rows are built), sortable (the whole header cell, with an arrow, D-127), filterable, searchable (text or regex, chosen columns), columns can be chosen and reordered; choices persist. |
| UI-04 | Side panel: overview counts per tab/filter and an issues list with type, priority and URL count; a search box that also finds checks without findings (D-066); clicking an entry filters the table. Tabs: Findings, Visualisation (D-069, a window of its own D-073) and Sitemap (D-070). A crawl checked before some checks existed is checked again when opened, without a notice (D-071, D-084). The link map spreads pages out, keeps dots small and lets them be dragged (D-085); the folder tree grows to the right or downwards (D-086). |
| UI-05 | Detail pane for the selected URL: overview, findings, inlinks, outlinks, images, response headers, source (stored HTML, shown as text only; saving it is off by default, D-037), and a search-result preview using pixel-width truncation. Tabs can be hidden. Inlinks and Outlinks can leave out links by place and kind, kept between addresses (D-115), and their counts follow it (D-123); a right-click menu on addresses (D-116). In Images, resting on an address shows a preview fetched then and never stored (D-125). |
| UI-06 | Exports: current view, all issues, inlinks to broken URLs, redirect chains; XML sitemap (D-070). Filename pattern with tokens `{date}`, `{time}`, `{domain}`, `{project}`, `{report}`. |
| UI-07 | Light and dark themes, full keyboard navigation, scalable text (zoom). English and Swedish. |
| UI-08 | The GUI stays responsive during crawls: crawling runs on background threads; the UI reads from the store with paged queries. |
| UI-09 | Android: card or reduced-column layout, system file picker and share sheet, visible foreground notification during long crawls, warning before crawls over a size threshold. |
| UI-10 | A crawl-scope selector next to the URL field with presets: Subdomain (whole host), Subfolder (default, per CR-10), All subdomains, Exact URL. Each is explained by an information mark beside it. See D-050. |
| UI-11 | While a crawl runs, the address field fills with a soft colour from the left, with the share done at its right end (D-063). Status bar: crawler state, average and current URLs per second, crawled of discovered with percentage and remaining; table footer with selected, shown and total counts. |
| UI-12 | Side panel crawl-depth histogram coloured by response class (blocked, no response, 2xx, 3xx, 4xx, 5xx). A folder-tree view is Later. |
| UI-13 | The kind of crawl (whole website or list) is chosen in the settings, not in the top bar (D-055). Configuration editor: searchable section list, one-line description per section, live validation against the config schema with a visible valid/invalid indicator. |
| UI-14 | Summary page for a crawl: key numbers that say whether they count all, internal or external addresses; what to fix first; how addresses answered; what was crawled; rings of the answers, of what the crawl is made of and of the pages that can be indexed, whose parts open their addresses. A ring of the segments when there are some (D-060). With "Internal" on, it counts the website's own addresses alone (D-062); with "External" on, those on other websites (D-141). The ring of answers is in the right column instead of bars of the same numbers, with server errors always listed (D-078). It is the first page of every crawl, also while it runs. |
| UI-15 | Stored crawls can be opened, continued and deleted from a page in the settings (Ctrl+O); deleting asks first. Opening a crawl shows its address in the address field. |
| UI-16 | Functions that are not built are not shown. |
| UI-17 | Every list in the detail pane can be exported where it is shown, for one address or all selected ones, with the same filter as on screen. Exports of views have a column of segments when there are some (D-060). The same can be exported for every address in a view. |
| UI-18 | Exports are Excel or CSV files; the app remembers the choice. Exported values equal those on screen, unshortened and as plain numbers. |
| UI-19 | Words and phrases: a list in the settings, one card per word (D-090); a view with one filter per search; a tab with the text around each match; results can be exported. |
| UI-20 | Appearance: theme, accent colour and size in a settings section of their own, shown at once and taken back by Cancel. Every accent has a contrast of at least 4.5:1 to its text and background. |
| UI-21 | AI assistants: a settings section with the text to connect one, its folder, the size of its crawls and of its replies. |

## 5b. AI assistants (MCP)

| ID | Requirement |
|---|---|
| MCP-01 | A Model Context Protocol server over standard input and output, in the app's own program file and in the command line. Nothing listens on the network. |
| MCP-02 | Tools to start, follow, stop and continue a crawl; to list crawls; to read the summary, findings with explanations, addresses and one address in detail; and to export a report. |
| MCP-03 | Crawls follow the settings in the app, including robots.txt, and never pass the owner's limit on addresses. One crawl at a time. |
| MCP-04 | Files are only written in one chosen folder and never replace another. No tool reads files, deletes or changes settings. |
| MCP-05 | Replies over the chosen size are refused with advice on how to ask for less. |
| MCP-06 | Text from websites is marked as data. Passwords and the owner's request headers are never part of a reply. |
| MCP-07 | When the assistant hangs up, a running crawl is stopped and saved, and can be continued. |

## 6. Command line (CLI)

| ID | Requirement |
|---|---|
| CLI-01 | `spidercraft-cli crawl <url> [--config file.json] [--max-urls N] [--out dir]` |
| CLI-02 | `spidercraft-cli list <file> [--out dir]` (text, CSV or sitemap XML) |
| CLI-03 | `spidercraft-cli export <crawl> --report <name> [--format csv or excel]`; the reports are listed in CLI.md |
| CLI-04 | `spidercraft-cli resume <crawl>` |
| CLI-05 | Machine-readable progress as JSON lines on stderr (`--progress json`); human output otherwise. |
| CLI-06 | Documented exit codes (0 finished, including "URL limit reached"; 1 usage/config error; 2 crawl could not start or resume; 3 crawl stopped or interrupted, resumable; 4 export error; 5 crawl failed while running; 10+ reserved). See D-019. |
| CLI-07 | `spidercraft-cli crawls` lists stored crawls with IDs. |
| CLI-08 | `spidercraft-cli mcp` answers an AI assistant (MCP-01). |

## 7. Storage (STO)

| ID | Requirement |
|---|---|
| STO-01 | SQLite database per crawl in the OS data directory, WAL mode, schema migrations versioned. |
| STO-02 | Tables at minimum: projects, crawls, config snapshot, urls, responses, headers, links, images, issues (catalogue + overrides), issue occurrences, frontier. |
| STO-03 | Writes are batched in transactions; the frontier lives on disk so memory does not grow with site size. |

## 8. Security and privacy (SEC)

| ID | Requirement |
|---|---|
| SEC-01 | Crawled content is untrusted data: never executed (except by a separate, hidden browser when the user turns that on, D-142), never rendered as HTML in the app, never interpreted as instructions. |
| SEC-02 | CSV/XLSX exports neutralise cells starting with `=`, `+`, `-`, `@`, tab or carriage return; HTML reports escape all content and set a restrictive CSP. |
| SEC-03 | Credentials never appear in logs, config files, crawl snapshots or exports. |
| SEC-04 | No telemetry and no network traffic other than the crawl the user starts. |
| SEC-05 | Resource limits protect the app from hostile pages (body size, link count, URL length, decompression ratio, header size, redirect count). |

## 9. Performance (PERF)

| ID | Requirement |
|---|---|
| PERF-01 | 100,000 URLs on a 16 GB desktop with bounded memory (target < 1.5 GB RSS for the crawl process). |
| PERF-02 | 10,000 URLs on a mid-range Android phone. |
| PERF-03 | GUI frame time stays under ~33 ms while crawling. |
| PERF-04 | Benchmark: 10,000 generated URLs from the local test site, run in CI. |

## 10. Testing (TEST)

| ID | Requirement |
|---|---|
| TEST-01 | `testsite/`: a local server with at least one failing and one passing page per check, plus redirects (single, chain, loop), robots.txt, slow responses, rate-limited responses (429 with `Retry-After`), broken encoding, very large pages, and a generator for 10,000 URLs. |
| TEST-02 | Unit tests per check (pass and fail fixture each). |
| TEST-03 | Integration tests: full crawl of the test site compared to an expected-results file (URLs, statuses, issue occurrences). |
| TEST-04 | CI: `cargo fmt --check`, `cargo clippy -D warnings`, tests, `cargo deny`, Android build of the core crates. |
| TEST-05 | Optional comparison runs against the original tool, only on the local test site, only after the owner approves each run; differences logged with an explanation. |

## 11. Release (REL)

| ID | Requirement |
|---|---|
| REL-01 | README (English), CONTRIBUTING, SECURITY, CHANGELOG, third-party notices, independence statement. |
| REL-02 | Every dependency licence compatible with MIT OR Apache-2.0, enforced by `cargo deny`. |
| REL-03 | GitHub Actions releases: Windows MSI + portable ZIP, macOS universal DMG, signed Android APK, SHA-256 checksums. |
| REL-04 | Signing and notarisation steps and costs documented; no keys in the repository. |

## 12. Phases (PH)

| ID | Phase | Done when |
|---|---|---|
| PH-0 | Spec, architecture, plan | Owner approves |
| PH-1 | core, store, CLI, test site | A full CLI crawl of the test site matches the expected URLs and statuses |
| PH-2 | All v0.1 checks, CSV export | Every planted fault found, no false positives |
| PH-3 | Desktop GUI | Windows build handles 10,000 URLs with pause and resume |
| PH-4 | Installers and CI releases | Clean install and uninstall verified |
| PH-5 | Android app, XML sitemap | APK installs and completes a crawl on a real device |
| PH-6+ | "Later" items | Agreed per item |

Version 0.1.0 = phases 0–3.
