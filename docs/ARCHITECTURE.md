# SpiderCraft — architecture, plan, risks

Status: approved; updated after Phase 3 (the plan below is the original one). Crate versions below are the intended choices;
each will be checked against crates.io / docs.rs and its licence before it is added (Phase 1).

## 1. Repository layout

The repository root is this `app/` folder (the Craft Anything workspace only allows changes
here; see DECISIONS D-001).

```
app/
  Cargo.toml              workspace
  crates/
    core/                 crawl engine: scheduler, frontier, fetcher, robots, URL normalisation, scope, throttle
    parse/                HTML token scan + DOM extraction, headers, links, resources, word count
    rules/                check catalogue + one module per check category, post-crawl analysis
    store/                SQLite schema, migrations, batched writer, read queries for UI/exports
    export/               CSV and XLSX; HTML report, XML sitemap (later)
    mcp/                  server for AI assistants, used by both programs
  apps/
    cli/                  spidercraft-cli (clap)
    desktop/              egui/eframe GUI
    android/              Android packaging, touch layout, JNI glue (Phase 5)
  testsite/               local fault-planted test server (axum) + expected results
  config/                 default config JSON + JSON Schema
  docs/                   INDEX, SPEC, ARCHITECTURE, DECISIONS, STATUS, PROVENANCE, DIFFERENCES
  .github/workflows/      CI and release
  deny.toml               licence / advisory policy
```

Dependency direction (no cycles, no GUI in `crates/`):

```
apps/cli ─┐
apps/desktop ─┼─► export ─► store ◄─ rules ◄─ parse
apps/android ─┘         ▲            ▲
                         └──── core ──┘   (core drives fetch → parse → store → rules)
```

## 2. Stack

| Concern | Choice | Why / notes |
|---|---|---|
| Async runtime | `tokio` | De-facto standard; needed by reqwest. MIT. |
| HTTP | `reqwest` with `rustls` (ring provider), no default features | Pure-Rust TLS cross-compiles to Android without OpenSSL. We pick the `ring` crypto provider over `aws-lc-rs` to avoid needing CMake/NASM in Android and Windows builds (verify in Phase 1). Redirects handled manually (policy `none`) so every hop is recorded. |
| HTML parsing | `html5ever` tokenizer **and** tree builder (via `scraper` or `markup5ever_rcdom`) | WHATWG-compliant. Two views needed — see §4.2. MIT/Apache. |
| URL | `url` (WHATWG URL Standard) + `idna`; `publicsuffix`/`psl` for subdomain scope | |
| Robots | own small RFC 9309 parser in `core` (≈300 lines, fully tested) | Lets us return the matching line and support "ignore but report"; avoids depending on a crate whose matching rules we can't control. Decision D-006. |
| Regex | `regex` | Linear-time, safe for user-supplied patterns. |
| Storage | `rusqlite` with `bundled` feature | No system SQLite needed on any platform incl. Android. Public domain SQLite + MIT crate. |
| Serialisation | `serde`, `serde_json`, `schemars` (JSON Schema for config) | |
| CLI | `clap` (derive) | |
| GUI | `eframe`/`egui` + `egui_extras` (virtualised tables) | Immediate-mode, one codebase for desktop and Android; MIT/Apache. |
| i18n | JSON text files, no dependency | English text as key, Swedish in `apps/desktop/texts/sv.json` (D-032). |
| Hashing | `blake3` for content hash | Fast; exact-duplicate detection needs collision resistance, not MD5 compatibility. |
| Encoding | `encoding_rs` (+ `chardetng` fallback) | Handles broken/legacy encodings from the test site. |
| Compression | reqwest `gzip`, `brotli`, `deflate` features | |
| Keychain | `keyring` (not used yet) | Passwords are kept in memory only for now (D-036). |
| Logging | `tracing` with a redaction layer | Never logs header values for `Authorization`/`Cookie`. |
| Test server | `axum` | Same runtime; easy to plant faults. |
| Platform dirs | `directories` | Data/config folders per OS. |

Every licence will be checked by `cargo deny` with an allow-list of MIT, Apache-2.0, BSD-2/3,
ISC, Zlib, Unicode-3.0, MPL-2.0 (file-level copyleft, compatible when unmodified) and CC0.

## 3. Crawl engine (`crates/core`)

- **Scheduler**: one tokio task owns crawl state and the frontier; N worker tasks fetch.
  Communication through bounded channels (back-pressure keeps memory flat).
- **Frontier on disk**: table `frontier(url_id, depth, priority, state, attempts, not_before)`.
  States `queued → in_flight → done|failed`. A small in-memory window is refilled from SQLite.
  On start-up after a crash, `in_flight` rows return to `queued` (CR-04).
- **Seen set**: normalised URL → id lookup in SQLite (unique index) with an in-memory LRU in front.
- **Per-host politeness**: a token bucket per host (requests/second) + global semaphore
  (concurrency). AIMD throttle: on 429/503/connection drop, rate × 0.5 and wait `Retry-After`
  (capped at 10 min); after 20 consecutive successes, +10% until the configured rate.
  If 5 consecutive connection failures on the start host → auto-pause with a reason (CR-31/32).
- **Fetcher**: manual redirect following so each hop is a stored response. Body read with a
  size cap; decompression ratio cap. Timing = request start → last byte.
- **Cookies**: per-chain jar for "session only"; shared jar for "persistent"; none for "off".
- **Events**: a broadcast stream of progress events (counts, rate, throttle state, errors)
  consumed by the GUI, CLI JSON progress and Android notification.
- **Control**: `CrawlHandle { pause(), resume(), stop() }`; pause stops dequeueing.

## 4. Parsing (`crates/parse`)

### 4.1 Extraction
From the DOM: titles, meta (description, keywords, robots + bot-specific), canonicals, next/prev,
hreflang, meta refresh, headings with order, links with anchor text / alt / rel / target / path type
/ element path / position (head, header, nav, main/content, aside, footer; configurable rules),
images with alt state and size attributes, forms, iframes, scripts, stylesheets, word count
for the configured content area. Header parsing: `X-Robots-Tag` (with optional bot prefix),
`Link` (canonical, next/prev, hreflang), `Refresh`, security headers.

### 4.2 Why two passes
The HTML parsing algorithm repairs documents: a second `<head>` tag is dropped, a `<body>` before
`<html>` is merged, and an invalid element in the head closes it early. The repaired tree alone
cannot tell us *that* this happened, so validation checks need the raw token stream:

1. **Token scan** (html5ever tokenizer only): records the sequence of start/end tags for
   `html`, `head`, `body`, and the first non-head element seen while still "in head".
   Produces `StructureFacts` (head/body counts, order, first invalid head element and its offset).
2. **Tree build** (full parser): the repaired DOM, exactly what a browser or search engine sees.
   "Outside `<head>`" checks look at where the title/meta/canonical *ended up* in this tree.

This matches the HTML standard's behaviour rather than any one tool's (see DIFFERENCES.md).

### 4.3 Pixel width
Width is estimated from a built-in table of the published Helvetica advance widths, which Arial
shares (D-025). Default limits are configurable. Results are labelled as approximate.

## 5. Checks (`crates/rules`)

- `catalogue.rs`: the 90 checks with ID, default type and priority. Names and explanations are in
  `texts/en.json` and `texts/sv.json`, compiled in; a test fails if any is missing.
- `config.rs`: the `checks` section of the crawl configuration.
- `page.rs`: checks that need one page (its facts, headers and links).
- `lib.rs`: `analyse()` reads the stored crawl, runs the page checks, then the checks that compare
  pages (duplicates, canonical targets, redirect chains), and replaces the previous findings in
  one transaction. It never makes a request (D-023).
- The answer key `testsite/expected/checks.json` lists exactly which addresses each check must
  find; the test fails on missed faults and on false alarms.

## 6. Storage (`crates/store`)

One SQLite file per crawl (`<data>/crawls/<uuid>.sqlite`) + a small `projects.sqlite` index.
WAL mode, `synchronous=NORMAL`, a single writer task that batches inserts (e.g. every 200 rows
or 250 ms). Readers (GUI, exports) open separate read connections.

Core tables (sketch):

```
projects(id, name, created_at, settings_json)
crawls(id, project_id, mode, start_url, started_at, finished_at, state, config_json, app_version)
urls(id, crawl_id, url, url_encoded, host, is_internal, depth, discovered_via, first_seen_from)
responses(url_id, status, reason, no_response_kind, content_type, sniffed_type, size, transferred,
          response_ms, http_version, last_modified, redirect_to, redirect_kind, fetched_at, content_hash)
headers(url_id, name, value)
pages(url_id, indexable, index_reason, title_count, title1, title1_len, title1_px, …, word_count,
      h1_count, h2_count, heading_seq, meta_robots, x_robots, structure_flags)
page_values(url_id, kind, ordinal, value, in_head)   -- titles, descriptions, h1, h2, canonicals …
links(id, source_id, target_id, kind, anchor, alt, rel, target_attr, follow, path_type, position, xpath)
images(page_id, image_id, alt_state, alt, width_attr, height_attr)
redirect_chains(start_id, hop, url_id, status)
checks(check_id, category, type, priority, enabled, thresholds_json)    -- effective per crawl
occurrences(check_id, url_id, detail)
frontier(url_id, depth, state, attempts, not_before)
searches(ord, name, missing, rule_json)
search_hits(search, url_id, hits)
search_matches(url_id, search, ord, before, text, after)      -- the first 25 per page and search
schema_migrations(version, applied_at)
```

Indexes on `urls(url)`, `links(target_id)`, `links(source_id)`, `occurrences(check_id)`,
`responses(status)`, and `responses(content_hash)`. Raw HTML stored only when enabled
(compressed, capped).

## 7. Front ends

- **CLI**: thin layer over `core` + `store` + `export`; JSON-lines progress on stderr.
- **Desktop** (`apps/desktop`): eframe app. The crawl runs on a tokio runtime in background threads
  and all reading from the store happens on a thread of its own (`reader.rs`), so the window never
  waits. The table keeps only the list of row numbers; the visible rows are read when needed.
  Questions to the store are in `crates/store/src/view.rs`. `tests/window.rs` drives the window
  without a screen (D-039).
- **AI assistants** (`crates/mcp`): JSON-RPC 2.0 over standard input and output, one message per
  line. Calls run on background threads and are answered as they finish. The settings are asked for before
  every call, so a change in the window counts at once. Started by `SpiderCraft.exe mcp` or
  `spidercraft-cli mcp` (D-048, D-049).
- **Android** (Phase 5): eframe on `android-activity` (NativeActivity/GameActivity) plus a small
  Kotlin/Java layer for the foreground service, file picker (Storage Access Framework) and share
  sheet, called through JNI. Reduced-column/card layout chosen by screen width.

## 8. Test site (`testsite/`)

An axum server on `127.0.0.1:8080`, routes grouped per check category, each with a
`/<category>/pass-…` and `/<category>/fail-…` page, plus: robots.txt with disallowed paths,
301/302/307/308 redirects, a 3-hop chain, a loop, meta and header refresh, 404/410/500/503,
a slow endpoint (configurable delay), a rate-limited area (429 + `Retry-After`), wrong and
broken encodings, a 3 MB page, a 60 MB page (size cap), a generator `/gen/{n}` producing
10,000 interlinked URLs, and an "external" second host on `127.0.0.2:8081`.
`testsite/expected/*.json` lists expected URLs, statuses and check occurrences — the oracle for
integration tests.

## 9. CI (GitHub Actions)

- `ci.yml` on every push: fmt, clippy `-D warnings`, tests (Windows, macOS, Linux runners),
  `cargo deny check`, Android build of `crates/*` + CLI for `aarch64-linux-android` via
  `cargo-ndk` (from Phase 1, per brief §3).
- `bench.yml`: 10,000-URL crawl of the generated test site, timing + peak memory recorded.
- `release.yml` (Phase 4): MSI (WiX via `cargo-wix` or `cargo-packager`), portable ZIP,
  universal DMG (`lipo` of x86_64 + aarch64), signed APK, `SHA256SUMS`.

---

## 10. Plan

| Phase | Steps (each ends compiling, tested, runnable) |
|---|---|
| 0 | Read sources; INDEX, SPEC, ARCHITECTURE, DECISIONS, STATUS, PROVENANCE; owner approval. **Done** (current phase: see STATUS) |
| 1a | Workspace skeleton, CI (fmt/clippy/test/deny/Android build), licence policy. |
| 1b | Test site v1 (pages, redirects, robots, errors, slow, 429) + expected results file. |
| 1c | `core`: URL normalisation, scope, robots (RFC 9309 tests), fetcher, frontier, throttle. |
| 1d | `store`: schema, migrations, batched writer, resume after kill. |
| 1e | `parse` (extraction needed for discovery) + CLI `crawl`, `list`, `resume`, `crawls`. |
| 1f | Integration test: CLI crawl of the test site matches expected URLs and statuses. **Report.** |
| 2a | Check framework, catalogue, EN/SV explanations, per-project overrides. |
| 2b | Checks by category, each with test-site pass/fail pages and unit fixtures. |
| 2c | Post-crawl analysis, CSV exports (+ formula neutralisation), CLI `export`. Optional comparison run (with your approval). **Report.** |
| 3a | Desktop shell: top bar, tabs, virtualised table, side panel. |
| 3b | Detail pane, search/filter, column chooser, themes, i18n, keyboard. |
| 3c | Exports from the GUI, filename patterns; 10,000-URL pause/resume test on Windows. **Report → v0.1.0.** |
| 4 | Installers, release workflow, signing docs; install/uninstall verified. |
| 5 | Android app, XML sitemap export; real-device crawl. |
| 6+ | One "Later" item at a time. |

## 11. Risks

| # | Risk | Mitigation |
|---|---|---|
| R1 | **Toolchain missing on this PC**: no Rust, no MSVC C++ build tools found, Android SDK without NDK, no Java on PATH. | Ask before installing (rustup + VS Build Tools for Phase 1; NDK + JDK in Phase 5). Until then nothing can be compiled here. |
| R2 | Validation checks depend on raw-token analysis that differs from tree-based tools. | Two-pass design (§4.2), fixtures from the HTML spec's own examples. |
| R3 | egui on Android is workable but young: text input/IME, file picker, share sheet and foreground service need JNI glue. | Prototype early in Phase 5; fall back to a simpler Android layout if IME issues block. |
| R4 | Android 14+ requires a declared foreground-service type, and recent Android versions limit `dataSync` foreground services to a few hours per day. | Verify against current Android docs in Phase 5; design crawls to checkpoint and resume. |
| R5 | Pixel widths can only be approximated (search engines change fonts/limits). | Label as estimates; make limits configurable. |
| R6 | 100k URLs with bounded memory. | Disk frontier, batched writes, paged UI queries; measured by benchmark from Phase 1. |
| R7 | macOS DMG/notarisation cannot be produced or tested on this Windows PC. | Build on GitHub macOS runners; you or a tester verifies on a Mac. Apple Developer Program (≈ USD 99/year) needed for notarisation. |
| R8 | Windows code signing costs money (certificate or a cloud signing service, typically tens to hundreds of USD/year). Unsigned MSIs trigger SmartScreen warnings. | Document options and current prices in Phase 4; ship unsigned dev builds until decided. |
| R9 | Clean-room drift: the vendor guide is detailed and easy to echo. | All explanation text written fresh; PROVENANCE ties each requirement to a source; no wording reused; reviewers can diff. |
| R10 | Dependency licences (e.g. `ring`'s licence history, MPL-2.0 for axe-core later). | `cargo deny` from day one; third-party notices generated (`cargo about`). |

## 12. Corrections / notes on the brief

1. **Robots.txt group selection.** The original's guide says it falls back to Googlebot rules
   before `*`. RFC 9309 says a crawler obeys the group matching *its own* product token, else `*`.
   We follow the RFC; users who want Googlebot rules select the Googlebot robots token. (D-005)
2. **Content hash.** The brief doesn't fix an algorithm; the original uses MD5. We use BLAKE3 on
   the decoded body (exact-duplicate semantics are the same). (D-007)
3. **Allowed sources.** The brief says `reference/`; the owner's documentation is actually in
   `guide/` and `reference/` is empty. We treat `guide/` as the reference documentation and
   ignore both in git. (D-003)
4. **"Website" vs desktop app.** Craft Anything's default target is a website; the brief asks for
   a Rust desktop/CLI/Android product. The brief wins. (D-002)
5. **MSI + universal DMG** are feasible; **signed APK** needs a keystore you keep outside the repo.
6. **Comparison CLI command** in the brief matches the vendor's documented CLI options; each run
   still needs your approval and only targets the local test site.
7. **"Check external links' status without crawling further"**: we also respect robots.txt of
   external hosts when checking them (one extra robots.txt request per external host); can be
   switched off.

## 13. Open questions for you

1. ~~Install permission for Phase 1~~ — answered: yes; Rust and C++ Build Tools installed
   (D-015). Android NDK + JDK later, when Phase 5 starts.
2. **Test devices**: Android phone — yes (PC has priority). Mac — still open.
3. ~~Default UI language~~ — follows the system (D-038).
4. **User-agent string**: OK to use `SpiderCraft/<version> (+https://github.com/<you>/spidercraft)`?
   Which GitHub owner/repo name should it point to?
5. **Check defaults**: are the proposed type/priority defaults in SPEC §4 acceptable, or do you want
   to review them as a list in Phase 2?
6. **Git**: should I `git init` in `app/` and commit per phase (no remote push unless you ask)?
