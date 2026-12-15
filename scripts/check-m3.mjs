#!/usr/bin/env node
import { readFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "node:http";
import { spawnSync } from "node:child_process";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

const helpers = readFileSync(join(root, "web/src/panel/lib/helpers.ts"), "utf8");
const store = readFileSync(join(root, "web/src/panel/store.svelte.ts"), "utf8");
assert(helpers.includes("toolMatches"), "toolMatches missing");
assert(helpers.includes("defaultAction"), "defaultAction missing");
assert(helpers.includes("actionTargets"), "actionTargets missing");
assert(helpers.includes("applySessionOrder"), "applySessionOrder missing");
assert(store.includes('ev.key === "Enter"'), "Enter handler missing");
assert(store.includes('ev.key === "Escape"'), "Escape handler missing");
assert(store.includes("pin_tool"), "pin_tool invoke missing");
console.log("PASS web panel M3 symbols");

async function domCheck() {
  let playwright;
  try {
    playwright = await import("playwright");
  } catch {
    try {
      spawnSync(
        "npm",
        ["install", "--no-save", "--no-package-lock", "playwright"],
        { cwd: root, encoding: "utf8", stdio: "ignore" }
      );
      playwright = await import(
        join(root, "node_modules/playwright/index.mjs")
      ).catch(() => import("playwright"));
    } catch {
      console.log("SKIP dom: playwright unavailable");
      return;
    }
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
    window.__QUICKBAR_MOCK_INVOKE__ = async (cmd, args) => {
      if (cmd === "list_tools") {
        return [
          {
            id: "a",
            name: "A",
            group: "G",
            pinned: false,
            usage_score: 1,
            status: { kind: "unknown", label: "-" },
            actions: [{ id: "run", label: "运行" }],
            models: [],
          },
          {
            id: "b",
            name: "B",
            group: "G",
            pinned: false,
            usage_score: 0,
            status: { kind: "unknown", label: "-" },
            actions: [{ id: "go", label: "Go" }],
            models: [],
          },
        ];
      }
      if (cmd === "run_tool_action") {
        window.__lastRun = args;
        return { ok: true, message: "ok" };
      }
      if (cmd === "pin_tool") {
        return [
          { id: "b", name: "B", group: "G", pinned: true, usage_score: 0, status: { kind: "unknown" }, actions: [{ id: "go", label: "Go" }], models: [] },
          { id: "a", name: "A", group: "G", pinned: false, usage_score: 1, status: { kind: "unknown" }, actions: [{ id: "run", label: "运行" }], models: [] },
        ];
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
    const search = document.getElementById("search-input");
    search.focus();
    ui.setSearch("Go");
    await new Promise((r) => setTimeout(r, 20));
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await new Promise((r) => setTimeout(r, 40));
    if (!window.__lastRun || window.__lastRun.actionId !== "go") {
      return "FAIL enter search " + JSON.stringify(window.__lastRun);
    }
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await new Promise((r) => setTimeout(r, 20));
    if (search.value) return "FAIL esc clear";
    const pin = document.querySelector('[data-testid="pin-b"]');
    pin?.click();
    await new Promise((r) => setTimeout(r, 40));
    const order = [...document.querySelectorAll("[data-tool-id]")].map((e) =>
      e.getAttribute("data-tool-id")
    );
    if (order[0] !== "b") return "FAIL pin order " + order;
    return "PASS pin+search+enter+esc";
  });
  await browser.close();
  server.close();
  assert(String(result).startsWith("PASS"), "dom: " + result);
  console.log("PASS dom: " + result);
}

await domCheck();
console.log("ALL M3 UI CHECKS OK");
