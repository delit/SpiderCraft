// Makes the Windows release files from a release build:
//
//   cargo build --release --locked -p spidercraft-desktop -p spidercraft-cli
//   node tools/package.mjs            the portable ZIP and SHA256SUMS.txt
//   node tools/package.mjs --msi      also the installer, with WiX Toolset 4 or later on the PATH
//   --local-test                      allow programs built on this computer (never to be shared)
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

const programs = ['spidercraft.exe', 'spidercraft-cli.exe'];
for (const p of programs) {
  if (!fs.existsSync(path.join('target/release', p))) {
    fail(`target/release/${p} is missing: build the release first`);
  }
}

// Programs built on someone's own computer name its folders in their messages for errors, the
// user's name among them. Files to share are built on GitHub (.github/workflows/release.yml); a
// local package is only for trying the packaging, and its files say so in their names.
const localTest = process.argv.includes('--local-test');
if (!process.env.CI) {
  const home = os.homedir();
  const named = programs.filter((p) => {
    const bytes = fs.readFileSync(path.join('target/release', p));
    return [home, home.replace(/\\/g, '/')].some((h) => bytes.includes(Buffer.from(h)));
  });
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
    run('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc']),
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
  return { text: parts.join('\r\n'), count: list.length };
}

// --- The portable folder and ZIP ----------------------------------------------------------
const out = path.join('target', 'package');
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
    '-o', path.join(out, msi),
  ]);
  fs.rmSync(path.join(out, `${name}.wixpdb`), { force: true });
  made.push(msi);
}

// --- Checksums -----------------------------------------------------------------------------
const sums = made.map((f) => {
  const hash = crypto.createHash('sha256').update(fs.readFileSync(path.join(out, f))).digest('hex');
  return `${hash}  ${f}`;
});
fs.writeFileSync(path.join(out, 'SHA256SUMS.txt'), sums.join('\n') + '\n');
for (const s of sums) console.log(s);
console.log(`in ${out}`);
