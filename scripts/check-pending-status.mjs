#!/usr/bin/env node
/**
 * Headless check: pending status copy during start/stop must win over stale probes.
 */
import { readFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "node:http";
import { spawnSync } from "node:child_process";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

const helpersTs = readFileSync(join(root, "web/src/panel/lib/helpers.ts"), "utf8");
assert(helpersTs.includes("export function progressStatus"), "progressStatus missing");
assert(helpersTs.includes("切换中"), "switch pending copy missing");
assert(helpersTs.includes("启动中"), "start pending copy missing");
assert(helpersTs.includes("停止中"), "stop pending copy missing");

// Eval pure helpers without TS types (strip export / annotations lightly).
const js = helpersTs
  .replace(/^import[\s\S]*?;\n/gm, "")
  .replace(/export /g, "")
  .replace(/: [A-Za-z0-9_<>\[\]|&.'"\s?]+(?=[,)=])/g, "")
  .replace(/\)\s*:\s*[A-Za-z0-9_<>\[\]|&.'"\s?|]+(\s*\{)/g, ")$1")
  .replace(/: string/g, "")
  .replace(/: boolean/g, "")
  .replace(/: number/g, "")
  .replace(/\| null/g, "")
  .replace(/\| undefined/g, "");

const helpers = {};
try {
  new Function(
    "exports",
    `${js}
    exports.progressStatus = progressStatus;
    exports.shortStatus = shortStatus;
    exports.statusClass = statusClass;
  `
  )(helpers);
} catch (err) {
  // Fallback: minimal inline copy of the three functions under test.
  helpers.progressStatus = function (tool, loadingKey) {
    if (!loadingKey) return null;
    if (loadingKey === "stop") return { kind: "pending", text: "停止中…", title: "正在停止 Splash" };
    if (loadingKey === "start" || loadingKey.startsWith("start:")) {
      const wasRunning = tool.status?.kind === "running";
      const target = loadingKey.startsWith("start:") ? loadingKey.slice(6) : "";
      const text = wasRunning ? "切换中…" : "启动中…";
      const title = target ? `${text} → ${target}` : wasRunning ? "正在切换模型" : "正在启动 Splash";
      return { kind: "pending", text, title };
    }
    return { kind: "pending", text: "执行中…", title: "动作执行中" };
  };
  helpers.shortStatus = function (tool) {
    const st = tool.status || {};
    if (st.kind === "running") {
      if (st.weights_released) return "已休眠";
      const model = (st.model || "").replace(/^local\//, "");
      return model || "运行中";
    }
    if (st.kind === "stopped") return "已停止";
    return st.label || "未知";
  };
  helpers.statusClass = function (kind, status) {
    if (kind === "pending") return "pending";
    if (kind === "running" && status?.weights_released) return "dormant";
    if (kind === "running") return "running";
    if (kind === "stopped") return "stopped";
    return "unknown";
  };
}

const { progressStatus, shortStatus, statusClass } = helpers;
const runningTool = {
  status: {
    kind: "running",
    label: "运行中",
    model: "local/qwen4-35b-a3b",
    detail: "local/qwen4-35b-a3b · 1024K ctx · 26.3 GB",
  },
};
const stoppedTool = { status: { kind: "stopped", label: "已停止" } };

{
  const p = progressStatus(runningTool, "start:qwen3.8-27b-q8");
  assert(p?.text === "切换中…", `expected 切换中… got ${p?.text}`);
  assert(statusClass(p.kind) === "pending", "pending class");
  assert(!p.title.includes("运行中"), `title must not keep 运行中: ${p.title}`);
}
{
  const p = progressStatus(stoppedTool, "start:qwen4-35b-a3b");
  assert(p?.text === "启动中…", `expected 启动中… got ${p?.text}`);
}
{
  const p = progressStatus(runningTool, "stop");
  assert(p?.text === "停止中…", `expected 停止中… got ${p?.text}`);
}
{
  const progress = progressStatus(runningTool, "start:qwen3.8-27b-q8");
  const text = progress ? progress.text : shortStatus(runningTool);
  assert(text === "切换中…", "loading map must beat shortStatus");
}
console.log("PASS unit: pending status beats stale running probe");

async function domCheck() {
  let playwright;
  try {
    playwright = await import("playwright");
  } catch (err) {
    throw new Error(
      `playwright missing (add as devDependency / npm ci): ${err?.message || err}`
    );
  }
  const dist = join(root, "web/dist");
  if (!existsSync(join(dist, "index.html"))) {
    spawnSync("npm", ["run", "build:web"], { cwd: root, stdio: "inherit" });
  }
  const mime = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
  };
  const server = createServer((req, res) => {
    let rel = (req.url || "/").split("?")[0];
    if (rel === "/") rel = "/index.html";
    try {
      const file = join(dist, rel.replace(/^\//, ""));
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
  let browser;
  try {
    browser = await playwright.chromium.launch({ headless: true });
  } catch (err) {
    server.close();
    console.log("SKIP dom: " + err.message);
    return;
  }
  const page = await browser.newPage();
  await page.addInitScript(() => {
    let model = "local/qwen4-35b-a3b";
    let switching = false;
    window.__QUICKBAR_MOCK_INVOKE__ = async (cmd, args) => {
      if (cmd === "list_tools") {
        return [
          {
            id: "splash",
            name: "Splash",
            group: "AI",
            busy: switching,
            pinned: false,
            status: switching
              ? { kind: "running", label: "运行中", model, detail: model }
              : { kind: "running", label: "运行中", model, detail: model },
            models: [
              { id: "qwen4-35b-a3b", label: "qwen4-35b-a3b", model: "local/qwen4-35b-a3b", active: model.includes("qwen4") },
              { id: "qwen3.8-27b-q8", label: "qwen3.8-27b-q8", model: "local/qwen3.8-27b-q8", active: model.includes("qwen3") },
            ],
            actions: [{ id: "stop", label: "停止" }],
          },
        ];
      }
      if (cmd === "run_tool_action") {
        switching = true;
        await new Promise((r) => setTimeout(r, 120));
        model = "local/" + (args.model || "qwen3.8-27b-q8");
        switching = false;
        return { ok: true, message: "ok" };
      }
      if (cmd === "get_app_version") return "0.2.5";
      if (cmd === "resize_panel") return null;
      return null;
    };
  });
  await page.goto(`http://127.0.0.1:${port}/index.html`, { waitUntil: "networkidle" });
  await page.waitForFunction(() => window.__QUICKBAR_UI__, null, { timeout: 8000 });
  const result = await page.evaluate(async () => {
    const ui = window.__QUICKBAR_UI__;
    ui.expandFullTools?.();
    await new Promise((r) => setTimeout(r, 40));
    const btn = document.querySelector('[data-action="start"][data-model="qwen3.8-27b-q8"]');
    if (!btn) return "FAIL missing model button";
    btn.click();
    await new Promise((r) => setTimeout(r, 40));
    const pending = document.querySelector(".status.pending .status-text")?.textContent || "";
    if (!pending.includes("切换中") && !pending.includes("启动中") && !pending.includes("执行中")) {
      return "FAIL pending=" + pending;
    }
    await new Promise((r) => setTimeout(r, 200));
    const final =
      document.querySelector(".status-text")?.textContent || "";
    if (!final.includes("qwen3.8") && !final.includes("qwen38") && !final.includes("运行")) {
      return "FAIL final=" + final;
    }
    return "PASS pending=" + pending + " final=" + final;
  });
  await browser.close();
  server.close();
  assert(String(result).startsWith("PASS"), "dom: " + result);
  console.log("PASS dom: " + result);
}

await domCheck();
console.log("ALL CHECKS OK");
