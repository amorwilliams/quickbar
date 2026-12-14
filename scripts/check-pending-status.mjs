#!/usr/bin/env node
/**
 * Headless check: pending status copy during start/stop must win over stale
 * probe results (e.g. refresh returning old「运行中」while switch is in flight).
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "node:http";
import { spawnSync } from "node:child_process";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const appJs = readFileSync(join(root, "ui/app.js"), "utf8");

function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

// --- Unit: extract and eval the pure helpers from app.js ---
const helpersSrc = (() => {
  const start = appJs.indexOf("function statusClass");
  const end = appJs.indexOf("/** Shorten long model");
  assert(start >= 0 && end > start, "could not locate status helpers in app.js");
  return appJs.slice(start, end);
})();

const helpers = {};
new Function(
  "exports",
  `${helpersSrc}
  exports.statusClass = statusClass;
  exports.progressStatus = progressStatus;
  exports.shortStatus = shortStatus;
`
)(helpers);

const { progressStatus, shortStatus, statusClass } = helpers;

const runningTool = {
  status: {
    kind: "running",
    label: "运行中",
    model: "local/qwen4-35b-a3b",
    detail: "local/qwen4-35b-a3b · 1024K ctx · 26.3 GB",
  },
};
const stoppedTool = {
  status: { kind: "stopped", label: "已停止" },
};

// Switch while already running → 切换中…
{
  const p = progressStatus(runningTool, "start:qwen3.8-27b-q8");
  assert(p?.text === "切换中…", `expected 切换中… got ${p?.text}`);
  assert(p?.kind === "pending", "pending kind");
  assert(statusClass(p.kind) === "pending", "pending class");
  assert(p.title.includes("切换中"), `title should be pending: ${p.title}`);
  assert(!p.title.includes("运行中"), `title must not keep 运行中: ${p.title}`);
}

// Start from stopped → 启动中…
{
  const p = progressStatus(stoppedTool, "start:qwen4-35b-a3b");
  assert(p?.text === "启动中…", `expected 启动中… got ${p?.text}`);
}

// Stop in flight → 停止中…
{
  const p = progressStatus(runningTool, "stop");
  assert(p?.text === "停止中…", `expected 停止中… got ${p?.text}`);
}

// Render decision: loading map beats stale shortStatus from refresh
function displayedStatus(tool, loadingKey) {
  const progress = progressStatus(tool, loadingKey);
  return {
    text: progress ? progress.text : shortStatus(tool),
    title: progress
      ? progress.title
      : tool.status?.detail
        ? `${tool.status.label || ""} · ${tool.status.detail}`
        : tool.status?.label || shortStatus(tool),
    dot: progress ? progress.kind : tool.status?.kind,
  };
}

{
  const mid = displayedStatus(runningTool, "start:qwen3.8-27b-q8");
  assert(mid.text === "切换中…", "mid-action text");
  assert(mid.dot === "pending", "mid-action dot");
  // Stale probe still says qwen4 running — must not surface
  assert(shortStatus(runningTool).includes("qwen4"), "precondition: stale shortStatus");
  assert(!mid.text.includes("qwen4"), "must not show stale model during switch");
}

{
  const doneTool = {
    status: {
      kind: "running",
      label: "运行中",
      model: "local/qwen3.8-27b-q8",
      detail: "local/qwen3.8-27b-q8 · 1024K ctx · 26.3 GB",
    },
  };
  const after = displayedStatus(doneTool, null);
  assert(after.text.includes("qwen3.8"), `final status got ${after.text}`);
  assert(after.dot === "running", "final dot running");
}

console.log("PASS unit: pending status beats stale running probe");

// --- DOM: serve preview-async.html and drive with Playwright if available ---
async function domCheck() {
  let playwright;
  try {
    playwright = await import("playwright");
  } catch {
    try {
      const r = spawnSync(
        "npm",
        ["install", "--no-save", "--no-package-lock", "playwright-core"],
        { cwd: root, encoding: "utf8" }
      );
      if (r.status !== 0) {
        console.log("SKIP dom: playwright unavailable");
        return;
      }
      playwright = await import(
        join(root, "node_modules/playwright-core/index.mjs")
      ).catch(() => import(join(root, "node_modules/playwright-core")));
    } catch {
      console.log("SKIP dom: playwright unavailable");
      return;
    }
  }

  const mime = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
  };
  const server = createServer((req, res) => {
    const rel = (req.url || "/").split("?")[0];
    const file =
      rel === "/"
        ? join(root, "ui/preview-async.html")
        : join(root, "ui", rel.replace(/^\//, ""));
    try {
      const body = readFileSync(file);
      const ext = file.slice(file.lastIndexOf("."));
      res.writeHead(200, { "Content-Type": mime[ext] || "text/plain" });
      res.end(body);
    } catch {
      res.writeHead(404);
      res.end("missing");
    }
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const { port } = server.address();

  const browserType =
    playwright.chromium ||
    playwright.firefox ||
    playwright.webkit;
  if (!browserType) {
    server.close();
    console.log("SKIP dom: no browser type");
    return;
  }

  let browser;
  try {
    browser = await browserType.launch({ headless: true });
  } catch (err) {
    server.close();
    console.log("SKIP dom: launch failed — " + err.message);
    return;
  }

  const page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${port}/preview-async.html`, {
    waitUntil: "domcontentloaded",
  });
  await page.waitForFunction(
    () => window.__CHECK__?.result && window.__CHECK__.result !== "RUNNING",
    null,
    { timeout: 8000 }
  );
  const check = await page.evaluate(() => window.__CHECK__);
  await browser.close();
  server.close();

  assert(
    String(check.result).startsWith("PASS"),
    "dom check failed: " + JSON.stringify(check)
  );
  console.log("PASS dom: " + check.result);
}

await domCheck();
console.log("ALL CHECKS OK");
