#!/usr/bin/env node
/**
 * Spotlight 0.4.0 static + Playwright checks (pure chrome, tabs, screenshots).
 */
import {
  readFileSync,
  existsSync,
  createReadStream,
  statSync,
  mkdirSync,
} from "node:fs";
import { dirname, join, extname } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "node:http";
import { spawnSync } from "node:child_process";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}
function read(rel) {
  return readFileSync(join(root, rel), "utf8");
}

assert(read("package.json").includes('"version": "0.4.0"'), "package 0.4.0");
assert(read("src-tauri/tauri.conf.json").includes('"version": "0.4.0"'), "tauri 0.4.0");
assert(read("src-tauri/tauri.conf.json").includes('"label": "spotlight"'), "spotlight label");
assert(!read("src-tauri/tauri.conf.json").includes('"label": "panel"'), "old panel label removed");
assert(!read("src-tauri/tauri.conf.json").includes('"label": "creator"'), "creator window removed");
assert(
  read("src-tauri/src/lib.rs").includes("toggle_spotlight") ||
    read("src-tauri/src/lib.rs").includes("open_spotlight_tab"),
  "spotlight toggle"
);
assert(read("src-tauri/src/commands/panel.rs").includes("open_spotlight_tab"), "open_spotlight_tab cmd");
assert(read("web/src/panel/App.svelte").includes("tab-tools"), "tools tab");
assert(read("web/src/panel/App.svelte").includes("tab-create"), "create tab");
assert(read("web/src/panel/App.svelte").includes("tab-history"), "history tab");
assert(read("web/src/panel/App.svelte").includes("ai-create-cta"), "AI create CTA");
assert(!existsSync(join(root, "web/src/panel/components/Titlebar.svelte")), "no Titlebar.svelte");
assert(!read("web/src/panel/App.svelte").includes("Titlebar"), "App has no Titlebar");
assert(read("web/src/panel/App.svelte").includes("SearchBar"), "hero SearchBar");
assert(read("web/src/panel/components/Footer.svelte").includes("btn-settings"), "footer settings");
assert(read("web/src/panel/components/Footer.svelte").includes("btn-wizard"), "footer wizard");
assert(
  read("src-tauri/tauri.conf.json").includes('"transparent": true'),
  "spotlight transparent for vibrancy"
);
assert(
  read("src-tauri/src/lib.rs").includes("apply_spotlight_vibrancy") ||
    read("src-tauri/Cargo.toml").includes("window-vibrancy"),
  "vibrancy wiring"
);
assert(existsSync(join(root, "web/src/panel/components/HistoryTab.svelte")), "HistoryTab");
assert(existsSync(join(root, "web/src/panel/components/CreateTab.svelte")), "CreateTab");
assert(read("CHANGELOG.md").includes("纯 Spotlight"), "CHANGELOG pure chrome");
assert(read("docs/DECISIONS.md").includes("纯 Spotlight"), "DECISIONS pure chrome");
console.log("PASS spotlight static symbols + pure chrome");

const distIndex = join(root, "web/dist/index.html");
if (!existsSync(distIndex)) {
  console.log("web/dist missing — building web…");
  const b = spawnSync("npm", ["run", "build:web"], { cwd: root, stdio: "inherit" });
  assert(b.status === 0, "build:web failed");
}

let playwright;
try {
  playwright = await import("playwright");
} catch (err) {
  throw new Error(`playwright missing: ${err?.message || err}`);
}

const mime = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".svg": "image/svg+xml",
  ".json": "application/json",
};
const distRoot = join(root, "web/dist");
const server = createServer((req, res) => {
  let url = (req.url || "/").split("?")[0];
  if (url === "/") url = "/index.html";
  const file = join(distRoot, url.replace(/^\//, ""));
  try {
    if (!statSync(file).isFile()) throw new Error("nf");
    res.writeHead(200, { "Content-Type": mime[extname(file)] || "application/octet-stream" });
    createReadStream(file).pipe(res);
  } catch {
    res.writeHead(404);
    res.end("nf");
  }
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const { port } = server.address();
const base = `http://127.0.0.1:${port}`;
const shotDir = join(root, "tmp", "spotlight-chrome");
mkdirSync(shotDir, { recursive: true });

let browser;
try {
  browser = await playwright.chromium.launch({ headless: true });
  const page = await browser.newPage({ viewport: { width: 720, height: 640 } });
  await page.addInitScript(() => {
    window.__QUICKBAR_MOCK_INVOKE__ = async (cmd) => {
      if (cmd === "list_tools") return [];
      if (cmd === "get_tool_status") return [];
      if (cmd === "get_app_version") return "0.4.0";
      if (cmd === "get_theme")
        return { preference: "dark", preferenceId: "dark", resolved: "dark" };
      if (cmd === "get_creator_bootstrap")
        return {
          providers: [{ id: "pi", displayName: "Pi", available: false, hints: [] }],
          defaultProvider: "pi",
          draft: null,
          examplePrompts: [],
          defaultTimeoutSecs: 180,
          creatorShortcutDefault: "CommandOrControl+Shift+K",
        };
      if (cmd === "get_creator_providers") return [];
      if (cmd === "get_creator_draft") return null;
      if (cmd === "get_audit_tail") return [];
      return null;
    };
  });
  await page.goto(`${base}/index.html`, { waitUntil: "networkidle" });
  await page.waitForSelector('[data-testid="spotlight-tabs"]');
  assert(
    (await page.locator('[data-testid="titlebar"]').count()) === 0,
    "dom must not have titlebar"
  );
  assert(
    (await page.locator('[data-testid="search-input"]').count()) === 1,
    "hero search required"
  );
  assert(
    (await page.locator('[data-testid="footer-actions"]').count()) === 1,
    "footer actions required"
  );

  await page.screenshot({
    path: join(shotDir, "tab-tools.png"),
    fullPage: true,
  });

  await page.click('[data-testid="tab-create"]');
  await page.waitForSelector('[data-testid="create-pane"]');
  await page.screenshot({
    path: join(shotDir, "tab-create.png"),
    fullPage: true,
  });

  await page.click('[data-testid="tab-history"]');
  await page.waitForSelector('[data-testid="history-tab"]');
  await page.screenshot({
    path: join(shotDir, "tab-history.png"),
    fullPage: true,
  });

  await page.click('[data-testid="tab-tools"]');
  await page.keyboard.press("Meta+2");
  await page.waitForSelector('[data-testid="create-pane"]');
  await page.keyboard.press("Escape");
  await page.waitForSelector('[data-testid="tool-list"]');
  console.log(`PASS dom: pure spotlight chrome + tabs (shots → ${shotDir})`);
} finally {
  if (browser) await browser.close();
  server.close();
}

console.log("ALL spotlight CHECKS OK");
