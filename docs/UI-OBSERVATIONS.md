# UI observations of the original (owner screenshots)

Source: ten screenshots supplied by the owner on 2026-12-16 (R01–R10 in `INDEX.md`), showing
the original tool (v25.2) crawling a live public website. They record **observed behaviour and
information layout only**. SpiderCraft must not copy the original's names, logo, colours, icons,
wording or exact layout (brief §2). Each observation below notes what we take from it as a
requirement, which we implement in our own design.

| ID | Observation (own words) | What SpiderCraft takes from it |
|---|---|---|
| X-01 | Classic desktop menu bar above a dark toolbar: URL field with clear and history buttons, a **crawl scope selector** next to it, then a primary start/pause/resume button, a clear button and a progress bar with a percentage. (R02, R04, R05, R07, R09) | UI-01 top bar; scope selector as a first-class control (UI-10). |
| X-02 | The scope selector offers four presets: this subdomain (selected in the screenshot), this subfolder, all subdomains, and exactly this URL. (R09) | Scope presets map onto CR-10/CR-11 plus a single-URL mode; our default stays the brief's start-folder scope (D-013). |
| X-03 | The window has three regions: a large table (top left) with category tabs; a side panel (right) with its own tabs; a lower detail pane (bottom left) with tabs for the selected URL. All tab strips overflow into a drop-down when narrow. (R02–R05, R07) | Matches UI-02/04/05. We'll use a similar three-region split because it suits the task, with our own styling and tab names. |
| X-04 | Above the table: a filter drop-down (per tab), a toggle between flat list and tree (folder) view, an export button and a search box with an advanced-search button. Below the table: count of selected cells and "filter total" with percentage of all. (R02–R05) | UI-03; add a footer with selected/visible/total counts (UI-11). Tree view goes to "Later". |
| X-05 | Table rows are numbered; the selected row and the active filter use one strong accent colour. A "+" at the right of the header row opens column selection. (R02–R05) | UI-03 column chooser; row numbers. Our own accent colour. |
| X-06 | Side panel "overview" is a collapsible tree: summary totals (encountered, crawled, internal, external, blocked, indexable, non-indexable) and then every tab with each filter's URL count and % of total; clicking a row filters the table. Under it, a chart of the selected group (donut for content types, bar chart for check counts). (R01, R02, R04) | UI-04; summary counts as listed. Charts: simple donut/bar in Phase 3 if time allows, otherwise Later. |
| X-07 | Side panel "issues" view: counters for issues / warnings / opportunities / total / disabled; a toggle "found in this crawl" vs "all checks"; a search box; a sortable table of check name (prefixed with category), type icon, priority, URL count and %. Selecting a check shows its explanation below with a copy button. (R03) | CHK-01/03 and UI-04; explanation pane with *what / why / how to fix*; disabled-count shows CHK-03 overrides. |
| X-08 | Side panel "site structure": a folder tree with URL counts per path and indexability, expandable by level; and a crawl-depth histogram coloured by status class (blocked, no response, 2xx, 3xx, 4xx, 5xx). (R07, R08) | New requirement UI-12 (depth histogram in Phase 3; folder tree Later). |
| X-09 | Lower pane for inlinks/outlinks: filters for link type, link origin, a "show links" selector and a column-set selector, export, search; columns type / from / to; total count in the footer. With nothing selected it shows a centred "no URL selected" placeholder. (R03, R05, R07) | UI-05; link-type filter and per-pane export; empty-state message. |
| X-10 | Status bar: crawler state (active/paused), average and current URLs per second, and "completed X of Y (p%) Z remaining". (R01–R05, R07) | UI-11 status bar; the core must expose average and current rate (CR events). |
| X-11 | Configuration is one dialog with a searchable tree of sections on the left, a breadcrumb title, a one-line description per section, and a "config is valid" indicator next to OK/Cancel. The crawl section shows a grid of link/resource types with separate crawl and store tick boxes, plus behaviour options (outside start folder, all subdomains, follow nofollow, invalid links) and XML sitemap options. (R06) | CR-13 grid confirmed; config editor validates live against the JSON Schema (CR-60) and shows validity. |
| X-12 | Observed crawl/store defaults in that config (may include the owner's own changes): images, CSS, JS on; media off; internal, external, canonicals, meta refresh, iframes on; pagination and hreflang store-only; mobile alternates and uncrawlable links off. (R06) | Consistent with CR-13 defaults. |
| X-13 | A "bulk export" menu groups exports by category; the links group includes all inlinks/outlinks, anchor text, external links, nofollow and empty-anchor variants, localhost links. (R10) | UI-06; our CLI/GUI export list will cover links exports by check, in our own naming. |
| X-14 | Table cells show sizes in human units (kB/MB) while exports use bytes (also stated in G03). (R09) | Display formatting vs raw export values (D-014). |
| X-15 | The crawl keeps showing live counts and the UI stays usable while paused and resumed (R07 shows "Paused" with the resume button). | UI-08; pause/resume (CR-03). |

## Second set (R11–R18, supplied 2026-12-17 for Phase 3)

| ID | Observation (own words) | What SpiderCraft takes from it |
|---|---|---|
| X-16 | The side panel's tabs and the lower pane's tabs can each be shown or hidden from a menu. | "Choose views" and "Choose tabs" (UI-02, UI-05). |
| X-17 | The crawl settings list link types with separate switches for requesting and storing; sections can be searched, and the window says whether the settings are valid. | Settings with search, and mistakes shown where they are (UI-13). |
| X-18 | There is one tab per category, including categories that need extra functions (structured data, hreflang, sitemaps, rendering, PageSpeed and more). | Only categories that work are shown (UI-16); the rest stay on the Later list. |
| X-19 | Custom search and extraction are set up in windows of their own, as lists of rules. | Search: a section in the settings (UI-19). Extraction is Later. |
| X-20 | Saved crawls are managed in a window of their own. | Stored crawls (UI-15). |
| X-21 | A dashboard collects key numbers and charts for the crawl. | A summary page with our own contents (UI-14). A custom dashboard is Later. |

## Third set (R19–R22, supplied 2026-12-17 with the request for exports and word search)

| ID | Observation (own words) | What SpiderCraft takes from it |
|---|---|---|
| X-22 | (R19, SpiderCraft itself) The lower pane had no way to export, an empty row above the table, and link texts that ran together. | All three corrected (UI-17, D-046). |
| X-23 | (R20) The original's lower pane can be exported, with a choice of file type and of opening the file afterwards. | Export in the pane; Excel or CSV; open the file or its folder (UI-17, UI-18). |
| X-24 | (R21) A menu exports lists for many addresses at once, by category. | The same for every address in a view or for the selected ones, in our own structure. |
| X-25 | (R22) Searches are rows with a name, contains or not, text or pattern, the text, and where to look. | The same choices, laid out and worded by ourselves (UI-19). |

## Fourth set (R23–R28, supplied 2026-12-17 with the request for appearance and AI assistants)

| ID | Observation (own words) | What SpiderCraft takes from it |
|---|---|---|
| X-26 | (R23, another program) The theme is chosen with small pictures, and the accent with round samples and a strip of hues. | The same way of choosing, drawn with our own window and colours (UI-20). A function that was greyed out there is left out (UI-16). |
| X-27 | (R24, another program) A section for MCP tells how to connect an assistant, limits it to chosen folders and limits its replies. | A section of our own (UI-21). No folder for reading, as no tool reads files (D-049). |
| X-28 | (R25, R26, SpiderCraft itself) The headings of the summary were small and grey, the blocks close together, and the top bar low. | All corrected (UI-14, STATUS). |
| X-29 | (R27 SpiderCraft, R28 the original) The names of the four scopes were long; the original uses the common short words. | The short words, on the owner's request (D-050), with our own explanations. |
| X-30 | (R29–R31, SpiderCraft itself) The summary text came too close to the panel on the right; the start button and the list of earlier addresses sat outside the address field; the cards did not say whether they count internal or external addresses. | More room; an arrow and a start sign inside the field; a small tag on each card (UI-14). |
| X-31 | (R32, another program) A ring with a legend beside it; pointing at a part shows its number and share in the middle. | Rings of our own drawing and colours, whose parts also open their addresses (UI-14, D-054). |
| X-32 | (R33, R34, SpiderCraft itself) The facts block on the summary was not wanted; the priority headings in the findings panel were small. | Facts replaced by rings (D-054); headings larger. |
| X-34 | (R37, SpiderCraft itself) The kind of crawl took room in the top bar. | Moved into the settings (D-055). |
| X-35 | (R38, another program) A ring of the response codes with a legend. | A ring of our own in the colours of our bars (UI-14). |
| X-36 | (R39, SpiderCraft itself) Nothing in the address field showed that a crawl had started. | A thin line that fills (D-057). |
| X-37 | (R40, SpiderCraft itself) A kind of answer could not be narrowed to one code. | Codes under the chosen kind (D-056). |
| X-38 | (R41, SpiderCraft itself) Long filter names were cut short with no way to read them. The owner also pasted another program's text about heading order; it was not copied. | Whole names on hover; clearer names of our own (D-058). |
| X-39 | (R42, SpiderCraft itself) The Choose views button took room, there was no quick way to see only internal addresses, and whole names came slowly. | An icon, a switch for internal addresses and whole names at once (D-059). |
| X-40 | (R43, another program) A column of coloured labels that sort addresses into groups by kind of page. The owner also pasted that program's text about it; it was not copied. (R44, R45, SpiderCraft itself) The button for tabs below the table had text while the one for views had an icon. | Segments of our own (D-060); the same icon for both (D-061). |
| X-41 | (R46, SpiderCraft itself) The arrow of a hidden column of views jumped to the top; the summary did not follow "Only internal". | The arrow stays at the bottom; the summary counts internal addresses alone (D-062). |
| X-42 | (R47–R50, SpiderCraft itself) The progress line at the bottom of the address field was too slight; the segment bars made the findings panel harder to read; the card said 2 high-priority findings but opened a list of 9 addresses. | A filled field with the percentage; no bars; the card opens the panel (D-063). |
| X-43 | (R51, R52, SpiderCraft itself) Clicking the high-priority card seemed to do nothing. | A soft glow over the high-priority findings (D-064). |
| X-44 | (R53–R55, R57–R59, SpiderCraft itself) A legend name ran into its number; the explanation's headings looked like the text; the panel had a checkbox and a button that weren't wanted; no H3/H4 views; the settings' buttons were small and on the left. | D-065 – D-068. |
| X-45 | (R56, another program) A menu of many pictures of a crawl: trees, force-directed diagrams, word clouds. Not copied. | Two pictures of our own in a tab, and a window of their own (D-069). |
| X-46 | (R60–R62, SpiderCraft itself) The heading views counted 1,322 addresses but the H3/H4 findings were 0 (an older crawl); a Structure tab that wasn't wanted; the pictures' window felt like part of the panel, without names on the link map, and zoomed slowly and not far enough. | D-071 – D-073. |
| X-47 | (R63–R66, SpiderCraft itself) The picture buttons were small; the heading views counted pages without the heading; the bars and the ring of answers showed the same numbers, and the ring left out 5xx. | D-074, D-076, D-078. |
| X-48 | (R67–R69, SpiderCraft itself, and the owner's sketch) The first page had the whole bar and a list of crawls; the owner wants the address, three large buttons and a line about the program. | D-080. |
| X-49 | (R70–R73, another program) A list of accessibility rules grouped by WCAG level. Not copied: the rules come from the public WCAG/ARIA texts and are named and explained in our own words. | D-079. |
| X-52 | (R80–R82, SpiderCraft itself) The settings still had lines at the top and at the bottom; Words and phrases started with a page and a button; Limits and Stored crawls were plain. | D-091 – D-094. |
| X-53 | (R83, SpiderCraft itself; R84–R89, another program) A segment's colours; another program's rules for a group of addresses: a fact, a way to compare, a value, capital letters, groups. Not copied: our own facts, our own words for the comparisons and our own layout. | D-095, D-096. |
| X-54 | (R90, SpiderCraft itself; R91–R98, another program) Stored crawls had room and borders between the rows. Another program's settings: a tree of grouped sections, each page with named cards, on/off switches at the right of a row with its help below the name, and tables with a column to crawl and a column to keep each kind of link. Not copied: our own groups, names, texts and order. | D-097 – D-101. |
| X-55 | (R99–R102, SpiderCraft itself) The list of sections was long with every group open; the switch for external links was close to the edge; "Crawl" and "Save" were not above their switches; there was much room under a card's name. | D-102, D-103. |
| X-56 | (R103, SpiderCraft itself) A card's edge touched the scroll bar. | D-105. |
| X-58 | (R109–R114) R109: SpiderCraft's earlier addresses reaching past the field. R110: another program's right-click menu on an address (copy, open in the browser, crawl again); only the idea of a menu on addresses was taken, with our own choices and words. R111: another program's export button with a sign; only the idea of a sign. R112: a table of recommended limits for the checks (headings, alt text, image size), used for the standard values. R113, R114: SpiderCraft's WCAG levels without an explanation. | D-111 – D-117. |
| X-59 | (R115–R121) R115, R116, R117: SpiderCraft's own Structured data and Sharing views of a crawl made before these facts were read (all filters 0, few columns). R118: SpiderCraft's Inlinks tab with Leave out. R119: SpiderCraft's settings list with arrows and bold names. R120: SpiderCraft's Images tab. R121: SpiderCraft's Findings tab. All SpiderCraft's own screens; nothing from another program. | D-121 – D-128. |
| X-57 | (R104–R108, SpiderCraft itself) A group's name only opened it; Open moved with the number of buttons; the AI section showed the user's own folder; the crawl state was white; checks had no explanation in the settings. | D-106 – D-110. |
| X-51 | (R78, R79, SpiderCraft itself) The text in the first page's address field was large; the settings had a line above and below every setting. | D-088 – D-090. |
| X-50 | (R74–R77, SpiderCraft itself) The first page's address field was small; two notices about checking again showed when a crawl was opened; the link map of a large site was a heap of large, overlapping balls and names; the sitemap's button was full width and large. | D-082 – D-087. |
| X-33 | (R35, R36, SpiderCraft itself) The Crawls and Panels buttons at the top were not wanted. | Stored crawls in the settings (D-052); arrow buttons on the panels (D-053). |
