<p align="center">
  <img src="docs/images/logo.png" alt="SpiderCraft logo" width="128" height="128">
</p>

<h1 align="center">SpiderCraft</h1>

<p align="center">
  <strong>An open-source website crawler and SEO auditor, written in Rust.</strong><br>
  It crawls a website, checks every address it finds and explains each problem in plain language,
  so the fix can be handed straight to a developer or an editor.
</p>

<p align="center">
  <img alt="Status: early alpha" src="https://img.shields.io/badge/status-early%20alpha-orange">
  <img alt="Platform: Windows, macOS and Linux" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-2f6f99">
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-b7410e">
  <img alt="Licence: MIT or Apache-2.0" src="https://img.shields.io/badge/licence-MIT%20%2F%20Apache--2.0-blue">
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#getting-started">Getting started</a> ·
  <a href="#building-from-source">Building from source</a> ·
  <a href="#documentation">Documentation</a>
</p>

<p align="center">
  <img src="docs/images/summary-dark.png" alt="SpiderCraft's summary after a crawl: key figures, the site health score, what to fix first, response codes, response times and more" width="100%">
</p>

## What is SpiderCraft?

SpiderCraft is a desktop app for anyone who looks after a website. Give it an address and it
follows every link, the way a search engine does. It records what it finds on each page, such as
titles, headings, links, images, response codes, redirects, canonicals, robots directives, security
headers, structured data and more. Then it runs **191 checks** on the result, and shows how ready
the website is for AI services such as ChatGPT, Claude and Perplexity.

Each finding is ranked by priority and comes with three short answers: **what it is**, **why it
matters** and **how to fix it**. The summary sums it all up in panels that fit any window size: a
**site health score** from 0 to 100, what to fix first, the broken addresses with the most links,
response codes, response times, titles and descriptions, and how each figure has changed since the
last crawl. Everything runs on your own computer, and crawls are kept as files on your disk.

The app and every explanation are available in nine languages: English, German, Spanish, French,
Brazilian Portuguese, Swedish, Turkish, Japanese and Korean.

## Features

<table>
  <tr>
    <td width="25%" valign="top">
      <img src="docs/images/icons/crawl.svg" width="48" height="48" alt=""><br>
      <strong>Crawl any website</strong><br>
      A whole site or a list of addresses, within robots.txt, at the speed you set. Pause, resume
      and log in.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/findings.svg" width="48" height="48" alt=""><br>
      <strong>Find what is broken</strong><br>
      Broken links, redirect chains, duplicates, missing tags, security headers, accessibility and
      AI readiness, ranked by priority.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/explain.svg" width="48" height="48" alt=""><br>
      <strong>Plain-language answers</strong><br>
      Every check says what it is, why it matters and how to fix it. A health score sums up the
      whole site.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/inspect.svg" width="48" height="48" alt=""><br>
      <strong>Inspect every address</strong><br>
      Its inlinks, outlinks, images with previews (SVG, GIF and WebP too), response headers, search
      preview and source.
    </td>
  </tr>
  <tr>
    <td width="25%" valign="top">
      <img src="docs/images/icons/map.svg" width="48" height="48" alt=""><br>
      <strong>See the whole site</strong><br>
      A folder tree and an interactive link map. Sitemaps, hreflang, Open Graph, structured data and
      llms.txt are checked too.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/compare.svg" width="48" height="48" alt=""><br>
      <strong>Compare crawls</strong><br>
      See what has changed since the last crawl, on the summary and in its own view. Group pages
      into segments and search them for words and phrases.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/export.svg" width="48" height="48" alt=""><br>
      <strong>Export and report</strong><br>
      Any view, a full report or selected addresses, as Excel or CSV, plus XML sitemaps.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/automate.svg" width="48" height="48" alt=""><br>
      <strong>Automate it</strong><br>
      Run it from the command line, or let an AI assistant such as Claude crawl and read the
      results over MCP.
    </td>
  </tr>
</table>

<table>
  <tr>
    <td width="50%"><img src="docs/images/health.png" alt="The site health score, with its explanation in the panel on the right" width="100%"></td>
    <td width="50%"><img src="docs/images/finding.png" alt="A finding with its explanation: what it is, why it matters and how to fix it" width="100%"></td>
  </tr>
  <tr>
    <td align="center">A health score that explains how it is counted</td>
    <td align="center">Every finding explains itself</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/ai-readiness.png" alt="AI readiness: which AI crawlers robots.txt lets in and how the server answered each" width="100%"></td>
    <td width="50%"><img src="docs/images/link-map.png" alt="The link map: every page as a dot and every link as a line" width="100%"></td>
  </tr>
  <tr>
    <td align="center">Can ChatGPT, Claude and Perplexity read and cite the website?</td>
    <td align="center">The whole site as a link map</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/changes.png" alt="Changes since the last crawl: new and gone addresses, changed answers and findings" width="100%"></td>
    <td width="50%"><img src="docs/images/segments.png" alt="The list of addresses with colored segment labels" width="100%"></td>
  </tr>
  <tr>
    <td align="center">What has changed since the last crawl</td>
    <td align="center">Addresses grouped into your own segments</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/languages.png" alt="The language setting: nine languages, each with its flag" width="100%"></td>
    <td width="50%"><img src="docs/images/settings.png" alt="The settings in the light look: speed, limits, include and exclude rules, login and more" width="100%"></td>
  </tr>
  <tr>
    <td align="center">Nine languages, or the computer's own</td>
    <td align="center">Every crawl setting in one searchable place, in a light or dark look</td>
  </tr>
</table>

## Getting started

1. Download SpiderCraft from **Releases**.
   - **Windows:** an installer (`.msi`) or a portable `.zip`.
   - **macOS 11 or later:** a `.dmg` for both Apple silicon and Intel Macs. Open it and drag
     SpiderCraft to Applications.
   - **Linux** (x86_64 or aarch64, glibc 2.35 or later, such as Ubuntu 22.04, Debian 12 or
     Fedora 36 and later):
     - an `.AppImage` that runs without installing: `chmod +x` it and open it,
     - a `.deb` for Debian, Ubuntu and Linux Mint: `sudo apt install ./SpiderCraft-*.deb`,
     - an `.rpm` for Fedora and openSUSE: `sudo dnf install ./SpiderCraft-*.rpm`,
     - or a `.tar.gz` to unpack anywhere.

   Check the download against the `SHA256SUMS` file for your system if you like.
2. Open SpiderCraft. The app is not signed yet:
   - On Windows, SmartScreen may warn about an unknown publisher. Choose **More info → Run anyway**.
   - On a Mac, macOS stops it the first time. Right-click the app and choose **Open**, or on
     macOS 15 and later open **System Settings → Privacy & Security** and choose **Open Anyway**.
3. Write the website's address at the top and press **Start**. You can pause or stop at any time.
4. The summary fills in while the crawl runs. Choose a view on the left, or a finding on the right,
   to see the addresses it concerns and how to fix it. Click an address to see its details below,
   or right-click it to open it in your web browser. Click the health score to see how it is
   counted.
5. **Export** saves what you see, or a whole report, as a file for Excel and other programs.

To look for words or phrases, write them under **Settings → Words and phrases** before you press
Start. The view with the same name then shows which pages contain them, how often and where.

To see whether AI services can read the website, open **AI readiness** on the left after a crawl.
It shows which AI crawlers robots.txt lets in and lists the checks for AI and GEO. To also see
whether a firewall turns AI crawlers away, turn on **Try the start page as each AI crawler** under
**Settings → robots.txt and nofollow**. Only do that on your own websites.

To change the language, open **Settings → Language and files**.

To let an AI assistant crawl and read results for you, open **Settings → AI assistants (MCP)**, copy
the text and paste it into the assistant's settings for MCP servers.

> [!NOTE]
> robots.txt can be turned off under **Settings → robots.txt and nofollow**. Only do that on your
> own websites, or with the owner's permission.

## Command line

The same crawler runs without a window, for scripts and scheduled jobs:

```sh
spidercraft-cli crawl https://example.com/ --out my-crawls
spidercraft-cli crawls --dir my-crawls
spidercraft-cli issues crawl- --dir my-crawls
```

`crawl-` is enough as a name while there is only one crawl in the folder. All commands, settings
and reports are described in [`docs/CLI.md`](docs/CLI.md).

## Building from source

You need the [Rust toolchain](https://rustup.rs) and, on Windows, the Visual Studio C++ build tools,
or on a Mac, Xcode's command-line tools (`xcode-select --install`).

```sh
cargo build --release
cargo test --workspace
```

The app is then `target/release/spidercraft`.

To try it on the included practice site, start the site in one window:

```sh
target/release/spidercraft-testsite
```

and crawl it from another:

```sh
target/release/spidercraft-cli crawl http://127.0.0.1:8080/checks/ --out my-crawls
```

### How the code is organised

| Folder | What it holds |
|---|---|
| `apps/desktop` | The desktop app (egui) |
| `apps/cli` | The command-line version |
| `crates/core` | The crawler: fetching, robots.txt, speed limits and sitemaps |
| `crates/parse` | Reading HTML: links, headings, structured data, Open Graph and accessibility |
| `crates/rules` | The 191 checks and their explanations, in nine languages |
| `crates/store` | Stored crawls (SQLite), search and audit |
| `crates/export` | Excel, CSV and XML sitemap export |
| `crates/mcp` | The MCP server for AI assistants |
| `testsite` | A practice website with planted faults for the tests |

## Status and roadmap

SpiderCraft is in **early alpha**. The desktop app and the command-line version work on Windows,
macOS and Linux. All release files are built by GitHub Actions
([`docs/RELEASING.md`](docs/RELEASING.md)). The Mac and Linux versions are new and have been tried
less than the Windows one. Android is planned but not yet built. See [`docs/STATUS.md`](docs/STATUS.md) for where the work stands.

## Documentation

| Document | What it covers |
|---|---|
| [`docs/SPEC.md`](docs/SPEC.md) | What SpiderCraft must do, with requirement IDs |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | How it is built, the phase plan and risks |
| [`docs/DECISIONS.md`](docs/DECISIONS.md) | Decisions taken and why |
| [`docs/STATUS.md`](docs/STATUS.md) | Where the work stands |
| [`docs/CLI.md`](docs/CLI.md) | The command line |
| [`docs/RELEASING.md`](docs/RELEASING.md) | How a release is made and checked |
| [`docs/INDEX.md`](docs/INDEX.md), [`docs/PROVENANCE.md`](docs/PROVENANCE.md) | Sources, and which requirement comes from where |

The same documents can be built as web pages with Node.js (no dependencies): `npm run build`, then
`npx serve dist`.

## Contributing

Bug reports and ideas are welcome as issues. See [`CONTRIBUTING.md`](CONTRIBUTING.md) before you
open a pull request, and [`SECURITY.md`](SECURITY.md) to report a security problem privately.

## Licence

SpiderCraft is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your
option.

SpiderCraft is an independent project. It is not affiliated with, endorsed by or connected to
Screaming Frog or ArtCraft.
