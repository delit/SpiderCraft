# Changelog

All notable changes to SpiderCraft. Versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

- On Linux, two libraries with known faults (zbus and zvariant) are updated.

## 0.6.1 — 2026-12-29

The Windows installer shows where it installs, and the icon is back on the taskbar.

- **Windows installer:** it now has pages that show where SpiderCraft is installed and let you choose
  another folder. An update remembers the folder. The last page can open SpiderCraft. The file is
  also less than half as large.
- **Windows:** the spider shows in the Start menu and on the taskbar. After installing, 0.6.0 and
  earlier showed a blank sheet of paper there.
- *Choose checks* has a button that goes back to the default checks.
- The field for trying an address of your own is taller, and every other row under *Saved crawls* has
  the same ground as the settings.

## 0.6.0 — 2026-12-29

Easier settings, pages built by JavaScript, and better protected passwords.

- **Settings menu:** new names and groups that follow the work: *Which pages*, *Fetching pages*, *Page
  content*, *Checks*, *Results* and *App*. Saving the source, exports and segments have places of their
  own. *Find a setting* also finds the old names and common terms such as "rendering".
- **Start and scope** asks three plain questions, with a picture for each choice. Each kind of file or
  link has one choice, *Test*, *Only list* or *Skip*, instead of two switches, and links that few need
  are folded away. *Run JavaScript* shows what the setting does and when it is needed.
- **A list of addresses** is pasted, typed or opened from a file right in the settings.
- *Include or skip addresses* and *Clean up addresses* have common choices to click, and show at once
  what the rules do with examples and with an address of your own. *Save source code* tells what it
  is good for.
- *Speed and retries*, *User agent, headers, cookies*, *Password-protected sites* and *Export* have
  choices with pictures and explanations. Export shows an example of the file.
- **Passwords are better protected:** a login is no longer sent to other ports of a website, nor
  without encryption when the crawl started with https://. The hidden browser that runs JavaScript
  never gets it. A name and password written in an address become a login instead of being saved
  with the address, as they were before.
- *Thresholds* has three choices, from relaxed to strict, and tells what each limit is for.
- *Crawl limits*, *What counts as content*, *AI assistants* and the links and files to test start
  with a few plain choices; the details show up for those who want them.
- **Common phrases in nine languages:** *Phrases and parameters* looks for the texts of SpiderCraft's
  own language, and a click adds those of another. The lists of links that say nothing, "not found"
  pages and filler texts are much longer, and were checked against what common tools write.
- *Saved crawls* comes first under *Results*, and has a button that deletes them all.
- The window that asks before a crawl is deleted tells which crawl it is.
- The name of a setting lights up under the pointer.
- SpiderCraft's own user agent follows the version of the app. It kept the version it was first
  saved with.
- Larger switches and buttons in the settings, and signs for the kinds of files.
- **Words and phrases** each have a colour, chosen in the settings, that marks them in the menu, in
  the table and in the details of a page.
- **JavaScript:** a setting, off from the start, runs the JavaScript of pages in a hidden Edge or
  Chrome, so that texts, titles and links it creates are read too. A new view and six new checks
  tell what only appears or changes after JavaScript.
- **Missing pages on other websites that answer OK** are now found: a new check reads the address,
  title and text, and with JavaScript on also pages that only then show "not found".
- The switch *Only internal* is now two, *Internal* and *External*. *External* shows only addresses
  on other websites and what is wrong with them, in the lists, the summary and the findings.
- The findings on the right follow the switches as well.
- On Linux, a library with a known fault (zbus) is updated. Another program could use it to cut the
  app off from screen readers.

## 0.5.0 — 2026-12-21

SpiderCraft for Linux.

- An AppImage, a .deb, an .rpm and a .tar.gz, each for x86_64 and aarch64 (Arm), for Linux with glibc
  2.35 or later. They hold the app and the command-line version, a desktop entry and the icon. They
  are made on GitHub's Ubuntu 22.04 (`docs/RELEASING.md`, `docs/DECISIONS.md` D-140).
- On Linux, Japanese and Korean letters come from Noto Sans CJK where it is installed, and the
  window carries the app id `spidercraft`, so the desktop shows its icon.
- The release workflow makes one draft release with the files for all three systems.

## 0.4.0 — 2026-12-20

SpiderCraft for Mac.

- A universal DMG for macOS 11 or later, for both Apple silicon and Intel Macs, with the app and the
  command-line version. It is made on GitHub's Mac with the tools that come with macOS, and signed
  ad hoc until it is notarized (`docs/RELEASING.md`, `docs/DECISIONS.md` D-139).
- On a Mac, shortcuts use and name the Command key, and Japanese and Korean letters come from the
  Mac's own fonts.

## 0.3.0 — 2026-12-20

AI readiness, nine languages and better image previews.

- A new view, **AI readiness**, shows whether AI services such as ChatGPT, Claude and Perplexity
  can read the website and cite it: which of twelve AI crawlers robots.txt lets in, whether they
  look for answers, fetch for a user or collect text for training, and whether the website has an
  llms.txt. A click on one of its checks lists the addresses.
- Ten new checks: AI search crawlers and AI fetchers for users blocked by robots.txt, AI training
  crawlers blocked, a server that turns AI crawlers away, pages that show nothing without
  JavaScript, `noai` directives, a missing or malformed llms.txt, structured data that lacks the
  fields its type needs (such as an article without an author or dates), and a website that
  describes no organization or person behind it (`docs/DECISIONS.md` D-137).
- Optionally, the start page can be asked for once as a web browser and once as each AI crawler,
  to see whether a firewall turns them away. It is off unless turned on under **Settings →
  robots.txt and nofollow**, since the requests carry the crawlers' names, and it runs beside the
  crawl so that a slow website doesn't hold it up.
- With robots.txt set to **Ignore**, robots.txt is not read for the AI checks either.
- The app and the explanations of all checks are in nine languages: English (US), German, Spanish,
  French, Brazilian Portuguese, Swedish, Turkish, Japanese and Korean, picked under **Settings** with
  a flag each, or the computer's language. Numbers are written as in each language, and CSV files
  use semicolons where numbers have a decimal comma. The texts are kept in JSON files that are easy
  to edit (`docs/TRANSLATIONS.md`, D-138).
- Hover an image's address in any list to see the image. GIF and WebP are shown too. Right-click
  it to see its type, size and file size, or to download it.
- The summary card of high-priority findings is now called **Serious problems**.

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
