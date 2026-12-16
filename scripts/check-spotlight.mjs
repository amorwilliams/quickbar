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
assert(!read("web/src/panel/App.svelte").includes("spotlight-hints"), "no collapsed hints");
assert(read("web/src/panel/App.svelte").includes("border-radius: 16px"), "body equal corner radius");
assert(read("web/src/panel/App.svelte").includes("@keyframes spotlight-pop"), "spotlight-pop keyframes");
assert(read("web/src/panel/App.svelte").includes("@keyframes spotlight-out"), "spotlight-out keyframes");
assert(read("web/src/panel/App.svelte").includes("is-entering"), "is-entering class");
assert(read("web/src/panel/App.svelte").includes("playSpotlightEnter"), "playSpotlightEnter on show");
assert(
  read("web/src/panel/store.svelte.ts").includes("schedulePanelResize") &&
    read("web/src/panel/store.svelte.ts").includes("marginTop") &&
    !/contentHeight\(results,\s*420\)/.test(read("web/src/panel/store.svelte.ts")),
  "results height remeasures with margins; no 420px artificial cap"
);
assert(
  read("web/src/panel/App.svelte").includes('data-testid="tools-empty"') &&
    read("web/src/panel/App.svelte").includes("tools-empty") &&
    read("web/src/panel/App.svelte").includes("emptyMatched"),
  "tools tab empty/no-match shell for intrinsic height"
);
assert(
  read("web/src/panel/store.svelte.ts").includes("ResizeObserver") &&
    read("web/src/panel/store.svelte.ts").includes("setResizeObservationTargets") &&
    read("web/src/panel/store.svelte.ts").includes("beginTabHeightHold") &&
    read("web/src/panel/store.svelte.ts").includes("releaseHold") &&
    !read("web/src/panel/store.svelte.ts").includes(", 640)"),
  "ResizeObserver remasure + tab height hold + no 640 pane cap"
);
assert(
  read("web/src/panel/App.svelte").includes("syncResizeObservation") &&
    read("web/src/panel/App.svelte").includes("beginTabHeightHold") &&
    read("web/src/panel/components/HistoryTab.svelte").includes("releaseHold") &&
    !read("web/src/panel/App.svelte").includes(
      "document.querySelector('[data-testid=\"spotlight-body\"]')"
    ),
  "tab hold + history release; do not observe spotlight-body box"
);
assert(read("web/src/panel/App.svelte").includes('listen("spotlight-shown"'), "enter tied to spotlight-shown");
assert(
  read("web/src/panel/App.svelte").includes('listen("spotlight-hidden"') &&
    read("web/src/panel/App.svelte").includes('listen("spotlight-prepare-show"') &&
    read("web/src/panel/App.svelte").includes("reveal_spotlight") &&
    read("web/src/panel/App.svelte").includes("is-preparing") &&
    read("web/src/panel/store.svelte.ts").includes("resetSpotlightSession"),
  "hide/prepare/reveal handshake + preparing frame"
);
assert(
  read("src-tauri/src/lib.rs").includes("spotlight-prepare-show") &&
    read("src-tauri/src/lib.rs").includes("reveal_spotlight_impl") &&
    read("src-tauri/src/lib.rs").includes("hide_spotlight") &&
    read("src-tauri/src/commands/panel.rs").includes("reveal_spotlight") &&
    read("src-tauri/tauri.conf.json").includes('"height": 72'),
  "native prepare/reveal + collapsed initial height 72"
);
assert(read("web/src/panel/App.svelte").includes("prefers-reduced-motion"), "respect reduced motion");
assert(read("web/src/panel/lib/actionSearch.ts").includes("rankActionMatches"), "rankActionMatches");
assert(read("web/src/panel/lib/actionSearch.ts").includes("shouldShowAiCreate"), "ai create heuristic");
assert(read("web/src/panel/lib/searchHistory.ts").includes("pushActionHistory"), "pushActionHistory");
assert(read("web/src/panel/store.svelte.ts").includes("create_tool"), "create_tool mapping");
assert(
  read("web/src/shared/tokens.css").includes("--cat-ai") &&
    read("web/src/shared/tokens.css").includes("--cat-create") &&
    read("web/src/shared/tokens.css").includes("--cat-cta") &&
    read("web/src/shared/tokens.css").includes("--cat-model") &&
    read("web/src/shared/tokens.css").includes("--cat-history") &&
    read("web/src/panel/components/ActionResults.svelte").includes('data-cat={cat}') &&
    read("web/src/panel/components/ActionResults.svelte").includes("AI 新建") &&
    read("web/src/panel/components/ActionResults.svelte").includes("AI 创建") &&
    read("web/src/panel/store.svelte.ts").includes("search_history") &&
    read("web/src/panel/store.svelte.ts").includes('source: "history"'),
  "result category tokens + ActionResults badges + spotlight history search"
);
assert(
  read("web/src/creator/creator.css").includes("flex: 0 1 auto") &&
    read("web/src/creator/creator.css").includes("var(--line") &&
    read("web/src/shared/tokens.css").includes("not(.search-input)"),
  "creator textarea default border + chat-pane hugs content"
);
assert(read("web/src/panel/store.svelte.ts").includes("fill_args"), "fill_args mapping");
assert(read("web/src/panel/store.svelte.ts").includes("suggest_cancel"), "suggest_cancel on clear");
assert(
  read("web/src/creator/promptDraft.ts").includes("quickbar.creatorPromptDraft") &&
    read("web/src/creator/store.svelte.ts").includes("scheduleSavePrompt") &&
    read("web/src/creator/store.svelte.ts").includes("restorePromptDraft") &&
    read("web/src/creator/store.svelte.ts").includes("setPrompt") &&
    read("web/src/creator/store.svelte.ts").includes("ai-suggestions-changed"),
  "creator prompt draft LS + restore + prefs refresh"
);
assert(
  read("src-tauri/src/commands/tools.rs").includes("ai-suggestions-changed"),
  "set_ai_suggestions emits ai-suggestions-changed"
);
assert(
  read("src-tauri/src/core/creator/pi.rs").includes("status_available_for_pi_deepseek_without_splash"),
  "rust asserts pi:deepseek available without splash"
);
assert(read("src-tauri/src/core/suggest/splash.rs").includes("suggestion-system.md"), "prompt file");
assert(!read("src-tauri/src/core/suggest/splash.rs").includes("DEFAULT_SYSTEM"), "no DEFAULT_SYSTEM");
assert(read("src-tauri/src/core/suggest/gate.rs").includes("SuggestGate"), "SuggestGate");
assert(read("src-tauri/src/commands/tools.rs").includes("suggest_cancel"), "suggest_cancel command");
assert(read("src-tauri/src/commands/panel.rs").includes("MIN_H: f64 = 64"), "MIN_H 64");
assert(read("src-tauri/src/commands/panel.rs").includes("anchor_top"), "resize_panel top-anchored");
assert(
  !read("src-tauri/src/commands/panel.rs").includes("center_spotlight_on_cursor_monitor"),
  "resize must not re-center vertically"
);
assert(!existsSync(join(root, "src-tauri/src/spotlight_glass.rs")), "native glass module removed");
assert(!existsSync(join(root, "web/src/panel/lib/spotlightGlass.ts")), "frontend glass sync removed");
assert(
  !read("src-tauri/src/commands/panel.rs").includes("set_spotlight_glass"),
  "set_spotlight_glass command removed"
);
assert(
  !read("src-tauri/permissions/quickbar.toml").includes("set_spotlight_glass"),
  "ACL has no set_spotlight_glass"
);
assert(
  !read("src-tauri/Cargo.toml").includes("window-vibrancy"),
  "window-vibrancy dependency removed"
);
assert(
  !read("web/src/panel/App.svelte").includes("data-native-glass") &&
    !read("web/src/panel/App.svelte").includes("syncSpotlightGlass"),
  "no data-native-glass / glass sync in App"
);
assert(read("web/src/shared/tokens.css").includes("--bg-spotlight"), "--bg-spotlight token");
assert(
  read("web/src/shared/tokens.css").includes("--spotlight-opacity") &&
    /rgba\(21,\s*23,\s*28,\s*var\(--spotlight-opacity\)\)/.test(
      read("web/src/shared/tokens.css")
    ),
  "body fill uses --spotlight-opacity"
);
assert(
  read("web/src/panel/App.svelte").includes("var(--bg-spotlight"),
  "body uses --bg-spotlight"
);
assert(
  read("web/src/panel/components/SearchBar.svelte").includes("--spotlight-opacity"),
  "capsule uses --spotlight-opacity"
);
assert(
  read("web/src/shared/tokens.css").includes("--placeholder") &&
    read("web/src/panel/components/SearchBar.svelte").includes("::placeholder") &&
    read("web/src/panel/components/SearchBar.svelte").includes("var(--placeholder") &&
    /color-mix\(in srgb,\s*var\(--muted\)\s+55%/.test(read("web/src/shared/tokens.css")),
  "search placeholder uses faded --placeholder token"
);
assert(
  read("src-tauri/src/core/prefs.rs").includes("spotlight_opacity") &&
    read("src-tauri/src/core/prefs.rs").includes("DEFAULT_SPOTLIGHT_OPACITY"),
  "prefs spotlight_opacity field"
);
assert(
  read("src-tauri/src/commands/theme.rs").includes("get_spotlight_opacity") &&
    read("src-tauri/src/commands/theme.rs").includes("set_spotlight_opacity") &&
    read("src-tauri/src/commands/theme.rs").includes("spotlight-opacity-changed"),
  "opacity get/set + event"
);
assert(
  read("web/src/shared/spotlightOpacity.ts").includes("bootSpotlightOpacity") &&
    read("web/src/panel/main.ts").includes("bootSpotlightOpacity"),
  "panel boots spotlight opacity"
);
assert(
  read("web/src/settings/App.svelte").includes('data-testid="spotlight-opacity"'),
  "settings opacity slider"
);
assert(read("src-tauri/tauri.conf.json").includes('"shadow": false'), "spotlight native shadow off");
assert(
  read("src-tauri/src/lib.rs").includes("WINDOW_BG_CLEAR"),
  "spotlight window stays clear underlay"
);
assert(read("docs/DECISIONS.md").includes("动作级") || read("docs/DECISIONS.md").includes("折叠"), "DECISIONS search");
assert(
  read("web/src/panel/lib/scrollIntoView.ts").includes('block: "nearest"'),
  "scrollRowIntoView nearest"
);
assert(
  read("web/src/panel/components/HistoryTab.svelte").includes('data-testid="history-rerun"') &&
    read("web/src/panel/components/HistoryTab.svelte").includes("i === selected"),
  "history Enter icon only on selected row"
);
assert(
  read("web/src/panel/components/HistoryTab.svelte").includes("min-height: 56px") &&
    read("web/src/panel/components/HistoryTab.svelte").includes("max-height: 64px") &&
    read("web/src/panel/components/HistoryTab.svelte").includes("width: 24px") &&
    read("web/src/panel/components/HistoryTab.svelte").includes("scroll-stable"),
  "history compact rows + subtle enter + thin scroll"
);
{
  const hist = read("web/src/panel/components/HistoryTab.svelte");
  assert(
    hist.includes('data-testid="history-refresh"') &&
      hist.includes('name="refresh-cw"') &&
      hist.includes('title="刷新 (⌘R)"') &&
      hist.includes('aria-label="刷新"') &&
      hist.includes("history-refresh-spin") &&
      hist.includes("prefers-reduced-motion") &&
      /history-refresh[\s\S]*width:\s*32px/.test(hist) &&
      /history-refresh[\s\S]*height:\s*32px/.test(hist) &&
      !/>\s*\{loading \? "刷新中…" : "刷新"\}\s*</.test(hist) &&
      !/class="btn"[^>]*history-refresh/.test(hist),
    "history-refresh must be compact icon button (no text label)"
  );
}
{
  const tok = read("web/src/shared/tokens.css");
  assert(
    tok.includes("overflow-y: scroll") &&
      tok.includes("::-webkit-scrollbar") &&
      tok.includes("width: 6px") &&
      tok.includes("::-webkit-scrollbar-track") &&
      tok.includes("background: transparent") &&
      read("web/src/panel/components/ActionResults.svelte").includes("scroll-stable") &&
      read("web/src/panel/App.svelte").includes("scroll-stable") &&
      read("web/src/panel/components/CreateTab.svelte").includes("scroll-stable") &&
      read("web/src/settings/App.svelte").includes('settings-main scroll-stable'),
    "thin always-on webkit scrollbar + scroll-stable on results/tools/create/settings"
  );
  assert(
    !/\*\s*\{[^}]*scrollbar-width:/s.test(tok.split("@-moz-document")[0]) &&
      !/\.scroll-stable\s*\{[^}]*scrollbar-width:/s.test(tok.split("@-moz-document")[0]),
    "scrollbar-width must not apply on WebKit (native white track)"
  );
  assert(
    !/scrollbar-gutter\s*:/.test(tok),
    "must not use wide scrollbar-gutter property"
  );
}
assert(
  read("web/src/panel/App.svelte").includes('shellMode !== "collapsed"') &&
    read("web/src/panel/App.svelte").includes("spotlight-panel-inner") &&
    read("web/src/panel/App.svelte").includes('data-panel-mode={shellMode}') &&
    !(read("web/src/panel/App.svelte").includes("{#if shellMode === \"results\"}") &&
      read("web/src/panel/App.svelte").includes("{#if shellMode === \"full\"}")),
  "single reusable spotlight-body shell (not dual results/full roots)"
);
assert(
  read("web/src/panel/store.svelte.ts").includes("WINDOW_HEIGHT_ANIM_MS") &&
    read("web/src/panel/store.svelte.ts").includes("#animateWindowTo") &&
    read("web/src/panel/App.svelte").includes("body-rise") &&
    read("web/src/panel/lib/heightAnim.ts").includes("WINDOW_HEIGHT_ANIM_MS"),
  "spotlight window height tween + body rise"
);
assert(
  read("web/src/panel/components/ActionResults.svelte").includes("scrollRowIntoView") &&
    read("web/src/panel/store.svelte.ts").includes("scrollSelectedIntoView"),
  "results + tools scroll selected into view"
);
{
  const bar = read("web/src/panel/components/SearchBar.svelte");
  assert(bar.includes("data-testid=\"search-ghost\""), "search-ghost testid");
  assert(bar.includes("z-index: 3"), "ghost-layer above input");
  assert(/\.search-input[\s\S]*?background:\s*transparent/.test(bar), "input background transparent");
  assert(!/\.search-input[\s\S]*?background:\s*var\(--surface\)/.test(bar), "input must not use opaque --surface");
  assert(bar.includes("pointer-events: none"), "ghost pointer-events none");
  const app = read("web/src/panel/App.svelte");
  assert(/\.panel-shell[\s\S]*?background:\s*transparent/.test(app), "shell transparent");
  assert(/\.panel-shell[\s\S]*?border:\s*0/.test(app), "shell no outer border");
  assert(app.includes("spotlight-body"), "body panel under capsule");
  assert(
    /\.spotlight-body[\s\S]*?box-shadow:\s*none/.test(app),
    "body must not use outer box-shadow (window-edge crop)"
  );
  assert(
    !/\.spotlight-body[\s\S]*?box-shadow:\s*var\(--shadow-spotlight/.test(app),
    "body must not use --shadow-spotlight"
  );
  assert(
    /\.search-capsule[\s\S]*?box-shadow:\s*none/.test(bar),
    "capsule must not use outer box-shadow"
  );
  assert(!bar.includes("0 10px 32px"), "capsule must not keep drop-shadow blur");
}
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
    try {
      localStorage.setItem("quickbar.spotlightOpacity", "93");
    } catch (_) {}
    window.__QUICKBAR_RESIZE_LOG__ = [];
    window.__QUICKBAR_ON_RESIZE_PANEL__ = (p) => {
      window.__QUICKBAR_RESIZE_LOG__.push(p);
    };
    window.__QUICKBAR_EVENT_HANDLERS__ = {};
    window.__QUICKBAR_EMIT__ = (event, payload) => {
      for (const h of window.__QUICKBAR_EVENT_HANDLERS__[event] || []) {
        h({ payload });
      }
    };
    window.__QUICKBAR_MOCK_INVOKE__ = async (cmd, args) => {
      window.__QUICKBAR_INVOKES__ = window.__QUICKBAR_INVOKES__ || [];
      window.__QUICKBAR_INVOKES__.push({ cmd, args });
      if (cmd === "list_tools") return tools;
      if (cmd === "search_tools") {
        // Let the panel fall back to local ranking when mock returns null.
        return null;
      }
      if (cmd === "suggest_tools") {
        const q = String(args?.query || "");
        // Async AI rows (simulate network) so height must remeasure after first paint.
        return new Promise((resolve) => {
          setTimeout(() => {
            if (/新建|工具|创建|清理/.test(q)) {
              const rows = [];
              if (/清理|缓存/.test(q) || /帮我/.test(q)) {
                rows.push({
                  kind: "run_action",
                  toolId: "system",
                  actionId: "mute",
                  label: "静音（AI）",
                  confidence: 0.7,
                  reason: "AI 建议",
                });
              }
              if (/新建|工具|创建/.test(q)) {
                rows.push({
                  kind: "create_tool",
                  label: `用 AI 创建「${q}」`,
                  confidence: 0.9,
                  reason: "AI 建议",
                });
              }
              resolve(rows);
            } else {
              resolve([]);
            }
          }, 120);
        });
      }
      if (cmd === "suggest_cancel") return null;
      if (cmd === "get_ai_suggestions")
        return window.__QUICKBAR_AI_SUGGESTIONS__ || "splash";
      if (cmd === "set_ai_suggestions") {
        const next = String(args?.provider || "off");
        window.__QUICKBAR_AI_SUGGESTIONS__ = next;
        queueMicrotask(() => window.__QUICKBAR_EMIT__?.("ai-suggestions-changed", { provider: next }));
        return next;
      }
      if (cmd === "list_suggestion_models") {
        return [
          { id: "off", label: "关闭", kind: "off", available: true },
          { id: "splash", label: "本地 Splash（默认）", kind: "splash", available: true },
          {
            id: "pi:deepseek/deepseek-flash",
            label: "DeepSeek / deepseek-flash",
            kind: "pi",
            available: true,
          },
        ];
      }
      if (cmd === "suggestion_status")
        return { id: "off", displayName: "关闭", available: true };
      if (cmd === "get_tool_status") return [];
      if (cmd === "get_app_version") return "0.4.0";
      if (cmd === "get_theme")
        return { preference: "dark", preferenceId: "dark", resolved: "dark" };
      if (cmd === "get_spotlight_opacity") return 93;
      if (cmd === "set_spotlight_opacity") return Number(args?.percent) || 93;
      if (cmd === "get_creator_bootstrap") {
        const ai = window.__QUICKBAR_AI_SUGGESTIONS__ || "splash";
        if (typeof ai === "string" && ai.startsWith("pi:")) {
          const model = ai.slice(3);
          const [provider] = model.split("/");
          const label =
            provider === "deepseek" ? `DeepSeek/${model.split("/")[1] || model}` : model;
          return {
            providers: [
              {
                id: "pi",
                displayName: "Pi",
                available: true,
                model,
                modelLabel: label,
                hints: [],
              },
            ],
            defaultProvider: "pi",
            draft: null,
            examplePrompts: ["示例清理缓存", "示例二维码工具"],
            defaultTimeoutSecs: 180,
            creatorShortcutDefault: "CommandOrControl+Shift+K",
          };
        }
        // splash / off path: Splash stopped → splash_stopped hint (pi models must not hit this).
        return {
          providers: [
            {
              id: "pi",
              displayName: "Pi",
              available: false,
              hints: [
                {
                  code: "splash_stopped",
                  message: "Splash 未运行。请在面板启动一个模型后再生成",
                  action: "start_splash",
                },
              ],
            },
          ],
          defaultProvider: "pi",
          draft: null,
          examplePrompts: ["示例清理缓存", "示例二维码工具"],
          defaultTimeoutSecs: 180,
          creatorShortcutDefault: "CommandOrControl+Shift+K",
        };
      }
      if (cmd === "get_creator_providers") return [];
      if (cmd === "get_creator_draft") return window.__QUICKBAR_CREATOR_DRAFT__ || null;
      if (cmd === "creator_start") {
        const draft = {
          id: "draft-mock",
          prompt: String(args?.prompt || ""),
          phase: "running",
          events: [{ type: "status", text: "准备生成" }, { type: "status", text: "开始生成" }],
          relatedTools: [
            {
              toolId: "system",
              name: "系统工具",
              description: "清理与静音",
              actions: ["clean(清理缓存)"],
              score: 0.8,
            },
          ],
        };
        window.__QUICKBAR_CREATOR_DRAFT__ = draft;
        queueMicrotask(() => window.__QUICKBAR_EMIT__?.("creator-changed", draft));
        return draft;
      }
      if (cmd === "creator_cancel") {
        window.__QUICKBAR_CREATOR_DRAFT__ = null;
        queueMicrotask(() => window.__QUICKBAR_EMIT__?.("creator-changed", null));
        return null;
      }
      if (cmd === "get_audit_tail") {
        const rows = Array.from({ length: 28 }, (_, i) => ({
          toolId: "system",
          actionId: i % 2 === 0 ? "mute" : "unmute",
          ok: true,
          durationMs: 12 + i,
          source: "panel",
          tsEnd: 1_700_000_000 + i,
        }));
        const delay = Number(window.__QUICKBAR_AUDIT_DELAY_MS__ || 0);
        if (delay > 0) {
          return new Promise((resolve) => setTimeout(() => resolve(rows), delay));
        }
        return rows;
      }
      if (cmd === "search_history") {
        const q = String(args?.query || "").trim().toLowerCase();
        if (!q) {
          return {
            items: Array.from({ length: 8 }, (_, i) => ({
              toolId: "system",
              actionId: i % 2 === 0 ? "mute" : "unmute",
              ok: true,
              durationMs: 12 + i,
              source: "panel",
              tsEnd: 1_700_000_000 + i,
              matchKind: "recent",
              score: 0,
              occurrences: 1,
            })),
            provider: "none",
            degraded: false,
            totalIndexed: 0,
          };
        }
        const cleanHit = q.includes("清理") || q.includes("clean") || q.includes("缓存");
        const muteHit = q.includes("静音") || q.includes("mute");
        const items = [];
        if (cleanHit) {
          items.push({
            toolId: "system",
            toolName: "系统工具",
            actionId: "clean",
            actionLabel: "清理缓存",
            ok: true,
            durationMs: 40,
            source: "panel",
            tsEnd: 1_700_000_100,
            matchKind: "semantic",
            score: 0.81,
            occurrences: 2,
          });
        }
        if (muteHit || items.length === 0) {
          items.push({
            toolId: "system",
            toolName: "系统工具",
            actionId: "mute",
            actionLabel: "静音",
            ok: true,
            durationMs: 12,
            source: "panel",
            tsEnd: 1_700_000_050,
            matchKind: cleanHit ? "keyword" : "semantic",
            score: cleanHit ? 0.62 : 0.77,
            occurrences: 1,
          });
        }
        return {
          items,
          provider: "lexical",
          degraded: true,
          totalIndexed: 28,
        };
      }
      if (cmd === "run_tool_action") return { ok: true };
      if (cmd === "hide_panel") {
        queueMicrotask(() => window.__QUICKBAR_EMIT__?.("spotlight-hidden"));
        return null;
      }
      if (cmd === "reveal_spotlight") {
        queueMicrotask(() => {
          window.__QUICKBAR_EMIT__?.("spotlight-shown");
          window.__QUICKBAR_EMIT__?.("panel-shown");
        });
        return null;
      }
      if (cmd === "resize_panel") {
        const h = Number(args?.height) || 0;
        // Simulate top-anchored native resize (y stays fixed across calls).
        window.__QUICKBAR_TOP_Y__ = window.__QUICKBAR_TOP_Y__ ?? 120;
        return {
          height: h,
          width: 680,
          x: 100,
          y: window.__QUICKBAR_TOP_Y__,
          anchorTop: true,
        };
      }
      return null;
    };
    // Wire invoke to mock immediately so bootSpotlightOpacity sees real prefs.
    window.__TAURI__ = {
      core: {
        invoke: (cmd, args) => window.__QUICKBAR_MOCK_INVOKE__(cmd, args),
      },
      event: {
        listen: async (event, handler) => {
          const bag = window.__QUICKBAR_EVENT_HANDLERS__;
          bag[event] = bag[event] || [];
          bag[event].push(handler);
          return () => {
            const arr = bag[event] || [];
            const i = arr.indexOf(handler);
            if (i >= 0) arr.splice(i, 1);
          };
        },
      },
    };
  }, mockTools);

  await page.goto(`${base}/index.html`, { waitUntil: "networkidle" });
  await page.waitForSelector('[data-testid="panel-shell"]');

  // --- collapsed ---
  assert((await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "collapsed", "initial collapsed");
  assert((await page.locator('[data-testid="spotlight-hints"]').count()) === 0, "no collapsed hints");
  assert((await page.locator('[data-testid="spotlight-tabs"]').count()) === 0, "no tabs collapsed");
  assert((await page.locator('[data-testid="tool-list"]').count()) === 0, "no tool list collapsed");
  assert((await page.locator('[data-testid="action-results"]').count()) === 0, "no results collapsed");
  assert((await page.locator('[data-testid="spotlight-body"]').count()) === 0, "no body collapsed");
  const measured = await page.evaluate(() => window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 999);
  assert(measured <= 72, `collapsed measurePanelHeight should be capsule-tight, got ${measured}`);
  assert(
    (await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "collapsed",
    "still collapsed"
  );
  // First paint should play spring enter (mount → playSpotlightEnter).
  await page.waitForFunction(() => {
    const shell = document.querySelector('[data-testid="panel-shell"]');
    if (!shell) return false;
    return (
      Number(shell.getAttribute("data-enter-gen") || 0) >= 1 &&
      shell.classList.contains("is-entering")
    );
  });

  // --- hide resets expanded chrome; prepare-show asks reveal_spotlight ---
  await page.fill('[data-testid="search-input"]', "旧搜索不要闪");
  await page.waitForSelector('[data-testid="action-results"]');
  assert(
    (await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "results",
    "results before hide reset"
  );
  await page.evaluate(() => window.__QUICKBAR_EMIT__?.("spotlight-hidden"));
  await page.waitForFunction(() => {
    const shell = document.querySelector('[data-testid="panel-shell"]');
    const input = document.querySelector('[data-testid="search-input"]');
    return (
      shell?.getAttribute("data-mode") === "collapsed" &&
      !(input && "value" in input && String(input.value || "").trim())
    );
  });
  const resizeAfterHide = await page.evaluate(() =>
    (window.__QUICKBAR_INVOKES__ || [])
      .filter((i) => i.cmd === "resize_panel")
      .map((i) => Number(i.args?.height) || 0)
  );
  assert(
    resizeAfterHide.some((h) => h > 0 && h <= 80),
    `hide should resize toward collapsed height, got ${JSON.stringify(resizeAfterHide.slice(-5))}`
  );
  const revealBefore = await page.evaluate(
    () => (window.__QUICKBAR_INVOKES__ || []).filter((i) => i.cmd === "reveal_spotlight").length
  );
  await page.evaluate(() =>
    window.__QUICKBAR_EMIT__?.("spotlight-prepare-show", { generation: 1 })
  );
  await page.waitForFunction((n) => {
    const shell = document.querySelector('[data-testid="panel-shell"]');
    const reveals = (window.__QUICKBAR_INVOKES__ || []).filter(
      (i) => i.cmd === "reveal_spotlight"
    ).length;
    return (
      reveals > n &&
      shell &&
      (shell.classList.contains("is-preparing") ||
        shell.classList.contains("is-entering") ||
        shell.getAttribute("data-mode") === "collapsed")
    );
  }, revealBefore);
  await page.waitForFunction(() => {
    const shell = document.querySelector('[data-testid="panel-shell"]');
    return shell && shell.classList.contains("is-entering");
  });
  assert(
    (await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "collapsed",
    "prepare/reveal first frame stays collapsed"
  );
  const enterAnim = await page.evaluate(() => {
    const shell = document.querySelector('[data-testid="panel-shell"]');
    const st = getComputedStyle(shell);
    return {
      gen: Number(shell.getAttribute("data-enter-gen") || 0),
      entering: shell.classList.contains("is-entering"),
      name: st.animationName,
    };
  });
  assert(enterAnim.gen >= 1, `enter gen should bump on mount, got ${enterAnim.gen}`);
  assert(
    enterAnim.entering && enterAnim.name.includes("spotlight-pop"),
    `mount should apply spotlight-pop, got ${JSON.stringify(enterAnim)}`
  );
  // Collapsed: no outer card chrome on panel-shell (capsule owns its own look).
  const shellChrome = await page.evaluate(() => {
    const shell = document.querySelector('[data-testid="panel-shell"]');
    const st = getComputedStyle(shell);
    const parseAlpha = (c) => {
      if (!c || c === "transparent") return 0;
      const m = c.match(/rgba?\(([^)]+)\)/);
      if (!m) return c.startsWith("#") ? 1 : 1;
      const p = m[1].split(",").map((x) => x.trim());
      return p.length === 4 ? Number.parseFloat(p[3]) : 1;
    };
    return {
      border: st.borderTopWidth,
      radius: st.borderRadius,
      bgAlpha: parseAlpha(st.backgroundColor),
      shadow: st.boxShadow,
    };
  });
  assert(
    shellChrome.border === "0px" || shellChrome.border === "0",
    `collapsed shell should have no border, got ${shellChrome.border}`
  );
  assert(
    shellChrome.bgAlpha < 0.05,
    `collapsed shell bg should be transparent, alpha=${shellChrome.bgAlpha}`
  );
  assert(
    !shellChrome.shadow || shellChrome.shadow === "none",
    `collapsed shell should have no outer box-shadow, got ${shellChrome.shadow}`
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
  // Catch opaque-input occlusion (innerText alone misses this).
  const ghostVis = await page.evaluate(() => {
    const ghost = document.querySelector('[data-testid="search-ghost"]');
    const suffix = document.querySelector('[data-testid="search-ghost-suffix"]');
    const input = document.querySelector('[data-testid="search-input"]');
    if (!ghost || !suffix || !input) return { ok: false, why: "missing nodes" };
    const gs = getComputedStyle(ghost);
    const ss = getComputedStyle(suffix);
    const is = getComputedStyle(input);
    const gZ = Number.parseInt(gs.zIndex, 10) || 0;
    const iZ = Number.parseInt(is.zIndex, 10) || 0;
    const parseAlpha = (c) => {
      if (!c || c === "transparent") return 0;
      const m = c.match(/rgba?\(([^)]+)\)/);
      if (!m) return 1;
      const parts = m[1].split(",").map((x) => x.trim());
      if (parts.length === 4) return Number.parseFloat(parts[3]);
      return 1;
    };
    const inputAlpha = parseAlpha(is.backgroundColor);
    const suffixAlpha = parseAlpha(ss.color);
    const box = suffix.getBoundingClientRect();
    return {
      ok: true,
      gZ,
      iZ,
      inputAlpha,
      suffixAlpha,
      suffixW: box.width,
      suffixH: box.height,
      suffixVisible: ss.visibility !== "hidden" && ss.display !== "none" && ss.opacity !== "0",
    };
  });
  assert(ghostVis.ok, `ghost visibility probe failed: ${ghostVis.why || JSON.stringify(ghostVis)}`);
  assert(ghostVis.gZ > ghostVis.iZ, `ghost z-index must be above input (${ghostVis.gZ} <= ${ghostVis.iZ})`);
  assert(ghostVis.inputAlpha < 0.05, `input bg must be transparent, alpha=${ghostVis.inputAlpha}`);
  assert(ghostVis.suffixAlpha > 0.15, `ghost suffix color must be visible, alpha=${ghostVis.suffixAlpha}`);
  assert(ghostVis.suffixW > 2 && ghostVis.suffixH > 8 && ghostVis.suffixVisible, `ghost suffix box invisible: ${JSON.stringify(ghostVis)}`);
  await page.screenshot({ path: join(shotDir, "ghost-completion.png") });
  await page.keyboard.press("Tab");
  const afterTab = await page.inputValue('[data-testid="search-input"]');
  assert(afterTab === "静音", `Tab accepts ghost to 静音, got "${afterTab}"`);
  // Reset shell (Tab may move focus; Esc returns to collapsed search).
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-mode") ===
      "collapsed"
  );

  // Mode switch must NOT replay enter animation.
  const genBeforeMode = await page.evaluate(() =>
    Number(document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-enter-gen") || 0)
  );

  // --- type 静音 (re-assert Enter path) ---
  await page.fill('[data-testid="search-input"]', "静音");
  await page.waitForSelector('[data-testid="action-results"]');
  assert((await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "results", "results mode");
  const genAfterMode = await page.evaluate(() =>
    Number(document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-enter-gen") || 0)
  );
  assert(
    genAfterMode === genBeforeMode,
    `mode switch should not bump enter gen (${genBeforeMode}→${genAfterMode})`
  );
  const bodyChrome = await page.evaluate(() => {
    const body = document.querySelector('[data-testid="spotlight-body"]');
    if (!body) return null;
    const st = getComputedStyle(body);
    return {
      radius: st.borderRadius,
      padBottom: parseFloat(st.paddingBottom) || 0,
      marginBottom: parseFloat(st.marginBottom) || 0,
      overflow: st.overflow,
    };
  });
  assert(bodyChrome, "results mode has spotlight-body");
  assert(
    bodyChrome.radius === "16px" || /^16px( 16px){0,3}$/.test(bodyChrome.radius),
    `body should have equal 16px corners, got ${bodyChrome.radius}`
  );
  assert(bodyChrome.padBottom >= 10, `body bottom padding, got ${bodyChrome.padBottom}`);
  assert(bodyChrome.marginBottom >= 6, `body bottom margin for radius inset, got ${bodyChrome.marginBottom}`);
  const noOuterShadow = await page.evaluate(() => {
    const body = document.querySelector('[data-testid="spotlight-body"]');
    const cap = document.querySelector(".search-capsule");
    const shell = document.querySelector('[data-testid="panel-shell"]');
    // Reject outer drop-shadows (blur that paints outside the box). Inset focus rings OK.
    const hasOuterDrop = (el) => {
      if (!el) return true;
      const s = getComputedStyle(el).boxShadow;
      if (!s || s === "none") return false;
      // Each shadow: optional "inset", then lengths; blur>0 without inset = outer drop.
      return s.split(/,(?![^(]*\))/).some((part) => {
        const p = part.trim();
        if (/\binset\b/i.test(p)) return false;
        const nums = [...p.matchAll(/-?\d+(?:\.\d+)?px/g)].map((m) => Number.parseFloat(m[0]));
        // x y blur [spread]
        const blur = nums[2] ?? 0;
        return blur > 0;
      });
    };
    return {
      bodyOuter: hasOuterDrop(body),
      capOuter: hasOuterDrop(cap),
      shellOuter: hasOuterDrop(shell),
      bodyShadow: body ? getComputedStyle(body).boxShadow : null,
      capShadow: cap ? getComputedStyle(cap).boxShadow : null,
    };
  });
  assert(!noOuterShadow.bodyOuter, `body must not have outer drop-shadow, got ${noOuterShadow.bodyShadow}`);
  assert(!noOuterShadow.capOuter, `capsule must not have outer drop-shadow, got ${noOuterShadow.capShadow}`);
  assert(!noOuterShadow.shellOuter, "shell must not have outer drop-shadow");
  // CSS-only translucent surfaces (no native glass / data-native-glass).
  assert(
    !(await page.evaluate(() => document.documentElement.hasAttribute("data-native-glass"))),
    "data-native-glass must not be set"
  );
  const surfaceAlpha = await page.evaluate(() => {
    const parseAlpha = (c) => {
      if (!c || c === "transparent") return 0;
      const slash = c.match(/\/\s*([0-9.]+)\s*\)/);
      if (slash) return Number.parseFloat(slash[1]);
      const m = c.match(/rgba?\(([^)]+)\)/);
      if (!m) return c.startsWith("#") ? 1 : 1;
      const p = m[1].split(/[,\s]+/).map((x) => x.trim()).filter(Boolean);
      if (p.length >= 4) return Number.parseFloat(p[3]);
      return 1;
    };
    const body = document.querySelector('[data-testid="spotlight-body"]');
    const cap = document.querySelector(".search-capsule");
    return {
      body: parseAlpha(body ? getComputedStyle(body).backgroundColor : ""),
      cap: parseAlpha(cap ? getComputedStyle(cap).backgroundColor : ""),
      bodyBg: body ? getComputedStyle(body).backgroundColor : null,
      capBg: cap ? getComputedStyle(cap).backgroundColor : null,
    };
  });
  assert(
    surfaceAlpha.body > 0.88 && surfaceAlpha.body <= 1,
    `body --spotlight-opacity alpha ~0.93, got ${JSON.stringify(surfaceAlpha)}`
  );
  assert(
    surfaceAlpha.cap > 0.88 && surfaceAlpha.cap <= 1,
    `capsule --spotlight-opacity alpha ~0.93, got ${JSON.stringify(surfaceAlpha)}`
  );
  const cssOp = await page.evaluate(() =>
    getComputedStyle(document.documentElement).getPropertyValue("--spotlight-opacity").trim()
  );
  assert(
    Math.abs(Number.parseFloat(cssOp) - 0.93) < 0.02,
    `--spotlight-opacity default ~0.93, got ${cssOp}`
  );
  const muteRow = page.locator('[data-testid="action-result"][data-action-id="mute"]');
  await muteRow.waitFor();
  // Local SearchIndex hit stays neutral (no AI 建议 badge / cat=local).
  const localMute = await page.evaluate(() => {
    const local = [...document.querySelectorAll('[data-testid="action-result"]')].find(
      (el) => el.getAttribute("data-action-id") === "mute"
    );
    return {
      cat: local?.getAttribute("data-cat"),
      tag: local?.querySelector('[data-testid="result-cat-tag"]')?.textContent || "",
      tokenLocal: getComputedStyle(document.documentElement).getPropertyValue("--cat-local").trim(),
      tokenAi: getComputedStyle(document.documentElement).getPropertyValue("--cat-ai").trim(),
    };
  });
  assert(
    localMute.cat === "local" && !localMute.tag && localMute.tokenLocal && localMute.tokenAi,
    `local mute must be cat=local without AI badge, got ${JSON.stringify(localMute)}`
  );
  await page.click('[data-testid="action-result"][data-cat="local"][data-action-id="mute"]');
  await page.waitForTimeout(50);
  const afterMute = await page.evaluate(() => window.__QUICKBAR_INVOKES__ || []);
  assert(
    afterMute.some(
      (x) =>
        x.cmd === "run_tool_action" &&
        (x.args?.actionId === "mute" ||
          JSON.stringify(x.args || {}).includes("mute"))
    ),
    `local mute should run_tool_action, got ${JSON.stringify(afterMute.slice(-5))}`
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
  const modelCat = await page.evaluate(() => {
    const row = [...document.querySelectorAll('[data-testid="action-result"]')].find((el) =>
      /Qwen/i.test(el.textContent || "")
    );
    return {
      cat: row?.getAttribute("data-cat"),
      kind: row?.getAttribute("data-kind"),
      tag: row?.querySelector('[data-testid="result-cat-tag"]')?.textContent || "",
      color: row ? getComputedStyle(row.querySelector(".label")).color : "",
      token: getComputedStyle(document.documentElement).getPropertyValue("--cat-model").trim(),
    };
  });
  assert(
    modelCat.cat === "model" && modelCat.tag.includes("模型") && modelCat.token,
    `model row category, got ${JSON.stringify(modelCat)}`
  );
  await page.screenshot({ path: join(shotDir, "results-qwen.png") });

  // --- github ---
  await page.fill('[data-testid="search-input"]', "github");
  await page.waitForSelector('[data-testid="action-result"][data-action-id="github"]');

  // --- no match → AI create (ghost + CTA) ---
  await page.fill('[data-testid="search-input"]', "帮我做一个清理缓存的工具");
  await page.waitForSelector('[data-testid="search-ghost-suffix"]');
  const aiGhost = await page.locator('[data-testid="search-ghost-suffix"]').innerText();
  assert(aiGhost.includes("AI") || aiGhost.includes("创建"), `AI create ghost visible, got "${aiGhost}"`);
  const aiGhostStack = await page.evaluate(() => {
    const ghost = document.querySelector('[data-testid="search-ghost"]');
    const input = document.querySelector('[data-testid="search-input"]');
    const gs = getComputedStyle(ghost);
    const is = getComputedStyle(input);
    const gZ = Number.parseInt(gs.zIndex, 10) || 0;
    const iZ = Number.parseInt(is.zIndex, 10) || 0;
    const bg = is.backgroundColor;
    const alpha =
      bg === "transparent"
        ? 0
        : (() => {
            const m = bg.match(/rgba?\(([^)]+)\)/);
            if (!m) return 1;
            const p = m[1].split(",").map((x) => x.trim());
            return p.length === 4 ? Number.parseFloat(p[3]) : 1;
          })();
    return { gZ, iZ, alpha };
  });
  assert(aiGhostStack.gZ > aiGhostStack.iZ, `AI ghost stacking broken: ${JSON.stringify(aiGhostStack)}`);
  assert(aiGhostStack.alpha < 0.05, `AI ghost covered by opaque input: ${JSON.stringify(aiGhostStack)}`);
  await page.waitForSelector('[data-testid="ai-create-cta"]');
  const ctaCat = await page.evaluate(() => {
    const cta = document.querySelector('[data-testid="ai-create-cta"]');
    return {
      cat: cta?.getAttribute("data-cat"),
      tag: cta?.querySelector('[data-testid="result-cat-tag"]')?.textContent || "",
      token: getComputedStyle(document.documentElement).getPropertyValue("--cat-cta").trim(),
      borderStyle: cta ? getComputedStyle(cta).borderTopStyle : "",
    };
  });
  assert(
    ctaCat.cat === "cta" && ctaCat.tag.includes("AI 创建") && ctaCat.token && ctaCat.borderStyle === "dashed",
    `AI create CTA category, got ${JSON.stringify(ctaCat)}`
  );
  // Natural-language query also gets async AI suggest rows (cat=ai / create) with distinct colors.
  await page.waitForFunction(() => {
    return [...document.querySelectorAll('[data-testid="action-result"]')].some(
      (el) => el.getAttribute("data-cat") === "ai" || el.getAttribute("data-cat") === "create"
    );
  }, { timeout: 4000 });
  const aiCats = await page.evaluate(() => {
    const ai = document.querySelector('[data-testid="action-result"][data-cat="ai"]');
    const create = document.querySelector('[data-testid="action-result"][data-cat="create"]');
    const local = document.querySelector('[data-testid="action-result"][data-cat="local"]');
    const color = (el) => (el ? getComputedStyle(el.querySelector(".label") || el).color : "");
    return {
      aiTag: ai?.querySelector('[data-testid="result-cat-tag"]')?.textContent || "",
      createTag: create?.querySelector('[data-testid="result-cat-tag"]')?.textContent || "",
      aiColor: color(ai),
      createColor: color(create),
      ctaColor: color(document.querySelector('[data-testid="ai-create-cta"]')),
      localColor: color(local),
      catAi: getComputedStyle(document.documentElement).getPropertyValue("--cat-ai").trim(),
      catCreate: getComputedStyle(document.documentElement).getPropertyValue("--cat-create").trim(),
    };
  });
  assert(
    aiCats.aiTag.includes("AI 建议") || aiCats.createTag.includes("AI 新建"),
    `AI rows need text badges, got ${JSON.stringify(aiCats)}`
  );
  // Spotlight NL query should also surface history hits (search_history → cat=history).
  await page.fill('[data-testid="search-input"]', "上次清理缓存");
  await page.waitForFunction(
    () =>
      [...document.querySelectorAll('[data-testid="action-result"]')].some(
        (el) => el.getAttribute("data-cat") === "history"
      ),
    { timeout: 4000 }
  );
  const histSpotlight = await page.evaluate(() => {
    const row = document.querySelector('[data-testid="action-result"][data-cat="history"]');
    return {
      cat: row?.getAttribute("data-cat"),
      kind: row?.getAttribute("data-kind"),
      tag: row?.querySelector('[data-testid="result-cat-tag"]')?.textContent || "",
      text: row?.textContent || "",
      token: getComputedStyle(document.documentElement).getPropertyValue("--cat-history").trim(),
      invoked: (window.__QUICKBAR_INVOKES__ || []).some((x) => x.cmd === "search_history"),
    };
  });
  assert(
    histSpotlight.cat === "history" &&
      histSpotlight.kind === "history" &&
      histSpotlight.tag.includes("历史") &&
      /清理|缓存|clean|重跑/i.test(histSpotlight.text) &&
      histSpotlight.token &&
      histSpotlight.invoked,
    `spotlight history search row missing, got ${JSON.stringify(histSpotlight)}`
  );
  assert(
    aiCats.catAi &&
      aiCats.catCreate &&
      (aiCats.aiColor || aiCats.createColor) &&
      aiCats.ctaColor &&
      (!aiCats.aiColor || aiCats.aiColor !== aiCats.ctaColor || aiCats.createColor !== aiCats.ctaColor),
    `AI category colors should be distinct, got ${JSON.stringify(aiCats)}`
  );
  // Height must grow when AI create CTA / async suggest rows land (no premature scrollbar).
  const heightBeforeAi = await page.evaluate(() => window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0);
  await page.waitForFunction(
    () => {
      const list = document.querySelector('[data-testid="action-results"]');
      const cta = document.querySelector('[data-testid="ai-create-cta"]');
      if (!list || !cta) return false;
      const h = window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0;
      // Content fits: no vertical overflow while under a generous roomy viewport.
      const fits = list.scrollHeight <= list.clientHeight + 2;
      return h >= 120 && fits && cta.getBoundingClientRect().height > 0;
    },
    { timeout: 4000 }
  );
  const heightAfterAi = await page.evaluate(() => {
    const list = document.querySelector('[data-testid="action-results"]');
    const rows = [...document.querySelectorAll('[data-testid="action-result"], [data-testid="ai-create-cta"]')];
    const lr = list?.getBoundingClientRect();
    const allVisible = rows.every((r) => {
      if (!lr) return false;
      const sr = r.getBoundingClientRect();
      return sr.top >= lr.top - 2 && sr.bottom <= lr.bottom + 2;
    });
    return {
      h: window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0,
      rowCount: rows.length,
      scrollH: list?.scrollHeight ?? 0,
      clientH: list?.clientHeight ?? 0,
      allVisible,
      resizeLogLen: (window.__QUICKBAR_RESIZE_LOG__ || []).length,
    };
  });
  assert(
    heightAfterAi.h >= heightBeforeAi || heightAfterAi.rowCount >= 1,
    `results height should cover AI CTA (before=${heightBeforeAi}, after=${JSON.stringify(heightAfterAi)})`
  );
  assert(
    heightAfterAi.scrollH <= heightAfterAi.clientH + 2,
    `results list should not scroll while content fits, got ${JSON.stringify(heightAfterAi)}`
  );
  assert(heightAfterAi.allVisible, `all result rows should be in viewport, got ${JSON.stringify(heightAfterAi)}`);
  // --- 新建工具: async AI suggest append grows measured height ---
  await page.fill('[data-testid="search-input"]', "新建工具");
  await page.waitForSelector('[data-testid="action-results"]');
  const h0 = await page.evaluate(() => window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0);
  await page.waitForFunction(
    (prev) => {
      const h = window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0;
      const aiRow = [...document.querySelectorAll('[data-testid="action-result"]')].some(
        (el) => el.getAttribute("data-kind") === "create_tool" || (el.textContent || "").includes("AI")
      );
      const cta = document.querySelector('[data-testid="ai-create-cta"]');
      const list = document.querySelector('[data-testid="action-results"]');
      const fits = list && list.scrollHeight <= list.clientHeight + 2;
      return (aiRow || cta) && h >= prev && fits;
    },
    h0,
    { timeout: 4000 }
  );
  const h1 = await page.evaluate(() => window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0);
  assert(h1 >= h0, `async AI suggest should not shrink height (${h0} → ${h1})`);
  const createToolCat = await page.evaluate(() => {
    const row = [...document.querySelectorAll('[data-testid="action-result"]')].find(
      (el) => el.getAttribute("data-kind") === "create_tool"
    );
    return {
      cat: row?.getAttribute("data-cat"),
      tag: row?.querySelector('[data-testid="result-cat-tag"]')?.textContent || "",
      token: getComputedStyle(document.documentElement).getPropertyValue("--cat-create").trim(),
    };
  });
  assert(
    !createToolCat.cat ||
      (createToolCat.cat === "create" &&
        createToolCat.tag.includes("AI 新建") &&
        createToolCat.token),
    `create_tool category, got ${JSON.stringify(createToolCat)}`
  );
  await page.fill('[data-testid="search-input"]', "帮我做一个清理缓存的工具");
  await page.waitForSelector('[data-testid="ai-create-cta"]');
  await page.click('[data-testid="ai-create-cta"]');
  await page.waitForSelector('[data-testid="create-pane"]');
  assert((await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "full", "full after AI");
  const promptVal = await page.locator("textarea, [data-testid='creator-prompt']").first().inputValue().catch(() => "");
  // CreateTab may use contenteditable or bound store — check creator store via DOM text
  const createText = await page.locator('[data-testid="create-pane"]').innerText();
  assert(createText.includes("清理") || promptVal.includes("清理"), "create prefills query");
  // Explicit AI create CTA must overwrite + persist draft (not keep a stale local draft).
  await page.waitForFunction(
    () => localStorage.getItem("quickbar.creatorPromptDraft")?.includes("清理"),
    { timeout: 2000 }
  );
  assert(
    (await page.evaluate(() => localStorage.getItem("quickbar.creatorPromptDraft") || "")).includes(
      "清理"
    ),
    "AI create query persisted to creatorPromptDraft"
  );

  // --- Creator prompt draft survives hide / tab switch ---
  await page.fill('[data-testid="creator-prompt"]', "草稿：清理 Xcode DerivedData");
  await page.waitForFunction(
    () => localStorage.getItem("quickbar.creatorPromptDraft") === "草稿：清理 Xcode DerivedData",
    { timeout: 2000 }
  );
  await page.click('[data-testid="tab-tools"]');
  await page.waitForSelector('[data-testid="tool-list"]');
  await page.click('[data-testid="tab-create"]');
  await page.waitForSelector('[data-testid="creator-prompt"]');
  assert(
    (await page.locator('[data-testid="creator-prompt"]').inputValue()) ===
      "草稿：清理 Xcode DerivedData",
    "create tab keeps draft after tab switch"
  );
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-mode") ===
      "collapsed"
  );
  // spotlight-shown clears search only — must not wipe creator draft.
  await page.evaluate(() => window.__QUICKBAR_EMIT__?.("spotlight-shown"));
  await page.click('[data-testid="tab-create"]').catch(() => {});
  // collapsed has no tabs — open via ⌘2
  await page.keyboard.press("Meta+2");
  await page.waitForSelector('[data-testid="creator-prompt"]');
  assert(
    (await page.locator('[data-testid="creator-prompt"]').inputValue()) ===
      "草稿：清理 Xcode DerivedData",
    "draft survives spotlight hide/shown + reopen create"
  );

  // Reload restores draft from localStorage.
  await page.reload({ waitUntil: "networkidle" });
  await page.waitForSelector('[data-testid="panel-shell"]');
  await page.keyboard.press("Meta+2");
  await page.waitForSelector('[data-testid="creator-prompt"]');
  assert(
    (await page.locator('[data-testid="creator-prompt"]').inputValue()) ===
      "草稿：清理 Xcode DerivedData",
    "draft restores after reload"
  );

  // Explicit AI create overwrites prior draft.
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-mode") ===
      "collapsed"
  );
  await page.fill('[data-testid="search-input"]', "覆盖草稿的新需求");
  await page.waitForSelector('[data-testid="ai-create-cta"]');
  await page.click('[data-testid="ai-create-cta"]');
  await page.waitForSelector('[data-testid="creator-prompt"]');
  const overwritten = await page.locator('[data-testid="creator-prompt"]').inputValue();
  assert(overwritten.includes("覆盖草稿"), `AI create overwrites draft, got ${overwritten}`);
  assert(!overwritten.includes("Xcode"), "old draft not kept after explicit AI create");

  // --- pi:deepseek + Splash stopped → no Splash 未运行 hint ---
  await page.evaluate(async () => {
    window.__QUICKBAR_AI_SUGGESTIONS__ = "pi:deepseek/deepseek-flash";
    await window.__QUICKBAR_MOCK_INVOKE__("set_ai_suggestions", {
      provider: "pi:deepseek/deepseek-flash",
    });
  });
  await page.waitForFunction(() => {
    const pill = document.querySelector('[data-testid="provider-pill"]');
    return pill && !pill.textContent.includes("Splash 未运行") && pill.textContent.includes("DeepSeek");
  }, { timeout: 3000 });
  const pillDeepseek = await page.locator('[data-testid="provider-pill"]').innerText();
  assert(
    !pillDeepseek.includes("Splash 未运行") && !pillDeepseek.includes("Splash"),
    `pi:deepseek pill must not show Splash hint, got ${pillDeepseek}`
  );
  assert(
    (await page.locator('[data-testid="provider-hints"]').count()) === 0,
    "no provider-hints row for available deepseek"
  );

  // Create tab default viewport: prompt + right-aligned generate fit (no example chips).
  await page.waitForSelector('[data-testid="creator-generate"]');
  await page.waitForSelector('[data-testid="creator-actions"]');
  assert(
    (await page.locator('[data-testid="example-chips"]').count()) === 0,
    "create tab must not show example prompt chips"
  );
  await page.waitForFunction(() => {
    const pane = document.querySelector('[data-testid="create-pane"]');
    const body = document.querySelector('[data-testid="spotlight-body"]');
    const ta = document.querySelector('[data-testid="creator-prompt"]');
    const btn = document.querySelector('[data-testid="creator-generate"]');
    const row = document.querySelector('[data-testid="creator-actions"]');
    if (!pane || !body || !ta || !btn || !row) return false;
    const within = (el) => {
      const er = el.getBoundingClientRect();
      const rr = body.getBoundingClientRect();
      return er.top >= rr.top - 2 && er.bottom <= rr.bottom + 2;
    };
    return (
      pane.scrollHeight <= pane.clientHeight + 2 &&
      within(ta) &&
      within(btn) &&
      within(row)
    );
  }, { timeout: 3000 });
  const createFit = await page.evaluate(() => {
    const pane = document.querySelector('[data-testid="create-pane"]');
    const body = document.querySelector('[data-testid="spotlight-body"]');
    const ta = document.querySelector('[data-testid="creator-prompt"]');
    const btn = document.querySelector('[data-testid="creator-generate"]');
    const row = document.querySelector('[data-testid="creator-actions"]');
    const within = (el) => {
      if (!el || !body) return false;
      const er = el.getBoundingClientRect();
      const rr = body.getBoundingClientRect();
      return er.top >= rr.top - 2 && er.bottom <= rr.bottom + 2;
    };
    const rr = row?.getBoundingClientRect();
    const br = btn?.getBoundingClientRect();
    return {
      paneScrollOk: !!pane && pane.scrollHeight <= pane.clientHeight + 2,
      ta: within(ta),
      btn: within(btn),
      row: within(row),
      btnNearRight: !!(rr && br && br.right >= rr.right - 8),
      noChips: !document.querySelector('[data-testid="example-chips"]'),
      measured: window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0,
    };
  });
  assert(
    createFit.paneScrollOk &&
      createFit.ta &&
      createFit.btn &&
      createFit.row &&
      createFit.btnNearRight &&
      createFit.noChips,
    `create tab should fit without scroll and generate on right, got ${JSON.stringify(createFit)}`
  );
  assert(createFit.measured >= 280, `create measurePanelHeight should grow, got ${createFit.measured}`);

  // Unfocused creator textarea must keep a faint border (not only on focus).
  const taBorder = await page.evaluate(() => {
    const ta = document.querySelector('[data-testid="creator-prompt"]');
    if (!ta) return null;
    ta.blur();
    const cs = getComputedStyle(ta);
    return {
      width: cs.borderTopWidth,
      style: cs.borderTopStyle,
      color: cs.borderTopColor,
    };
  });
  assert(
    taBorder &&
      taBorder.style === "solid" &&
      Number.parseFloat(taBorder.width) >= 1 &&
      !/rgba?\(0,\s*0,\s*0,\s*0\)|transparent/i.test(taBorder.color),
    `unfocused creator textarea needs faint border, got ${JSON.stringify(taBorder)}`
  );

  // Running view: height hugs prompt/status/chat — no huge empty flex gap.
  await page.fill('[data-testid="creator-prompt"]', "测高度工具");
  await page.click('[data-testid="creator-generate"]');
  await page.waitForFunction(() => {
    const shell = document.querySelector('[data-testid="creator-shell"]');
    return shell && shell.getAttribute("data-phase") === "running";
  }, { timeout: 3000 });
  await page.waitForSelector('[data-testid="creator-log"]');
  // Related tools from creator_start draft should appear compactly while generating.
  await page.waitForSelector('[data-testid="creator-related-tools"]', { timeout: 3000 });
  const relatedUi = await page.evaluate(() => {
    const box = document.querySelector('[data-testid="creator-related-tools"]');
    const chips = [...document.querySelectorAll('[data-testid="creator-related-chip"]')].map(
      (el) => el.textContent || ""
    );
    const rect = box?.getBoundingClientRect();
    return {
      label: box?.textContent || "",
      chips,
      height: rect?.height || 0,
    };
  });
  assert(
    /相关|参考/.test(relatedUi.label) &&
      relatedUi.chips.some((t) => /系统|清理|缓存/i.test(t)) &&
      relatedUi.height > 0 &&
      relatedUi.height <= 56,
    `creator relatedTools UI missing/compact fail, got ${JSON.stringify(relatedUi)}`
  );
  const runningFit = await page.evaluate(() => {
    const shell = document.querySelector('[data-testid="creator-shell"]');
    const log = document.querySelector('[data-testid="creator-log"]');
    const body = document.querySelector('[data-testid="spotlight-body"]');
    if (!shell || !log || !body) return null;
    const measured = window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0;
    const logH = log.getBoundingClientRect().height;
    const kids = [...log.children].reduce((s, c) => s + c.getBoundingClientRect().height, 0);
    return {
      measured,
      bodyH: body.getBoundingClientRect().height,
      logH,
      kids,
      slack: logH - kids,
      phase: shell.getAttribute("data-phase"),
    };
  });
  assert(
    runningFit &&
      runningFit.phase === "running" &&
      runningFit.measured > 0 &&
      runningFit.measured < 520 &&
      runningFit.slack < 80,
    `running create height should hug content, got ${JSON.stringify(runningFit)}`
  );

  // --- Esc layers: full → collapsed ---
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-mode") ===
      "collapsed"
  );
  assert((await page.getAttribute('[data-testid="panel-shell"]', "data-mode")) === "collapsed", "esc to collapsed");
  assert((await page.locator('[data-testid="spotlight-hints"]').count()) === 0, "esc collapsed has no hints");

  // Re-show after hide must replay enter (spotlight-shown).
  const genBeforeShow = await page.evaluate(() =>
    Number(document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-enter-gen") || 0)
  );
  await page.evaluate(() => window.__QUICKBAR_EMIT__?.("spotlight-shown"));
  await page.waitForFunction((prev) => {
    const shell = document.querySelector('[data-testid="panel-shell"]');
    if (!shell) return false;
    const gen = Number(shell.getAttribute("data-enter-gen") || 0);
    return gen > prev && shell.classList.contains("is-entering");
  }, genBeforeShow);
  const afterShow = await page.evaluate(() => {
    const shell = document.querySelector('[data-testid="panel-shell"]');
    const st = getComputedStyle(shell);
    return {
      gen: Number(shell.getAttribute("data-enter-gen") || 0),
      entering: shell.classList.contains("is-entering"),
      name: st.animationName,
    };
  });
  assert(afterShow.gen > genBeforeShow, `spotlight-shown should bump enter gen, got ${JSON.stringify(afterShow)}`);
  assert(
    afterShow.entering && afterShow.name.includes("spotlight-pop"),
    `spotlight-shown should replay spotlight-pop, got ${JSON.stringify(afterShow)}`
  );

  // --- ⌘1 full tools ---
  await page.keyboard.press("Meta+1");
  await page.waitForSelector('[data-testid="tool-list"]');
  assert((await page.locator('[data-testid="spotlight-tabs"]').count()) === 1, "tabs in full");

  // --- tools list keyboard scroll ---
  await page.evaluate(() => {
    const el = document.querySelector('[data-testid="tool-list"]');
    if (el) {
      el.style.maxHeight = "160px";
      el.style.height = "160px";
      el.style.overflow = "auto";
    }
  });
  const toolScrollBefore = await page.evaluate(
    () => document.querySelector('[data-testid="tool-list"]')?.scrollTop ?? 0
  );
  for (let i = 0; i < 10; i++) await page.keyboard.press("ArrowDown");
  await page.waitForFunction(
    () => {
      const list = document.querySelector('[data-testid="tool-list"]');
      const sel =
        list?.querySelector(".kb-focused") ||
        list?.querySelector(".tool.kb-selected") ||
        list?.querySelector('[data-testid="tool-card"].kb-selected');
      if (!list || !sel) return false;
      const lr = list.getBoundingClientRect();
      const sr = sel.getBoundingClientRect();
      return sr.top >= lr.top - 2 && sr.bottom <= lr.bottom + 2;
    },
    { timeout: 3000 }
  );
  const toolScroll = await page.evaluate(() => {
    const list = document.querySelector('[data-testid="tool-list"]');
    const sel =
      list?.querySelector(".kb-focused") ||
      list?.querySelector(".tool.kb-selected") ||
      list?.querySelector('[data-testid="tool-card"].kb-selected');
    if (!list || !sel) return { ok: false };
    const lr = list.getBoundingClientRect();
    const sr = sel.getBoundingClientRect();
    return {
      ok: true,
      scrollTop: list.scrollTop,
      visible: sr.top >= lr.top - 2 && sr.bottom <= lr.bottom + 2,
    };
  });
  assert(toolScroll.ok, `tools scroll probe failed: ${JSON.stringify(toolScroll)}`);
  assert(
    toolScroll.scrollTop > toolScrollBefore || toolScroll.visible,
    `tools ArrowDown should scroll or keep selection visible (${toolScrollBefore} → ${toolScroll.scrollTop})`
  );
  assert(toolScroll.visible, "selected tool row should stay in list viewport");

  // --- tools tab no-match: empty copy + AI CTA fully visible, no internal scroll ---
  await page.evaluate(() => {
    const el = document.querySelector('[data-testid="tool-list"]');
    if (el) {
      el.style.maxHeight = "";
      el.style.height = "";
      el.style.overflow = "";
    }
  });
  await page.fill('[data-testid="search-input"]', "创建工具");
  await page.waitForSelector('[data-testid="tools-empty"]', { timeout: 3000 });
  await page.waitForSelector('[data-testid="ai-create-cta"]');
  await page.waitForTimeout(350);
  const toolsEmptyFit = await page.evaluate(() => {
    const list = document.querySelector('[data-testid="tool-list"]');
    const empty = document.querySelector('[data-testid="tools-empty"]');
    const cta = document.querySelector('[data-testid="ai-create-cta"]');
    const footer = document.querySelector('[data-testid="footer"]');
    const body = document.querySelector('[data-testid="spotlight-body"]');
    if (!list || !empty || !cta || !footer || !body) {
      return { ok: false, reason: "missing nodes" };
    }
    const lr = list.getBoundingClientRect();
    const cr = cta.getBoundingClientRect();
    const er = empty.getBoundingClientRect();
    const fr = footer.getBoundingClientRect();
    const br = body.getBoundingClientRect();
    const measured = window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0;
    return {
      ok: true,
      listScroll: list.scrollHeight - list.clientHeight,
      noInternalScroll: list.scrollHeight <= list.clientHeight + 1,
      ctaInList: cr.top >= lr.top - 2 && cr.bottom <= lr.bottom + 2,
      ctaInBody: cr.top >= br.top - 2 && cr.bottom <= br.bottom + 2,
      emptyInBody: er.bottom <= br.bottom + 2,
      footerVisible: fr.height > 8 && fr.bottom <= br.bottom + 4,
      ctaAboveFooter: cr.bottom <= fr.top + 1,
      measured,
      listClient: list.clientHeight,
      listScrollH: list.scrollHeight,
    };
  });
  assert(
    toolsEmptyFit.ok &&
      toolsEmptyFit.noInternalScroll &&
      toolsEmptyFit.ctaInList &&
      toolsEmptyFit.ctaInBody &&
      toolsEmptyFit.ctaAboveFooter &&
      toolsEmptyFit.footerVisible,
    `tools no-match must fit empty+CTA+footer without clipping, got ${JSON.stringify(toolsEmptyFit)}`
  );

  // Cap the list artificially: content taller than viewport must still scroll to CTA.
  await page.evaluate(() => {
    const list = document.querySelector('[data-testid="tool-list"]');
    if (list) {
      list.style.maxHeight = "72px";
      list.style.height = "72px";
    }
  });
  await page.evaluate(() => {
    const list = document.querySelector('[data-testid="tool-list"]');
    const cta = document.querySelector('[data-testid="ai-create-cta"]');
    if (list && cta) {
      cta.scrollIntoView({ block: "nearest" });
      list.scrollTop = list.scrollHeight;
    }
  });
  const toolsEmptyScroll = await page.evaluate(() => {
    const list = document.querySelector('[data-testid="tool-list"]');
    const cta = document.querySelector('[data-testid="ai-create-cta"]');
    if (!list || !cta) return { ok: false };
    const lr = list.getBoundingClientRect();
    const cr = cta.getBoundingClientRect();
    return {
      ok: true,
      canScroll: list.scrollHeight > list.clientHeight + 1,
      ctaVisible: cr.top >= lr.top - 2 && cr.bottom <= lr.bottom + 2,
    };
  });
  assert(
    toolsEmptyScroll.ok && toolsEmptyScroll.canScroll && toolsEmptyScroll.ctaVisible,
    `capped tool-list must scroll to reveal CTA, got ${JSON.stringify(toolsEmptyScroll)}`
  );
  await page.evaluate(() => {
    const el = document.querySelector('[data-testid="tool-list"]');
    if (el) {
      el.style.maxHeight = "";
      el.style.height = "";
    }
  });
  await page.fill('[data-testid="search-input"]', "");
  await page.waitForTimeout(200);

  // --- History async load: height grows when rows arrive (ResizeObserver / remasure) ---
  await page.evaluate(() => {
    window.__QUICKBAR_AUDIT_DELAY_MS__ = 220;
  });
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-mode") ===
      "collapsed"
  );
  const histH0 = await page.evaluate(() => window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0);
  await page.keyboard.press("Meta+3");
  await page.waitForSelector('[data-testid="history-tab"]');
  // While loading, pane may be short; rows arriving must grow measured height.
  await page.waitForSelector('[data-testid="history-row"]');
  await page.waitForFunction(
    (prev) => {
      const h = window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0;
      const rows = document.querySelectorAll('[data-testid="history-row"]').length;
      const list = document.querySelector('[data-testid="history-list"]');
      const row = document.querySelector('[data-testid="history-row"]');
      const body = document.querySelector('[data-testid="spotlight-body"]');
      if (!list || !row || !body || rows < 2) return false;
      const rr = row.getBoundingClientRect();
      const br = body.getBoundingClientRect();
      const rowVisible = rr.top >= br.top - 2 && rr.bottom <= br.bottom + 2;
      return h > prev + 40 && rowVisible;
    },
    histH0,
    { timeout: 4000 }
  );
  const histAsync = await page.evaluate(() => ({
    h: window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0,
    rows: document.querySelectorAll('[data-testid="history-row"]').length,
  }));
  assert(
    histAsync.h > histH0 + 40 && histAsync.rows >= 2,
    `async history should grow height (${histH0} → ${JSON.stringify(histAsync)})`
  );
  await page.evaluate(() => {
    window.__QUICKBAR_AUDIT_DELAY_MS__ = 0;
  });

  // --- ⌘3 history: selected-only Enter icon + keyboard scroll ---
  await page.keyboard.press("Meta+1");
  await page.waitForSelector('[data-testid="tool-list"]');
  await page.keyboard.press("Meta+3");
  await page.waitForSelector('[data-testid="history-tab"]');
  await page.waitForSelector('[data-testid="history-list"]');
  const historyChrome = await page.evaluate(() => {
    const rows = [...document.querySelectorAll('[data-testid="history-row"]')];
    const reruns = [...document.querySelectorAll('[data-testid="history-rerun"]')];
    const selected = document.querySelector(".history-row.selected");
    const refresh = document.querySelector('[data-testid="history-refresh"]');
    const rcs = refresh ? getComputedStyle(refresh) : null;
    const search = document.querySelector('[data-testid="history-search"]');
    return {
      rowCount: rows.length,
      rerunCount: reruns.length,
      selectedHasRerun: !!(selected && selected.querySelector('[data-testid="history-rerun"]')),
      rerunLabel: reruns[0]?.getAttribute("aria-label") || "",
      refresh: refresh
        ? {
            label: refresh.getAttribute("aria-label") || "",
            title: refresh.getAttribute("title") || "",
            text: (refresh.textContent || "").replace(/\s+/g, "").trim(),
            hasSvg: !!refresh.querySelector("svg.qb-icon, svg"),
            w: refresh.getBoundingClientRect().width,
            h: refresh.getBoundingClientRect().height,
            searchH: search?.getBoundingClientRect().height || 0,
            pad: rcs?.padding,
          }
        : null,
    };
  });
  assert(historyChrome.rowCount > 5, `history should list many rows, got ${historyChrome.rowCount}`);
  assert(
    historyChrome.refresh &&
      historyChrome.refresh.hasSvg &&
      historyChrome.refresh.label === "刷新" &&
      historyChrome.refresh.title.includes("⌘R") &&
      !historyChrome.refresh.text.includes("刷新") &&
      historyChrome.refresh.w >= 28 &&
      historyChrome.refresh.w <= 36 &&
      historyChrome.refresh.h >= 28 &&
      historyChrome.refresh.h <= 36 &&
      Math.abs(historyChrome.refresh.h - historyChrome.refresh.searchH) <= 2,
    `history-refresh must be compact icon button, got ${JSON.stringify(historyChrome.refresh)}`
  );
  assert(
    historyChrome.rerunCount === 1 && historyChrome.selectedHasRerun,
    `only selected row shows Enter icon, got ${JSON.stringify(historyChrome)}`
  );
  assert(
    historyChrome.rerunLabel.includes("Enter") || historyChrome.rerunLabel.includes("重跑"),
    `rerun aria-label should mention Enter, got ${historyChrome.rerunLabel}`
  );
  const historyCompact = await page.evaluate(() => {
    const row = document.querySelector('[data-testid="history-row"]');
    const rerun = document.querySelector('[data-testid="history-rerun"]');
    if (!row || !rerun) return null;
    const rr = row.getBoundingClientRect();
    const br = rerun.getBoundingClientRect();
    const cs = getComputedStyle(rerun);
    return {
      rowH: rr.height,
      rerunW: br.width,
      rerunH: br.height,
      bg: cs.backgroundColor,
      borderW: cs.borderTopWidth,
    };
  });
  assert(
    historyCompact &&
      historyCompact.rowH >= 52 &&
      historyCompact.rowH <= 68 &&
      historyCompact.rerunW <= 28 &&
      historyCompact.rerunH <= 28,
    `history rows/enter icon should be compact, got ${JSON.stringify(historyCompact)}`
  );
  await page.evaluate(() => {
    const list = document.querySelector('[data-testid="history-list"]');
    if (list) {
      list.style.maxHeight = "140px";
      list.style.height = "140px";
      list.style.overflow = "auto";
    }
  });
  const histScrollBefore = await page.evaluate(
    () => document.querySelector('[data-testid="history-list"]')?.scrollTop ?? 0
  );
  for (let i = 0; i < 12; i++) await page.keyboard.press("ArrowDown");
  // Wait until selection has scrolled into the list viewport (no microtask race).
  await page.waitForFunction(
    () => {
      const list = document.querySelector('[data-testid="history-list"]');
      const sel = document.querySelector(".history-row.selected");
      if (!list || !sel) return false;
      const lr = list.getBoundingClientRect();
      const sr = sel.getBoundingClientRect();
      const visible = sr.top >= lr.top - 2 && sr.bottom <= lr.bottom + 2;
      return visible && list.scrollTop > 0;
    },
    { timeout: 3000 }
  );
  const histScroll = await page.evaluate(() => {
    const list = document.querySelector('[data-testid="history-list"]');
    const sel = document.querySelector(".history-row.selected");
    if (!list || !sel) return { ok: false };
    const lr = list.getBoundingClientRect();
    const sr = sel.getBoundingClientRect();
    return {
      ok: true,
      scrollTop: list.scrollTop,
      visible: sr.top >= lr.top - 2 && sr.bottom <= lr.bottom + 2,
      rerunCount: document.querySelectorAll('[data-testid="history-rerun"]').length,
    };
  });
  assert(histScroll.ok, "history scroll probe failed");
  assert(
    histScroll.scrollTop > histScrollBefore,
    `history ArrowDown should increase scrollTop (${histScrollBefore} → ${histScroll.scrollTop})`
  );
  assert(histScroll.visible, "selected history row should stay in list viewport");
  assert(histScroll.rerunCount === 1, "still only one Enter icon after nav");

  // --- history semantic search ---
  await page.fill('[data-testid="history-search"]', "上次清理缓存");
  await page.waitForFunction(
    () => {
      const rows = [...document.querySelectorAll('[data-testid="history-row"]')];
      const badge = document.querySelector('[data-testid="history-semantic-badge"]');
      const text = rows.map((r) => r.textContent || "").join(" ");
      return rows.length >= 1 && rows.length <= 5 && !!badge && /清理|clean/i.test(text);
    },
    { timeout: 3000 }
  );
  const histSem = await page.evaluate(() => ({
    rows: document.querySelectorAll('[data-testid="history-row"]').length,
    badge: document.querySelector('[data-testid="history-semantic-badge"]')?.textContent || "",
    text: [...document.querySelectorAll('[data-testid="history-row"]')]
      .map((r) => r.textContent || "")
      .join(" "),
  }));
  assert(
    histSem.rows >= 1 &&
      histSem.rows <= 5 &&
      histSem.badge.length > 0 &&
      /清理|缓存|clean/i.test(histSem.text),
    `history semantic search should return clean hits + badge, got ${JSON.stringify(histSem)}`
  );
  await page.fill('[data-testid="history-search"]', "");
  await page.waitForFunction(
    () => document.querySelectorAll('[data-testid="history-row"]').length > 5,
    { timeout: 3000 }
  );

  // --- results list keyboard scroll ---
  await page.keyboard.press("Meta+1");
  await page.waitForSelector('[data-testid="tool-list"]');
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-mode") ===
      "collapsed"
  );
  await page.fill('[data-testid="search-input"]', "a");
  await page.waitForSelector('[data-testid="action-results"]');
  await page.evaluate(() => {
    const el = document.querySelector('[data-testid="action-results"]');
    if (el) {
      el.style.maxHeight = "110px";
      el.style.height = "110px";
      el.style.overflow = "auto";
    }
  });
  const resBefore = await page.evaluate(
    () => document.querySelector('[data-testid="action-results"]')?.scrollTop ?? 0
  );
  for (let i = 0; i < 8; i++) await page.keyboard.press("ArrowDown");
  await page.waitForFunction(
    () => {
      const list = document.querySelector('[data-testid="action-results"]');
      const sel = document.querySelector(".result-row.selected");
      if (!list || !sel) return false;
      const lr = list.getBoundingClientRect();
      const sr = sel.getBoundingClientRect();
      return sr.top >= lr.top - 2 && sr.bottom <= lr.bottom + 2;
    },
    { timeout: 3000 }
  );
  const resScroll = await page.evaluate(() => {
    const list = document.querySelector('[data-testid="action-results"]');
    const sel = document.querySelector(".result-row.selected");
    if (!list || !sel) return { ok: false };
    const lr = list.getBoundingClientRect();
    const sr = sel.getBoundingClientRect();
    return {
      ok: true,
      scrollTop: list.scrollTop,
      visible: sr.top >= lr.top - 2 && sr.bottom <= lr.bottom + 2,
      rows: document.querySelectorAll('[data-testid="action-result"]').length,
    };
  });
  assert(resScroll.ok && resScroll.rows >= 2, `need enough action rows, got ${JSON.stringify(resScroll)}`);
  assert(
    resScroll.scrollTop > resBefore || resScroll.visible,
    `action results should scroll or keep selection visible, got ${JSON.stringify(resScroll)} before=${resBefore}`
  );
  assert(resScroll.visible, "selected action result should be in viewport");

  // --- ↓ from collapsed ---
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-mode") ===
      "collapsed"
  );
  await page.keyboard.press("ArrowDown");
  await page.waitForSelector('[data-testid="tool-list"]');

  // resize log present + top-anchored (y stable across height changes)
  const resizeLog = await page.evaluate(() => window.__QUICKBAR_RESIZE_LOG__ || []);
  assert(resizeLog.length >= 1, "resize_panel sync called");
  const withY = resizeLog.filter((r) => typeof r?.y === "number");
  if (withY.length >= 2) {
    const ys = withY.map((r) => r.y);
    const ymin = Math.min(...ys);
    const ymax = Math.max(...ys);
    assert(
      ymax - ymin < 0.5,
      `top-anchored y should stay fixed across resizes, got ${JSON.stringify(ys.slice(0, 8))}`
    );
  }
  assert(
    resizeLog.some((r) => r?.anchorTop === true),
    `resize log should mark anchorTop, got ${JSON.stringify(resizeLog.slice(-3))}`
  );

  // Back to collapsed, then results — for gutter + height-tween checks.
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-mode") ===
      "collapsed"
  );
  // Wait until window height has settled near capsule size (tween may still be running).
  await page.waitForFunction(() => {
    const h = window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 9999;
    const last = window.__QUICKBAR_RESIZE_LOG__?.at?.(-1)?.height;
    return h < 120 && (last == null || last < 140);
  }, { timeout: 3000 });

  // Mode switch height tween: collapsed → results should log intermediate heights.
  await page.evaluate(() => {
    window.__QUICKBAR_RESIZE_LOG__ = [];
  });
  await page.fill('[data-testid="search-input"]', "静音");
  await page.waitForSelector('[data-testid="action-results"]');
  await page.waitForFunction(() => {
    const heights = (window.__QUICKBAR_RESIZE_LOG__ || [])
      .map((r) => Number(r?.height))
      .filter((n) => Number.isFinite(n) && n > 0);
    const unique = [...new Set(heights.map((n) => Math.round(n / 4) * 4))];
    const measured = window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0;
    const last = heights[heights.length - 1] || 0;
    return unique.length >= 3 && measured > 120 && measured < 900 && Math.abs(last - measured) < 40;
  }, { timeout: 4000 });
  const tweenLog = await page.evaluate(() => {
    const heights = (window.__QUICKBAR_RESIZE_LOG__ || [])
      .map((r) => Number(r?.height))
      .filter((n) => Number.isFinite(n) && n > 0);
    const unique = [...new Set(heights)];
    const measured = window.__QUICKBAR_UI__?.measurePanelHeight?.() ?? 0;
    const last = heights[heights.length - 1] || 0;
    return { count: heights.length, unique: unique.length, last, measured, heights: heights.slice(0, 16) };
  });
  assert(
    tweenLog.unique >= 3 &&
      tweenLog.measured > 120 &&
      tweenLog.measured < 900 &&
      Math.abs(tweenLog.last - tweenLog.measured) < 40,
    `mode expand should tween through intermediate heights, got ${JSON.stringify(tweenLog)}`
  );

  // Thin always-on scrollbar: content width stable; bar ~6px; no bright native track.
  const gutterStable = await page.evaluate(() => {
    const list = document.querySelector('[data-testid="action-results"]');
    const row = document.querySelector('[data-testid="action-result"]');
    const body = document.querySelector('[data-testid="spotlight-body"]');
    if (!list || !row || !body) return null;
    const measureSb = (el) => {
      const cs = getComputedStyle(el);
      return {
        overflowY: cs.overflowY,
        sbWidthProp: cs.scrollbarWidth || "",
        sbColorProp: cs.scrollbarColor || "",
        gutter: cs.scrollbarGutter || "",
        reserved: el.offsetWidth - el.clientWidth,
      };
    };
    const before = {
      listW: list.clientWidth,
      rowW: row.getBoundingClientRect().width,
      sb: measureSb(list),
      padL: getComputedStyle(body).paddingLeft,
      padR: getComputedStyle(body).paddingRight,
      theme: document.documentElement.getAttribute("data-theme") || "dark",
      colorScheme: getComputedStyle(document.documentElement).colorScheme,
      bg: getComputedStyle(document.documentElement).getPropertyValue("--bg").trim(),
    };
    const prevMax = list.style.maxHeight;
    list.style.maxHeight = "72px";
    void list.offsetHeight;
    const after = {
      listW: list.clientWidth,
      rowW: row.getBoundingClientRect().width,
      sb: measureSb(list),
    };
    list.style.maxHeight = prevMax;
    return {
      before,
      after,
      same: before.listW === after.listW && Math.abs(before.rowW - after.rowW) < 1,
      bodyPadOk:
        Number.parseFloat(before.padL) >= 8 && Number.parseFloat(before.padR) >= 8,
      thinOk: before.sb.reserved <= 8 && after.sb.reserved <= 8,
      noGutter: !String(before.sb.gutter).includes("stable"),
      noNativeSbProps:
        (!before.sb.sbWidthProp || before.sb.sbWidthProp === "auto") &&
        (!before.sb.sbColorProp || before.sb.sbColorProp === "auto"),
      darkOk:
        before.colorScheme.includes("dark") ||
        before.bg.toLowerCase().startsWith("#15") ||
        before.bg.toLowerCase().startsWith("rgb(21"),
    };
  });
  assert(
    gutterStable?.same &&
      gutterStable.bodyPadOk &&
      gutterStable.thinOk &&
      gutterStable.noGutter &&
      gutterStable.noNativeSbProps &&
      gutterStable.darkOk,
    `scrollbar must stay thin webkit (no native white track), got ${JSON.stringify(gutterStable)}`
  );

  // Single persistent dropdown shell across mode switches.
  const shellPersist = await page.evaluate(() => {
    const body = document.querySelector('[data-testid="spotlight-body"]');
    if (!body) return null;
    body.setAttribute("data-shell-probe", "1");
    return { mode: body.getAttribute("data-panel-mode"), marked: true };
  });
  assert(shellPersist?.marked, "spotlight-body present in results");
  await page.keyboard.press("Meta+1");
  await page.waitForSelector('[data-testid="tool-list"]');
  const shellAfter = await page.evaluate(() => {
    const bodies = document.querySelectorAll('[data-testid="spotlight-body"]');
    const body = bodies[0];
    return {
      count: bodies.length,
      kept: body?.getAttribute("data-shell-probe") === "1",
      mode: body?.getAttribute("data-panel-mode"),
      hasInner: !!document.querySelector('[data-testid="spotlight-panel-inner"]'),
    };
  });
  assert(
    shellAfter.count === 1 && shellAfter.kept && shellAfter.mode === "full" && shellAfter.hasInner,
    `spotlight-body should persist across mode switch, got ${JSON.stringify(shellAfter)}`
  );

  // prefers-reduced-motion: jump without intermediate steps.
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      document.querySelector('[data-testid="panel-shell"]')?.getAttribute("data-mode") ===
      "collapsed"
  );
  await page.evaluate(() => {
    window.__QUICKBAR_RESIZE_LOG__ = [];
  });
  await page.fill('[data-testid="search-input"]', "github");
  await page.waitForSelector('[data-testid="action-results"]');
  await page.waitForTimeout(280);
  const reducedTween = await page.evaluate(() => {
    const heights = (window.__QUICKBAR_RESIZE_LOG__ || [])
      .map((r) => Number(r?.height))
      .filter((n) => Number.isFinite(n) && n > 0);
    return { count: heights.length, unique: [...new Set(heights)].length, heights };
  });
  assert(
    reducedTween.unique <= 5 && reducedTween.count <= 12,
    `reduced-motion should snap (not a long tween), got ${JSON.stringify(reducedTween)}`
  );
  await page.emulateMedia({ reducedMotion: "no-preference" });

  // Tab switches: height should not reverse-shrink (empty/loading dip) before growing.
  await page.keyboard.press("Meta+1");
  await page.waitForSelector('[data-testid="tool-list"]');
  await page.waitForTimeout(200);
  await page.evaluate(() => {
    window.__QUICKBAR_RESIZE_LOG__ = [];
  });
  await page.keyboard.press("Meta+3");
  await page.waitForSelector('[data-testid="history-pane"], [data-testid="history-tab"]', {
    timeout: 4000,
  });
  await page.waitForTimeout(500);
  await page.keyboard.press("Meta+2");
  await page.waitForSelector('[data-testid="create-pane"], [data-testid="creator-shell"]', {
    timeout: 4000,
  });
  await page.waitForTimeout(450);
  await page.keyboard.press("Meta+1");
  await page.waitForSelector('[data-testid="tool-list"]');
  await page.waitForTimeout(450);
  const tabResize = await page.evaluate(() => {
    const heights = (window.__QUICKBAR_RESIZE_LOG__ || [])
      .map((r) => Number(r?.height))
      .filter((n) => Number.isFinite(n) && n > 0);
    if (!heights.length) return { ok: false, reason: "empty", heights };
    // Bounce = shrink then recover above the pre-shrink height (empty/loading dip).
    // A plain shrink when switching to a shorter tab is allowed.
    let bounces = 0;
    for (let i = 1; i < heights.length - 1; i++) {
      if (heights[i] >= heights[i - 1] - 24) continue;
      const pre = heights[i - 1];
      for (let j = i + 1; j < Math.min(i + 16, heights.length); j++) {
        if (heights[j] > pre + 8) {
          bounces += 1;
          break;
        }
      }
    }
    const first = heights[0];
    const early = heights.slice(0, Math.min(10, heights.length));
    const earlyMin = Math.min(...early);
    return {
      ok: bounces === 0 && earlyMin >= first - 16,
      bounces,
      first,
      earlyMin,
      last: heights[heights.length - 1],
      heights: heights.slice(0, 32),
    };
  });
  assert(
    tabResize.ok,
    `tab switches must not bounce height (shrink-then-grow), got ${JSON.stringify(tabResize)}`
  );

  await page.screenshot({ path: join(shotDir, "full-tools.png") });
  console.log(`PASS dom: collapsed/results/full + actions (shots → ${shotDir})`);
} finally {
  if (browser) await browser.close();
  server.close();
}

console.log("ALL spotlight CHECKS OK");
