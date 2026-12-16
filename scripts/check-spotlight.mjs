#!/usr/bin/env node
/**
 * Spotlight: collapsed search → action results → full tabs.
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
assert(read("src-tauri/tauri.conf.json").includes('"label": "spotlight"'), "spotlight label");
assert(!existsSync(join(root, "web/src/panel/components/Titlebar.svelte")), "no Titlebar");
assert(read("web/src/panel/App.svelte").includes('data-mode={shellMode}'), "shell mode");
assert(read("web/src/panel/App.svelte").includes("spotlight-hints"), "collapsed hints");
assert(read("web/src/panel/lib/actionSearch.ts").includes("rankActionMatches"), "rankActionMatches");
assert(read("web/src/panel/lib/actionSearch.ts").includes("shouldShowAiCreate"), "ai create heuristic");
assert(read("web/src/panel/lib/searchHistory.ts").includes("pushActionHistory"), "pushActionHistory");
assert(read("web/src/panel/store.svelte.ts").includes("create_tool"), "create_tool mapping");
assert(read("web/src/panel/store.svelte.ts").includes("fill_args"), "fill_args mapping");
assert(read("web/src/panel/store.svelte.ts").includes("suggest_cancel"), "suggest_cancel on clear");
assert(read("src-tauri/src/core/suggest/splash.rs").includes("suggestion-system.md"), "prompt file");
assert(!read("src-tauri/src/core/suggest/splash.rs").includes("DEFAULT_SYSTEM"), "no DEFAULT_SYSTEM");
assert(read("src-tauri/src/core/suggest/gate.rs").includes("SuggestGate"), "SuggestGate");
assert(read("src-tauri/src/commands/tools.rs").includes("suggest_cancel"), "suggest_cancel command");
assert(read("src-tauri/src/commands/panel.rs").includes("MIN_H: f64 = 64"), "MIN_H 64");
assert(read("docs/DECISIONS.md").includes("动作级") || read("docs/DECISIONS.md").includes("折叠"), "DECISIONS search");
console.log("PASS spotlight static collapsed + action search");

const distIndex = join(root, "web/dist/index.html");
if (!existsSync(distIndex)) {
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

const mockTools = [
  {
    id: "system",
    name: "系统",
    group: "系统",
    pinned: true,
    usage_score: 10,
    status: { kind: "stopped", label: "已停止" },
    actions: [
      { id: "mute", label: "静音" },
      { id: "unmute", label: "取消静音" },
    ],
    models: [],
  },
  {
    id: "splash",
    name: "Splash",
    group: "AI",
    pinned: false,
    usage_score: 5,
    status: { kind: "stopped" },
    actions: [{ id: "stop", label: "停止" }],
    models: [
      { id: "qwen3.8", label: "Qwen3.8" },
      { id: "qwen4", label: "Qwen4" },
    ],
  },
  {
    id: "links",
    name: "链接",
    group: "链接",
    usage_score: 2,
    status: { kind: "stopped" },
    actions: [
      { id: "github", label: "GitHub" },
      { id: "terminal", label: "Terminal" },
    ],
    models: [],
  },
];

let browser;
try {
  browser = await playwright.chromium.launch({ headless: true });
  const page = await browser.newPage({ viewport: { width: 720, height: 800 } });
  const invokes = [];
  await page.addInitScript((tools) => {
    window.__QUICKBAR_RESIZE_LOG__ = [];
    window.__QUICKBAR_ON_RESIZE_PANEL__ = (p) => {
      window.__QUICKBAR_RESIZE_LOG__.push(p);
    };
    window.__QUICKBAR_MOCK_INVOKE__ = async (cmd, args) => {
      window.__QUICKBAR_INVOKES__ = window.__QUICKBAR_INVOKES__ || [];
      window.__QUICKBAR_INVOKES__.push({ cmd, args });
      if (cmd === "list_tools") return tools;
      if (cmd === "search_tools") {
        // Let the panel fall back to local ranking when mock returns null.
        return null;
      }
      if (cmd === "suggest_tools") return [];
      if (cmd === "suggest_cancel") return null;
      if (cmd === "get_ai_suggestions") return "off";
      if (cmd === "suggestion_status")
        return { id: "off", displayName: "关闭", available: true };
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
      if (cmd === "run_tool_action") return { ok: true };
      if (cmd === "hide_panel") return null;
      if (cmd === "resize_panel") return null;
      return null;
    };
  }, mockTools);

  await page.goto(`${base}/index.html`, { waitUntil: "networkidle" });
  await page.waitForSelector('[data-testid="panel-shell"]');

  // --- collapsed ---
  assert((await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "collapsed", "initial collapsed");
  assert((await page.locator('[data-testid="spotlight-hints"]').count()) === 1, "hints visible");
  assert((await page.locator('[data-testid="spotlight-tabs"]').count()) === 0, "no tabs collapsed");
  assert((await page.locator('[data-testid="tool-list"]').count()) === 0, "no tool list collapsed");
  assert((await page.locator('[data-testid="action-results"]').count()) === 0, "no results collapsed");
  const measured = await page.evaluate(() => window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 999);
  assert(measured < 120, `collapsed measurePanelHeight should be short, got ${measured}`);
  assert(
    (await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "collapsed",
    "still collapsed"
  );
  await page.screenshot({ path: join(shotDir, "collapsed.png") });

  // --- history + ghost Tab ---
  await page.evaluate(() => {
    const ui = window.__QUICKBAR_UI__;
    ui.pushActionHistory?.({ toolId: "system", actionId: "mute", label: "静音" });
  });
  await page.fill('[data-testid="search-input"]', "静");
  await page.waitForSelector('[data-testid="search-ghost"]');
  const ghostText = await page.locator('[data-testid="search-ghost"]').innerText();
  assert(ghostText.includes("音"), `ghost should complete 静→静音, got "${ghostText}"`);
  await page.keyboard.press("Tab");
  const afterTab = await page.inputValue('[data-testid="search-input"]');
  assert(afterTab === "静音", `Tab accepts ghost to 静音, got "${afterTab}"`);
  // Reset shell (Tab may move focus; Esc returns to collapsed search).
  await page.keyboard.press("Escape");
  await page.waitForSelector('[data-testid="spotlight-hints"]');

  // --- type 静音 (re-assert Enter path) ---
  await page.fill('[data-testid="search-input"]', "静音");
  await page.waitForSelector('[data-testid="action-results"]');
  assert((await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "results", "results mode");
  const muteRow = page.locator('[data-testid="action-result"][data-action-id="mute"]');
  await muteRow.waitFor();
  await page.keyboard.press("Enter");
  await page.waitForTimeout(50);
  const afterMute = await page.evaluate(() => window.__QUICKBAR_INVOKES__ || []);
  assert(
    afterMute.some(
      (x) =>
        x.cmd === "run_tool_action" &&
        (x.args?.actionId === "mute" ||
          JSON.stringify(x.args || {}).includes("mute"))
    ),
    `Enter mute should run_tool_action, got ${JSON.stringify(afterMute.slice(-5))}`
  );
  const hist = await page.evaluate(() => window.__QUICKBAR_UI__?.loadSearchHistory?.() || []);
  assert(
    hist.some((h) => String(h).includes("静音") || String(h).includes("system/mute")),
    `action history recorded, got ${JSON.stringify(hist.slice(0, 5))}`
  );

  // --- qwen model ---
  await page.fill('[data-testid="search-input"]', "qwen");
  await page.waitForSelector('[data-testid="action-result"]');
  const qwenHit = await page.locator('[data-testid="action-result"]').filter({ hasText: /Qwen/i }).first();
  await qwenHit.waitFor();
  await page.screenshot({ path: join(shotDir, "results-qwen.png") });

  // --- github ---
  await page.fill('[data-testid="search-input"]', "github");
  await page.waitForSelector('[data-testid="action-result"][data-action-id="github"]');

  // --- no match → AI create ---
  await page.fill('[data-testid="search-input"]', "帮我做一个清理缓存的工具");
  await page.waitForSelector('[data-testid="ai-create-cta"]');
  await page.click('[data-testid="ai-create-cta"]');
  await page.waitForSelector('[data-testid="create-pane"]');
  assert((await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "full", "full after AI");
  const promptVal = await page.locator("textarea, [data-testid='creator-prompt']").first().inputValue().catch(() => "");
  // CreateTab may use contenteditable or bound store — check creator store via DOM text
  const createText = await page.locator('[data-testid="create-pane"]').innerText();
  assert(createText.includes("清理") || promptVal.includes("清理"), "create prefills query");

  // --- Esc layers: full → collapsed ---
  await page.keyboard.press("Escape");
  await page.waitForSelector('[data-testid="spotlight-hints"]');
  assert((await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "collapsed", "esc to collapsed");

  // --- ⌘1 full tools ---
  await page.keyboard.press("Meta+1");
  await page.waitForSelector('[data-testid="tool-list"]');
  assert((await page.locator('[data-testid="spotlight-tabs"]').count()) === 1, "tabs in full");

  // --- ⌘3 history ---
  await page.keyboard.press("Meta+3");
  await page.waitForSelector('[data-testid="history-tab"]');

  // --- ↓ from collapsed ---
  await page.keyboard.press("Escape");
  await page.waitForSelector('[data-testid="spotlight-hints"]');
  await page.keyboard.press("ArrowDown");
  await page.waitForSelector('[data-testid="tool-list"]');

  // resize log present
  const resizeLog = await page.evaluate(() => window.__QUICKBAR_RESIZE_LOG__ || []);
  assert(resizeLog.length >= 1, "resize_panel sync called");

  await page.screenshot({ path: join(shotDir, "full-tools.png") });
  console.log(`PASS dom: collapsed/results/full + actions (shots → ${shotDir})`);
} finally {
  if (browser) await browser.close();
  server.close();
}

console.log("ALL spotlight CHECKS OK");
