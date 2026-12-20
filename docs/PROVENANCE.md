# Provenance

For each requirement in `SPEC.md`, the source(s) it is based on. Source IDs are defined in
`INDEX.md`: **B** = owner's brief (B§n = section), **G/T/V** = public vendor documentation in
`guide/` (behaviour only, never wording), **S** = public standards, **O** = our own design
decision (see `DECISIONS.md`), **R** = owner screenshots of the original, summarised as **X-n**
observations in `UI-OBSERVATIONS.md`. Comparison runs on the local test site will be added as
further X-n entries (with approval).

No requirement is based on the original program's files, configuration, network traffic or
licence data. Explanation texts for checks are written from scratch from the standards and
general web knowledge.

| Requirement | Sources |
|---|---|
| GEN-01 | B§intro, B§11 |
| GEN-02 | B§3 |
| GEN-03 | B§intro, B§9 |
| GEN-04 | B§2, B§11 |
| GEN-05 | B§7 |
| GEN-06 | B§3 (data model: projects), B§6 (per-project overrides) |
| CR-01, CR-02 | B§4; T38 (scheme required, de-duplication); S05 (sitemap format) |
| CR-03, CR-04 | B§4; G04 (database storage, auto-save) |
| CR-10, CR-11 | B§4; G02 (start folder, subdomains, CDNs); O (Public Suffix List) |
| CR-12 | B§4; G02 (external links checked one level) |
| CR-13 | B§4; G02 (per-resource store/crawl switches and defaults) |
| CR-14 | B§4; S01; T50, G04 (blocked filter, matching line); D-005 |
| CR-15 | B§4; G02 (follow nofollow options); S07 |
| CR-16 | G02 (invalid links); S03 |
| CR-20 – CR-27 | B§4 (defaults); G02 (limits) |
| CR-30 – CR-33 | B§4; G02 (speed, auto-throttle, retries); G07; S02 (`Retry-After`) |
| CR-40 | B§4; S03; G02 (normalisation options) |
| CR-41 | B§4; G02 (include/exclude semantics) |
| CR-42 | B§4; G02 (remove parameters, regex replace) |
| CR-50, CR-51 | B§4; G02 (user-agent, HTTP header) |
| CR-52 | B§4, B§9; T06, T24 |
| CR-53 | B§4; G02 (cookie storage modes) |
| CR-54 | S02; O |
| CR-60, CR-61 | B§4, B§3; G07 (JSON config) |
| DATA-01 – DATA-16 | B§5; G03 (column meanings) |
| DATA-17 | O (D-008); S04; T28 |
| CHK-01 – CHK-04 | B§6; G01 (types, priorities); G07 (configurable issues) |
| CHK-05 | G02 (ignore non-indexable for issues); D-010 |
| CHK-06 | B§6 |
| response.* | B§6; G03 (response codes); T07; S02 |
| title.*, description.* | B§6; G03; S04 (`title`, `meta name=description`) |
| h1.*, h2.* | B§6; G03; S04 (heading content) |
| url.* | B§6; G03 (URL filters); S03 |
| content.* | B§6; G03 (content filters); T20 |
| image.* | B§6; G03 (images); T47; S04 (`alt` rules); D-012 |
| canonical.* | B§6; G03 (canonicals); T10; S07 |
| directive.* | B§6; G03 (directives); S07 |
| link.* | B§6; G03 (links); T48; T08 (positions) |
| security.* | B§6; G03 (security); S06; T01 |
| validation.* | B§6; G03 (validation); T28; S04 |
| UI-01 – UI-04 | B§7; V01 (live table, overview and issue side panels); G04 (columns, search) |
| UI-05 | B§7; G03 (lower panes) |
| UI-06 | B§7; G07 (filename patterns); G04 (exports) |
| UI-07 | B§7; G04 (themes) |
| UI-08 | B§3 |
| UI-09 | B§7 |
| UI-10 | B§4 (scope options); R09 / X-02; D-013; O (D-050); R27, R28 / X-29 |
| UI-02 (panel arrows) | O (request of 2026-12-18, D-053); R36 / X-33 |
| UI-02 (code filters, whole names), UI-11 (progress line), UI-13 (kind of crawl), UI-14 (answer ring) | O (requests of 2026-12-18, D-055 – D-058); R37–R41 / X-34 – X-38 |
| UI-02 (only internal, icon) | O (request of 2026-12-18, D-059); R42 / X-39 |
| UI-02, UI-14, UI-17 (segments), tabs icon | O (request of 2026-12-18, D-060, D-061); R43–R45 / X-40 |
| UI-14 (summary and only internal), UI-02 (arrow of hidden views) | O (request of 2026-12-18, D-062); R46 / X-41 |
| UI-11 (filled address field), UI-14 (high-priority card), findings panel without segment bars | O (request of 2026-12-18, D-063); R47–R50 / X-42 |
| UI-14 (glow over high priority) | O (request of 2026-12-18, D-064); R51, R52 / X-43 |
| UI-04 (search box, tabs), UI-02 (H3/H4 views), UI-05 (links without menu and footer), UI-13 (settings buttons), checks h3.*/h4.* | O (request of 2026-12-18, D-065 – D-068); R53–R55, R57–R59 / X-44 |
| UI-04 (Visualisation), UI-06 (sitemap) | O (request of 2026-12-18, D-069, D-070); R56 / X-45 (not copied); sitemaps.org protocol 0.9 |
| UI-04 (tabs, pictures' window), checks run again for older crawls | O (request of 2026-12-18, D-071 – D-073); R60–R62 / X-46 |
| UI-04 (picture buttons, sitemap button), UI-02 (heading views), UI-14 (ring of answers), checks h3/h4.non_sequential | O (request of 2026-12-18, D-074 – D-078); R63–R66 / X-47 |
| Checks a11y.* (D-079) | O (request of 2026-12-18); public W3C texts: WCAG 2.0, 2.1 and 2.2, WAI-ARIA 1.2, HTML-AAM, the HTML standard (autocomplete values); R70–R73 / X-49 (not copied) |
| UI-01 first page (D-080), logo and icon (D-081) | O (request of 2026-12-18, the owner's sketch R69 and their own drawings in `../icon`, copied to `apps/desktop/assets`); R67, R68 / X-48 |
| UI-02 segment rules and colours, settings without lines, Limits and Stored crawls (D-091 – D-096) | O (request of 2026-12-19); R80–R83 / X-52; the idea of rules from R84–R89 / X-53, with our own facts and words |
| UI-03 striped stored crawls; Checks, Limits for the checks, Page content and What to crawl as cards; grouped sections (D-097 – D-101) | O (request of 2026-12-19); R90 / X-54; the idea of cards, switches and groups from R91–R98 / X-54, with our own groups and words |
| UI-04 closed groups in the settings' list, Stored crawls on its own, switches in line (D-102, D-103) | O (request of 2026-12-19); R99–R102 / X-55 |
| UI-05 every settings section as cards, room before the scroll bar (D-104, D-105) | O (request of 2026-12-19); R103 / X-56 |
| UI-06 groups open their first section, General, Open at the right, private paths hidden, flags, check explanations on hover (D-106 – D-110) | O (request of 2026-12-19); R104–R108 / X-57; the flags drawn from their public designs |
| UI-02, UI-05, UI-03 level explanations, limits, Inlinks/Outlinks, Leave out, export sign, address menu, file columns (D-111 – D-117) | O (request of 2026-12-19); R109–R114 / X-58 (R110, R111 not copied) |
| UI-02 columns and notes of the Sharing, Structured data and Language versions views, export of changes, counts with Leave out, settings signs, image preview, two-column Leave out, clickable headers, room in Findings (D-121 – D-128) | O (request of 2026-12-19); R115–R121 / X-59 (SpiderCraft's own screens) |
| CR-05, checks sitemap.*, hreflang.*, social.*, structured.*, changes view (D-118 – D-120) | O (request of 2026-12-19, after SpiderCraft's assistant recommended them); sitemaps.org protocol 0.9 and the robots.txt Sitemap line (RFC 9309), the Open Graph protocol, schema.org and JSON-LD, BCP 47 language tags, search engines' public hreflang guidance — all from knowledge |
| UI-01 address text, settings without lines, Words and phrases and Segments as cards (D-088 – D-090) | O (request of 2026-12-19); R78, R79 / X-51 |
| UI-01 larger address field, the .exe icon, quiet checking again, link map and folder tree, sitemap button (D-082 – D-087) | O (request of 2026-12-18, the owner's "sold blue.png" in `../icon/1x`); R74–R77 / X-50. The resource file format is Microsoft's public documentation of .res files and icon groups. |
| UI-11 | B§7 (progress, speed); R01–R05 / X-04, X-10 |
| UI-12 | R07, R08 / X-08 |
| UI-13 | B§4 (JSON config); R06 / X-11, X-17 |
| UI-14, UI-15 | R11–R18 / X-20, X-21; O; R29–R33, R35 / X-30 – X-33; D-052, D-054 |
| UI-16 | B§12 (no placeholders); O (D-033) |
| UI-17, UI-18 | B§7; O (request of 2026-12-17); R19–R21 / X-22–X-24; S08 |
| UI-19 | O (request of 2026-12-17); T35; R22 / X-25 |
| UI-20 | O (request of 2026-12-17, D-047); R23 / X-26 |
| UI-21, MCP-01 – MCP-07, CLI-08 | O (request of 2026-12-17, D-048, D-049); R24 / X-27; the public MCP specification, from knowledge |
| CLI-01 – CLI-07 | B§8; G04 (CLI options, crawl IDs) |
| STO-01 – STO-03 | B§3; G04 (database storage); D-009 |
| SEC-01 – SEC-05 | B§9; S08 |
| PERF-01 – PERF-04 | B§3, B§10; T26 |
| TEST-01 – TEST-05 | B§10, B§2 |
| REL-01 – REL-04 | B§11; installer, packaging, release workflow, RELEASING.md, CHANGELOG (D-130 – D-134): B§11, B§12 and O (start of phase 4, 2026-12-19) |
| PH-0 – PH-6+ | B§12 |
