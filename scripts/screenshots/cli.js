#!/usr/bin/env node
// Screenshots of real `verlato` terminal sessions.
//
// Runs each command in the demo repository, converts its output (ANSI colours included, if
// any) to HTML, frames it as a dark terminal window and captures it with Playwright.
//
// Usage: node scripts/screenshots/cli.js --repo DIR [--fresh-repo DIR] [--changelog-repo DIR]
//        [--out docs/assets/screenshots]
// Needs: `verlato` on PATH (and its parser bundle).
"use strict";

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { spawnSync } = require("node:child_process");

const ROOT = path.resolve(__dirname, "..", "..");

const PREVIEW = ["verlato", "draft", "preview", "--from-latest-tag", "--version", "v1.1.0"];

// Each session runs in one of the demo repositories capture.sh makes: `repo` (reviewed, the
// default), `fresh` (nobody has reviewed it) or `changelog` (custom sections in verlato.json).
// A command is an argv array, or {shell, show} to run a pipeline and show it as typed.
const SESSIONS = [
  { name: "cli-help", commands: [["verlato", "--help"]], width: 820 },
  { name: "cli-doctor-engine", commands: [["verlato", "doctor", "engine"]], width: 820 },
  { name: "cli-draft-preview", commands: [PREVIEW], width: 980 },
  // The same unreviewed draft as before 0.2.0-beta.2 (the evidence summary) and now (prose).
  {
    name: "cli-summary-evidence",
    repo: "fresh",
    env: { VERLATO_SUMMARY_STYLE: "evidence" },
    commands: [{ shell: PREVIEW.join(" "), show: `VERLATO_SUMMARY_STYLE=evidence ${PREVIEW.join(" ")}` }],
    width: 980,
  },
  { name: "cli-summary-prose", repo: "fresh", commands: [PREVIEW], width: 980 },
  // Custom sections and a fragment, then the stats of the same draft.
  {
    name: "cli-changelog-sections",
    repo: "changelog",
    commands: [
      ["cat", "verlato.json"],
      ["verlato", "fragment", "new", "--pr", "12", "--section", "added",
        "Export a board as CSV with export_csv(board), including each task's tags."],
      PREVIEW,
    ],
    width: 980,
  },
  {
    name: "cli-draft-stats",
    repo: "changelog",
    commands: [{
      shell: "verlato draft json --from-latest-tag --stats | jq '.stats | del(.sections)'",
      show: "verlato draft json --from-latest-tag --stats | jq '.stats | del(.sections)'",
    }],
    width: 820,
  },
];

const ANSI_COLOURS = {
  30: "#545454", 31: "#f14c4c", 32: "#23d18b", 33: "#f5f543", 34: "#3b8eea", 35: "#d670d6", 36: "#29b8db", 37: "#e5e5e5",
  90: "#666666", 91: "#f14c4c", 92: "#23d18b", 93: "#f5f543", 94: "#3b8eea", 95: "#d670d6", 96: "#29b8db", 97: "#ffffff",
};

function escapeHtml(text) {
  return text.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]);
}

/** SGR colour and bold codes to <span>s; everything else is dropped. */
function ansiToHtml(text) {
  let open = 0;
  const html = escapeHtml(text).replace(/\x1b\[([0-9;]*)m/g, (_, codes) => {
    let out = "";
    for (const code of (codes || "0").split(";").map(Number)) {
      if (code === 0) {
        out += "</span>".repeat(open);
        open = 0;
      } else if (code === 1) {
        out += '<span style="font-weight:700">';
        open += 1;
      } else if (ANSI_COLOURS[code]) {
        out += `<span style="color:${ANSI_COLOURS[code]}">`;
        open += 1;
      }
    }
    return out;
  });
  return html.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, "") + "</span>".repeat(open);
}

/** Light Markdown/JSON highlighting for uncoloured output, so the captures stay readable. */
function highlight(text) {
  return text
    .split("\n")
    .map((line) => {
      if (/^#{2,3} /.test(line)) return `<span class="heading">${line}</span>`;
      return line
        .replace(/^(\s*)(&quot;|")([^"]+)("):/, '$1<span class="key">"$3"</span>:')
        .replace(/^(\S[^:\n]*:)$/, '<span class="section">$1</span>');
    })
    .join("\n");
}

/** Quote an argument the way a person would type it. */
function shellWord(word) {
  return /^[\w@%+=:,./-]+$/.test(word) ? word : `"${word.replace(/(["\\$`])/g, "\\$1")}"`;
}

function render(session, repo) {
  const blocks = [];
  for (const command of session.commands) {
    const env = { ...process.env, COLUMNS: "96", CLICOLOR_FORCE: "1", ...(session.env || {}) };
    const [file, args, shown] = Array.isArray(command)
      ? [command[0], command.slice(1), command.map(shellWord).join(" ")]
      : ["bash", ["-o", "pipefail", "-c", command.shell], command.show];
    const result = spawnSync(file, args, { cwd: repo, encoding: "utf8", env });
    if (result.status !== 0) {
      throw new Error(`${shown} failed (${result.status}): ${result.stderr}`);
    }
    const output = result.stdout.replace(/\s+$/, "");
    const body = output.includes("\x1b[") ? ansiToHtml(output) : highlight(escapeHtml(output));
    blocks.push(`<div><span class="prompt">${path.basename(repo)} $</span> ${escapeHtml(shown)}</div>${output ? `<div>${body}</div>` : ""}`);
  }
  return terminalPage(blocks.join("\n"));
}

/** A dark terminal window around `body` (HTML). */
function terminalPage(body) {
  return `<!DOCTYPE html><html><head><meta charset="utf-8"><style>
  html, body { margin: 0; background: transparent; }
  .window { margin: 16px; border-radius: 10px; overflow: hidden; background: #181818; box-shadow: 0 8px 28px rgba(0,0,0,.45); border: 1px solid #2b2b2b; }
  .bar { height: 30px; display: flex; align-items: center; gap: 8px; padding: 0 12px; background: #252526; }
  .dot { width: 12px; height: 12px; border-radius: 50%; }
  .title { flex: 1; text-align: center; color: #9d9d9d; font: 12px Inter, system-ui, sans-serif; margin-right: 52px; }
  pre { margin: 0; padding: 14px 16px 18px; color: #cccccc; font: 13px/1.45 'JetBrains Mono', 'DejaVu Sans Mono', monospace; white-space: pre-wrap; word-break: break-word; }
  .prompt { color: #23d18b; }
  .heading { color: #3b8eea; font-weight: 700; }
  .key { color: #9cdcfe; }
  .section { color: #cca700; }
</style></head><body><div class="window"><div class="bar"><span class="dot" style="background:#ff5f57"></span><span class="dot" style="background:#febc2e"></span><span class="dot" style="background:#28c840"></span><span class="title">Terminal</span></div><pre>${body}</pre></div></body></html>`;
}

async function main() {
  const argv = process.argv.slice(2);
  const option = (name) => (argv.indexOf(name) >= 0 ? path.resolve(argv[argv.indexOf(name) + 1]) : null);
  const repos = { repo: option("--repo"), fresh: option("--fresh-repo"), changelog: option("--changelog-repo") };
  const outIndex = argv.indexOf("--out");
  const out = outIndex >= 0 ? path.resolve(argv[outIndex + 1]) : path.join(ROOT, "docs", "assets", "screenshots");
  fs.mkdirSync(out, { recursive: true });
  const { chromium } = require("playwright");
  const browser = await chromium.launch();
  const staging = fs.mkdtempSync(path.join(os.tmpdir(), "verlato-cli-shots-"));
  for (const session of SESSIONS) {
    const repo = repos[session.repo || "repo"];
    if (!repo) {
      console.log(`skipped ${session.name}: no --${session.repo}-repo given`);
      continue;
    }
    const file = path.join(staging, `${session.name}.html`);
    fs.writeFileSync(file, render(session, repo));
    const page = await browser.newPage({ viewport: { width: session.width, height: 400 }, deviceScaleFactor: 2 });
    await page.goto(`file://${file}`);
    const target = path.join(out, `${session.name}.png`);
    await page.locator(".window").screenshot({ path: target, omitBackground: true });
    await page.close();
    console.log(`wrote ${path.relative(ROOT, target)}`);
  }
  await browser.close();
}

module.exports = { ansiToHtml, escapeHtml, highlight, terminalPage };

if (require.main === module) {
  main().catch((error) => {
    console.error(error);
    process.exit(1);
  });
}
