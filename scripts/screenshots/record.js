#!/usr/bin/env node
// Recordings (animated GIFs) of the VS Code view and of the command line, made from real runs.
//
// `vscode-workflow.gif`: the extension's own `ReleaseControlViewProvider` runs under Node with the
// `vscode` stand-in. Its HTML is shown in Chromium, clicks in the page go to the provider as they
// do in VS Code, and the provider runs the real `verlato` executable. A pointer is drawn on top.
// `cli-draft.gif`: real `verlato` output, revealed as if typed.
//
// Frames are stills with a chosen duration, so a recording doesn't depend on machine speed.
//
// Usage: node scripts/screenshots/record.js --repo DIR [--out docs/assets/recordings]
// Needs: a fresh demo repository, `npm run build` in vscode-extension/, `verlato` and ffmpeg on PATH.
"use strict";

const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const Module = require("node:module");
const { spawnSync } = require("node:child_process");

const ROOT = path.resolve(__dirname, "..", "..");
const fakeVscode = require("./fake-vscode");
const { themed } = require("./theme");
const { ansiToHtml, escapeHtml, highlight, terminalPage } = require("./cli");

const originalResolve = Module._resolveFilename;
Module._resolveFilename = function (request, ...rest) {
  if (request === "vscode") return path.join(__dirname, "fake-vscode.js");
  return originalResolve.call(this, request, ...rest);
};
const dist = path.join(ROOT, "vscode-extension", "dist");
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Collects stills with durations and writes them as one looping GIF. */
class Recorder {
  constructor(name) {
    this.dir = fs.mkdtempSync(path.join(os.tmpdir(), `verlato-${name}-`));
    this.frames = [];
  }

  async still(page, seconds) {
    const file = path.join(this.dir, `${String(this.frames.length).padStart(4, "0")}.png`);
    await page.screenshot({ path: file });
    this.frames.push({ file, seconds });
  }

  write(target, width) {
    const list = this.frames.map((frame) => `file '${frame.file}'\nduration ${frame.seconds}`);
    list.push(`file '${this.frames[this.frames.length - 1].file}'`);
    const concat = path.join(this.dir, "frames.txt");
    fs.writeFileSync(concat, list.join("\n"));
    const filter = `scale=${width}:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle`;
    const result = spawnSync("ffmpeg", ["-y", "-v", "error", "-f", "concat", "-safe", "0", "-i", concat,
      "-filter_complex", filter, "-fps_mode", "vfr", "-loop", "0", target], { encoding: "utf8" });
    if (result.status !== 0) throw new Error(`ffmpeg failed: ${result.stderr || result.error}`);
    const total = this.frames.reduce((sum, frame) => sum + frame.seconds, 0);
    console.log(`wrote ${path.relative(ROOT, target)} (${total.toFixed(1)} s, ${Math.round(fs.statSync(target).size / 1024)} KB)`);
    fs.rmSync(this.dir, { recursive: true });
  }
}

async function recordWorkflow(browser, repo, target) {
  fakeVscode.__setConfiguration({ "verlato.modelProvider": "mock", "verlato.suggestionParallelism": 1 });
  fakeVscode.workspace.workspaceFolders = [{ uri: { fsPath: repo } }];
  const { VerlatoClient } = require(path.join(dist, "client", "verlatoClient.js"));
  const { ReleaseControlViewProvider } = require(path.join(dist, "webview", "releaseControlView.js"));
  const { PreviewPanel } = require(path.join(dist, "webview", "previewPanel.js"));
  const output = { appendLine() {}, append() {}, show() {}, dispose() {} };
  const client = new VerlatoClient(
    { uri: { fsPath: repo }, name: "taskboard", index: 0 },
    fs.mkdtempSync(path.join(os.tmpdir(), "verlato-ext-")),
    output,
  );
  const provider = new ReleaseControlViewProvider({ fsPath: path.join(ROOT, "vscode-extension") }, client, new PreviewPanel());

  const recorder = new Recorder("workflow");
  const page = await browser.newPage({ viewport: { width: 420, height: 720 }, deviceScaleFactor: 2 });
  const file = path.join(recorder.dir, "view.html");
  let state;
  let send = () => {};
  const messages = [];
  await page.exposeFunction("__post", (message) => messages.push(message));
  await page.exposeFunction("__state", (value) => { state = value; });
  const webview = { options: {}, html: "", asWebviewUri: (uri) => uri, onDidReceiveMessage: (handler) => { send = handler; } };
  provider.resolveWebviewView({ webview, visible: true });

  const pointer = { x: 330, y: 560 };
  const drawPointer = () => page.evaluate(({ x, y }) => {
    let mark = document.getElementById("__pointer");
    if (!mark) {
      mark = document.createElement("div");
      mark.id = "__pointer";
      mark.innerHTML = '<svg width="20" height="24" viewBox="0 0 20 24"><path d="M2 1v18l4.600-4.200 3 7 3.200-1.400-3-6.800H16z" fill="#fff" stroke="#000" stroke-width="1.300"/></svg>';
      mark.style.cssText = "position:fixed;z-index:9999;pointer-events:none;line-height:0";
      document.body.append(mark);
    }
    mark.style.left = `${x}px`;
    mark.style.top = `${y}px`;
  }, pointer);

  let shown = "";
  const showLatest = async () => {
    // The nonce differs on every render; compare without it.
    const key = webview.html.replace(/nonce="\d+"/g, "");
    if (key === shown) return;
    shown = key;
    const api = `<script>(() => { let s = ${JSON.stringify(state ?? null).replace(/</g, "\\u003c")} || undefined;
      window.acquireVsCodeApi = () => ({ postMessage: (m) => window.__post(m), getState: () => s, setState: (v) => { s = v; window.__state(v); } }); })();</script>
      <style>*, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent; }</style>`;
    fs.writeFileSync(file, themed(webview.html).replace(/<script>window\.acquireVsCodeApi[\s\S]*?<\/script>/, () => api));
    await page.goto(`file://${file}`);
    await page.waitForTimeout(80);
    await drawPointer();
  };
  const busy = () => /aria-busy|Reading commits…/.test(webview.html) || client.getCommandRequests().some((request) => request.status === "running");
  /** Pass the page's messages to the provider, then show what it renders once it is idle. */
  const settle = async (recordProgress = false) => {
    await page.waitForTimeout(60);
    let recorded = false;
    const pending = messages.splice(0).map((message) => send(message));
    void pending;
    const deadline = Date.now() + 60_000;
    await sleep(40);
    while (busy()) {
      if (Date.now() > deadline) throw new Error("the view did not become idle in 60 s");
      if (recordProgress && !recorded && /progress-strip scan/.test(webview.html)) {
        await showLatest();
        await recorder.still(page, 1.1);
        recorded = true;
      }
      await sleep(40);
    }
    await sleep(320); // the provider batches renders for 250 ms
    await showLatest();
  };
  const moveTo = async (locator) => {
    await locator.scrollIntoViewIfNeeded();
    const box = await locator.boundingBox();
    const to = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    const from = { ...pointer };
    for (let step = 1; step <= 8; step += 1) {
      const eased = 1 - (1 - step / 8) ** 3;
      pointer.x = from.x + (to.x - from.x) * eased;
      pointer.y = from.y + (to.y - from.y) * eased;
      await drawPointer();
      await recorder.still(page, 0.05);
    }
    await recorder.still(page, 0.35);
  };
  const click = async (selector, hold, options = {}) => {
    const target = page.locator(selector).first();
    await moveTo(target);
    await target.click();
    await settle(options.progress);
    await drawPointer();
    await recorder.still(page, hold);
  };

  await settle();
  await recorder.still(page, 2.6);
  await click('[data-action="scan"]', 2.4, { progress: true });
  await click('[data-action="dismissNotice"]', 0.6);
  await click('.filters [data-filter="review"]', 1.8);
  // Reword the CSV export change by its title: which changes need review depends on the engine.
  await click('.filters [data-filter="all"]', 1.0);
  const csv = '.item:not([hidden]):has-text("Export the board as CSV")';
  await click(`${csv} [data-action="edit"]`, 0.6);
  const editor = page.locator(".editor textarea");
  await editor.fill("");
  const wording = "Export a board as CSV with `export_csv`.";
  for (let length = 4; length < wording.length + 4; length += 4) {
    await editor.fill(wording.slice(0, length));
    await recorder.still(page, 0.09);
  }
  await recorder.still(page, 0.6);
  await click('[data-action="saveEdit"]', 1.4);
  await click(`${csv} [data-action="accept"]`, 1.4);
  await click('.range-panel > summary', 0.9);
  await click('[data-action="useVersion"]', 1.2);
  await click('[data-action="applyChangelog"]', 3.6);
  recorder.write(target, 630);
  await page.close();
  client.dispose();
  if (!fs.existsSync(path.join(repo, "CHANGELOG.md"))) throw new Error("the recorded run did not write CHANGELOG.md");
}

async function recordCli(browser, repo, target) {
  const recorder = new Recorder("cli");
  const page = await browser.newPage({ viewport: { width: 900, height: 600 }, deviceScaleFactor: 2 });
  const file = path.join(recorder.dir, "terminal.html");
  const prompt = `<span class="prompt">${path.basename(repo)} $</span> `;
  const done = [];
  const show = async (body, seconds) => {
    fs.writeFileSync(file, terminalPage(body).replace("html, body { margin: 0; background: transparent; }",
      "html, body { margin: 0; background: #0d1117; } .window { min-height: 566px; box-sizing: border-box; }"));
    await page.goto(`file://${file}`);
    await recorder.still(page, seconds);
  };
  const commands = [
    { argv: ["verlato", "draft", "preview", "--from-latest-tag", "--version", "v1.1.0"], hold: 3.6 },
    { argv: ["verlato", "draft", "apply", "--from-latest-tag", "--version", "v1.1.0", "--target", "changelog"], hold: 1.6 },
    { argv: ["git", "status", "--short"], hold: 3.2 },
  ];
  await show(`${prompt}█`, 0.8);
  for (const { argv, hold } of commands) {
    const line = argv.join(" ");
    for (let length = 3; length < line.length + 3; length += 3) {
      await show([...done, `${prompt}${escapeHtml(line.slice(0, length))}█`].join("\n"), 0.06);
    }
    const result = spawnSync(argv[0], argv.slice(1), { cwd: repo, encoding: "utf8", env: { ...process.env, COLUMNS: "96" } });
    if (result.status !== 0) throw new Error(`${line} failed: ${result.stderr}`);
    const text = result.stdout.replace(/\s+$/, "").split(`${repo}/`).join("");
    done.push(`${prompt}${escapeHtml(line)}`, text.includes("\x1b[") ? ansiToHtml(text) : highlight(escapeHtml(text)));
    await show([...done, `${prompt}█`].join("\n"), hold);
  }
  recorder.write(target, 900);
  await page.close();
}

async function main() {
  const argv = process.argv.slice(2);
  const option = (name, fallback) => (argv.includes(name) ? path.resolve(argv[argv.indexOf(name) + 1]) : fallback);
  const repo = option("--repo");
  if (!repo) throw new Error("--repo DIR is required");
  const out = option("--out", path.join(ROOT, "docs", "assets", "recordings"));
  fs.mkdirSync(out, { recursive: true });
  const { chromium } = require("playwright");
  const browser = await chromium.launch();
  await recordCli(browser, repo, path.join(out, "cli-draft.gif"));
  // The CLI run wrote the changelog and cached its commit reviews; the editor recording starts
  // without them, so it shows the progress of a first draft.
  for (const name of ["CHANGELOG.md", ".verlato_semantic_cache.json"]) fs.rmSync(path.join(repo, name), { force: true });
  await recordWorkflow(browser, repo, path.join(out, "vscode-workflow.gif"));
  await browser.close();
}

main().then(() => process.exit(0), (error) => {
  console.error(error);
  process.exit(1);
});
