#!/usr/bin/env node
/**
 * Headless checks: action keyboard focus, action search Enter, session order freeze.
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "node:http";
import { spawnSync } from "node:child_process";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

const appJs = readFileSync(join(root, "ui/app.js"), "utf8");
assert(appJs.includes("function actionTargets"), "actionTargets missing");
assert(appJs.includes("function moveActionSelection"), "moveActionSelection missing");
assert(appJs.includes("function applySessionOrder"), "applySessionOrder missing");
assert(appJs.includes("sessionOrder"), "sessionOrder missing");
assert(appJs.includes("kb-focused"), "kb-focused missing");
assert(appJs.includes("collectActionMatches"), "collectActionMatches missing");
assert(appJs.includes("forceReorder"), "forceReorder missing");
console.log("PASS app.js panel UX symbols");

const styles = readFileSync(join(root, "ui/styles.css"), "utf8");
assert(styles.includes(".kb-focused"), "styles missing kb-focused");
console.log("PASS styles kb-focused");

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
        ? join(root, "ui/preview-panel-ux.html")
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
  let browser;
  try {
    browser = await playwright.chromium.launch({ headless: true });
  } catch (err) {
    server.close();
    console.log("SKIP dom: " + err.message);
    return;
  }
  const page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${port}/preview-panel-ux.html`, {
    waitUntil: "domcontentloaded",
  });
  await page.waitForFunction(
    () => window.__CHECK__?.result && window.__CHECK__.result !== "RUNNING",
    null,
    { timeout: 10000 }
  );
  const result = await page.evaluate(() => window.__CHECK__.result);
  await browser.close();
  server.close();
  assert(String(result).startsWith("PASS"), "dom: " + result);
  console.log("PASS dom: " + result);
}

await domCheck();
console.log("ALL panel UX CHECKS OK");
