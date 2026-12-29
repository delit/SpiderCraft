# Decisions

Format: ID — date — decision — reason. Newest last. Status: *proposed* until the owner approves
the phase that introduced it, then *accepted*. The owner approved Phase 0 by starting Phase 1 on
2026-12-16, Phase 1 by starting Phase 2 and Phase 2 by starting Phase 3, both on 2026-12-17.

- **D-001** — 2026-12-16 — The repository root is `app/`. The brief's `docs/`, `crates/`, `apps/`,
  `testsite/` live under it. — Craft Anything only permits changes inside `app/`; everything else
  in the workspace is read-only evidence. *(accepted)*
- **D-002** — 2026-12-16 — Build the Rust product described in the brief (desktop GUI, CLI,
  Android), not a website imitation of the original. — The owner's brief names the stack and the
  product explicitly; it takes precedence over the tool's default website target. *(accepted)*
- **D-003** — 2026-12-16 — `guide/` (owner-saved vendor documentation and video) is treated as the
  allowed "public documentation" source; `reference/` is currently empty. Both, plus any output of
  the original tool, are git-ignored. — Clean-room rules in brief §2. *(accepted)*
- **D-004** — 2026-12-16 — Stack: tokio, reqwest + rustls (aws-lc-rs provider, see D-016), html5ever, url,
  regex, rusqlite (bundled), serde/serde_json/schemars, clap, eframe/egui, fluent, blake3,
  encoding_rs, axum (test site). — See ARCHITECTURE §2; all permissive licences, all cross-compile
  to Android without system C libraries except the bundled SQLite. *(accepted)*
- **D-005** — 2026-12-16 — Robots.txt group selection follows RFC 9309 (own token, else `*`), not
  the original's documented Googlebot fallback. — Standards decide correctness (brief §2).
  *(accepted)*
- **D-006** — 2026-12-16 — Write our own RFC 9309 robots parser/matcher. — Need the matching rule
  line for reports and exact control of edge cases; small, fully testable. *(accepted)*
- **D-007** — 2026-12-16 — Content hash = BLAKE3 of the decoded response body. — Exact-duplicate
  detection only needs equality; faster and not MD5. *(accepted)*
- **D-008** — 2026-12-16 — HTML is analysed in two passes: raw token scan for structure
  validation, then a standards-compliant tree for extraction. — The parser's error recovery hides
  structural faults (ARCHITECTURE §4.2). *(accepted)*
- **D-009** — 2026-12-16 — One SQLite file per crawl, WAL mode, single batched writer, on-disk
  frontier. — Meets the disk-backed 100k-URL target and gives crash recovery. *(accepted)*
- **D-010** — 2026-12-16 — Content checks (titles, descriptions, headings, low content, deep pages)
  apply only to indexable 200 HTML pages by default, with an option to include all. — Avoids
  noise on noindex/canonicalised pages; reduces false positives (phase 2 goal). *(accepted)*
- **D-011** — 2026-12-16 — Translations use Fluent `.ftl` files (English source, Swedish). —
  Plural/grammar support and translator-friendly plain text. *(replaced by D-032)*
- **D-012** — 2026-12-16 — `alt=""` is reported as a low-priority warning, not an issue. — The
  HTML standard defines empty alt as correct for decorative images. *(accepted)*
- **D-013** — 2026-12-16 — Scope presets in the UI and config: `folder` (default: same host, at
  or below the start folder, as brief §4 asks), `host`, `all_subdomains`, `single_url`. The
  owner's screenshot (R09) shows the original's selector defaulting to the whole subdomain; we
  keep the brief's default and log this as a known difference. *(accepted)*
- **D-014** — 2026-12-16 — Sizes are shown in human units (kB/MB) in the UI and exported as raw
  bytes. — Readable on screen, exact in spreadsheets. *(accepted)*
- **D-015** — 2026-12-16 — Toolchain on the owner's PC: Rust stable 1.100.1 (MSVC target) via
  rustup, Visual Studio 2022 Build Tools 17.14 with the C++ workload (MSVC 14.44), both installed
  with winget at the owner's request. Android NDK/JDK deferred: the owner prioritises the PC
  version. *(accepted)*
- **D-016** — 2026-12-16 — TLS uses rustls with the **aws-lc-rs** crypto provider (reqwest
  feature `rustls`), not ring. — rustls marks its ring default provider deprecated (no
  post-quantum key exchange); aws-lc-rs built cleanly with the installed MSVC tools. Android
  cross-build of aws-lc-rs is still to be verified in Phase 5. *(accepted)*
- **D-017** — 2026-12-16 — Auto-throttle is additive-increase / multiplicative-decrease: on a
  429/503 or timeout the gap between requests to a host doubles (at most once per cooldown, capped
  at 10 s); after 5 successes in a row it halves and snaps back to the configured speed below
  250 ms. `Retry-After` is honoured up to `max_retry_after_secs`. — The first design backed off
  too hard (test-site crawl took 82 s at 0.2 URL/s); this one finishes in about 13 s while still
  slowing down for rate-limited pages. *(accepted)*
- **D-018** — 2026-12-16 — List mode always uses the `single_url` scope: listed URLs are fetched,
  their links are recorded but not followed. — That is what "audit this list" means; following
  links would turn it into a spider crawl. *(accepted)*
- **D-019** — 2026-12-16 — CLI exit code 0 when a crawl ends because the configured URL limit was
  reached (the summary says "URL limit reached"); exit 3 only when the crawl was stopped
  (Ctrl+C or stop) and can be resumed. — Hitting a limit you set is a normal finish; scripts need
  to tell "done" from "interrupted". SPEC CLI-06 updated to match. *(accepted)*
- **D-020** — 2026-12-16 — A redirect target gets the depth of the redirecting URL + 1, the same
  as a link. — Simple and predictable; depth limits then also cap long redirect chains.
  *(accepted)*
- **D-021** — 2026-12-16 — The test site takes an optional `--lifetime-secs N` and exits on its
  own. — Scripted runs (benchmarks, comparison runs) never have to kill a process. *(accepted)*
- **D-022** — 2026-12-16 — Dependencies under MPL-2.0 (cssparser, selectors, dtoa-short via
  scraper; option-ext via directories) are allowed, used unmodified. — MPL-2.0 is file-level
  copyleft: it only binds changes to those files, so SpiderCraft stays MIT OR Apache-2.0. If we
  ever patch one of them, the patched files must be published under MPL-2.0. All other
  dependencies are permissive (MIT, Apache-2.0, BSD-3-Clause, ISC, Unicode-3.0, Zlib).
  *(accepted)*
- **D-023** — 2026-12-17 — All checks run in one analysis step right after crawling, from facts
  stored per page, instead of page checks running while pages arrive. — One code path, and checks
  can be re-run with other settings without any requests (0.65 s for 10,000 pages). The page checks
  are plain functions, so the desktop app can also call them per page for live results. *(accepted)*
- **D-024** — 2026-12-17 — Pages nested deeper than 5,000 elements are not analysed, and say so in
  the URL report. — Building the document tree takes time proportional to the square of the depth
  (20,000 levels: 2.5 s; a hostile page could stall a crawl). Browsers stop at about 512 levels.
  *(accepted)*
- **D-025** — 2026-12-17 — Pixel widths use the published Helvetica advance widths, which Arial
  shares by design, written into the code as a table. — No font file or download needed. Limits are
  our own estimates: titles 200–600 px at 20 px, descriptions 400–1,000 px at 14 px. *(accepted)*
- **D-026** — 2026-12-17 — Choices that avoid false alarms: `<title>` inside SVG is not a page
  title; left-out optional tags (`</head>`) are not faults; numbers don't count as repeated URL
  parts; a file sent as generic binary data is not a wrong type if it is a PDF; "not found" phrases
  in the running text only count on pages of 150 words or less; links from a site to itself on
  this computer are not "localhost" faults. *(accepted)*
- **D-027** — 2026-12-17 — `canonical.unlinked` is not run on list crawls, stopped crawls or crawls
  that hit the URL limit, and the program says so. — "Nothing links here" is only true when the
  whole site has been read. *(accepted)*
- **D-028** — 2026-12-17 — A `noindex` aimed at one named crawler is reported, but the page still
  counts as indexable unless it names the robots token in use. *(accepted)*
- **D-029** — 2026-12-17 — CSV files start with a UTF-8 marker and the separator can be changed to
  semicolon. — Excel otherwise garbles å, ä and ö, and Swedish Excel expects semicolons.
  *(accepted)*
- **D-030** — 2026-12-17 — If the start address redirects to another host of the same registrable
  domain (typically with or without `www`), that host is crawled too, with the same start folder.
  A redirect to another site is not followed, but the summary says where it leads. — Found on a
  real website: starting at the `www` address gave one request and no explanation. Only redirects
  of the start address count, so a page that redirects to a subdomain doesn't widen the crawl.
  List crawls and `single_url` are unchanged. *(accepted)*
- **D-031** — 2026-12-17 — A link named only by `aria-label`, `aria-labelledby` or `title` is not
  "without text". — The same real website's logo links are labelled that way, which screen readers
  do read, so reporting them was a false alarm. The link report shows the name in a new last
  column, `label`. *(accepted)*
- **D-032** — 2026-12-17 — Translations are plain JSON files: the English text is the key and
  `apps/desktop/texts/sv.json` holds the Swedish. Replaces Fluent (D-011). — The check texts already
  worked that way, the app needs few plural forms, and it saves a dependency. *(proposed)*
- **D-033** — 2026-12-17 — The views are a column on the left with a filter per check under the
  open one, not a row of tabs. — All names stay readable without an overflow menu, and it is our own
  layout. Functions that don't exist yet are left out instead of shown empty. *(proposed)*
- **D-034** — 2026-12-17 — The checks also run now and then during a crawl, and once more at the
  end. — The owner wants to see results before exporting. Only the last run compares everything.
  *(proposed)*
- **D-035** — 2026-12-17 — A crawl file is locked while it is being crawled, so the app and the
  command line can't continue the same crawl at once. *(proposed)*
- **D-036** — 2026-12-17 — Login passwords typed in the app are kept in memory only and never saved;
  `keyring` is not used yet. — Safest start; saving them in Windows' own store can be added.
  *(proposed)*
- **D-037** — 2026-12-17 — Saving the source of pages (`content.save_source`) is off by default.
  — It makes crawl files much larger; the source tab says how to turn it on. *(proposed)*
- **D-038** — 2026-12-17 — The app follows the system's language (Swedish or English) and theme
  until something else is chosen in the settings. *(proposed)*
- **D-039** — 2026-12-17 — The window is tested with egui_kittest, which clicks and types in the
  real interface without a screen and also fails when a control has no name for screen readers.
  Pictures are optional and drawn by one process per test, as the graphics driver crashed when
  several tests drew at once. *(proposed)*
- **D-040** — 2026-12-17 — Two more licence types are allowed for what egui brings along: BSL-1.0
  (clipboard) and, for the built-in fonts, OFL-1.1 and Ubuntu-font-1.0. — All allow free use and
  redistribution; the font licences apply to the fonts only. *(proposed)*
- **D-041** — 2026-12-17 — Words and phrases are looked for while crawling, and the matches are stored
  with the crawl; the text of pages is not. If the source was saved, other words can be looked for
  afterwards. — Keeps crawl files small, and no second download is needed when the source is there.
  Custom search leaves the Later list; extraction stays there. *(proposed)*
- **D-042** — 2026-12-17 — Excel files are written with `rust_xlsxwriter` (MIT OR Apache-2.0), row by
  row through a temporary file. The tests read them back with another library, `calamine` (MIT). —
  Real files with numbers and filters and no garbled letters, also for very large reports.
  *(proposed)*
- **D-043** — 2026-12-17 — The app saves Excel files unless CSV is chosen, and remembers the last
  choice. The command line keeps CSV as standard, with unchanged column names. *(proposed)*
- **D-044** — 2026-12-17 — Files from the app have the column names and words of the window's language;
  files from the command line keep stable English keys, for scripts. *(proposed)*
- **D-045** — 2026-12-17 — A file is written beside its final name and swapped in when complete, and
  a file that is open in another program is explained. Only tables that SpiderCraft has written can
  be opened from the app, never a saved page. *(proposed)*
- **D-046** — 2026-12-17 — Link texts have a space between blocks inside a link. — They ran together
  in the owner's picture R19, although visitors see them apart. *(proposed)*
- **D-047** — 2026-12-17 — An accent colour is stored as a hue only; its lightness is fixed per theme in
  the OKLCH colour space. — Any choice stays readable, which a free colour picker can't promise.
  Colours with a meaning don't change. *(proposed)*
- **D-048** — 2026-12-17 — AI assistants connect through MCP over standard input and output, written by
  hand with `serde_json` in `crates/mcp`. The assistant starts `SpiderCraft.exe mcp`. — Nothing
  listens on the network, no account or key is needed, and no large dependency is added. The MCP
  server leaves the Later list. *(requested by the owner; the form is proposed)*
- **D-049** — 2026-12-17 — An assistant follows the crawl settings in the app and can't turn robots.txt
  off, pass the owner's limits, delete, change settings or read files. It saves files in one folder and
  never replaces one. One crawl runs at a time. Replies mark website text as data, since a page can try
  to give an assistant orders. *(proposed)*
- **D-050** — 2026-12-17 — The owner asked for the scope names Subdomain, Subfolder, All subdomains and
  Exact URL. — They are ordinary words for parts of an address, also used by the original; the
  explanations are our own. The keys in settings files are unchanged. *(owner)*
- **D-051** — 2026-12-17 — A crawl always opens on its summary, also while it runs. *(owner)*
- **D-052** — 2026-12-18 — Stored crawls are a page in the settings instead of a button and a window
  of their own. Opening or continuing a crawl there closes the settings, unless something in them was
  changed and not saved; then they stay open. *(owner)*
- **D-053** — 2026-12-18 — The panels are hidden and shown with small arrow buttons without text, with
  their name on hover, instead of a Panels menu. They slide, and the choice is remembered. *(owner)*
- **D-054** — 2026-12-18 — The facts about the crawl on the summary gave way to two rings: what the crawl
  is made of and how many pages can be indexed. The start, the end and the state are still in the
  status bar and in the list of stored crawls. *(owner)*
- **D-055** — 2026-12-18 — The kind of crawl, whole website or list of addresses, is chosen in the
  settings under What to crawl. The top bar keeps the address field, or the button for the list, and
  Settings and Export have small drawn signs before their names. *(owner)*
- **D-056** — 2026-12-18 — Each kind of answer in the Responses view opens into the response codes the
  crawl met, with the words the website sent, such as 404 Not Found. Each code is a filter. *(owner)*
- **D-057** — 2026-12-18 — While a crawl runs, a thin line along the bottom of the address field fills
  up; while it starts, a short piece moves. The status bar keeps its details. *(owner)*
- **D-058** — 2026-12-18 — The two checks of the heading order already existed. Their names were cut
  short in the side panel, so they got shorter names (H1 isn't the first heading; Heading level skipped
  after H1), and names that are cut short show in full on hover. The explanations are our own. *(owner)*
- **D-059** — 2026-12-18 — A switch "Only internal" at the foot of the column of views keeps every
  view, its numbers and its exports to the crawled website's own addresses. The app remembers it. The
  summary and the findings panel still count everything; their cards and tags say what they count.
  Views are chosen with an icon without text, named on hover. Names that are cut short show in full
  at once instead of after the usual wait. *(owner)*
- **D-060** — 2026-12-18 — Segments: named groups of addresses, each with one of eight colours, made in
  Settings → Segments. An address belongs to a segment when it contains the segment's text, or matches
  its pattern (a regular expression) when Pattern is ticked; capital letters don't matter, and an
  address can be in several. They are kept with the app's settings, not with a crawl, so they apply to
  every crawl at once without crawling again. They show as coloured labels in a column of every view
  and as names in exports of views, in a Segments view with a filter for each, and as a ring on the summary
  (a thin bar under each finding was tried and removed at the owner's wish, D-063). A wrong pattern names its segment and can't be saved.
  The design is our own; the owner's pasted text about another program was not copied. *(owner)*
- **D-061** — 2026-12-18 — The button that chooses the tabs of the lower pane has the same list icon as
  the one that chooses views, named on hover. *(owner)*
- **D-062** — 2026-12-18 — The summary follows "Only internal" too: its cards, findings, bars and rings
  count only the website's own addresses, and the card of external addresses is left out. This
  replaces the part of D-059 that said the summary counts everything. When the column of views is
  hidden, its arrow stays at the bottom, where the one that hid it was. *(owner)*
- **D-063** — 2026-12-18 — While a crawl runs, the whole address field fills from the left with a soft
  tint of the accent (of the warning colour when paused or stopping), with a clear edge where it has
  come to; the share done is written at the right end, before the list of earlier addresses. This
  replaces the thin line of D-057. The findings panel has no segment bars: it is kept plain and easy
  to read. The card of high-priority findings counts kinds of findings, as the panel does; it now
  opens the panel instead of the first kind's addresses, whose number differed from the card's and
  looked wrong. *(owner)*
- **D-064** — 2026-12-18 — Clicking the card of high-priority findings opens the findings panel and lets
  its high-priority section glow softly twice, with a thin line on its left, and scrolls to it. No
  movement or change of size. *(owner)*
- **D-065** — 2026-12-18 — Smaller changes asked for together: the ring of answers is called Response
  codes; the 4xx kind of answer is called Not found (4xx) everywhere (names in a ring's legend are cut
  short before the number instead of running into it); the explanation of a finding has its headings
  in the accent colour, which is light in dark mode and dark in light mode so it stays readable, the
  sub-headings a little larger; the settings' buttons are 50 % taller, on the right, Save furthest
  right. *(owner)*
- **D-066** — 2026-12-18 — The findings panel has a search box instead of "All checks" and "Run checks
  again". Searching also finds checks that found nothing. After a change of the check settings, a
  message offers to run the checks again (as before); a crawl without checks has a button to run them.
  *(owner)*
- **D-067** — 2026-12-18 — The Links out tab can leave out links in the menu (nav and header elements)
  and in the footer (footer element), on screen and in its export. The place of a link was already
  stored. *(owner)*
- **D-068** — 2026-12-18 — H3 and H4 headings: the first of each is stored per page (a new step of the
  store; older crawls show them empty), with columns, a view each and three checks each (missing,
  same first one on several pages, too long), all observations of low priority with our own
  explanations. The test site's pages now have an H3 and an H4, and pages with faults for them.
  *(owner)*
- **D-069** — 2026-12-18 — A Visualisation tab in the panel on the right with two pictures of our own
  design: a folder tree (dots sized by addresses, coloured by the worst answer) and a link map (pages
  as dots placed by a force layout, at most 800 closest to the start, links as lines). Choosing a
  picture shows it in the panel; choosing it again, or "Open in a window", opens it in a window of
  its own, where it can be zoomed and moved. Another program's list of pictures was seen (R56) but
  not copied: names, kinds and drawings are our own. *(owner)*
- **D-070** — 2026-12-18 — A Sitemap tab lists the pages that belong in a sitemap (internal, answered
  200, read as HTML, indexable or not yet checked, no canonical link to another address), shows them
  as a list or as the XML itself, and exports the file (sitemaps.org 0.9, addresses escaped, the date
  from Last-Modified when sent, at most 50,000 addresses). Also in the Export menu. *(owner)*
- **D-071** — 2026-12-18 — A crawl checked before some of today's checks existed (such as H3 and H4)
  showed the views' totals but no findings for the new checks. When such a crawl is opened, its checks
  are run again once, from the stored page facts (no requests), with a message saying why; the first
  H3 and H4 of each page are filled in from the same facts. *(owner, R60)*
- **D-072** — 2026-12-18 — The Structure tab is removed from the panel on the right; the depth of
  pages is still shown on the summary. *(owner, R61)*
- **D-073** — 2026-12-18 — The pictures' window stands on its own: it draws by itself, has its own
  choice of picture, a search for a page (Enter moves to it and chooses it), zoom buttons, Fit and a
  Names switch. The link map writes the pages' names (their titles, or the last part of the address,
  cut short) beside the dots without overlapping, the most linked first. Zooming is faster (a scroll
  step is about twice as strong) and goes to 80 times. Clicking a page shows its links and details,
  with "Show in the list" to choose it in the main window. *(owner, R62)*
- **D-074** — 2026-12-18 — The Visualisation tab has two large buttons, each with a small drawing,
  a name and a few words; a click opens the picture's window at once. The picture in the panel and
  "Open in a window" are gone, which leaves the panel its room. The sitemap's export is a large
  button in the accent colour with a sign. *(owner, R63)*
- **D-075** — 2026-12-18 — The explanation behind the "i" at the top shows as soon as the pointer
  rests on it, without the usual wait for a tooltip. *(owner)*
- **D-076** — 2026-12-18 — A view of headings (H1–H4) lists and counts only the pages that have that
  heading; the pages without it are in its "No H…" filter. Pages store their first heading of each
  level, so the number is exact. *(owner, R64)*
- **D-077** — 2026-12-18 — "Heading level skipped after H2" (an H4 or lower before any H3 under an H2)
  and the same after H3, as checks of the H3 and H4 views. *(owner)*
- **D-078** — 2026-12-18 — On the summary, the ring of response codes takes the place of the bars of
  how the addresses answered (the same numbers) in the right column, and always lists server errors
  (5xx), also when there are none. *(owner, R65, R66)*
- **D-079** — 2026-12-18 — Accessibility: a view at the bottom of the column with 70 checks read from
  each page's HTML (text alternatives, names of links, buttons and fields, valid ARIA, language,
  lists and tables, landmarks, zoom, timing), each tied to WCAG 2.0, 2.1 or 2.2 at level A, AA or AAA,
  or to good practice, with a filter per level. The rules are written from the public WCAG 2.x,
  WAI-ARIA 1.2 and HTML-AAM texts. Another program's list of rules was seen (R70–R73) but its names
  and wording are not used. Without a browser, what only shows when a page is drawn (colour
  contrast, focus, sizes set in CSS) is not judged; the 24-pixel target check uses size attributes
  and is a warning. Crawls made before this need a new crawl for these checks. *(owner)*
- **D-080** — 2026-12-18 — The first page has no bar at the top: the spider and a heading, the
  address with its list of earlier addresses and the start button, three large buttons (Crawl
  settings, Stored crawls, Appearance) and a discreet line about the program. How far to crawl is
  chosen in the crawl settings; the bar at the top returns once a crawl starts or opens. *(owner,
  R67–R69)*
- **D-081** — 2026-12-18 — The owner's own spider drawing is the logo (beside the name and on the
  first page, in the accent colour) and, on a blue ground, the window's icon. The PNG files are read
  with the small png crate, which was already among the tests' dependencies. The icon of the .exe
  file itself in Explorer needs a Windows resource, which belongs to the installer (Phase 4).
  *(owner)*
- **D-082** — 2026-12-18 — The address field on the first page is half as large again as in the bar
  at the top: its height, its text and the buttons inside it. *(owner)*
- **D-083** — 2026-12-18 — The icon is the spider on a solid blue ground (the owner's "sold blue.png"),
  and it is now also the icon of the .exe file itself, so a link on the desktop shows it. A build
  script makes the sizes 16–256 from the PNG and writes them as a Windows resource file, which the
  linker takes as it is; no tool or crate is added (png was already used). This replaces the part of
  D-081 that left the file's icon to the installer. *(owner)*
- **D-084** — 2026-12-18 — When a crawl checked before some checks existed is opened, the checks are
  run again without a notice, and without the notice that they have been run; only a failure is
  told. The notices said nothing the user could act on. *(owner)*
- **D-085** — 2026-12-18 — The link map is laid out with more room: pages with many links are heavier,
  push others further away and are pulled less by their links, so the pages around a menu page no
  longer pile up; the distance aimed for is twice what it was. Dots keep their size on the screen
  (at most 10 points, growing only a little when zoomed in), so zooming in spreads them out instead
  of making large balls. A name is written only where it covers neither another name nor a dot, and
  links are fainter when there are many. A dot can be dragged; it stays where it is put, also when
  the layout runs again, and only it moves. Dragging the background still moves the picture, and
  "Fit" or a double click fits the picture to all dots again. Letting the neighbours follow was
  tried and dropped: a page linked from every page took the whole map with it. *(owner)*
- **D-086** — 2026-12-18 — The folder tree can grow to the right (as before, the default) or
  downwards, chosen with two buttons in the window. Downwards, the names are written under the dots,
  as wide as the room between them. *(owner)*
- **D-087** — 2026-12-18 — The sitemap's export button is as wide as its words and 15 % smaller
  (37 points high, text 13.2). *(owner)*
- **D-088** — 2026-12-19 — The text in the first page's address field is 19 points instead of 22.5;
  the field keeps its size. *(owner)*
- **D-089** — 2026-12-19 — No lines between the settings: space and the names set them apart. *(owner)*
- **D-090** — 2026-12-19 — Words and phrases and Segments are laid out like Appearance: each word or
  segment is a card with a small name above every field, a drawn × to remove it, and, for segments,
  a stripe in its colour and the label as it will show. An empty list shows a sign, what it is for and
  a main button to start. Which pages to list is two buttons instead of a menu. Below the list, the
  main button adds one, with how many there are of the most allowed. *(owner)*
- **D-091** — 2026-12-19 — The settings window has no lines at all: not under its title, not above
  its buttons and not beside the list of sections. *(owner)*
- **D-092** — 2026-12-19 — Words and phrases and Segments start with one empty card to fill in,
  instead of a page with a button, so nothing has to be added first. An empty word or segment is
  not saved. *(owner)*
- **D-093** — 2026-12-19 — Limits are two cards, "When the crawl stops" and "Each address", with an
  explanation for every limit. A limit that can be turned off is chosen with "No limit" or "At most"
  and a number, instead of a checkbox. *(owner)*
- **D-094** — 2026-12-19 — Stored crawls are rows instead of a table: a sign for a website or a list,
  the address, and below it the state (with a coloured dot), the number of addresses, the date and
  the size. The whole row lights up under the pointer and opens the crawl when clicked; Open,
  Continue and Delete are at its right end. *(owner)*
- **D-095** — 2026-12-19 — Segments have three more colours (indigo, lime, magenta) and a round
  button with every hue that opens a strip to choose any colour. *(owner)*
- **D-096** — 2026-12-19 — A segment can be chosen by rules instead of its address: a "Rules" box
  beside Pattern opens them for that segment only. A rule looks at one of 24 facts about an address
  (address, path, on the website itself, type, response code, response time, size, clicks from the
  start, indexable, title and its length, description and its length, H1–H4, words, canonical, meta
  robots, links in and out, redirect, last changed), compares in a way that suits it (text: contains,
  is exactly, begins, ends, matches a pattern, each also negated, is empty, has a value; numbers: is,
  is more or less than, at most, at least; yes/no), and has a value. Text rules have an "Aa" button for
  capital letters. An address is in the segment when every rule of one group holds; groups are
  "or". The list of facts can be searched. What was written in the address field becomes the first
  rule. Our own words and our own set of facts: the owner's pictures of another program's rule
  dialog (R84–R89) gave the idea, not the texts. Counting segments reads the whole rows only when a
  rule looks at more than the address. *(owner)*
- **D-097** — 2026-12-19 — Stored crawls are striped rows with no room between them and no border:
  every other row is a little darker, and the row under the pointer lights up. *(owner)*
- **D-098** — 2026-12-19 — Checks: a card for how the checks judge, then one card per group of
  checks with its name, how many of them are on, and "All on"/"All off". Each check is a striped row
  with its box, then its type (coloured: issue red, warning orange, opportunity in the accent) and its
  priority to the right. *(owner)*
- **D-099** — 2026-12-19 — Limits for the checks are five cards (titles, descriptions, text on the
  page, addresses and links, file sizes); a least and a most are written on one line as "from to".
  *(owner)*
- **D-100** — 2026-12-19 — Page content is three cards: saved pages, what counts as content, and texts
  that should not be there. *(owner)*
- **D-101** — 2026-12-19 — What to crawl is three cards: where the crawl goes (kind of crawl, where to
  crawl with what the chosen one means written below it, and checking external links), the files the
  pages use, and the other links between pages. The last two are tables with a "Crawl" and a "Save"
  column of switches; what is crawled is always saved, so its Save switch is on and dimmed. Inside a
  card, a setting that is on or off is a row with its name and help to the left and a sliding switch
  to the right, and the whole row can be clicked. The list of sections is in five named groups (the
  crawl, asking the website, reading the pages, judging the pages, the program), with lower rows so
  that all of them fit. The idea of named cards, switch columns and grouped sections came from the
  owner's pictures of another program (R91–R98); its names, texts and layout were not copied.
  *(owner)*
- **D-102** — 2026-12-19 — The groups of the settings' list are closed: only their names show, with
  an arrow, and a click opens one. One group is open at a time, so the list stays short; the group of
  the section that is shown opens by itself. A closed group with a mistake in it shows "!". Stored
  crawls is a section on its own between the groups, not part of a group. *(owner)*
- **D-103** — 2026-12-19 — A setting's switch stands as far from the card's edge as the Save switches
  of the tables, the names "Crawl" and "Save" are centred above their switches, and there is less
  room between a card's name and its first setting. *(owner)*
- **D-104** — 2026-12-19 — Every section of the settings is now made of named cards. robots.txt: a
  card with the three choices as large rows (a round mark, name and help; the chosen one coloured)
  and the name to look for, and a card for nofollow links. Speed and retries: how fast, and new tries.
  Include and exclude and Word lists: one card per list. Rewrite addresses: tidy addresses, and find
  and replace. Browser name and headers: how SpiderCraft introduces itself, and extra headers. Login:
  one card. Lists of pairs (find and replace, headers, logins) are striped rows whose fields share the
  width, with the round remove button, and say so when they are empty. Appearance: light or dark,
  accent colour and size. AI assistants: connecting, what the assistant may do, and what you share.
  Language and files: language, and exported files. *(owner)*
- **D-105** — 2026-12-19 — The cards and the stored crawls end 18 points before the scroll bar, so
  they don't touch it. *(owner)*
- **D-106** — 2026-12-19 — Opening a group in the settings' list also shows its first section.
  Stored crawls is the first section of the last group, which is called "General" (Swedish
  "Allmänt") instead of "The program": it holds what isn't about one crawl. *(owner)*
- **D-107** — 2026-12-19 — In the stored crawls, Open is the rightmost button on every row, so the
  buttons line up; Continue and Delete come to its left. The state ("Finished") has the colour of the
  rest of its line; only the dot is coloured. *(owner)*
- **D-108** — 2026-12-19 — Paths that are shown (the assistant's settings text and command, its
  folder, where crawls are saved) write the user's own folder as %USERPROFILE% (~ outside Windows),
  so pictures of the screen don't show the user's name. What is copied keeps the whole path, which
  the assistant needs. No user names or private paths are in the source or the documents. *(owner)*
- **D-109** — 2026-12-19 — The language list has a small flag before each language (British for
  English, Swedish for Svenska) and a screen for "Same as the computer". The flags are drawn by the
  program, so no picture files or fonts with flags are needed. *(owner)*
- **D-110** — 2026-12-19 — Resting the pointer on a check in the settings shows what it looks for,
  from the check's own explanation. *(owner)*
- **D-111** — 2026-12-19 — Every WCAG level in the Accessibility view explains itself in the panel on
  the right like a check does: what the version and level mean, what SpiderCraft checks for it, and
  its checks with their numbers, each a way into that check. Every accessibility check already had
  its own explanation in both languages. *(owner)*
- **D-112** — 2026-12-19 — New standard limits for the checks: headings up to 100 characters, alt
  text up to 125, images up to 450 kB. Saved settings that still had the old standard values (70,
  100, 100 kB) get the new ones; limits the user changed are kept. *(owner)*
- **D-113** — 2026-12-19 — "Same as the computer" in the language list has no picture. The list of
  earlier addresses under the first page's field opens inwards, ending at the button's right edge.
  *(owner)*
- **D-114** — 2026-12-19 — "Links in" and "Links out" are called Inlinks and Outlinks (Swedish
  Inlänkar and Utlänkar), in the lower pane, the exports and the columns. *(owner)*
- **D-115** — 2026-12-19 — One "Leave out" list replaces the two menu and footer boxes. It leaves out
  links by where they are (page head, header, menu, content, side column, footer) and by kind (link,
  image, style sheet, script, canonical, pagination, hreflang, frame, redirect, refresh), several at
  once. The choice counts for Inlinks and Outlinks and their exports and is kept when another address
  is chosen. The link map has the same list; at first it leaves out everything but ordinary links,
  as before, and other kinds can be drawn too. *(owner)*
- **D-116** — 2026-12-19 — The lower pane's export buttons have the export sign. A right click on an
  address in Inlinks, Outlinks or Images offers to copy, open in the web browser or show the page it
  is on and the address it points to. *(owner)*
- **D-117** — 2026-12-19 — Lists of files that aren't pages (images, scripts, style sheets, PDF files
  and other files, under All, Internal and External) leave out the columns only pages have (why not
  indexable, title, H1, words, inlinks) until other columns are chosen, and each keeps its own
  choice. Images show a new Alt text column: the different alt texts pages give the image. *(owner)*
- **D-118** — 2026-12-19 — A spider crawl reads the website's sitemaps when it first runs: those
  robots.txt names, else /sitemap.xml, and the sitemaps an index lists (at most 50 files, 50,000
  addresses each; compressed sitemaps are not read yet). A sitemap that answers becomes an address
  of the crawl; what it lists is kept but not crawled. Three checks compare it with the crawl: no
  sitemap found, a listed page no link leads to (the finding is on the sitemap, the details give the
  address) and a listed page that can't be indexed. A crawl made before this says the checks did not
  run. The new Sitemaps view lists the sitemaps and the crawled addresses they list. *(owner,
  recommended by SpiderCraft's assistant)*
- **D-119** — 2026-12-19 — Pages are now read for language versions (hreflang), Open Graph tags and
  structured data (JSON-LD, read only as data with a JSON parser; microdata; RDFa). Ten checks: a
  language code that isn't valid, a language version outside the head, versions that leave out the
  page itself, a version that doesn't link back, a version that can't be shown; no Open Graph tags,
  Open Graph tags missing; no structured data, broken JSON-LD, structured data without a type. Pages
  read before this are skipped. Each check has a planted fault on the test site, and every test-site
  page now has correct Open Graph tags and JSON-LD. Three views: Language versions, Sharing (Open
  Graph) and Structured data. *(owner, recommended by SpiderCraft's assistant)*
- **D-120** — 2026-12-19 — "Changes since the last crawl" is the last view in the list. It compares
  the open crawl with the latest earlier crawl of the same website (same host and port, same kind of
  crawl), or another one chosen from a list: new and gone addresses, changed answers, titles and
  indexing, and for each check the new and fixed findings (a gone page doesn't count as fixed). It is
  read in the background and shows at most 300 rows per list. *(owner)*
- **D-121** — 2026-12-19 — The views Sharing (Open Graph), Structured data and Language versions
  show what was read in columns of their own: the Open Graph title, description and image; the types,
  formats and problems of the structured data; the language codes of the language versions. They are
  read from the stored page facts with SQLite's JSON functions, so nothing new is stored, and a page
  whose facts aren't valid JSON shows nothing instead of failing. Each of the three views says in one
  line what it is for and that the filters list the pages with problems. A crawl made before these
  facts were read says so, and that crawling again fills the columns. *(owner)*
- **D-122** — 2026-12-19 — "Changes since the last crawl" can be exported (button and Ctrl+E, also
  "This view" in the Export menu) as Excel or CSV: one row per change with the kind of change, the
  address, the check (for findings) and the values before and now. Cells are made safe as in every
  other export. *(owner)*
- **D-123** — 2026-12-19 — The counts on Inlinks and Outlinks follow what Leave out leaves out:
  counted among the rows when all were read, else from a count of links per kind and place. *(owner)*
- **D-124** — 2026-12-19 — The groups of the settings list have a drawn sign each instead of an arrow
  (the crawl: a globe; asking the website: two arrows; reading the pages: a page; judging the pages: a
  tick; general: sliders). A group's name is bold only while it is open. *(owner)*
- **D-125** — 2026-12-19 — In the Images tab, resting the pointer on an image's address shows a small
  preview with its size in pixels. The picture is fetched only then, with the crawl's settings, at
  most 8 MB; it is decoded in memory (PNG and JPEG only, at most 12,000 pixels a side), made small and
  dropped as soon as the pointer leaves. Nothing is written to disk or to the crawl. Other kinds (GIF,
  WebP, SVG) say that there is no preview; reading them would need new libraries, which the owner
  would have to approve. The decoder is the `image` library the window already used, now also with
  JPEG. *(owner)*
- **D-126** — 2026-12-19 — Leave out lists Place and Kind in two columns side by side, with a thin
  line between them; "Where on the page" is now called "Place". *(owner)*
- **D-127** — 2026-12-19 — A whole header cell of the list sorts when clicked, with a hand pointer
  and a light background on hover. A small triangle shows the order; on hover it shows the order a
  click gives. The name is painted, so screen readers hear the header once, with its order. *(owner)*
- **D-128** — 2026-12-19 — The Findings tab of the lower pane has more room after each check. *(owner)*
- **D-129** — 2026-12-19 — The Images tab has a Size column (the size of the picture's answer; empty for error pages). The preview is larger (up to 420 points), reads up to 40 MB and 20,000 pixels a side, follows up to five redirects and asks for JPEG or PNG, so servers that choose a format send one it can show. The entries of the right-click menus on addresses have signs: two sheets for copy, lines for rows, a globe for the web browser, a magnifying glass for showing it in SpiderCraft and the export sign. *(owner)*
- **D-130** — 2026-12-19 — Phase 4 started on the owner's word. Release files for Windows are an MSI
  installer and a portable ZIP with SHA-256 checksums, made by `.github/workflows/release.yml` when a
  version tag is pushed, as a draft release that the owner publishes after trying it. macOS is left
  out (owner); Android is phase 5. *(owner, brief §11–12)*
- **D-131** — 2026-12-19 — The installer is made with WiX Toolset 5 from `installer/spidercraft.wxs`:
  for the whole computer in Program Files, a Start menu entry, the command-line version on the PATH,
  a fixed upgrade code so that newer versions replace older ones, no dialogs of its own. Settings and
  stored crawls are kept on uninstall. WiX is installed only on GitHub's build machine. *(SpiderCraft)*
- **D-132** — 2026-12-19 — `THIRD-PARTY-NOTICES.txt` is made by `tools/package.mjs` from `cargo
  metadata`: the libraries built into the two programs (not those for tests or building), their
  licences and the licence texts they ship with, each text once. No new tool is needed. *(SpiderCraft,
  brief §11)*
- **D-133** — 2026-12-19 — Programs built on a person's own computer contain its folder paths, the
  user name among them, in their messages for errors. Release files are therefore made only on
  GitHub; `tools/package.mjs` refuses local programs unless `--local-test` is given, and then names
  the files "LOCAL-TEST-do-not-share". *(SpiderCraft, owner's rule on private information)*
- **D-134** — 2026-12-19 — The files are not signed yet. `docs/RELEASING.md` lists the ways to sign
  and their approximate costs; the owner chooses. Keys never go into the repository. *(brief §11)*
- **D-135** — 2026-12-20 — The health score of the summary is counted address by address: every
  address of the website that was crawled starts at 100 and loses a share of what it has left for
  each kind of finding there (errors: high 40 %, medium 15 %, low 4 %; warnings: high 25 %, medium
  8 %, low 1 %; opportunities nothing), and the score is the average. Grades: 90 Excellent, 70 Good,
  50 Needs work, below that Poor. Made after reading how other tools describe theirs in public help
  pages (share of addresses with errors; errors weighed above warnings; notices left out; the share
  of pages a problem is on), so that small things barely move it. The earlier way, points per kind
  of finding, was too hard on small faults. *(owner asked; SpiderCraft's own formula)*
- **D-136** — 2026-12-20 — SVG pictures are previewed, drawn with resvg (MIT or Apache-2.0). An SVG may
  not read anything outside itself: pictures it names by path or address are left out, only those
  inside it as data are drawn, and files over 8 MB are not drawn. Text uses the computer's fonts.
  BSD-2-Clause, which resvg brings along (arrayref), is allowed in `deny.toml`. *(owner asked)*
- **D-137** — 2026-12-20 — AI readiness. At the start of a spider crawl, robots.txt (unless robots.txt
  is to be ignored) and llms.txt are stored as they are; the checks judge them for twelve AI crawlers
  named in `crates/rules/src/ai.rs`, grouped as AI search, fetching for a user and training. Only
  blocking AI search is an error; blocking training is a choice and reported with low priority.
  llms.txt is a proposal, not a standard, so its checks are low priority, and a web page answering
  at /llms.txt counts as no file. Asking for the start page as each AI crawler is off unless chosen,
  since the requests carry the crawlers' names and a firewall that verifies crawlers may take them
  for fakes; a robot check counts only when the crawler gets it and a web browser doesn't. The
  robots.txt parser moved to `spidercraft-parse` so that the checks can use it. *(owner asked)*
- **D-138** — 2026-12-20 — The app and the check texts are translated into German, Spanish, French,
  Japanese, Korean, Brazilian Portuguese, Swedish and Turkish, with US English as the source. The
  English text in the code is the key; `apps/desktop/texts/<code>.json` and
  `crates/rules/texts/<code>.json` hold the translations, and tests require every text in every
  language with the same placeholders and HTML tags. Japanese and Korean use the fonts that come
  with Windows. *(owner asked)*
- **D-139** — 2026-12-20 — macOS after all, on the owner's word: a universal DMG (Apple silicon and
  Intel in one program, macOS 11 or later), made by the `macos` job of the release workflow on
  GitHub's Mac with the tools that come with macOS. Signed ad hoc until a Developer ID and
  notarization are chosen (USD 99 a year). Shortcuts are named with Cmd on a Mac; Japanese and Korean
  letters come from the Mac's own fonts (Hiragino, Apple SD Gothic Neo), the interface keeps the
  built-in font there. Replaces the part of D-130 that left macOS out. *(owner asked)*
- **D-140** — 2026-12-21 — Linux, on the owner's word: an AppImage, a .deb, an .rpm and a .tar.gz for
  x86_64 and aarch64, each built natively on GitHub's Ubuntu 22.04 so that glibc 2.35 is enough.
  The packages are made by `tools/package.mjs --linux` with dpkg-deb, rpmbuild and appimagetool,
  without a packaging crate. The window libraries are loaded at start, so the packages depend on
  EGL and xkbcommon and recommend the rest. The window's app id is `spidercraft`, as is the desktop
  entry. Japanese and Korean letters come from Noto Sans CJK where installed; the interface keeps
  the built-in font. *(owner asked)*
- **D-141** — 2026-12-29 — The switch "Only internal" (D-059, D-062) is two switches, Internal and
  External, of which at most one is on; with neither, everything shows. External keeps every view,
  the summary and the findings to addresses on other websites and what is wrong with them. Views and
  panels about the website's own pages are left out then, as they would all be empty. The panel of
  findings follows both switches, which it did not before. *(owner asked)*
- **D-142** — 2026-12-29 — Running JavaScript (`javascript.run`), off by default. The browser is the
  Edge or Chrome already on the computer, steered over the DevTools protocol with
  `tokio-tungstenite` (MIT) on a local socket: nothing is downloaded, and the installers don't grow. It has
  an empty profile that is deleted, may not save files, and gets the answer the crawl already has,
  so no page is requested twice. Its other requests follow robots.txt and the speed limits; visitor
  statistics are left out, so that a crawl isn't counted as visits. This is the exception to SEC-01,
  and the app itself still never shows or runs crawled content. *(owner asked)*
- **D-143** — 2026-12-29 — "Not found" pages on other websites that answer 200 are a finding of their
  own, `response.external_not_found`, judged while crawling from the address, title, H1 and short text
  of the page. When JavaScript is run, empty pages are judged after it. The linked address gets the
  finding, also when it redirects first. robots.txt of the other website is still obeyed.
  *(owner asked)*
- **D-144** — 2026-12-29 — Every word or phrase has a colour (`hue` in `searches`), given when it is
  added and changed like a segment's. Two searches that differ only in colour are the same, so a new
  colour shows at once in the crawl on screen, without searching again. *(owner asked)*
- **D-145** — 2026-12-29 — The settings are grouped by the task instead of by what the program does:
  Which pages, Fetching pages, Page content, Checks, Results and App. "Limits" beside "Limits for the
  checks", and "Words and phrases" beside "Word lists", were mixed up, and Login promised more than
  HTTP basic authentication. Language moved to the appearance and filler texts to the other phrases;
  saving the source and exports got pages of their own. The search knows the old names and the
  terms of the trade. Stored settings are not affected. *(owner chose this of three proposals)*
- **D-146** — 2026-12-29 — The two switches for each kind of link, crawl and save, are one choice of
  three in the app: Test (or Crawl), Only list, Skip. "Crawled but not saved" was never possible there.
  The settings file keeps `store` and `crawl`. The scope isn't shown for a list of addresses, where it
  has no effect. Words start with pink, since blue is the app's own colour. *(owner asked)*
- **D-147** — 2026-12-29 — The app offers three speeds (1 request at a time and 2 per second, 5, 20)
  and three user agents (SpiderCraft, Googlebot, Chrome), or one's own. They only fill in the ordinary
  settings; nothing about the choice is stored. A stored user agent that is SpiderCraft's own with an
  older version is replaced by that of now. *(owner asked for a redesign)*
- **D-148** — 2026-12-29 — Where a login may be sent is decided in one place (`core/src/login.rs`):
  the host it is for, on the standard port, a port that is written, or that of a start address; over
  http:// only if the crawl started so, or on this computer. What a page's scripts ask for behind a
  login is fetched by SpiderCraft and handed to the browser, since other programs can listen on the
  browser's DevTools socket. Credentials in a start address are taken out before anything is saved.
  Not protected against: a program that can read SpiderCraft's memory. *(owner asked for a review)*
- **D-149** — 2026-12-29 — The common texts of each language are in `rules/src/phrases.rs`: link texts
  from Google Lighthouse's list and WordPress's and Elementor's translations; "not found" and sample
  texts from the same translations, with common variants added by hand. "Not found" phrases say that
  the page is missing, not only that it was looked for. The window starts with its own language only;
  the command line keeps English and Swedish. Turkish i with and without a dot are compared as the
  same letter. *(owner)*
- **D-150** — 2026-12-29 — The Windows installer shows its pages (`WixToolset.UI.wixext` 5.0.2, MS-RL, from
  NuGet like WiX itself): welcome, folder, ready, done. There is no licence page, as nothing has to be
  accepted. The folder is kept in `HKLM\Software\SpiderCraft` for updates. The Start menu entry is an
  ordinary link to the program instead of an advertised one, whose icon file had no ending and was
  shown as a blank sheet. The checker's ICE43 and ICE57 ask for a per-user key for such links; this
  installer is only ever for the whole computer, so they do not apply. *(owner asked)*
