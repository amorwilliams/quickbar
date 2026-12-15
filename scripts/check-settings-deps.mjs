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

const html = readFileSync(join(root, "ui/settings.html"), "utf8");
const js = readFileSync(join(root, "ui/settings.js"), "utf8");
const css = readFileSync(join(root, "ui/settings.css"), "utf8");
assert(html.includes("用户工具"), "settings.html missing 用户工具 section");
assert(html.includes("btn-open-home-tools"), "open home tools button missing");
assert(html.includes("btn-open-data-tools"), "open data tools button missing");
assert(html.includes("依赖"), "settings.html missing 依赖 section");
assert(html.includes("btn-install-splash"), "install button missing");
assert(html.includes("btn-redeetect"), "redeetect button missing");
assert(html.includes("Pi 集成"), "settings.html missing Pi section");
assert(html.includes("btn-configure-pi"), "configure pi button missing");
assert(html.includes("权限 / 审计 / 日志"), "settings.html missing observe section");
assert(html.includes("btn-open-audit"), "open audit button missing");
assert(html.includes("btn-open-daemon-log"), "open daemon log button missing");
assert(html.includes("settings-tabs"), "settings.html missing tab nav");
assert(html.includes('data-tab="general"'), "settings.html missing general tab");
assert(html.includes('data-tab="maintain"'), "settings.html missing maintain tab");
assert(html.includes('data-panel="splash"'), "settings.html missing splash panel");
assert(js.includes("get_audit_tail"), "settings.js missing get_audit_tail");
assert(js.includes("get_metrics"), "settings.js missing get_metrics");
assert(js.includes("get_permissions_report"), "settings.js missing get_permissions_report");
assert(js.includes("refreshObserve"), "settings.js missing refreshObserve");
assert(js.includes("switchSettingsTab"), "settings.js missing switchSettingsTab");
assert(js.includes("get_tools_dirs"), "settings.js missing get_tools_dirs");
assert(
  ["btn-open-home-tools", "btn-install-splash", "btn-configure-pi", "btn-export-diag", "shortcut-input", "chk-autostart"].every(
    (id) => html.includes(`id="${id}"`)
  ),
  "settings.html lost required control ids"
);
assert(js.includes("open_user_tools_dir"), "settings.js missing open_user_tools_dir");
assert(js.includes("open_data_tools_dir"), "settings.js missing open_data_tools_dir");
assert(js.includes("get_deps_status"), "settings.js missing get_deps_status");
assert(js.includes("install_splash_dep"), "settings.js missing install_splash_dep");
assert(js.includes("applyDeps"), "settings.js missing applyDeps");
assert(js.includes("get_pi_status"), "settings.js missing get_pi_status");
assert(js.includes("configure_pi"), "settings.js missing configure_pi");
assert(js.includes("applyPiStatus"), "settings.js missing applyPiStatus");
assert(css.includes(".dep-row"), "settings.css missing dep styles");
assert(
  readFileSync(join(root, "ui/app.js"), "utf8").includes("打开设置安装 Splash"),
  "panel hint for missing splash missing"
);
console.log("PASS settings deps+pi symbols");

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
        ? join(root, "ui/preview-settings-deps.html")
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
  async function runPreview(name) {
    const page = await browser.newPage();
    await page.goto(`http://127.0.0.1:${port}/${name}`, {
      waitUntil: "domcontentloaded",
    });
    await page.waitForFunction(
      () => window.__CHECK__?.result && window.__CHECK__.result !== "RUNNING",
      null,
      { timeout: 8000 }
    );
    const result = await page.evaluate(() => window.__CHECK__.result);
    await page.close();
    assert(result === "OK", `${name}: ${result}`);
    console.log(`PASS ${name}`);
  }

  await runPreview("preview-settings-deps.html");
  await runPreview("preview-settings-pi.html");
  await browser.close();
  server.close();
}

await domCheck();
