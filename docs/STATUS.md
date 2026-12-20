# Status

_Last updated: 2026-12-20_

## Current phase: 4 — installers and releases → **started 2026-12-19**

### Phase 4 so far
- 0.1.0 published on GitHub on 2026-12-20. 0.2.0 (2026-12-20): the summary redone as panels that
  fit the window, a site health score counted per address (D-135), SVG previews (D-136),
  right-click menus in the summary and cards that open their lists in the view of changes.
- Made: the installer's description (`installer/spidercraft.wxs`), `tools/package.mjs` (portable
  ZIP, third-party notices for 345 libraries, SHA-256 checksums, MSI when WiX is there), the release
  workflow on GitHub (draft releases from version tags), `docs/RELEASING.md` (how to release, how to
  check an install and uninstall, signing and its costs) and `CHANGELOG.md` (D-130 – D-134).
- Checked: a release build packed into the ZIP; unpacked, the command-line version starts and
  reports 0.1.0. The packaging refuses programs that contain the user's folder path.
- With the owner's yes, the .NET 8 SDK (8.0.428, telemetry off) and WiX Toolset 5.0.2 were put in
  `target/tools/` (inside the build folder, nothing installed in Windows; `cargo clean` removes
  them). The MSI builds from `installer/spidercraft.wxs` without errors (44 MB, next to the 18 MB
  ZIP).
- Not done: installing and uninstalling the MSI. Craft Anything stopped it, as installing changes
  Windows; reading the MSI's tables and WiX's own validation were stopped too. The owner can allow
  it in the project's approvals ("system"), or follow the check in `docs/RELEASING.md` by hand.
  That check is what finishes phase 4. No signing yet.

## Phase 3 — desktop app → **done on Windows**

### Added after Phase 3, on the owner's twenty-third request (2026-12-19)
- **Views:** Sharing (Open Graph), Structured data and Language versions now show the tags, types
  and language codes in columns, say in one line what they are for, and say when a crawl was made
  before these were read (D-121). "Changes since the last crawl" can be exported (D-122).
- **Lower pane:** the Inlinks and Outlinks counts follow Leave out (D-123); Leave out has Place and
  Kind side by side (D-126); Findings has more room between checks (D-128); in Images, resting on an
  image's address shows a preview that is fetched then and never saved (D-125).
- **Other:** the settings groups have signs instead of arrows and are bold only when open (D-124);
  the whole header cell sorts, with an arrow on hover (D-127).
- Checked: all 10 window tests (with the export of changes, the columns side by side, the tab count
  with links left out, the clickable header, the Sharing view and a picture shown and then dropped),
  the 10,000-address test in release mode (now also searching every column: 0.3 s), 27 desktop unit
  tests (with PNG decoding and refusing other kinds) and all other tests, including the new columns
  on the test site; clippy and formatting are clean.
- Then: the Images tab shows each picture's size; the preview is larger, follows redirects and asks for JPEG or PNG; the right-click menus have signs (D-129). All 10 window tests and the other tests pass again.
- Not done: previews of GIF, WebP and SVG pictures (would need new libraries).

### Added after Phase 3, on the owner's twenty-second request (2026-12-19)
- **SEO:** the crawl reads the website's sitemaps and compares them with what it found; pages are
  read for language versions (hreflang), Open Graph tags and structured data; 13 new checks (181 in
  all) and four new views. "Changes since the last crawl" compares with an earlier crawl of the same
  website.
- **Lower pane and lists:** Inlinks and Outlinks (new names) can leave out links by place and kind,
  also in the link map; export sign; a right-click menu on addresses; files that aren't pages have
  fewer standard columns, and Images shows alt text.
- **Other:** every WCAG level explains itself; new standard limits (headings 100, alt 125, images
  450 kB); no picture for "Same as the computer"; the earlier addresses open inwards.
- Checked: all 10 window tests (with the level explanation, the Leave out list in the lower pane and
  the link map, the right-click menu, the alt text column and the comparison of two crawls), the
  10,000-address test in release mode, 26 desktop unit tests and all other tests pass, including the
  test site where all 13 new checks find their planted fault and nothing else; clippy and
  formatting are clean.
- Not done: compressed (gzip) sitemaps are not read; the sitemap's addresses are compared, not
  crawled.

### Added after Phase 3, on the owner's twenty-first request (2026-12-19)
- **Settings:** a group's name opens its first section at once. Stored crawls is in the last group,
  now called General. Open is always the rightmost button of a stored crawl, and its state is in the
  same colour as the rest of the line. The user's own folder is shown as %USERPROFILE%. Languages
  have flags. A check explains itself when the pointer rests on it.
- Checked: all 10 window tests (with the first section, the flags and a check's explanation), the
  10,000-address test in release mode, 23 desktop unit tests (with hiding the user's folder) and the
  91 other tests pass; clippy and formatting are clean.

### Added after Phase 3, on the owner's twentieth request (2026-12-19)
- **Settings:** every section is now made of named cards, also robots.txt (the three choices as large
  rows), speed, include and exclude, rewriting, browser name and headers, login, word lists,
  appearance, AI assistants and language and files. Cards and stored crawls keep away from the
  scroll bar.
- Checked: all 10 window tests (with pictures of a new header and a new login row), the
  10,000-address test in release mode, 22 desktop unit tests and the 91 other tests pass; clippy and
  formatting are clean.

### Added after Phase 3, on the owner's nineteenth request (2026-12-19)
- **Settings:** the groups of the list are closed until their name is clicked, one open at a time;
  Stored crawls stands on its own. Switches are in line with each other, "Crawl" and "Save" are
  centred above theirs, and there is less room under a card's name.
- Checked: all 10 window tests (with groups that open and close), the 10,000-address test in release
  mode, 22 desktop unit tests and the 91 other tests pass; clippy and formatting are clean.

### Added after Phase 3, on the owner's eighteenth request (2026-12-19)
- **Settings:** stored crawls are striped rows without room or borders between them. Checks, Limits
  for the checks, Page content and What to crawl are cards. Checks can be turned on or off a group at
  a time. What to crawl has tables with a switch to crawl and a switch to save each kind of file and
  link. The sections are in five named groups.
- Checked: all 10 window tests, the 10,000-address test in release mode, 22 desktop unit tests and the
  91 other tests pass; clippy and formatting are clean.

### Added after Phase 3, on the owner's seventeenth request (2026-12-19)
- **Settings:** no lines anywhere. Words and phrases and Segments open with an empty card to fill in.
  Limits are two cards with "No limit" or "At most". Stored crawls are rows that light up under the
  pointer and open with a click.
- **Segments:** 11 colours and any other colour from a strip. A segment can be chosen by rules on 24
  facts of an address (title, response code, words, indexable and more), in groups, with capital
  letters when wanted; the list of facts can be searched.
- Checked: all 10 window tests (with a segment chosen by response code compared with the stored
  crawl, the rules, the search among facts and the colour strip), the 10,000-address test in release
  mode, 22 desktop unit tests (with the rules) and the 91 other tests pass; clippy and formatting are
  clean. Once, while all ten window tests ran at the same time, the words test waited too long for a
  search; it passed alone and in the next full run.

### Added after Phase 3, on the owner's sixteenth request (2026-12-19)
- **First page:** the address text is a little smaller.
- **Settings:** no lines between the settings. Words and phrases and Segments show each entry as a
  card with named fields, and an empty list explains itself and has a main button to start.
- Checked: all 10 window tests (with a picture of the empty list), the 10,000-address test in release
  mode, 20 desktop unit tests and the 91 other tests pass; clippy and formatting are clean.

### Added after Phase 3, on the owner's fifteenth request (2026-12-18)
- **First page:** the address field is half as large again.
- **Icon:** the spider on a solid blue ground, now also on the .exe file itself, so a link on the
  desktop shows it.
- **Opening an older crawl** checks it again without notices.
- **Link map:** the pages are spread out with more room, dots stay small when zoomed in, names never
  cover dots or each other, and dots can be dragged and stay where they are put. On a site of 10,000
  addresses the 800 dots came to rest in 0.16 s.
- **Folder tree:** grows to the right (as before) or downwards, chosen in the window.
- **Sitemap:** the export button is as wide as its words and 15 % smaller.
- Checked: all 10 window tests (including dragging a dot and turning the tree), the 10,000-address
  test in release mode with a picture of its link map, 20 desktop unit tests and the 91 engine,
  command-line and MCP tests pass; clippy and formatting are clean. The .exe file's icon was read back
  from the file. Pictures of the window were looked at.

### Added after Phase 3, on the owner's eleventh to fourteenth requests (2026-12-18)
- **Accessibility:** a view at the bottom of the column with 70 checks from each page's HTML, tied to
  WCAG 2.0/2.1/2.2 levels A, AA and AAA or to good practice, with a filter per level and the success
  criterion in each explanation. The test site has pages with planted faults for every one.
- **First page:** no bar at the top; the spider, the address field, three large buttons (crawl
  settings, stored crawls, appearance) and a discreet line about the program.
- **Logo and icon:** the owner's spider drawing beside the name, on the first page and as the window's
  icon.
- **Summary:** the ring of response codes is on the right, instead of bars with the same numbers, and
  always lists server errors.
- **Panel:** Visualisation has two large picture buttons that open the window at once; the sitemap's
  export button is larger; the "i" at the top explains at once.
- **Headings:** views of H1–H4 count and list only the pages that have the heading; H3 and H4 have a
  check for a skipped level.
- Checked: all 10 window tests (and the 10,000-address test in release mode), 17 desktop unit tests
  and the 91 engine, command-line and MCP tests pass; clippy and formatting are clean. Pictures of the
  first page, the summary and the panel were looked at.

### Added after Phase 3, on the owner's tenth request (2026-12-18)
- **Headings:** a crawl checked before the H3/H4 checks existed is checked again when it is opened, so
  the H3/H4 filters are no longer 0; the first H3 and H4 of each page are filled in from what was stored.
- **The Structure tab** is gone.
- **The pictures' window** stands on its own, with the pages' names on the link map, a search for a
  page, zoom buttons, faster zoom up to 80 times and the details of the page clicked.
- Checked: all 10 window tests (and the 10,000-address test in release mode), 17 desktop unit tests
  and the 85 engine, command-line and MCP tests pass; clippy and formatting are clean. Pictures of the
  window were looked at.

### Added after Phase 3, on the owner's eighth and ninth requests (2026-12-18)
- **The high-priority card** makes the high-priority findings glow softly in the panel on the right.
- **Names and colours:** the ring is called Response codes, 4xx is "Not found (4xx)", the explanation of
  a finding has headings in the accent colour, and the settings' buttons are larger, on the right.
- **The findings panel** has a search box instead of "All checks" and "Run checks again", and two new
  tabs: **Visualisation** (a folder tree and a link map, also in a window of their own) and
  **Sitemap** (the pages that belong in one, as a list or XML, and an export of the file).
- **Links out** can leave out links in the menu and in the footer.
- **H3 and H4 headings** have views, columns and checks of their own.
- Checked: all 10 window tests (and the 10,000-address test in release mode), 15 desktop unit tests
  and the 84 engine, command-line and MCP tests pass; clippy and formatting are clean.

### Added after Phase 3, on the owner's seventh request (2026-12-18)
- **The address field fills** with a soft colour as the crawl goes on, with the percentage at its right
  end.
- **The findings panel** is plain again: no segment bars.
- **The high-priority card** counts kinds of findings and opens them in the panel on the right; it no
  longer jumps to one kind, whose number of addresses differed from the card's.
- Checked: all 9 window tests, 13 desktop unit tests and the 82 engine, command-line and MCP tests
  pass; clippy and formatting are clean.

### Added after Phase 3, on the owner's sixth request (2026-12-18)
- **Segments:** named groups of addresses in eight colours, made in Settings → Segments by a piece of
  the address or a pattern. They show as coloured labels in every view and in exports, in a Segments
  view with a filter each, and as a ring on the summary.
- **Choose tabs** below the table has the same list icon as Choose views.
- **The summary follows "Only internal"**, and the arrow of the hidden column of views stays at the
  bottom.
- Checked: all 9 window tests (and the 10,000-address test in release mode), 13 desktop unit tests and
  the 82 engine, command-line and MCP tests pass; clippy and formatting are clean.

### Added after Phase 3, on the owner's fifth request (2026-12-18)
- **Only internal:** a switch at the foot of the views keeps every view and its numbers to the
  website's own addresses. Choosing views is an icon. Names that are cut short show in full at once.
- Checked: all 8 window tests, 11 desktop unit tests and the 82 engine, command-line and MCP tests
  pass; clippy is clean.

### Added after Phase 3, on the owner's fourth request (2026-12-18)
- **The kind of crawl** (whole website or list) is chosen in the settings; Settings and Export have
  small signs.
- **A ring of the answers** on the summary, beside the others.
- **A thin line in the address field** fills while a crawl runs; the status bar is unchanged.
- **Response codes:** the chosen kind of answer opens into its codes, such as 404 and 410.
- **Whole names on hover** when a name in the side panels is cut short. The heading order checks
  (H1 and H2) got shorter, clearer names.
- Checked: all 8 window tests, 11 desktop unit tests and the 82 engine, command-line and MCP tests
  pass; clippy is clean.

### Added after Phase 3, on the owner's third request (2026-12-17 – 2026-12-18)
- **The address field** holds the list of earlier addresses and a start button with a sign instead of
  text. Opening a stored crawl puts its address in the field.
- **The summary** has more room, and each card says with a small tag whether it counts all, internal
  or external addresses. The facts block gave way to two rings, what the crawl is made of and the
  pages that can be indexed; pointing at a part shows its number and share, clicking opens the
  addresses.
- **The priority headings** in the findings panel are larger.
- **Stored crawls** are a page in the settings (also Ctrl+O); the Crawls button is gone.
- **The panels** slide away and back with small arrow buttons that name themselves on hover; the
  Panels menu is gone.
- Checked: all 8 window tests, 11 desktop unit tests and the 82 engine, command-line and MCP tests
  pass; clippy is clean. Two window tests that time searches failed once when all ran at the same
  time and passed when run again.

### Added after Phase 3, on the owner's second request (2026-12-17)
- **Appearance** has a section of its own in the settings: light, dark or the computer's choice with
  small pictures, eight accent colours, a strip with every hue, and the size of text. Changes show
  at once; Cancel takes them back.
- **AI assistants can use SpiderCraft** through MCP. The settings show the text to paste into the
  assistant, and decide its folder for files, the size of its crawls and of its replies. It has ten
  tools: crawl, follow, stop, continue, read and export. It can't delete, change settings or read files.
- **The summary is the first page** when a crawl starts, and fills in while the crawl goes on. Its
  headings are larger and stronger, with more space between the blocks.
- **The top bar is 50 % higher**, in two rows when the window is small. The choices of what to crawl are
  called Subdomain, Subfolder, All subdomains and Exact URL, with an information mark that explains
  them.

### Added after Phase 3, on the owner's first request (2026-12-17)
- **Export from the pane below the table**: findings, links in, links out, images, response headers
  and words, for the address shown or for all selected addresses; the source as a file. The
  Export menu does the same for every address in the view, for example all links to every broken page.
- **Excel files** (standard) as well as CSV. After saving, the file or its folder can be opened.
- **Words and phrases** are looked for on every page: pages with or without them, in the visible
  text, the content, a part of the page or the source; whole words, capital letters, patterns. They
  have a view with a filter for each, a tab with the text around each match, and two reports.
- If the source of pages was saved, other words can be looked for without crawling again. Crawls
  made earlier without it have to be run again.
- **Fault fixed:** results were meant to be saved at least every quarter of a second, but a quick
  crawl kept putting it off, so a crash could lose more than the last moment. A test now covers it.

Phase 2 was approved when the owner asked for Phase 3 on 2026-12-17. Version 0.1.0 = phases 0–3.
The brief's goal for Phase 3 also names macOS; that half is **not verified**, as there is no Mac.

### How to open the app
Double-click `SpiderCraft.exe` in this folder. It is built here and not signed. Installers come in
Phase 4.

### Phase 3: what works (all run on Windows 11, Rust 1.100.1 MSVC)
- Crawl a whole website or a list of addresses; pause, resume, stop, and continue a stopped crawl.
- **Results on screen while crawling**: a left column of views by category with a filter per check,
  a sortable and searchable table (plain text or regular expression), and chosen columns.
- **Findings** by priority, with what it is, why it matters and how to fix it. A summary page, and
  charts of answers and of clicks from the start address.
- **Details per address** in nine tabs: overview, findings, links in, links out, images, words, search
  preview, response headers, source (only if saving the source is turned on). Tabs can be hidden.
- **Settings** in 16 searchable sections. Mistakes are shown at once and can't be saved.
  **robots.txt can be turned off**; the status bar then says so.
- Stored crawls: open, continue, delete (asks first).
- Export to Excel or CSV: the current view, the selected rows, everything in the lower pane, and
  eight reports about the whole crawl.
- English and Swedish, light and dark, accent colour, adjustable size, keyboard shortcuts.
- AI assistants that speak MCP can crawl, read results and export.

### Checks run
- `cargo test --workspace`: **109 tests pass**. Eight of them drive the app's window without a
  screen: crawl, filter, search and export; robots.txt and settings; lists, stored crawls and
  Swedish; pause, resume, stop and continue; words from settings to files; a crawl without words;
  colours and the assistant's settings; a wide window.
- The assistant's server is tested by talking to the real command line program as an assistant does:
  two crawls of the test site, every tool, mistakes, limits, stopping, hanging up in the middle and
  continuing. The app's own program file was also started as a server and answered. **No real
  assistant has been connected yet**; that is the owner's to try.
- Every one of the 360 accent colours, in light and dark, has a contrast of at least 4.5 to 1
  against the text and backgrounds it is used with.
- Exported files are read back, Excel and CSV, and compared with what the lower pane shows. The word
  counts of a crawl are compared with counts made from the saved pages without the search code.
- Exporting a crawl of 10,003 addresses with three searches: at most 1 s per report as Excel,
  0.3 s for all links as CSV.
- **10,000 addresses with pause and resume** (release build, local test site, 10 at a time):
  10,003 addresses in 12.3 s. Preparing a frame took 2.0 ms in the middle, 6.1 ms at 95 % and
  15.2 ms at most, against a limit of 33 ms. Drawing by the graphics card is not included. Peak memory
  (measured before words and Excel were added) 74 MB for window, crawler and test site together, without a graphics card in use.
- The real program was started twice: it opened, showed a stored crawl of the test site with the
  right numbers, used about 215 MB, and closed without errors. Clicking through it was done by the
  window tests, not by hand.
- `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings`: clean.

### Limits to know about
- Accessibility is judged from the HTML alone: colour contrast, focus and sizes from CSS need a drawn
  page and are not checked. Crawls made before the accessibility checks need a new crawl for them.
- Segments with rules on more than the address read every row of the crawl when they are counted,
  which takes longer on large crawls than segments by address.
- Windows may keep showing an old icon for an existing desktop link until its icon cache is renewed
  or the link is made again.
- The save window, "Open the file" and "Show in folder" belong to Windows and are not clicked by the
  tests; what is written to the files is tested.
- Word search has no place for the page head only (choose the source), and patterns can't look ahead
  or behind. At most 200 words; the first 25 matches per page and word are kept with their text.
- An assistant can't use logins whose password was typed in the window, as passwords aren't saved.
- An assistant's crawl is not shown live in the window; open it under Crawls.
- Choosing the assistant's folder uses Windows' own window, which the tests don't click.
- Passwords for logins are only kept until the app closes (D-036).
- Projects (GEN-06) are not built: crawls are listed by website and settings are shared by all.
- Columns can be shown and hidden, but not reordered (rest of UI-03).
- The element path of each link (part of DATA-15) is not collected.
- The short detail next to each finding is in English also when Swedish is chosen.
- Content added by JavaScript is not seen.
- The word count splits on spaces, so it is not meaningful for languages such as Chinese.
- `security.mixed_content`, `security.missing_hsts` and the HTTPS half of `security.insecure_form`
  are covered by unit tests only: the test site has no HTTPS.
- "No false alarms" is shown in full only on our own test site (see Phase 2 below).

### Seen in the owner's pictures, planned for later
Not shown in the app, so that nothing looks finished when it isn't: custom extraction,
structured data, hreflang and pagination checks, sitemaps, JavaScript rendering, spelling,
accessibility, PageSpeed, connections to other services, segments, comparing crawls, a custom
dashboard, and the folder tree.

### Not done / not verified
- macOS, Linux and Android: never built. CI is written but has never run, as there is no git
  repository or remote.
- 100,000 addresses (PERF-01): not measured.
- cargo-deny has not been run locally (installing it needs the owner's approval). The licences of
  the 402 packages used on Windows were compared with the allowed list by a script instead.
- Standards S01–S08 cited from knowledge, not checked clause by clause against the official text.
- No comparison run with the original (none requested).

### Next: Phase 4 (started 2026-12-19, see above)
An installer and a portable version for Windows, the release files, and instructions for signing.

### Open questions
See ARCHITECTURE §13 (user-agent address / GitHub owner, check defaults, git).

## Phase 2 — all v0.1 checks and CSV export (done 2026-12-17)
- All 90 checks, each with an explanation in English and Swedish; indexability with a reason for
  every internal address; results in the terminal; six CSV reports. See `docs/CLI.md`.
- Test site `/checks/`: over 100 pages with one planted fault each, plus correct pages that are easy
  to flag by mistake. The test fails on a missed fault and on a finding that isn't in the answer key.
- Benchmark, 10,000 generated pages with the default settings: crawl 23.2 s, all checks 0.65 s.

### First real website (named by the owner)
- schoolofmotion.com, 300 addresses at 2 requests per second, robots.txt respected, external links
  not requested: no crawl errors, 31 kinds of findings (0 high, 5 medium, 26 low).
- Confirmed against the page code on samples: missing H1, first heading not H1, repeated first H2,
  empty alt, new-tab links without protection. The other findings were not checked by hand.
- Two faults in SpiderCraft found and fixed (D-030, D-031), confirmed with a new 40-address crawl;
  the 300-address crawl was not repeated. Crawling any other site needs the owner's permission.
