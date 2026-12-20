# SpiderCraft

An open-source SEO crawler and site auditor written in Rust, for Windows, macOS and Android.
It crawls a website, records what it finds on every URL, and explains problems in plain language
so they can be handed to developers and editors.

SpiderCraft is an independent project. It is not affiliated with, endorsed by or connected to
Screaming Frog or ArtCraft.

## Status

The desktop app and the command-line version work on Windows: they crawl, run 90 SEO checks with
explanations in English and Swedish, and export reports. An installer and a portable version are
made on GitHub (`docs/RELEASING.md`); they are not published yet. macOS and
Android are planned and not yet built or tested. Details: `docs/STATUS.md`.

## Using the app

1. Open `SpiderCraft.exe`. It is not signed yet, so Windows may ask if you trust it.
2. Write the website's address at the top and press **Start**. Pause or stop whenever you like.
3. The summary fills in while the crawl runs. Choose a view on the left, or a finding on the right to see
   the addresses it concerns and how to fix it. Click an address for its details below.
4. **Export** saves what you see, or a whole report, as a file for Excel and other programs. The lists
   in the lower pane have an Export button of their own, also for several selected addresses.

To look for words or phrases, write them under **Settings → Words and phrases** before you press Start.
The view with the same name then shows which pages have them, how many times and where.

To let an AI assistant such as Claude crawl and read results for you, open **Settings → AI assistants
(MCP)**, copy the text and paste it into the assistant's settings for MCP servers.

Under **Settings** you choose speed, limits, checks, colours, language and more. robots.txt can be turned off
under "robots.txt and nofollow"; do that only on your own websites or with permission.

## Building and trying it

Requires the Rust toolchain (https://rustup.rs) and, on Windows, the Visual Studio C++ build tools.

```
cargo build --release
cargo test --workspace
```

The app is then `target/release/spidercraft`.

Try it on the included practice site. Start the site in one window:

```
target/release/spidercraft-testsite
```

and crawl it in another:

```
target/release/spidercraft-cli crawl http://127.0.0.1:8080/checks/ --out my-crawls
target/release/spidercraft-cli crawls --dir my-crawls
target/release/spidercraft-cli issues crawl- --dir my-crawls
```

`crawl-` is enough as a name while there is only one crawl in the folder. All commands, settings
and reports are described in `docs/CLI.md`.

## Documentation

1. `docs/SPEC.md`: what SpiderCraft must do (requirement IDs).
2. `docs/ARCHITECTURE.md`: how it is built, the phase plan and risks.
3. `docs/DECISIONS.md`: decisions taken and why.
4. `docs/STATUS.md`: where the work stands.
5. `docs/CLI.md`: the command line.
6. `docs/INDEX.md` and `docs/PROVENANCE.md`: sources, and which requirement comes from where.

The same documents can be built as web pages with Node.js (no dependencies): `npm run build`, then
`npx serve dist`.

## Licence

MIT OR Apache-2.0, see `LICENSE-MIT` and `LICENSE-APACHE`.
