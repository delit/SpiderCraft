<p align="center">
  <img src="docs/images/logo.png" alt="SpiderCraft logo" width="128" height="128">
</p>

<h1 align="center">SpiderCraft</h1>

<p align="center">
  <strong>An open-source website crawler and SEO auditor, written in Rust.</strong><br>
  Find what is wrong on a website, and see how to fix it, in plain language.
</p>

<p align="center">
  <img alt="Status: early alpha" src="https://img.shields.io/badge/status-early%20alpha-orange">
  <img alt="Platform: Windows, macOS and Linux" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-2f6f99">
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-b7410e">
  <img alt="Licence: MIT or Apache-2.0" src="https://img.shields.io/badge/licence-MIT%20%2F%20Apache--2.0-blue">
</p>

<p align="center">
  <a href="#what-it-does">What it does</a> ·
  <a href="#more-pictures">More pictures</a> ·
  <a href="#tips">Tips</a> ·
  <a href="#download">Download</a> ·
  <a href="#get-started">Get started</a> ·
  <a href="#for-developers">For developers</a>
</p>

<p align="center">
  <img src="docs/images/summary.png" alt="SpiderCraft's summary after a crawl: key figures, the site health score, what to fix first, response codes, response times and more" width="100%">
</p>

SpiderCraft is a desktop app for anyone who looks after a website. Give it an address, and it
follows every link the way a search engine does. It then runs **198 checks** on what it found.

- **Easy to understand.** Every finding is explained in plain language, and so are the settings.
- **Private.** Everything runs on your own computer, and crawls are saved there.
- **In nine languages.** See [which ones](#languages).

## What it does

<table>
  <tr>
    <td width="25%" valign="top">
      <img src="docs/images/icons/crawl.svg" width="40" height="40" alt=""><br>
      <strong>Crawls websites</strong><br>
      A whole website or a list of addresses. Pause and continue when you like.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/findings.svg" width="40" height="40" alt=""><br>
      <strong>Finds problems</strong><br>
      Broken links, missing titles, slow pages, security, accessibility and more.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/explain.svg" width="40" height="40" alt=""><br>
      <strong>Explains them</strong><br>
      What it is, why it matters and how to fix it, sorted by priority.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/inspect.svg" width="40" height="40" alt=""><br>
      <strong>Shows every page</strong><br>
      Its links, images, headings, search preview and source code.
    </td>
  </tr>
  <tr>
    <td width="25%" valign="top">
      <img src="docs/images/icons/map.svg" width="40" height="40" alt=""><br>
      <strong>Draws the website</strong><br>
      As a folder tree, and as a map of how the pages link to each other.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/compare.svg" width="40" height="40" alt=""><br>
      <strong>Compares crawls</strong><br>
      See what is new, gone or fixed since last time.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/export.svg" width="40" height="40" alt=""><br>
      <strong>Exports</strong><br>
      Excel, CSV and XML sitemaps.
    </td>
    <td width="25%" valign="top">
      <img src="docs/images/icons/automate.svg" width="40" height="40" alt=""><br>
      <strong>Works with AI</strong><br>
      See if AI services can read the website, or let an AI assistant do the crawling.
    </td>
  </tr>
</table>

## More pictures

### Settings that explain themselves

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/images/start-and-scope.png" alt="The settings page Start and scope, with a picture and a short text for each choice" width="100%"></td>
    <td width="50%" valign="top"><img src="docs/images/run-javascript.png" alt="The settings page Run JavaScript, with three pictures of what happens" width="100%"></td>
  </tr>
  <tr>
    <td align="center" valign="top"><strong>Start and scope</strong><br>Choose how much of the website to crawl</td>
    <td align="center" valign="top"><strong>Run JavaScript</strong><br>Read pages that are built in the browser</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/images/what-counts-as-content.png" alt="The settings page What counts as content, with four choices" width="100%"></td>
    <td width="50%" valign="top"><img src="docs/images/appearance.png" alt="The settings page Language and appearance, in the light look" width="100%"></td>
  </tr>
  <tr>
    <td align="center" valign="top"><strong>What counts as content</strong><br>Leave out menus and footers, or choose the parts yourself</td>
    <td align="center" valign="top"><strong>Light or dark</strong><br>Choose language, look and color</td>
  </tr>
</table>

### Results you can explore

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/images/ai-readiness.png" alt="AI readiness: which AI crawlers robots.txt lets in and how the server answered each" width="100%"></td>
    <td width="50%" valign="top"><img src="docs/images/link-map.png" alt="The link map: every page as a dot and every link as a line" width="100%"></td>
  </tr>
  <tr>
    <td align="center" valign="top"><strong>AI readiness</strong><br>Can ChatGPT, Claude and Perplexity read the website?</td>
    <td align="center" valign="top"><strong>Link map</strong><br>How the pages link to each other</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/images/changes.png" alt="Changes since the last crawl: gone addresses, changed answers and findings" width="100%"></td>
    <td width="50%" valign="top"><img src="docs/images/segments.png" alt="The list of addresses with colored segment labels" width="100%"></td>
  </tr>
  <tr>
    <td align="center" valign="top"><strong>Changes</strong><br>What has happened since the last crawl</td>
    <td align="center" valign="top"><strong>Segments</strong><br>Group the pages your own way, with colors</td>
  </tr>
</table>

## Tips

| I want to … | Go to |
|---|---|
| find a word on every page | **Settings → Page content → Find words and phrases** |
| crawl a website that is built with JavaScript | **Settings → Fetching pages → Run JavaScript** |
| crawl a website behind a password | **Settings → Fetching pages → Password-protected sites** |
| make the checks stricter or more relaxed | **Settings → Checks → Thresholds** |
| let an AI assistant crawl for me | **Settings → App → AI assistants (MCP)** |
| change the language | **Settings → App → Language and appearance** |

> [!NOTE]
> SpiderCraft follows robots.txt. It can be turned off in the settings, but only do that on your own
> websites or with the owner's permission.

## Download

Get the latest version from [**Releases**](https://github.com/delit/SpiderCraft/releases/latest).

| System | File | How to install it |
|---|---|---|
| **Windows** | `.msi` or `.zip` | Run the installer, or unpack the `.zip` anywhere |
| **macOS 11 or later** | `.dmg` | Open it and drag SpiderCraft to Applications |
| **Linux** | `.AppImage`, `.deb`, `.rpm` or `.tar.gz` | See below |

<details>
<summary><strong>Your computer warns about the app?</strong></summary>

SpiderCraft is not signed yet, so the computer doesn't recognise it the first time.

- **Windows:** choose **More info → Run anyway**.
- **Mac:** right-click the app and choose **Open**. On macOS 15 and later, open **System Settings →
  Privacy & Security** and choose **Open Anyway**.

You can check a download against the `SHA256SUMS` file for your system.

</details>

<details>
<summary><strong>Installing on Linux</strong></summary>

For x86_64 and aarch64 with glibc 2.35 or later, such as Ubuntu 22.04, Debian 12 or Fedora 36.

- `.AppImage`: make it executable with `chmod +x` and open it
- `.deb` for Debian, Ubuntu and Linux Mint: `sudo apt install ./SpiderCraft-*.deb`
- `.rpm` for Fedora and openSUSE: `sudo dnf install ./SpiderCraft-*.rpm`
- `.tar.gz`: unpack it anywhere

</details>

### Languages

The app and the explanations of all checks come in nine languages. Choose yours under **Settings → App →
Language and appearance**.

<table>
  <tr>
    <td width="270"><img src="docs/images/flags/en.svg" width="30" height="20" alt="">&nbsp;<strong>English</strong></td>
    <td width="270"><img src="docs/images/flags/de.svg" width="30" height="20" alt="">&nbsp;<strong>Deutsch</strong><br>German</td>
    <td width="270"><img src="docs/images/flags/es.svg" width="30" height="20" alt="">&nbsp;<strong>Español</strong><br>Spanish</td>
  </tr>
  <tr>
    <td width="270"><img src="docs/images/flags/fr.svg" width="30" height="20" alt="">&nbsp;<strong>Français</strong><br>French</td>
    <td width="270"><img src="docs/images/flags/pt.svg" width="30" height="20" alt="">&nbsp;<strong>Português&nbsp;(Brasil)</strong><br>Brazilian&nbsp;Portuguese</td>
    <td width="270"><img src="docs/images/flags/sv.svg" width="30" height="20" alt="">&nbsp;<strong>Svenska</strong><br>Swedish</td>
  </tr>
  <tr>
    <td width="270"><img src="docs/images/flags/tr.svg" width="30" height="20" alt="">&nbsp;<strong>Türkçe</strong><br>Turkish</td>
    <td width="270"><img src="docs/images/flags/ja.svg" width="30" height="20" alt="">&nbsp;<strong>日本語</strong><br>Japanese</td>
    <td width="270"><img src="docs/images/flags/ko.svg" width="30" height="20" alt="">&nbsp;<strong>한국어</strong><br>Korean</td>
  </tr>
</table>

## Get started

1. **Write the website's address** at the top and press **Start**.
2. **Read the summary.** It fills in while the crawl runs, and shows what to fix first.
3. **Click a finding** on the right to see which pages it concerns and how to fix it.
4. **Export** what you see, or a whole report, as Excel or CSV.

The standard settings suit most websites, so you can start right away.

## Status

SpiderCraft is in **early alpha**. It works on Windows, macOS and Linux; the Mac and Linux versions
are newer and less tried. See [`CHANGELOG.md`](CHANGELOG.md) for what is new.

Bug reports and ideas are welcome as [issues](https://github.com/delit/SpiderCraft/issues). See
[`CONTRIBUTING.md`](CONTRIBUTING.md) before you open a pull request, and
[`SECURITY.md`](SECURITY.md) to report a security problem privately.

## For developers

<details>
<summary><strong>Command line</strong></summary>

The same crawler runs without a window, for scripts and scheduled jobs:

```sh
spidercraft-cli crawl https://example.com/ --out my-crawls
spidercraft-cli crawls --dir my-crawls
spidercraft-cli issues crawl- --dir my-crawls
```

`crawl-` is enough as a name while there is only one crawl in the folder. Everything is described in
[`docs/CLI.md`](docs/CLI.md).

</details>

<details>
<summary><strong>Building from source</strong></summary>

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

</details>

<details>
<summary><strong>How the code is organised</strong></summary>

| Folder | What it holds |
|---|---|
| `apps/desktop` | The desktop app (egui) |
| `apps/cli` | The command-line version |
| `crates/core` | The crawler: fetching, robots.txt, speed limits and sitemaps |
| `crates/parse` | Reading HTML: links, headings, structured data, Open Graph and accessibility |
| `crates/rules` | The 198 checks and their explanations, in nine languages |
| `crates/store` | Stored crawls (SQLite), search and audit |
| `crates/export` | Excel, CSV and XML sitemap export |
| `crates/mcp` | The MCP server for AI assistants |
| `testsite` | A practice website with planted faults for the tests |

</details>

<details>
<summary><strong>Documentation</strong></summary>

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

</details>

## Licence

SpiderCraft is dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your
option.

SpiderCraft is an independent project. It is not affiliated with, endorsed by or connected to
Screaming Frog or ArtCraft.
