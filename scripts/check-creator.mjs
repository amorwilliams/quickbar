#!/usr/bin/env node
/**
 * Creator window + provider surface checks (static + Playwright DOM states).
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

function read(rel) {
  return readFileSync(join(root, rel), "utf8");
}

assert(existsSync(join(root, "skills/quickbar-tool-maker/SKILL.md")), "skill missing");
assert(read("src-tauri/src/core/creator/provider.rs").includes("ToolGenerationProvider"), "provider trait");
assert(read("src-tauri/src/core/creator/pi.rs").includes("PiProvider"), "pi provider");
assert(
  read("src-tauri/src/core/creator/pi.rs").includes("SuggestionTarget::Pi") &&
    read("src-tauri/src/core/creator/pi.rs").includes("model_provider") &&
    read("src-tauri/src/core/creator/pi.rs").includes("deepseek"),
  "creator pi uses prefs AI model / deepseek path"
);
assert(
  read("src-tauri/src/core/creator/mod.rs").includes("SuggestionTarget::Pi") &&
    read("src-tauri/src/core/daemon.rs").includes("ai_target"),
  "creator start + context wire ai_target from prefs"
);
assert(read("src-tauri/src/core/creator/mod.rs").includes("CreatorService"), "creator service");
assert(
  read("web/src/panel/components/CreateTab.svelte").includes("Pi · ${model}") &&
    !read("web/src/panel/components/CreateTab.svelte").includes("Pi · Splash 就绪"),
  "create tab pill shows selected model, not Splash-only ready"
);
assert(
  read("web/src/creator/promptDraft.ts").includes("quickbar.creatorPromptDraft") &&
    read("web/src/creator/store.svelte.ts").includes("scheduleSavePrompt") &&
    read("web/src/panel/components/CreateTab.svelte").includes("scheduleSavePrompt"),
  "creator prompt draft persistence wired"
);
assert(
  read("web/src/panel/store.svelte.ts").includes("ResizeObserver") &&
    !read("web/src/panel/store.svelte.ts").includes(", 640)") &&
    read("web/src/panel/App.svelte").includes("creator-body-inner"),
  "create pane uses intrinsic height + ResizeObserver (no 640 cap)"
);
assert(
  read("web/src/creator/eventChat.ts").includes("eventsToChatLines") &&
    read("web/src/panel/components/CreateTab.svelte").includes("eventsToChatLines") &&
    read("web/src/creator/creator.css").includes(".chat-pane") &&
    read("src-tauri/src/core/creator/pi.rs").includes("emit_pi_json_event") &&
    read("src-tauri/src/core/creator/pi.rs").includes("parse_message_update_keeps_text_delta_only"),
  "creator running view is chat-like (no raw pi JSON dumps)"
);
assert(
  read("src-tauri/src/core/creator/pi.rs").includes("SuggestionTarget::Pi") &&
    read("src-tauri/src/core/creator/pi.rs").includes("splash_stopped") &&
    read("src-tauri/src/core/creator/pi.rs").includes(
      "status_available_for_pi_deepseek_without_splash"
    ),
  "pi cloud models skip splash_stopped"
);
assert(
  read("src-tauri/src/lib.rs").includes("open_creator_window") ||
    read("src-tauri/src/commands/windows.rs").includes("open_creator_window"),
  "lib open_creator"
);
assert(
  read("src-tauri/src/lib.rs").includes("creator_start") ||
    read("src-tauri/src/commands/creator.rs").includes("creator_start"),
  "lib creator_start"
);
assert(
  read("src-tauri/tauri.conf.json").includes('"label": "spotlight"') ||
    read("src-tauri/tauri.conf.json").includes('"label": "creator"'),
  "tauri spotlight/creator window"
);
assert(
  read("src-tauri/capabilities/default.json").includes('"spotlight"') ||
    read("src-tauri/capabilities/default.json").includes('"creator"'),
  "caps spotlight/creator window"
);
assert(
  read("web/src/panel/App.svelte").includes("tab-create") ||
    read("web/src/panel/components/CreateTab.svelte").includes("creator-shell"),
  "create tab in spotlight"
);
assert(
  read("web/src/panel/components/CreateTab.svelte").includes("creator-related-tools") &&
    read("web/src/panel/components/CreateTab.svelte").includes("relatedTools") &&
    read("web/src/creator/store.svelte.ts").includes("relatedTools") &&
    read("web/src/creator/creator.css").includes(".related-tools"),
  "create tab shows draft relatedTools"
);
assert(read("src-tauri/capabilities/default.json").includes("allow-creator"), "caps allow-creator");
assert(
  read("src-tauri/permissions/quickbar.toml").includes('identifier = "allow-creator"'),
  "perm allow-creator"
);
assert(read("vite.config.ts").includes("creator.html"), "vite creator input");
assert(existsSync(join(root, "web/creator.html")), "creator.html");
assert(read("web/src/creator/App.svelte").includes('data-testid="creator-shell"'), "creator shell");
assert(!existsSync(join(root, "web/src/panel/components/Titlebar.svelte")), "Titlebar removed");
assert(read("README.md").includes("创建工具") || read("docs/AI_TOOL_AUTHORING.md").includes("创建"), "docs mention");
console.log("PASS creator static symbols + ACL surface");

const dist = join(root, "web/dist");
if (!existsSync(join(dist, "creator.html"))) {
  console.log("web/dist/creator.html missing — building web…");
  const b = spawnSync("npm", ["run", "build:web"], { cwd: root, stdio: "inherit" });
  assert(b.status === 0, "build:web failed");
}

let chromium;
try {
  ({ chromium } = await import("playwright"));
} catch (err) {
  console.log("SKIP dom: " + err.message);
  console.log("ALL creator CHECKS OK");
  process.exit(0);
}

function mime(p) {
  if (p.endsWith(".html")) return "text/html";
  if (p.endsWith(".js")) return "text/javascript";
  if (p.endsWith(".css")) return "text/css";
  if (p.endsWith(".svg")) return "image/svg+xml";
  return "application/octet-stream";
}

const server = createServer((req, res) => {
  let url = req.url?.split("?")[0] || "/";
  if (url === "/") url = "/creator.html";
  const file = join(dist, url.replace(/^\//, ""));
  if (!existsSync(file)) {
    res.writeHead(404);
    res.end("missing " + url);
    return;
  }
  res.writeHead(200, { "Content-Type": mime(file) });
  res.end(readFileSync(file));
});

await new Promise((r) => server.listen(0, "127.0.0.1", r));
const port = server.address().port;
const browser = await chromium.launch({ headless: true });
const page = await browser.newPage();

await page.addInitScript(() => {
  window.__TAURI__ = {
    core: { invoke: async () => null },
    event: { listen: async () => () => {} },
  };
  const mode = new URLSearchParams(location.search).get("mode") || "input";
  const ai = new URLSearchParams(location.search).get("ai") || "splash";
  window.__QUICKBAR_STATE__ = { mode, tested: mode === "ready" ? false : false, ai };
  window.__QUICKBAR_MOCK_INVOKE__ = async (cmd) => {
    const st = window.__QUICKBAR_STATE__;
    const readyDraft = () => ({
      id: "d1",
      provider: "pi",
      prompt: "做一个 hello 工具",
      phase:
        st.mode === "done"
          ? "installed"
          : st.mode === "fail"
            ? "failed"
            : st.mode === "running"
              ? "running"
              : "ready",
      events: [
        { kind: "status", message: "启动 pi" },
        { kind: "log", stream: "stdout", line: "wrote files" },
        { kind: "done", summary: "ok" },
      ],
      files: ["tool.yaml", "run.sh"],
      validate:
        st.mode === "fail"
          ? { ok: false, errors: ["entry not found"], warnings: [] }
          : { ok: true, errors: [], warnings: [], toolId: "hello", toolName: "Hello" },
      preview: {
        id: "hello",
        name: "Hello",
        icon: "👋",
        toolType: "script",
        runtime: "bash",
        actions: [{ id: "run", label: "Run", confirm: false }],
        permissions: [],
        dangerousPermissions: false,
        files: [{ path: "tool.yaml", name: "tool.yaml", content: "id: hello\nname: Hello\n" }],
      },
      test: st.tested ? { ok: true, message: "hi", durationMs: 3 } : undefined,
      install:
        st.mode === "done" ? { ok: true, id: "hello", path: "/tmp/hello" } : undefined,
      draftDir: "/tmp/d1",
      relatedTools: [
        {
          toolId: "system",
          name: "系统工具",
          description: "清理与静音",
          actions: ["clean(清理缓存)"],
          score: 0.8,
        },
      ],
    });

    if (cmd === "get_theme") {
      return { preferenceId: "dark", preference: "dark", resolved: "dark" };
    }
    if (cmd === "set_window_background") return null;
    if (cmd === "resize_creator") return null;
    if (cmd === "close_creator_window") return null;
    if (cmd === "get_creator_providers") {
      return [
        {
          id: "pi",
          displayName: "Pi",
          available: true,
          model: "local/demo",
          modelLabel: "demo",
          hints: [],
        },
      ];
    }
    if (cmd === "get_creator_bootstrap") {
      if (st.ai === "pi:deepseek/deepseek-flash" || st.ai === "deepseek") {
        return {
          providers: [
            {
              id: "pi",
              displayName: "Pi",
              available: true,
              model: "deepseek/deepseek-flash",
              modelLabel: "DeepSeek/deepseek-flash",
              hints: [],
            },
          ],
          defaultProvider: "pi",
          draft: st.mode === "input" ? null : readyDraft(),
          examplePrompts: ["示例清理缓存", "示例二维码"],
          defaultTimeoutSecs: 180,
          creatorShortcutDefault: "CommandOrControl+Shift+K",
        };
      }
      return {
        providers: [
          {
            id: "pi",
            displayName: "Pi",
            available: true,
            model: "local/demo",
            modelLabel: "demo",
            hints: [],
          },
        ],
        defaultProvider: "pi",
        draft: st.mode === "input" ? null : readyDraft(),
        examplePrompts: ["示例清理缓存", "示例二维码"],
        defaultTimeoutSecs: 180,
        creatorShortcutDefault: "CommandOrControl+Shift+K",
      };
    }
    if (cmd === "get_creator_draft") {
      return st.mode === "input" ? null : readyDraft();
    }
    if (cmd === "creator_start") {
      st.mode = "running";
      return { ...readyDraft(), phase: "running" };
    }
    if (cmd === "creator_cancel") {
      st.mode = "input";
      return null;
    }
    if (cmd === "creator_discard") {
      st.mode = "input";
      return null;
    }
    if (cmd === "creator_retry") {
      st.mode = "running";
      return { ...readyDraft(), phase: "running" };
    }
    if (cmd === "creator_test") {
      st.tested = true;
      return readyDraft();
    }
    if (cmd === "creator_install") {
      st.mode = "done";
      return readyDraft();
    }
    return null;
  };
});

async function gotoMode(mode) {
  await page.goto(`http://127.0.0.1:${port}/creator.html?mode=${mode}`, {
    waitUntil: "networkidle",
  });
  await page.waitForSelector('[data-testid="creator-shell"]');
}

await gotoMode("input");
assert(
  (await page.getAttribute('[data-testid="creator-shell"]', "data-phase")) === "input",
  "input phase"
);
await page.waitForSelector('[data-testid="creator-prompt"]');
await page.waitForSelector('[data-testid="provider-pill"]');
await page.waitForSelector('[data-testid="creator-actions"]');
assert(
  (await page.locator('[data-testid="example-chips"]').count()) === 0,
  "example prompt chips removed"
);
const generateLayout = await page.evaluate(() => {
  const row = document.querySelector('[data-testid="creator-actions"]');
  const btn = document.querySelector('[data-testid="creator-generate"]');
  if (!row || !btn) return null;
  const rr = row.getBoundingClientRect();
  const br = btn.getBoundingClientRect();
  return {
    btnNearRight: br.right >= rr.right - 8,
    btnAfterHint: br.left > rr.left + 40,
  };
});
assert(
  generateLayout?.btnNearRight && generateLayout?.btnAfterHint,
  `generate button should sit on the right of actions row, got ${JSON.stringify(generateLayout)}`
);

// Draft persistence: type → debounce save → reload restores (does not clobber if already typed).
await page.fill('[data-testid="creator-prompt"]', "草稿 hello 工具");
await page.waitForFunction(
  () => localStorage.getItem("quickbar.creatorPromptDraft") === "草稿 hello 工具",
  { timeout: 2000 }
);
await page.reload({ waitUntil: "networkidle" });
await page.waitForSelector('[data-testid="creator-prompt"]');
assert(
  (await page.locator('[data-testid="creator-prompt"]').inputValue()) === "草稿 hello 工具",
  "creator prompt draft restores after reload"
);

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
  `unfocused textarea faint border, got ${JSON.stringify(taBorder)}`
);

await page.fill('[data-testid="creator-prompt"]', "做一个 hello 工具");
await page.click('[data-testid="creator-generate"]');
await page.waitForFunction(() => {
  const el = document.querySelector('[data-testid="creator-shell"]');
  return el && el.getAttribute("data-phase") === "running";
});
assert(await page.locator('[data-testid="creator-log"]').count(), "log pane while running");
const runningSlack = await page.evaluate(() => {
  const log = document.querySelector('[data-testid="creator-log"]');
  if (!log) return null;
  const kids = [...log.children].reduce((s, c) => s + c.getBoundingClientRect().height, 0);
  return { logH: log.getBoundingClientRect().height, kids, slack: log.getBoundingClientRect().height - kids };
});
assert(
  runningSlack && runningSlack.slack < 80,
  `running chat-pane should hug lines, got ${JSON.stringify(runningSlack)}`
);

// pi:deepseek path: available + no Splash 未运行 (splash_running=false implied by mock).
await page.goto(`http://127.0.0.1:${port}/creator.html?mode=input&ai=pi:deepseek/deepseek-flash`, {
  waitUntil: "networkidle",
});
await page.waitForSelector('[data-testid="provider-pill"]');
const deepseekPill = await page.locator('[data-testid="provider-pill"]').innerText();
assert(
  deepseekPill.includes("DeepSeek") && !deepseekPill.includes("Splash"),
  `deepseek pill ok without Splash hint, got ${deepseekPill}`
);
assert((await page.locator('[data-testid="provider-hints"]').count()) === 0, "no splash hints for deepseek");

await gotoMode("fail");
await page.waitForSelector('[data-testid="validate-box"]');
assert(await page.locator('[data-testid="retry-with-errors"]').count(), "retry button");

await gotoMode("ready");
await page.waitForSelector('[data-testid="preview-card"]');
await page.waitForSelector('[data-testid="file-preview"]');
await page.click('[data-testid="test-run"]');
await page.waitForSelector('[data-testid="test-result"]');
await page.click('[data-testid="install"]');
await page.waitForSelector('[data-testid="done-box"]');

const theme = await page.evaluate(() => document.documentElement.dataset.theme);
assert(theme === "light" || theme === "dark", "theme dataset");

console.log("PASS dom: creator input/running/result/retry/install/theme");
await browser.close();
server.close();
console.log("ALL creator CHECKS OK");
