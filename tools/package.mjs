// Makes the Windows release files from a release build:
//
//   cargo build --release --locked -p spidercraft-desktop -p spidercraft-cli
//   node tools/package.mjs            the portable ZIP and SHA256SUMS.txt
//   node tools/package.mjs --msi      also the installer, with WiX Toolset 4 or later on the PATH
//   --local-test                      allow programs built on this computer (never to be shared)
//
// On a Mac, after building both kinds of Mac (Apple silicon and Intel):
//
//   cargo build --release --locked --target aarch64-apple-darwin -p spidercraft-desktop -p spidercraft-cli
//   cargo build --release --locked --target x86_64-apple-darwin -p spidercraft-desktop -p spidercraft-cli
//   node tools/package.mjs --macos    SpiderCraft.app in a universal DMG, and SHA256SUMS-macos.txt
//
// The Mac programs are joined into one with lipo, the icon is made with sips and iconutil, the app
// is signed ad hoc with codesign and the DMG is made with hdiutil: all come with macOS.
//
// On Linux, after a release build on the kind of computer to package for (x86_64 or aarch64):
//
//   node tools/package.mjs --linux    an AppImage, a .deb, an .rpm, a .tar.gz and
//                                     SHA256SUMS-linux-<arch>.txt
//
// It needs ImageMagick (convert), dpkg-deb, rpmbuild, and appimagetool, found as APPIMAGETOOL or
// on the PATH.
//
// Everything goes to target/package/. The third-party notices are made from `cargo metadata` and
// the licence files the dependencies ship with; nothing is downloaded.

import { spawnSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
process.chdir(root);
const wantMsi = process.argv.includes('--msi');
const mac = process.argv.includes('--macos');
const linux = process.argv.includes('--linux');
// The kind of computer a Linux package is for: the one it is made on, as the programs are built
// there too.
const linuxArch = { x64: 'x86_64', arm64: 'aarch64' }[process.arch];
const MAC_TARGETS = ['aarch64-apple-darwin', 'x86_64-apple-darwin'];

function fail(message) {
  console.error(`package: ${message}`);
  process.exit(1);
}

function run(command, args, options = {}) {
  const r = spawnSync(command, args, { encoding: 'utf8', maxBuffer: 1 << 30, ...options });
  if (r.error) fail(`${command}: ${r.error.message}`);
  if (r.status !== 0) fail(`${command} ${args.join(' ')} failed:\n${r.stderr || r.stdout}`);
  return r.stdout;
}

const version = /\[workspace\.package\][^[]*?version\s*=\s*"([^"]+)"/s.exec(
  fs.readFileSync('Cargo.toml', 'utf8'),
)?.[1];
if (!version) fail('no version in Cargo.toml');

const programs = mac || linux ? ['spidercraft', 'spidercraft-cli'] : ['spidercraft.exe', 'spidercraft-cli.exe'];
// Where each program is built: one folder on Windows, one for each kind of Mac.
const builds = mac ? MAC_TARGETS.map((t) => path.join('target', t, 'release')) : ['target/release'];
for (const dir of builds) {
  for (const p of programs) {
    if (!fs.existsSync(path.join(dir, p))) {
      fail(`${dir}/${p} is missing: build the release first`);
    }
  }
}

// Programs built on someone's own computer name its folders in their messages for errors, the
// user's name among them. Files to share are built on GitHub (.github/workflows/release.yml); a
// local package is only for trying the packaging, and its files say so in their names.
const localTest = process.argv.includes('--local-test');
if (!process.env.CI) {
  const home = os.homedir();
  const named = builds.flatMap((dir) =>
    programs
      .filter((p) => {
        const bytes = fs.readFileSync(path.join(dir, p));
        return [home, home.replace(/\\/g, '/')].some((h) => bytes.includes(Buffer.from(h)));
      })
      .map((p) => path.join(dir, p)),
  );
  if (named.length && !localTest) {
    fail(
      `${named.join(' and ')} contain the path of your user folder. Make release files on GitHub,\n` +
        'or add --local-test to try the packaging; such files must not be shared.',
    );
  }
}

// --- Third-party notices -------------------------------------------------------------------
function notices() {
  const meta = JSON.parse(
    run('cargo', [
      'metadata', '--format-version', '1', '--locked',
      // The libraries are the same for both kinds of Mac.
      '--filter-platform',
      mac ? MAC_TARGETS[0] : linux ? `${linuxArch}-unknown-linux-gnu` : 'x86_64-pc-windows-msvc',
    ]),
  );
  const byId = new Map(meta.packages.map((p) => [p.id, p]));
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const ours = new Set(meta.workspace_members);
  // What is built into the two programs: normal dependencies, not those for tests or build scripts.
  const shipped = new Set();
  const start = meta.packages
    .filter((p) => ours.has(p.id) && ['spidercraft-desktop', 'spidercraft-cli'].includes(p.name))
    .map((p) => p.id);
  const todo = [...start];
  while (todo.length) {
    const id = todo.pop();
    if (shipped.has(id)) continue;
    shipped.add(id);
    for (const d of nodes.get(id)?.deps ?? []) {
      if (d.dep_kinds.some((k) => k.kind === null)) todo.push(d.pkg);
    }
  }
  const licenceFile = /^(licen[cs]e|copying|notice|copyright|unlicense)/i;
  const texts = new Map(); // text -> names of the packages that ship it
  const list = [];
  for (const id of shipped) {
    if (ours.has(id)) continue;
    const p = byId.get(id);
    const name = `${p.name} ${p.version}`;
    list.push(`${name.padEnd(44)} ${p.license ?? p.license_file ?? 'see its files'}`);
    const dir = path.dirname(p.manifest_path);
    const files = fs
      .readdirSync(dir)
      .filter((f) => licenceFile.test(f) && fs.statSync(path.join(dir, f)).isFile())
      .sort();
    for (const f of files) {
      const text = fs.readFileSync(path.join(dir, f), 'utf8').replace(/\r\n/g, '\n').trim();
      if (!texts.has(text)) texts.set(text, []);
      texts.get(text).push(`${name} (${f})`);
    }
    if (files.length === 0) {
      const text = `${p.name} ships no licence file; it is published under ${p.license}, whose standard text applies.`;
      texts.set(text, [name]);
    }
  }
  list.sort();
  const parts = [
    `SpiderCraft ${version} includes the following open-source software. Each is used under its`,
    'own licence, listed here, followed by the licence texts the packages ship with.',
    '',
    ...list,
    '',
  ];
  for (const [text, names] of texts) {
    parts.push('='.repeat(100), ...names.sort(), '-'.repeat(100), text, '');
  }
  return { text: parts.join(mac || linux ? '\n' : '\r\n'), count: list.length };
}

const out = path.join('target', 'package');

// The Mac files have their own list, as both are put in the same release.
function checksums(made, file = 'SHA256SUMS.txt') {
  const sums = made.map((f) => {
    const hash = crypto.createHash('sha256').update(fs.readFileSync(path.join(out, f))).digest('hex');
    return `${hash}  ${f}`;
  });
  fs.writeFileSync(path.join(out, file), sums.join('\n') + '\n');
  for (const s of sums) console.log(s);
  console.log(`in ${out}`);
}

// --- Linux: AppImage, .deb, .rpm and .tar.gz --------------------------------------------------
if (linux) {
  if (process.platform !== 'linux') fail('--linux needs Linux: dpkg-deb, rpmbuild and appimagetool run there');
  if (!linuxArch) fail(`no Linux package for ${process.arch}`);
  const arch = linuxArch;
  const base = `SpiderCraft-${version}-linux-${arch}${localTest ? '-LOCAL-TEST-do-not-share' : ''}`;
  fs.rmSync(out, { recursive: true, force: true });
  fs.mkdirSync(out, { recursive: true });
  const work = path.join(out, 'work');
  const { text: noticeText, count } = notices();
  console.log(`notices: ${count} packages`);

  // The icon in the sizes desktops look for, from the same picture as on Windows and the Mac.
  const iconDir = path.join(work, 'icons');
  fs.mkdirSync(iconDir, { recursive: true });
  const ICON_SIZES = [32, 48, 64, 128, 256, 512];
  for (const n of ICON_SIZES) {
    run('convert', ['apps/desktop/assets/icon.png', '-resize', `${n}x${n}`, path.join(iconDir, `${n}.png`)]);
  }
  // Exec takes a crawl to open, as on the other systems; StartupWMClass is the app id the window
  // gives (main.rs), so that the desktop ties the window to this entry and its icon.
  const desktopEntry = [
    '[Desktop Entry]',
    'Type=Application',
    'Name=SpiderCraft',
    'GenericName=Website crawler',
    'Comment=Crawl a website and see what to fix',
    'Exec=spidercraft %f',
    'Icon=spidercraft',
    'Terminal=false',
    'Categories=Development;WebDevelopment;',
    'Keywords=SEO;crawler;spider;audit;website;',
    'StartupWMClass=spidercraft',
    '',
  ].join('\n');
  const docs = ['README.md', 'LICENSE-MIT', 'LICENSE-APACHE'];

  // The files as they lie on a computer, under usr/, for the .deb, the .rpm and the AppImage.
  function install(root) {
    const bin = path.join(root, 'usr', 'bin');
    fs.mkdirSync(bin, { recursive: true });
    for (const p of programs) {
      fs.copyFileSync(path.join('target/release', p), path.join(bin, p));
      fs.chmodSync(path.join(bin, p), 0o755);
    }
    const share = path.join(root, 'usr', 'share');
    fs.mkdirSync(path.join(share, 'applications'), { recursive: true });
    fs.writeFileSync(path.join(share, 'applications', 'spidercraft.desktop'), desktopEntry);
    for (const n of ICON_SIZES) {
      const dir = path.join(share, 'icons', 'hicolor', `${n}x${n}`, 'apps');
      fs.mkdirSync(dir, { recursive: true });
      fs.copyFileSync(path.join(iconDir, `${n}.png`), path.join(dir, 'spidercraft.png'));
    }
    const doc = path.join(share, 'doc', 'spidercraft');
    fs.mkdirSync(doc, { recursive: true });
    for (const f of docs) fs.copyFileSync(f, path.join(doc, f));
    fs.writeFileSync(path.join(doc, 'THIRD-PARTY-NOTICES.txt'), noticeText);
  }
  const made = [];

  // The .tar.gz: the programs, the desktop entry and its icon in one folder, to unpack anywhere.
  {
    const folder = path.join(work, base);
    fs.mkdirSync(folder, { recursive: true });
    for (const p of programs) {
      fs.copyFileSync(path.join('target/release', p), path.join(folder, p));
      fs.chmodSync(path.join(folder, p), 0o755);
    }
    fs.writeFileSync(path.join(folder, 'spidercraft.desktop'), desktopEntry);
    fs.copyFileSync(path.join(iconDir, '256.png'), path.join(folder, 'spidercraft.png'));
    for (const f of docs) fs.copyFileSync(f, path.join(folder, f));
    fs.writeFileSync(path.join(folder, 'THIRD-PARTY-NOTICES.txt'), noticeText);
    const file = `${base}.tar.gz`;
    run('tar', ['--owner=0', '--group=0', '-czf', path.resolve(out, file), base], { cwd: work });
    made.push(file);
  }

  // The window and keyboard libraries are loaded when the app starts, so the packages name them;
  // the programs themselves only need the C library (glibc 2.35 or later).
  const summary = 'Website crawler and SEO auditor';
  const description =
    'SpiderCraft crawls a website, checks every address it finds and explains each problem in ' +
    'plain language, so the fix can be handed straight to a developer or an editor.';
  const homepage = 'https://github.com/delit/SpiderCraft';

  // The .deb, for Debian, Ubuntu and the like.
  {
    const root = path.join(work, 'deb');
    install(root);
    fs.mkdirSync(path.join(root, 'DEBIAN'));
    const kb = Math.ceil(
      programs.reduce((n, p) => n + fs.statSync(path.join('target/release', p)).size, 0) / 1024,
    );
    fs.writeFileSync(path.join(root, 'DEBIAN', 'control'), [
      'Package: spidercraft',
      `Version: ${version}`,
      `Architecture: ${{ x86_64: 'amd64', aarch64: 'arm64' }[arch]}`,
      'Maintainer: SpiderCraft <7721246+delit@users.noreply.github.com>',
      `Installed-Size: ${kb}`,
      'Depends: libc6 (>= 2.35), libegl1, libxkbcommon0',
      'Recommends: libwayland-client0, libwayland-egl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, ' +
        'libxkbcommon-x11-0, xdg-desktop-portal',
      'Suggests: fonts-noto-cjk',
      'Section: web',
      'Priority: optional',
      `Homepage: ${homepage}`,
      `Description: ${summary}`,
      ` ${description}`,
      '',
    ].join('\n'));
    const file = `${base}.deb`;
    run('dpkg-deb', ['--root-owner-group', '-Zxz', '--build', root, path.join(out, file)]);
    run('dpkg-deb', ['--info', path.join(out, file)]);
    made.push(file);
  }

  // The .rpm, for Fedora, openSUSE and the like. The files are put in place as they are; rpmbuild
  // only wraps them.
  {
    const root = path.resolve(work, 'rpm-files');
    install(root);
    const top = path.resolve(work, 'rpmbuild');
    const spec = path.join(work, 'spidercraft.spec');
    fs.writeFileSync(spec, [
      '%global debug_package %{nil}',
      '%global __os_install_post %{nil}',
      '%global _build_id_links none',
      'Name: spidercraft',
      `Version: ${version}`,
      'Release: 1',
      `Summary: ${summary}`,
      'License: MIT OR Apache-2.0',
      `URL: ${homepage}`,
      'AutoReqProv: no',
      'Requires: libc.so.6()(64bit)',
      'Requires: libEGL.so.1()(64bit)',
      'Requires: libxkbcommon.so.0()(64bit)',
      'Recommends: xdg-desktop-portal',
      '',
      '%description',
      description,
      '',
      '%install',
      `cp -a ${root}/. %{buildroot}/`,
      '',
      '%files',
      '/usr/bin/spidercraft',
      '/usr/bin/spidercraft-cli',
      '/usr/share/applications/spidercraft.desktop',
      ...ICON_SIZES.map((n) => `/usr/share/icons/hicolor/${n}x${n}/apps/spidercraft.png`),
      '/usr/share/doc/spidercraft',
      '',
    ].join('\n'));
    run('rpmbuild', ['-bb', '--target', arch, '--define', `_topdir ${top}`, spec]);
    const built = path.join(top, 'RPMS', arch, `spidercraft-${version}-1.${arch}.rpm`);
    const file = `${base}.rpm`;
    fs.copyFileSync(built, path.join(out, file));
    run('rpm', ['-qpl', path.join(out, file)]);
    made.push(file);
  }

  // The AppImage: one file that runs on most Linux systems without installing.
  {
    const appDir = path.join(work, 'SpiderCraft.AppDir');
    install(appDir);
    fs.writeFileSync(path.join(appDir, 'spidercraft.desktop'), desktopEntry);
    fs.copyFileSync(path.join(iconDir, '256.png'), path.join(appDir, 'spidercraft.png'));
    fs.symlinkSync('spidercraft.png', path.join(appDir, '.DirIcon'));
    fs.symlinkSync('usr/bin/spidercraft', path.join(appDir, 'AppRun'));
    const file = `${base}.AppImage`;
    run(process.env.APPIMAGETOOL ?? 'appimagetool', [appDir, path.join(out, file)], {
      env: { ...process.env, ARCH: arch },
    });
    made.push(file);
  }

  fs.rmSync(work, { recursive: true, force: true });
  checksums(made, `SHA256SUMS-linux-${arch}.txt`);
  process.exit(0);
}

// --- macOS: SpiderCraft.app in a DMG ---------------------------------------------------------
if (mac) {
  if (process.platform !== 'darwin') fail('--macos needs a Mac: lipo, iconutil and hdiutil come with macOS');
  const name = `SpiderCraft-${version}-macos-universal${localTest ? '-LOCAL-TEST-do-not-share' : ''}`;
  const stage = path.join(out, name);
  const app = path.join(stage, 'SpiderCraft.app');
  const contents = path.join(app, 'Contents');
  fs.rmSync(out, { recursive: true, force: true });
  for (const d of ['MacOS', 'Resources']) fs.mkdirSync(path.join(contents, d), { recursive: true });

  // One program for both kinds of Mac.
  for (const p of programs) {
    const into = path.join(contents, 'MacOS', p);
    run('lipo', ['-create', '-output', into, ...builds.map((dir) => path.join(dir, p))]);
    const archs = run('lipo', ['-archs', into]).trim().split(/\s+/).sort().join(' ');
    if (archs !== 'arm64 x86_64') fail(`${p} holds ${archs}, not arm64 and x86_64`);
  }

  // The icon, in the sizes macOS asks for, from the same picture as on Windows.
  const iconset = path.join(out, 'SpiderCraft.iconset');
  fs.mkdirSync(iconset);
  for (const n of [16, 32, 128, 256, 512]) {
    for (const [scale, size] of [['', n], ['@2x', n * 2]]) {
      run('sips', ['-z', String(size), String(size), 'apps/desktop/assets/icon.png',
        '--out', path.join(iconset, `icon_${n}x${n}${scale}.png`)]);
    }
  }
  run('iconutil', ['-c', 'icns', iconset, '-o', path.join(contents, 'Resources', 'SpiderCraft.icns')]);
  fs.rmSync(iconset, { recursive: true });

  const plist = {
    CFBundleDevelopmentRegion: 'en',
    CFBundleDisplayName: 'SpiderCraft',
    CFBundleExecutable: 'spidercraft',
    CFBundleIconFile: 'SpiderCraft',
    CFBundleIdentifier: 'io.github.delit.spidercraft',
    CFBundleInfoDictionaryVersion: '6.0',
    CFBundleName: 'SpiderCraft',
    CFBundlePackageType: 'APPL',
    CFBundleShortVersionString: version,
    CFBundleVersion: version,
    LSApplicationCategoryType: 'public.app-category.developer-tools',
    LSMinimumSystemVersion: '11.0',
    NSHighResolutionCapable: true,
    NSHumanReadableCopyright: 'MIT or Apache-2.0',
  };
  const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');
  const entries = Object.entries(plist).map(([k, v]) =>
    `\t<key>${k}</key>\n\t${v === true ? '<true/>' : `<string>${esc(v)}</string>`}`);
  fs.writeFileSync(path.join(contents, 'Info.plist'), [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">',
    '<plist version="1.0">', '<dict>', ...entries, '</dict>', '</plist>', '',
  ].join('\n'));
  run('plutil', ['-lint', path.join(contents, 'Info.plist')]);
  fs.writeFileSync(path.join(contents, 'PkgInfo'), 'APPL????');

  const { text, count } = notices();
  fs.writeFileSync(path.join(contents, 'Resources', 'THIRD-PARTY-NOTICES.txt'), text);
  console.log(`notices: ${count} packages`);
  for (const f of ['README.md', 'LICENSE-MIT', 'LICENSE-APACHE']) {
    fs.copyFileSync(f, path.join(contents, 'Resources', f));
  }

  // Not signed with a developer certificate yet (docs/RELEASING.md), but every program on Apple
  // silicon must carry a signature, and the joined ones and the bundle need a fresh one.
  run('codesign', ['--force', '--deep', '--sign', '-', '--timestamp=none', app]);
  run('codesign', ['--verify', '--deep', '--strict', app]);

  // The DMG: the app and a link to the Applications folder to drag it to.
  fs.symlinkSync('/Applications', path.join(stage, 'Applications'));
  const dmg = `${name}.dmg`;
  run('hdiutil', ['create', '-volname', 'SpiderCraft', '-srcfolder', stage, '-fs', 'HFS+',
    '-format', 'UDZO', '-ov', path.join(out, dmg)]);
  run('hdiutil', ['verify', path.join(out, dmg)]);
  checksums([dmg], 'SHA256SUMS-macos.txt');
  process.exit(0);
}

// --- The portable folder and ZIP ----------------------------------------------------------
const name = `SpiderCraft-${version}-windows-x64${localTest ? '-LOCAL-TEST-do-not-share' : ''}`;
const folder = path.join(out, name);
fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(folder, { recursive: true });
for (const p of programs) fs.copyFileSync(path.join('target/release', p), path.join(folder, p));
for (const f of ['README.md', 'LICENSE-MIT', 'LICENSE-APACHE']) fs.copyFileSync(f, path.join(folder, f));
const { text, count } = notices();
fs.writeFileSync(path.join(folder, 'THIRD-PARTY-NOTICES.txt'), text);
console.log(`notices: ${count} packages`);

const zip = `${name}.zip`;
// Windows' own tar writes ZIP files; Git's tar does not.
const tar = path.join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', 'tar.exe');
run(tar, ['-a', '-c', '-f', zip, name], { cwd: out });
const made = [zip];

// --- The installer -------------------------------------------------------------------------
if (wantMsi) {
  const msi = `${name}.msi`;
  // `wix` on the PATH, or WIX_DLL (with DOTNET) for a copy unpacked from its NuGet package.
  const [wix, first] = process.env.WIX_DLL
    ? [process.env.DOTNET ?? 'dotnet', [process.env.WIX_DLL]]
    : ['wix', []];
  run(wix, [
    ...first,
    'build', path.join('installer', 'spidercraft.wxs'),
    '-arch', 'x64',
    '-d', `Version=${version}`,
    '-d', `SourceDir=${path.resolve(folder)}`,
    '-d', `Here=${path.resolve('installer')}`,
    // The installer's pages. WIX_UI is the extension's DLL, for a copy unpacked from its package.
    '-ext', process.env.WIX_UI ?? 'WixToolset.UI.wixext',
    '-loc', path.join('installer', 'en-us.wxl'),
    '-o', path.join(out, msi),
  ]);
  fs.rmSync(path.join(out, `${name}.wixpdb`), { force: true });
  made.push(msi);
}

// --- Checksums -----------------------------------------------------------------------------
checksums(made);
