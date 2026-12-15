#!/usr/bin/env node
/**
 * Headless checks: action keyboard focus, collapse/groups, session freeze, resize, scrollbars.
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
assert(appJs.includes("groupToolsInOrder"), "groupToolsInOrder missing");
assert(appJs.includes("setToolExpanded"), "setToolExpanded missing");
assert(appJs.includes("schedulePanelResize"), "schedulePanelResize missing");
assert(appJs.includes("resize_panel"), "resize_panel invoke missing");
assert(appJs.includes("quickbar.toolExpanded"), "toolExpanded storage key missing");
console.log("PASS app.js panel UX symbols");

const styles = readFileSync(join(root, "ui/styles.css"), "utf8");
assert(styles.includes(".kb-focused"), "styles missing kb-focused");
assert(styles.includes("scrollbar-width: thin"), "styles missing thin scrollbar");
assert(styles.includes("::-webkit-scrollbar"), "styles missing webkit scrollbar");
assert(styles.includes(".tool-group"), "styles missing tool-group");
assert(styles.includes(".tool.collapsed"), "styles missing tool.collapsed");
assert(
  !styles.includes("outline: 2px solid #6ee7b7"),
  "kb-focused should not use thick bright outline"
);
assert(
  styles.includes("rgba(110, 231, 183, 0.14)") ||
    styles.includes("rgba(110, 231, 183, 0.1"),
  "kb-focused should use soft accent fill"
);
assert(
  styles.includes("rgba(255, 255, 255, 0.035)") ||
    styles.includes("rgba(255, 255, 255, 0.03"),
  "kb-selected should use subtle background"
);
console.log("PASS styles collapse/groups/scrollbar/soft-focus");

assert(
  appJs.includes("if (inSearch) return") &&
    appJs.includes('ev.key === "ArrowLeft"') &&
    appJs.includes('ev.key === "ArrowRight"'),
  "search box should keep ←→ for caret (inSearch early return)"
);
assert(appJs.includes('ev.key === "Tab"'), "Tab should still cycle actions");
console.log("PASS keyboard ←→ vs Tab in search");

const settingsCss = readFileSync(join(root, "ui/settings.css"), "utf8");
assert(
  settingsCss.includes("scrollbar-width: thin") || styles.includes("scrollbar-width: thin"),
  "settings/panel missing thin scrollbar"
);
console.log("PASS settings scrollbar");

const indexHtml = readFileSync(join(root, "ui/index.html"), "utf8");
assert(indexHtml.includes("btn-expand-toggle"), "index missing expand toggle");

const rustLib = readFileSync(join(root, "src-tauri/src/lib.rs"), "utf8");
assert(rustLib.includes("fn resize_panel"), "lib.rs missing resize_panel");
assert(rustLib.includes("LogicalSize"), "lib.rs missing LogicalSize");

const yamlFiles = [
  ["tools/splash.yaml", "AI"],
  ["tools/system/tool.yaml", "系统"],
  ["tools/links/tool.yaml", "链接"],
  ["tools/test/tool.yaml", "测试"],
];
for (const [rel, group] of yamlFiles) {
  const y = readFileSync(join(root, rel), "utf8");
  assert(y.includes(`group: ${group}`), `${rel} missing group: ${group}`);
}
console.log("PASS builtin tool groups");

const registry = readFileSync(join(root, "src-tauri/src/core/registry.rs"), "utf8");
assert(registry.includes("pub group:"), "Tool missing group field");
const daemon = readFileSync(join(root, "src-tauri/src/core/daemon.rs"), "utf8");
assert(daemon.includes("pub group:"), "ToolView missing group field");
console.log("PASS Rust group field");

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
    { timeout: 15000 }
  );
  const result = await page.evaluate(() => window.__CHECK__.result);
  await browser.close();
  server.close();
  assert(String(result).startsWith("PASS"), "dom: " + result);
  console.log("PASS dom: " + result);
}

await domCheck();
console.log("ALL panel UX CHECKS OK");
