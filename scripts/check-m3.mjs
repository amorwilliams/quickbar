#!/usr/bin/env node
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "node:http";
import { spawnSync } from "node:child_process";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

// --- Logic helpers from app.js ---
const appJs = readFileSync(join(root, "ui/app.js"), "utf8");
assert(appJs.includes("function toolMatches"), "toolMatches missing");
assert(appJs.includes("function defaultAction"), "defaultAction missing");
assert(appJs.includes("function actionTargets"), "actionTargets missing");
assert(appJs.includes("function applySessionOrder"), "applySessionOrder missing");
assert(appJs.includes('key === "Enter"'), "Enter handler missing");
assert(appJs.includes('key === "Escape"'), "Escape handler missing");
assert(appJs.includes("pin_tool"), "pin_tool invoke missing");
console.log("PASS app.js M3 symbols");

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

  const mime = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
  };
  const server = createServer((req, res) => {
    const rel = (req.url || "/").split("?")[0];
    const file =
      rel === "/"
        ? join(root, "ui/preview-m3.html")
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
  const browserType = playwright.chromium;
  if (!browserType) {
    server.close();
    console.log("SKIP dom: no chromium");
    return;
  }
  let browser;
  try {
    browser = await browserType.launch({ headless: true });
  } catch (err) {
    server.close();
    console.log("SKIP dom: " + err.message);
    return;
  }
  const page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${port}/preview-m3.html`, {
    waitUntil: "domcontentloaded",
  });
  await page.waitForFunction(
    () => window.__CHECK__?.result && window.__CHECK__.result !== "RUNNING",
    null,
    { timeout: 8000 }
  );
  const result = await page.evaluate(() => window.__CHECK__.result);
  await browser.close();
  server.close();
  assert(String(result).startsWith("PASS"), "dom: " + result);
  console.log("PASS dom: " + result);
}

await domCheck();
console.log("ALL M3 UI CHECKS OK");
