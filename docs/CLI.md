# Command line (`spidercraft-cli`)

State after the work on appearance and AI assistants, verified on Windows 11 on 2026-12-17.

## Commands

| Command | What it does |
|---|---|
| `crawl <url>` | Spider mode: start at one URL and follow links inside the scope. |
| `list <file>` | List mode: request the URLs in a text file (one per line, or the first CSV column) or an XML sitemap (`<urlset>`). Links are recorded but not followed (D-018). A sitemap *index* is refused. |
| `resume <crawl>` | Continue a crawl that was stopped, interrupted or killed. `<crawl>` is the crawl id, its first characters, or the path to the database. |
| `issues <crawl> [--check <id>] [--lang en\|sv]` | Show what the checks found, most important first. With `--check`: the explanation and up to 50 addresses. |
| `checks [<id>] [--lang en\|sv]` | List all 90 checks, or explain one. |
| `analyse <crawl> [--config file.json]` | Run the checks again, for example with other limits. Makes no requests. |
| `export <crawl> --report <name> [--out file]` | Write a report (see below) as CSV, or with `--format excel` as an Excel file. CSV goes to standard output without `--out`; Excel needs `--out`. |
| `crawls` | List stored crawls with id, state, number of URLs, start time and start URL. |
| `mcp` | Answer an AI assistant over standard input and output (see below). The assistant starts it; there is no reason to run it by hand. |
| `default-config` | Print the full default configuration as JSON. |

Shared options for `crawl` and `list`: `--config <file.json>`, `--max-urls <n>`, `--out <folder>`
(where the crawl database goes), `--robots respect|ignore|report` (overrides `robots.mode`;
`ignore` turns robots.txt off completely), `--find <text>` (look for a word or phrase on every page;
can be repeated), `--progress text|json|none` (on standard error).
`resume`, `issues`, `analyse`, `export` and `crawls` take `--dir <folder>` to look somewhere other than the default
data folder (on Windows: `%APPDATA%\SpiderCraft\data\crawls`).

Ctrl+C stops a crawl cleanly; finished pages are saved and `resume` picks up the rest. A crawl
whose process was killed outright can also be resumed: URLs that were being fetched are fetched
again.

## AI assistants (`mcp`)

The app's program file does the same: `SpiderCraft.exe mcp` uses the settings made in the window, and
the text to paste is shown there, under Settings → App → AI assistants (MCP). With the command line program the
choices are given as options:

| Option | Meaning | Standard |
|---|---|---|
| `--config <file.json>` | Settings for its crawls | the defaults |
| `--folder <folder>` | The only folder where it may save files | `SpiderCraft` in your documents |
| `--max-addresses <n>` | The most addresses in one crawl | 1,000 |
| `--max-reply <bytes>` | Longer replies are refused | 100,000 |
| `--lang en\|sv` | Language of check names and explanations | en |
| `--dir <folder>` | Where crawls are stored | the data folder |

Tools: `start_crawl`, `crawl_status`, `stop_crawl`, `continue_crawl`, `list_crawls`, `crawl_summary`,
`crawl_findings`, `list_addresses`, `address_details` and `export_report`. Protocol versions 2024-11-05
to 2025-11-25.

## Exit codes (SPEC CLI-06, D-019)

| Code | Meaning |
|---|---|
| 0 | Finished, including "URL limit reached". |
| 1 | Usage or configuration error. |
| 2 | Could not start or resume (bad URL, unreadable list, crawl already finished, database error). |
| 3 | Stopped or interrupted; can be resumed. |
| 4 | Export failed. |
| 5 | The crawl failed while running. |

## Configuration file

Start from `spidercraft-cli default-config > my-config.json` and keep only the keys you change;
everything else uses the defaults. Unknown keys are an error, so typos are caught.

| Key | Default | Meaning |
|---|---|---|
| `scope` | `folder` | `folder` (same host, at or below the start folder), `host`, `all_subdomains`, `single_url`. If the start address redirects to another host of the same site (with or without `www`), `folder` and `host` follow it there. |
| `check_external` | `true` | Request external / out-of-scope URLs once for their status; never follow them. |
| `discovery.<kind>.store` / `.crawl` | all on; pagination and hreflang store only | Kinds: images, css, scripts, canonicals, pagination, hreflang, meta_refresh, iframes. |
| `robots.mode` | `respect` | `respect`, `ignore`, or `report` (fetch anyway but mark blocked URLs). |
| `robots.user_agent_token` | `SpiderCraft` | Product token used to pick the robots.txt group (RFC 9309). |
| `robots.try_ai_crawlers` | `false` | At the start of a crawl, read `/robots.txt` and `/llms.txt` as they are and request the start page once as a web browser and once as each AI crawler that robots.txt lets in, to see whether a firewall turns AI crawlers away. Off by default: the requests carry the crawlers' names, and a firewall that checks where crawlers come from may take them for fake crawlers. llms.txt is read either way, and robots.txt unless `robots.mode` is `ignore`. |
| `follow_internal_nofollow`, `follow_external_nofollow` | `false` | Follow links marked nofollow / sponsored / ugc. |
| `limits.max_depth`, `limits.max_urls` | none | Depth counts clicks from the start; a redirect adds one (D-020). |
| `limits.max_url_length`, `max_links_per_page`, `max_page_bytes`, `timeout_secs`, `max_redirects` | 10000, 10000, 50 MB, 20, 10 | Safety limits. |
| `speed.concurrency` | 5 | Parallel requests. |
| `speed.max_requests_per_second` | none | Per-host rate cap. |
| `speed.auto_throttle` | `true` | Slow down on 429/503/timeouts, speed up again after successes (D-017). |
| `speed.max_retry_after_secs` | 600 | Longest `Retry-After` honoured. |
| `retries.server_error`, `connection`, `rate_limited` | 1, 1, 3 | Extra attempts. DNS failures are not retried. |
| `include`, `exclude` | empty | Regular expressions on discovered URLs. |
| `rewrite.keep_fragment`, `remove_parameters`, `regex_replace` | off, none, none | URL rewriting before de-duplication. |
| `request.user_agent` | `Mozilla/5.0 (compatible; SpiderCraft/0.1.0)` | |
| `request.headers` | none | Extra request headers. |
| `request.cookies` | `session` | `session` (only carried across a redirect), `persistent`, `none`. |
| `request.basic_auth` | none | `[{"host": "...", "username": "...", "password_env": "NAME"}]`: the password is read from an environment variable and never stored. |
| `javascript.run` | `false` | Open every page in Edge or Chrome, as installed on the computer, and read it as it is after its scripts have run (also `--javascript`). Much slower. See below. |
| `javascript.check_external` | `true` | With `javascript.run`: also open links to other websites whose answer is an empty page that scripts fill in, to see whether they lead to a "not found" page. |
| `javascript.wait_secs` | 8 | The longest wait for a page to be ready (1–60). It is read as soon as nothing has been loading for half a second. |
| `content.include`, `content.exclude` | whole page; `nav`, `footer` | CSS selectors for the text that counts as content. Applied while crawling. |
| `content.placeholder_phrases` | English and Swedish list | Filler text to look for. Applied while crawling. |
| `content.save_source` | `false` | Keep the source code of pages in the crawl file, for the Source tab in the app. Makes the file larger. |
| `searches` | none | Words and phrases to look for on every page, at most 200; see below. Applied while crawling. |
| `checks.only_indexable` | `true` | Title, description, heading, content and depth checks skip pages search engines won't index. |
| `checks.overrides` | none | Per check: `{"h2.multiple": {"enabled": false}, "title.missing": {"type": "warning", "priority": "low"}}`. |
| `checks.thresholds.*` | see `default-config` | Limits for lengths, pixel widths, word count, file sizes, depth and link counts. |
| `checks.non_descriptive_anchors`, `soft_404_phrases`, `tracking_parameters` | English and Swedish lists | Word lists. Giving a list replaces the default one. |

### JavaScript

With `javascript.run` on, a browser without a window runs the scripts of each page. It is the Edge,
Chrome or Chromium installed on the computer; `SPIDERCRAFT_BROWSER` names another program file. It has
an empty profile in the folder for temporary files, which is deleted after the crawl.

- The page itself is requested once, by the crawler; the browser is handed that answer. What the
  page then loads follows robots.txt (with `robots.mode` `respect`) and the speed limits. Pictures,
  fonts, video, frames and common visitor statistics are not loaded.
- Titles, texts, links and the saved source are those of the finished page. The HTML structure
  checks and `ai.js_only_content` still judge what the server sent.
- The `javascript.*` checks tell what scripts added or changed.
- With `robots.mode` `respect`, links that the other website's robots.txt keeps out are not opened,
  so a "not found" page there isn't seen. `report` opens them and says so.
- Nothing is clicked, no login is filled in, and content inside shadow DOM is not read.

### Words and phrases

`searches` is a list. Only `find` is needed:

```json
{"searches": [
  {"find": "out of stock"},
  {"name": "No analytics", "find": "gtag(", "place": "source", "missing": true},
  {"find": "\\d+ kr", "pattern": true, "place": "part", "selector": ".price"}
]}
```

| Key | Default | Meaning |
|---|---|---|
| `find` | | The word or phrase. A line break or several spaces in the page count as one space. |
| `name` | the text itself | Shown in lists and reports. |
| `missing` | `false` | Report the pages that do not have it. |
| `place` | `text` | `text` (all visible text), `text_without_links`, `content` (what counts as content, see above), `part` (the elements matching the CSS selector in `selector`), `source` (the HTML). |
| `whole_words` | `false` | Don't match inside longer words. |
| `match_case` | `false` | Capital and small letters are different. |
| `pattern` | `false` | `find` is a regular expression (no look-ahead or look-behind). |
| `hue` | by its place in the list | The colour of the word in the app, as a hue from 0 to 359. |

All matches are counted; the first 25 per page and search are kept with the text around them. A page
that was cut off at the size limit is never reported as lacking something.

## Reports

| `--report` | Contents |
|---|---|
| `urls` (default) | Every requested address: response, indexability and reason, title, description, headings, canonical, robots, word count, link counts. |
| `issues` | One row per finding with its fix, most important first. `--check <id>` limits it to one check. |
| `summary` | One row per check with counts and the full explanation. |
| `broken-links` | Links to addresses that failed, with the page they are on. |
| `redirect-chains` | Every redirect from first to last address, with loops marked. |
| `links` | Every link with text, type, position and how it was written. `as_written` is the address exactly as in the page. |
| `words` | Each kept match of the searches with the text around it, and the pages that lack what they should have. |
| `word-counts` | One row per page and one column per search, with how many times it was found. |

`--lang en|sv` sets the language of names and explanations. The `detail` column is always in
English. `--delimiter semicolon` suits Excel with Swedish settings. Cells that a spreadsheet would treat as
a formula (starting with `=`, `+`, `-`, `@`, tab or carriage return) get a leading `'` in CSV.

Excel files have real numbers, a fixed first row and filter buttons. Text is always stored as text, so
nothing in it can run. Excel holds at most 1,048,576 rows per sheet, so longer reports continue on
further sheets, and 32,767 characters per cell; a longer text is cut and ends in `…`. CSV has all of it.

## Measured on the owner's PC (release build, local test site)

- Fault-planted test site: 46 URLs requested, all outcomes as expected, about 13 s (most of it
  deliberate slow and rate-limited pages).
- 10,000 generated pages: 10,003 URLs requested, exit 0, **23.2 s** to crawl and about **0.65 s**
  for all checks (2026-12-17; Phase 1 took 26–30 s). Peak memory was **not measured**: the sandbox refused the
  process-sampling commands.
