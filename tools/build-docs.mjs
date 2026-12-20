// Builds a static, dependency-free viewer for the SpiderCraft documents.
// Output: dist/index.html (README) and dist/<page>/index.html for each document.
import { readFileSync, writeFileSync, mkdirSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const out = join(root, "dist");

const pages = [
  { slug: "", file: "README.md", label: "Overview" },
  { slug: "spec", file: "docs/SPEC.md", label: "Specification" },
  { slug: "architecture", file: "docs/ARCHITECTURE.md", label: "Architecture & plan" },
  { slug: "decisions", file: "docs/DECISIONS.md", label: "Decisions" },
  { slug: "status", file: "docs/STATUS.md", label: "Status" },
  { slug: "cli", file: "docs/CLI.md", label: "Command line" },
  { slug: "releasing", file: "docs/RELEASING.md", label: "Releasing" },
  { slug: "changelog", file: "CHANGELOG.md", label: "Changelog" },
  { slug: "ui-observations", file: "docs/UI-OBSERVATIONS.md", label: "UI observations" },
  { slug: "provenance", file: "docs/PROVENANCE.md", label: "Provenance" },
  { slug: "index-of-sources", file: "docs/INDEX.md", label: "Sources" },
];

const esc = (s) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

function inline(text) {
  const codes = [];
  let s = text.replace(/`([^`]+)`/g, (_, c) => {
    codes.push(c);
    return `\u0000${codes.length - 1}\u0000`;
  });
  s = esc(s)
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^*])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>")
    .replace(/\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g, '<a href="$2" rel="noopener noreferrer">$1</a>')
    .replace(/(^|[\s(])(https?:\/\/[^\s)<]+)/g, '$1<a href="$2" rel="noopener noreferrer">$2</a>');
  return s.replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${esc(codes[+i])}</code>`);
}

function splitRow(line) {
  const cells = [];
  let cur = "";
  let inCode = false;
  const body = line.trim().replace(/^\|/, "").replace(/\|$/, "");
  for (let i = 0; i < body.length; i++) {
    const ch = body[i];
    if (ch === "\\" && body[i + 1] === "|") {
      cur += "|";
      i++;
      continue;
    }
    if (ch === "`") inCode = !inCode;
    if (ch === "|" && !inCode) {
      cells.push(cur.trim());
      cur = "";
    } else cur += ch;
  }
  cells.push(cur.trim());
  return cells;
}

function markdown(md) {
  const lines = md.replace(/\r\n/g, "\n").split("\n");
  const html = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (/^```/.test(line)) {
      const buf = [];
      i++;
      while (i < lines.length && !/^```/.test(lines[i])) buf.push(lines[i++]);
      i++;
      html.push(`<pre><code>${esc(buf.join("\n"))}</code></pre>`);
      continue;
    }
    const h = line.match(/^(#{1,6})\s+(.*)$/);
    if (h) {
      const level = h[1].length;
      const id = h[2].toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
      html.push(`<h${level} id="${id}">${inline(h[2])}</h${level}>`);
      i++;
      continue;
    }
    if (/^---+\s*$/.test(line)) {
      html.push("<hr>");
      i++;
      continue;
    }
    if (/^\s*\|/.test(line) && i + 1 < lines.length && /^\s*\|?\s*:?-{2,}/.test(lines[i + 1])) {
      const head = splitRow(line);
      i += 2;
      const rows = [];
      while (i < lines.length && /^\s*\|/.test(lines[i])) rows.push(splitRow(lines[i++]));
      html.push(
        `<div class="table"><table><thead><tr>${head.map((c) => `<th>${inline(c)}</th>`).join("")}</tr></thead><tbody>` +
          rows.map((r) => `<tr>${r.map((c) => `<td>${inline(c)}</td>`).join("")}</tr>`).join("") +
          "</tbody></table></div>"
      );
      continue;
    }
    if (/^\s*([-*]|\d+\.)\s+/.test(line)) {
      const ordered = /^\s*\d+\./.test(line);
      const items = [];
      while (i < lines.length && /^\s*([-*]|\d+\.)\s+/.test(lines[i])) {
        let item = lines[i++].replace(/^\s*([-*]|\d+\.)\s+/, "");
        while (i < lines.length && /^\s{2,}\S/.test(lines[i]) && !/^\s*([-*]|\d+\.)\s+/.test(lines[i]))
          item += " " + lines[i++].trim();
        items.push(`<li>${inline(item)}</li>`);
      }
      html.push(`<${ordered ? "ol" : "ul"}>${items.join("")}</${ordered ? "ol" : "ul"}>`);
      continue;
    }
    if (line.trim() === "") {
      i++;
      continue;
    }
    const para = [];
    while (
      i < lines.length &&
      lines[i].trim() !== "" &&
      !/^(#{1,6}\s|```|\s*\||\s*([-*]|\d+\.)\s+|---+\s*$)/.test(lines[i])
    )
      para.push(lines[i++].trim());
    html.push(`<p>${inline(para.join(" "))}</p>`);
  }
  return html.join("\n");
}

const css = `
:root{--bg:#f7f8f6;--fg:#1d2321;--muted:#5d6762;--line:#d8ddd9;--accent:#2f6f5e;--panel:#fff;--code:#eef1ee}
@media (prefers-color-scheme:dark){:root{--bg:#141816;--fg:#e4e9e6;--muted:#9aa5a0;--line:#2c3430;--accent:#6cc2a8;--panel:#1b201e;--code:#222926}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.55 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
header{position:sticky;top:0;z-index:1;background:var(--panel);border-bottom:1px solid var(--line)}
.bar{max-width:1100px;margin:auto;padding:.6rem 1rem;display:flex;flex-wrap:wrap;gap:.4rem 1rem;align-items:center}
.brand{font-weight:700;margin-right:auto;display:flex;gap:.5rem;align-items:center}
.logo{width:22px;height:22px;border-radius:50%;background:conic-gradient(var(--accent) 0 25%,transparent 0 50%,var(--accent) 0 75%,transparent 0);border:2px solid var(--accent)}
nav a{color:var(--muted);text-decoration:none;padding:.2rem .1rem;border-bottom:2px solid transparent}
nav a[aria-current=page]{color:var(--fg);border-color:var(--accent)}
nav{display:flex;flex-wrap:wrap;gap:.2rem .9rem}
main{max-width:1100px;margin:auto;padding:1.5rem 1rem 4rem}
.note{background:var(--panel);border:1px solid var(--line);border-left:4px solid var(--accent);padding:.6rem .9rem;border-radius:6px;color:var(--muted)}
h1,h2,h3{line-height:1.25}h2{margin-top:2rem;border-bottom:1px solid var(--line);padding-bottom:.3rem}
a{color:var(--accent)}code{background:var(--code);padding:.05rem .3rem;border-radius:4px;font-size:.9em}
pre{background:var(--code);padding:.8rem;border-radius:6px;overflow:auto}pre code{background:none;padding:0}
.table{overflow-x:auto;margin:1rem 0}table{border-collapse:collapse;width:100%;background:var(--panel);font-size:.93rem}
th,td{border:1px solid var(--line);padding:.35rem .55rem;text-align:left;vertical-align:top}th{background:var(--code)}
hr{border:0;border-top:1px solid var(--line);margin:2rem 0}footer{color:var(--muted);font-size:.85rem;text-align:center;padding:2rem 1rem}
`;

rmSync(out, { recursive: true, force: true });
for (const page of pages) {
  const md = readFileSync(join(root, page.file), "utf8");
  const depth = page.slug ? "../" : "./";
  const nav = pages
    .map(
      (p) =>
        `<a href="${depth}${p.slug ? p.slug + "/" : ""}"${p === page ? ' aria-current="page"' : ""}>${esc(p.label)}</a>`
    )
    .join("");
  const doc = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src 'self' data:">
<title>${esc(page.label)} · SpiderCraft planning</title><style>${css}</style></head>
<body><header><div class="bar"><div class="brand"><span class="logo" aria-hidden="true"></span>SpiderCraft</div><nav>${nav}</nav></div></header>
<main><p class="note">These pages are the documents. SpiderCraft itself is a Windows program: open SpiderCraft.exe in the app folder. The macOS and Android versions are not built yet.</p>
${markdown(md)}</main>
<footer>SpiderCraft is independent and not affiliated with Screaming Frog or ArtCraft.</footer></body></html>`;
  const dir = page.slug ? join(out, page.slug) : out;
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "index.html"), doc);
}
console.log(`Built ${pages.length} pages into dist/`);
