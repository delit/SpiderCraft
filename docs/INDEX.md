# Source index

One line per source read in Phase 0. IDs are used in `SPEC.md` and `PROVENANCE.md`.
All `G`/`T`/`V` sources are the vendor's public documentation, saved by the owner into `guide/`
(outside this repository; never committed). They describe behaviour only; no text, names,
layout or templates are copied from them.

Read on 2026-12-16 as plain text extracted from the saved pages. Large pages (G02, G03, G04)
were read in the sections relevant to version 0.1; later-phase sections were skimmed by heading.

## Brief
- B — `SpiderCraft-prompt-EN.md`: the owner's build brief (requirements, phases, rules). Sections cited as B§n.

## Main guide pages
- G01 — Issues overview: issue types (issue/warning/opportunity), priorities (high/medium/low), list of issue categories.
- G02 — Configuration: per-resource store/crawl switches, scope options, limits, advanced options, preferences (thresholds), robots.txt modes, URL rewriting, include/exclude, speed and auto-throttle, user-agent, headers, auth; later-phase integrations.
- G03 — Tabs: per-category columns and filters (Internal, External, Security, Response codes, URL, Titles, Meta description, Meta keywords, H1, H2, Content, Images, Canonicals, Pagination, Directives, Hreflang, JavaScript, Links, Validation, …) and lower-pane detail views (inlinks, outlinks, images, resources, SERP preview, source, headers).
- G04 — General: install/uninstall, crawling modes, saving and database storage, exporting, robots.txt handling, memory, XML sitemap creation, reports, CLI options, UI (themes, tabs, columns, search).
- G05 — FAQ: short answers (mostly licensing/support; little behavioural content).
- G06 — Getting started guide: first crawl walkthrough, viewing data, finding issues.
- G07 — Release notes v25: JSON config, configurable issues, link-path exclude, auto-throttle, filename patterns, social tags.
- G08 — Product page: feature overview (broken links, redirects, metadata, duplicates, robots, sitemaps, integrations, visualisation, scheduling, comparison).

## Video
- V01 — Product overview video and English subtitles: live-updating table, right-hand overview and prioritised issues panels, lower pane inlinks with anchor/follow/link position, pause and export, spider/list/compare modes.

## Tutorials (`guide/tuts/`)
- T01 — HSTS and 307 redirects: HSTS policy causes local internal 307s; option to see the real status.
- T02 — Broken link building: list mode, external-only crawl, export broken external links.
- T03 — Broken link checker: 4xx filter, inlinks pane, bulk export of inlinks to errors.
- T04 — Running the crawler in the cloud (later; not relevant to v0.1).
- T05 — Virtual framebuffer for headless Linux rendering (not relevant).
- T06 — Password-protected sites: basic/digest and form authentication.
- T07 — Status codes while crawling: meaning of "0" statuses (blocked by robots, DNS failure, timeout, refused, no response) and common 2xx–5xx causes.
- T08 — Link position: classifying links as head/nav/header/content/sidebar/footer from semantic HTML, configurable rules.
- T09 — AMP audits (out of scope per brief).
- T10 — Canonical audits: store/crawl canonicals, canonicals tab, non-indexable canonical targets.
- T11 — Core Web Vitals via PageSpeed API (phase 6+).
- T12 — Mobile usability via Lighthouse (phase 6+).
- T13 — PDF audits (later).
- T14 — Redirect audits in migrations: list mode, always follow redirects, redirect report columns.
- T15 — Social meta tags (phase 6+).
- T16 — XML sitemap audits (phase 6+).
- T17 — Scheduled reports to dashboards (later).
- T18 — URL Inspection API (later).
- T19 — Geo-IP redirection workaround (not relevant).
- T20 — Duplicate content: exact (hash) vs near (minhash, 90%), content area settings.
- T21 — Crawl comparison (phase 6+).
- T22 — MCP via tunnel (phase 6+).
- T23 — MCP via another tunnel (phase 6+).
- T24 — Crawling staging sites: robots, auth, IP allow-listing.
- T25 — JavaScript crawling and rendering (phase 6+).
- T26 — Large sites: disk storage, memory, narrowing scope.
- T27 — AI prompts (not in brief).
- T28 — Invalid elements in `<head>`: allowed head elements; an invalid element ends the head early.
- T29 — Debugging missing pages: robots, nofollow, JS links, limits, connection issues.
- T30 — Broken bookmarks / fragment links (candidate later check).
- T31 — Orphan pages (phase 6+, needs sitemaps/analytics).
- T32 — Cookie audit (later).
- T33 — Raw vs rendered parity audit (phase 6+).
- T34 — Accessibility audit with an open-source engine (phase 6+).
- T35 — Custom search: lists of rules (contains or not, text or pattern), where to look, counts per page, bulk entry, exports. Read from the saved copy on 2026-12-17.
- T36 — Email notifications (not in brief).
- T37 — Readability scoring (phase 6+).
- T38 — List mode: protocol required, normalisation and de-duplication of uploaded lists.
- T39 — N-grams (not in brief).
- T40 — Site migrations (workflow; informs redirect reports).
- T41 — Embeddings for redirect mapping (not in brief).
- T42 — Crawling with an AI provider via JS snippets (not in brief).
- T43 — Debugging JS snippets (not in brief).
- T44 — Semantic similarity (not in brief).
- T45 — MCP with another IDE (phase 6+).
- T46 — Team workflows: sharing configs and exports.
- T47 — Image alt text: missing attribute vs empty alt, image details pane.
- T48 — Internal linking audit: crawl depth, inlink counts, non-descriptive anchors.
- T49 — Analytics connection issues (later).
- T50 — Robots.txt testing: blocked filter, matched line, custom robots.txt.
- T51 — Getting started (identical copy of G06).
- T52 — Simulating user interactions (not in brief).
- T53 — Visualisations (phase 6+).
- T54 — Structured data validation (phase 6+).
- T55 — Custom extraction / scraping (phase 6+).
- T56 — Spelling and grammar (phase 6+).
- T57 — Link score (internal PageRank-like metric; candidate later).
- T58 — XML sitemap generation (phase 5).

## Owner screenshots of the original (2026-12-16, kept outside the repository)
Observed behaviour only; summarised in `UI-OBSERVATIONS.md`.
- R01 — Side panel overview, external content-type counts with donut chart; status bar progress.
- R02 — Main window: security tab with a filter selected, side overview with filter counts and bar chart, empty lower pane, status bar.
- R03 — Table with a selected URL and the lower inlinks pane (filters, type/from/to columns, totals).
- R04 — Main window: meta keywords tab; side issues panel with type/priority counters and an explanation pane.
- R05 — Main window: internal tab; side overview summary totals and content-type donut.
- R06 — Configuration dialog, crawl section: crawl/store grid, crawl behaviour and sitemap options.
- R07 — Configuration menu open; paused crawl; side site-structure folder tree and crawl-depth chart.
- R08 — Close-up of the site-structure panel and crawl-depth histogram.
- R09 — Crawl scope drop-down (subdomain, subfolder, all subdomains, exact URL); human-readable size columns.
- R10 — Bulk export menu with the links sub-menu.

### Second set (2026-12-17)
- R11–R18 — Side-panel tabs, lower-pane tabs, crawl settings, category tabs, custom search, extraction, stored crawls and dashboard. Summarised as X-16 to X-21.

### Third set (2026-12-17)
- R19 — SpiderCraft's own lower pane on the owner's crawl. R20 — The original's lower pane with its export and save window. R21 — Its bulk export menu. R22 — Its settings for custom search. Summarised as X-22 to X-25.
- R23, R24 — Another program's settings for appearance and for MCP. R25–R27 — SpiderCraft's own summary, top bar and list of scopes. R28 — The original's list of scopes. Summarised as X-26 to X-29.

### Fourth set (2026-12-17 – 2026-12-18)
- R29–R31 — SpiderCraft's own summary, address field and cards. R32 — Another program's ring chart. R33–R36 — SpiderCraft's own facts block, findings headings and top buttons. Summarised as X-30 to X-33.
- R37 — SpiderCraft's own kind-of-crawl list. R38 — Another program's ring of response codes. R39–R41 — SpiderCraft's own address field, Responses view and H1 filters. Summarised as X-34 to X-38.
- R42 — SpiderCraft's own foot of the column of views. Summarised as X-39.
- R43 — Another program's table with a column of coloured group labels. R44, R45 — SpiderCraft's own buttons for views and tabs. Summarised as X-40.
- R46 — SpiderCraft's own strip of a hidden column of views. Summarised as X-41.
- R47–R50 — SpiderCraft's own address field while crawling, findings panel with segment bars, high-priority card and the list it opened. Summarised as X-42.
- R51, R52 — SpiderCraft's own high-priority card and the findings it leads to. Summarised as X-43.
- R53–R55, R57–R59 — SpiderCraft's own ring legend, explanation, panel tabs, panel buttons, views of headings and settings buttons. Summarised as X-44.
- R56 — Another program's menu of pictures. Summarised as X-45.
- R60–R62 — SpiderCraft's own heading views, Structure tab and Visualisation tab. Summarised as X-46.
- R63–R66 — SpiderCraft's own Visualisation tab, H4 view, summary and ring of answers. Summarised as X-47.
- R67–R69 — SpiderCraft's own first page and top bar, and the owner's sketch of a new first page. Summarised as X-48.
- R70–R73 — Another program's list of accessibility rules. Summarised as X-49.
- R74–R77 — SpiderCraft's own first page, notices on opening a crawl, link map of a large site and sitemap button. Summarised as X-50.
- R78, R79 — SpiderCraft's own first page and Appearance settings. Summarised as X-51.
- R80–R82 — SpiderCraft's own settings: lines, Segments and Words and phrases. Summarised as X-52.
- R83 — SpiderCraft's own segment card; R84–R89 — another program's rules for a group of addresses. Summarised as X-53.
- R90 — SpiderCraft's own stored crawls; R91–R98 — another program's settings pages. Summarised as X-54.
- R99–R102 — SpiderCraft's own settings list and What to crawl. Summarised as X-55.
- R103 — SpiderCraft's own settings card beside the scroll bar. Summarised as X-56.
- R104–R108 — SpiderCraft's own settings list, stored crawls, AI section and checks. Summarised as X-57.
- R109 — SpiderCraft's own earlier addresses; R110, R111 — another program's address menu and export button; R112 — recommended limits for the checks; R113, R114 — SpiderCraft's own accessibility levels. Summarised as X-58.
- R115–R121 — SpiderCraft's own Structured data, Sharing, Inlinks, settings list, Images and Findings screens. Summarised as X-59.

## Public standards (to be verified against official text before implementing each part)
- S01 — RFC 9309 Robots Exclusion Protocol.
- S02 — RFC 9110 HTTP Semantics (status codes, `Retry-After`, `Content-Type`).
- S03 — RFC 3986 URI syntax; WHATWG URL Standard (parsing/normalisation as browsers do).
- S04 — WHATWG HTML Living Standard (parsing algorithm, `<head>` content model, `meta refresh`, link types).
- S05 — sitemaps.org protocol 0.9 (limits 50,000 URLs / 50 MB uncompressed).
- S06 — RFC 6797 HSTS; Content-Security-Policy, `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy` specs (W3C/WHATWG/MDN).
- S07 — Google Search Central documentation on robots meta / `X-Robots-Tag`, canonical, hreflang (de-facto behaviour of the main consumer).
- S08 — RFC 4180 CSV; OWASP guidance on CSV/formula injection.
