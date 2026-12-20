# Changelog

All notable changes to SpiderCraft. Versions follow [Semantic Versioning](https://semver.org/).

## 0.2.0 — 2026-12-20

A new summary, a health score and SVG previews.

- The summary is made of panels that arrange themselves in three, two or one column after the
  width of the window. Long addresses are cut short instead of running into each other.
- A site health score from 0 to 100, counted address by address: every address starts at 100 and
  loses a share for each kind of error or warning found there, and the score is the average.
  Opportunities do not count, and small things barely move it. A click on the score explains how it
  is counted and what costs the most points on the website (`docs/DECISIONS.md` D-135).
- New panels: the broken addresses with the most links, response times with the slowest pages,
  titles and descriptions, and facts about the crawl.
- The cards at the top show how each figure has changed since the last crawl, and have clearer names.
- Right-click an address in the summary to open it in the web browser, copy it or show its details;
  right-click a finding to list its addresses or read what it means.
- SVG pictures can be previewed in the Images tab. An SVG may not read anything outside itself
  (D-136).
- In the view of changes since the last crawl, a click on a card opens its list.
- The rings and bars are drawn smooth, without jagged edges, and the bars round only their outer
  ends.

## 0.1.0 — 2026-12-20

The first version, for Windows.

- A crawler for websites in spider mode and for lists of addresses, with robots.txt, limits, speed
  settings, login, rewriting of addresses and include and exclude rules; pause, resume and stored
  crawls.
- SEO, security, HTML structure and accessibility checks with explanations in English and Swedish,
  including sitemaps, language versions (hreflang), Open Graph tags and structured data.
- The desktop app: views and filters, a lower pane with links, images and the source, a summary,
  a link map, segments, word and phrase searches, comparison with an earlier crawl, export as Excel
  or CSV and an XML sitemap.
- The command-line version (`spidercraft-cli`) and an MCP server for AI assistants.
- Release files: an installer (MSI), a portable ZIP and SHA-256 checksums, made on GitHub
  (`docs/RELEASING.md`).
