# Releasing SpiderCraft

Phase 4: an installer and a portable version for Windows, made on GitHub, with checksums.
macOS gets a universal DMG for Apple silicon and Intel Macs (D-139), Linux an AppImage, a .deb, an
.rpm and a .tar.gz for x86_64 and aarch64 (D-140); Android comes in phase 5.

## What a release contains

| File | What it is |
|---|---|
| `SpiderCraft-<version>-windows-x64.msi` | The installer. Puts SpiderCraft in `Program Files\SpiderCraft`, adds it to the Start menu, makes `spidercraft-cli` usable from any folder, and can be removed under Settings → Apps. It shows the folder and lets you choose another. Installing asks for administrator rights. A newer version replaces an older one. |
| `SpiderCraft-<version>-windows-x64.zip` | The portable version: unpack anywhere and open `spidercraft.exe`. Nothing is installed. |
| `SHA256SUMS.txt` | The SHA-256 checksum of each file, so a download can be checked. |

Both contain the app, the command-line version, the README, the two licences and
`THIRD-PARTY-NOTICES.txt`: every library built into the programs, with its licence and the licence
texts it ships with (made by `tools/package.mjs` from `cargo metadata`; nothing is downloaded).

Uninstalling removes the programs, the Start menu entry and the `PATH` entry. Settings
(`%APPDATA%\SpiderCraft\config`) and stored crawls (`%APPDATA%\SpiderCraft\data\crawls`) are kept,
as most programs do, so that a reinstall finds them; they can be deleted by hand.

## How to make a release

1. Set the version in `Cargo.toml` (`[workspace.package]`), note the changes in `CHANGELOG.md` and
   check that CI passes.
2. Push a tag with the same version: `git tag v0.1.0 && git push origin v0.1.0`.
3. `.github/workflows/release.yml` builds on Windows, makes the MSI (WiX Toolset 5), the ZIP and the
   checksums, and creates a **draft** release with the three files. The workflow stops if the tag
   and the version differ.
4. Download the files from the draft, try them as described below, and publish the draft.

The workflow can also be started by hand (Actions → Release → Run workflow); the files are then kept
as a build artifact and no release is made.

### Locally

```
cargo build --release --locked -p spidercraft-desktop -p spidercraft-cli
node tools/package.mjs --local-test          # the ZIP and checksums in target/package/
node tools/package.mjs --local-test --msi    # also the MSI, with WiX Toolset 4 or later installed
```

WiX can also be used without installing it: unpack its NuGet package (`wix` 5.0.2, a ZIP file) and
set `WIX_DLL` to its `tools\net6.0\any\wix.dll`, `DOTNET` to `dotnet.exe` and
`DOTNET_ROLL_FORWARD=Major` so that it runs on .NET 8. The installer's pages come from the package
`WixToolset.UI.wixext` 5.0.2: set `WIX_UI` to its `wixext5\WixToolset.UI.wixext.dll`. That is how it was built on the owner's
computer, from `target/tools/`.

Programs built on your own computer contain the paths of its folders, your user name among them, in
their messages for errors. `tools/package.mjs` therefore refuses to package them unless
`--local-test` is given, and then puts `LOCAL-TEST-do-not-share` in the file names. Files to share
are always made on GitHub.

## Checking a release (clean install and uninstall)

On a Windows computer, or a fresh Windows Sandbox, without SpiderCraft:

1. Check the checksum: `Get-FileHash <file> -Algorithm SHA256` matches `SHA256SUMS.txt`.
2. Install the MSI. The folder can be changed. SpiderCraft is in the Start menu with
   its icon, also on the taskbar when open; it crawls a website.
3. In a new terminal, `spidercraft-cli --version` prints the version.
4. Install the same MSI again, then a newer one: only one SpiderCraft is listed under Apps.
5. Uninstall under Settings → Apps. `Program Files\SpiderCraft` and the Start menu entry are gone,
   and `spidercraft-cli` is no longer found in a new terminal.
6. Unpack the ZIP into a folder of its own and open `spidercraft.exe`; delete the folder afterwards.

## macOS

The `macos` job of the release workflow runs on GitHub's Mac: it runs the tests, builds both
programs for Apple silicon (`aarch64-apple-darwin`) and for Intel (`x86_64-apple-darwin`), and runs
`node tools/package.mjs --macos`, which

- joins each pair into one universal program with `lipo` and checks that both halves are there,
- makes `SpiderCraft.app` with `Info.plist` (macOS 11 or later), the icon made from
  `apps/desktop/assets/icon.png` with `sips` and `iconutil`, the README, the licences and the
  third-party notices; `spidercraft-cli` lies beside the app in `Contents/MacOS`,
- signs the app ad hoc (`codesign --sign -`), as every program on Apple silicon must carry a
  signature, and checks the signature,
- puts the app and a link to the Applications folder in `SpiderCraft-<version>-macos-universal.dmg`,
  checks the DMG with `hdiutil verify` and writes `SHA256SUMS-macos.txt`.

The job then starts the command-line version, also as Intel through Rosetta, opens the window for
20 seconds and takes a picture of the screen, kept with the run. A last job puts the files of both
jobs in one draft release.

Without a Developer ID signature and Apple's notarization, macOS refuses to open an app that was
downloaded: open it the first time with right-click → **Open**, or on macOS 15 and later under
**System Settings → Privacy & Security → Open Anyway**. Notarization needs the Apple Developer
Program (USD 99 a year) and is done with `xcrun notarytool` from the workflow, with the keys in
GitHub's encrypted secrets.

On a Mac it can be tried locally with `--local-test` added, as on Windows. From Windows the code can
be checked for both kinds of Mac (`cargo check --target aarch64-apple-darwin`, with `zig cc` as the
C compiler for SQLite and the TLS library), but not linked: that needs Apple's SDK, which may only
be used on a Mac.

### Checking a Mac release

1. `shasum -a 256 SpiderCraft-*.dmg` matches `SHA256SUMS-macos.txt`.
2. Open the DMG and drag SpiderCraft to Applications. Open it (see above); the icon is the spider.
3. Crawl a website; switch the language to Japanese and Korean and check that the letters show.
4. Export a table: Numbers or Excel opens it. Reveal a stored crawl in Finder.
5. Do it on an Apple silicon Mac and on an Intel Mac (or with Rosetta).

## Linux

The `linux` job of the release workflow runs once on GitHub's Ubuntu 22.04 for x86_64 and once on
its Ubuntu 22.04 for Arm (aarch64). Each runs the tests, builds both programs and runs
`node tools/package.mjs --linux`, which makes for its kind of computer:

| File | What it is |
|---|---|
| `SpiderCraft-<version>-linux-<arch>.AppImage` | One file that runs on most Linux systems: make it executable and open it. |
| `SpiderCraft-<version>-linux-<arch>.deb` | For Debian, Ubuntu, Linux Mint and the like: `sudo apt install ./<file>.deb`. |
| `SpiderCraft-<version>-linux-<arch>.rpm` | For Fedora, openSUSE and the like: `sudo dnf install ./<file>.rpm`. |
| `SpiderCraft-<version>-linux-<arch>.tar.gz` | The programs, a desktop entry and the icon in a folder, to unpack anywhere. |
| `SHA256SUMS-linux-<arch>.txt` | Their checksums. |

The programs need glibc 2.35 or later (Ubuntu 22.04, Debian 12, Fedora 36 and later). The window,
graphics and keyboard libraries (EGL or OpenGL, Wayland or X11, xkbcommon) are loaded when the app
starts, so the .deb and .rpm name them as dependencies. File dialogs go through
`xdg-desktop-portal`. Japanese and Korean letters need Noto Sans CJK (`fonts-noto-cjk` and the like).

The job installs the .deb, checks its desktop entry, lists the .rpm, opens the AppImage and the
installed app on a virtual screen (Xvfb), and keeps a picture of the screen with the run. The
AppImage is made with appimagetool, downloaded by the job.

## Signing

The files are not signed yet. Windows SmartScreen therefore warns that the publisher is unknown,
and some companies block unsigned programs. Signing needs a code-signing certificate whose key
must never be in the repository: it is kept by a signing service or in GitHub's encrypted secrets
and used only by the release workflow.

The ways to get one, with prices as last seen; check them before buying:

| Way | Cost | Notes |
|---|---|---|
| SignPath Foundation | Free for open-source projects | Signs on their servers after a review of the project; the signature names SignPath Foundation. |
| Microsoft Azure Artifact Signing (formerly Trusted Signing) | About USD 10 a month | Microsoft checks the identity of a person or company; signs from GitHub Actions without a key file. Not offered in every country. |
| An OV code-signing certificate from a certificate authority | About USD 200–500 a year | Since 2023 the key must be on a hardware token or in a cloud service, which costs extra. |
| An EV code-signing certificate | About USD 300–700 a year | The same, with a stricter check of a company; gives no extra standing with SmartScreen any more. |

A signature is added to both programs before packaging and to the MSI after it, with `signtool sign
/fd sha256 /tr <timestamp server> /td sha256 …` or the service's own GitHub action. Until then the
README says how to open an unsigned program.

## Not done yet

- The MSI builds on the owner's computer but has not been installed or uninstalled there yet
  (`docs/STATUS.md`). The release workflow has not run, as the project has no GitHub repository yet.
- No signing (above).
- The Mac DMG is built and started on GitHub's Mac, but not yet tried by hand on a Mac (D-139).
- The Linux packages have not been tried by hand on a Linux desktop yet (D-140).
