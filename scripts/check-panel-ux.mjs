#!/usr/bin/env node
/**
 * Headless checks against Svelte panel (web/src + web/dist).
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

const helpers = read("web/src/panel/lib/helpers.ts");
assert(helpers.includes("export function actionTargets"), "helpers missing actionTargets");
assert(helpers.includes("applySessionOrder"), "helpers missing applySessionOrder");
assert(helpers.includes("groupToolsInOrder"), "helpers missing groupToolsInOrder");
assert(helpers.includes("collectActionMatches"), "helpers missing collectActionMatches");

const store = read("web/src/panel/store.svelte.ts");
assert(store.includes("sessionOrder"), "store missing sessionOrder");
assert(store.includes("resize_panel"), "store missing resize_panel");
assert(store.includes("kb-focused") || store.includes("currentFocusKey"), "store missing focus helpers");
assert(store.includes("if (inSearch) return"), "store missing search caret ←→ guard");
assert(store.includes('ev.key === "Tab"'), "store missing Tab action cycle");

const styles = [
  read("web/src/panel/components/ToolCard.svelte"),
  read("web/src/shared/tokens.css"),
].join("\n");
assert(styles.includes("scrollbar-width: thin"), "tokens missing thin scrollbar");
assert(styles.includes("rgba(110, 231, 183, 0.14)"), "soft kb-focused missing");
assert(styles.includes("rgba(255, 255, 255, 0.035)"), "soft kb-selected missing");
assert(!styles.includes("outline: 2px solid #6ee7b7"), "thick outline must stay gone");
assert(styles.includes("tool-group") || read("web/src/panel/components/GroupSection.svelte").includes("tool-group"), "group styles missing");
const titlebar = read("web/src/panel/components/Titlebar.svelte");
assert(
  existsSync(join(root, "web/src/shared/icons/Icon.svelte")),
  "missing Icon.svelte"
);
assert(
  existsSync(join(root, "web/src/shared/icons/BrandMark.svelte")),
  "missing BrandMark.svelte"
);
assert(
  titlebar.includes("BrandMark") || titlebar.includes("chevrons-up-down"),
  "titlebar missing SVG icons"
);
assert(existsSync(join(root, "tools/system/icon.svg")), "system icon.svg missing");
assert(existsSync(join(root, "tools/links/icon.svg")), "links icon.svg missing");
assert(existsSync(join(root, "tools/test/icon.svg")), "test icon.svg missing");
assert(read("tools/system/tool.yaml").includes("icon.svg"), "system yaml should use icon.svg");
assert(!read("tools/test/tool.yaml").includes("🧪"), "test yaml still has emoji icon");
console.log("PASS web panel symbols + soft focus + scrollbar + icon system");

const distIndex = join(root, "web/dist/index.html");
if (!existsSync(distIndex)) {
  const r = spawnSync("npm", ["run", "build:web"], {
    cwd: root,
    encoding: "utf8",
    stdio: "inherit",
  });
  assert(r.status === 0, "build:web failed");
}
assert(existsSync(distIndex), "web/dist/index.html missing after build");
assert(existsSync(join(root, "web/dist/settings.html")), "web/dist/settings.html missing");
console.log("PASS web/dist built");

async function domCheck() {
  let playwright;
  try {
    playwright = await import("playwright");
  } catch {
    try {
      spawnSync("npm", ["install", "--no-save", "--no-package-lock", "playwright"], {
        cwd: root,
        encoding: "utf8",
        stdio: "ignore",
      });
      playwright = await import(join(root, "node_modules/playwright/index.mjs")).catch(() =>
        import("playwright")
      );
    } catch {
      console.log("SKIP dom: playwright unavailable");
      return;
    }
  }

  const mime = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".svg": "image/svg+xml",
  };
  const dist = join(root, "web/dist");
  const server = createServer((req, res) => {
    let rel = (req.url || "/").split("?")[0];
    if (rel === "/") rel = "/index.html";
    const file = join(dist, rel.replace(/^\//, ""));
    try {
      const body = readFileSync(file);
      const ext = file.slice(file.lastIndexOf("."));
      res.writeHead(200, { "Content-Type": mime[ext] || "application/octet-stream" });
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
    window.__resizeCalls = [];
    window.__QUICKBAR_ON_RESIZE_PANEL__ = (args) => window.__resizeCalls.push(args);
    let tools = [
      {
        id: "system",
        name: "系统工具",
        group: "系统",
        busy: false,
        pinned: false,
        usage_score: 0.1,
        status: { kind: "unknown", label: "无状态" },
        models: [],
        actions: [
          { id: "mute", label: "静音" },
          { id: "unmute", label: "取消静音" },
          { id: "terminal", label: "打开终端" },
        ],
      },
      {
        id: "links",
        name: "常用网址",
        group: "链接",
        busy: false,
        pinned: false,
        usage_score: 0.9,
        status: { kind: "unknown", label: "无状态" },
        models: [],
        actions: [
          { id: "github", label: "GitHub" },
          { id: "brew", label: "Homebrew" },
        ],
      },
      {
        id: "orphan",
        name: "未分组",
        busy: false,
        pinned: false,
        usage_score: 0,
        status: { kind: "unknown", label: "无状态" },
        models: [],
        actions: [{ id: "run", label: "运行" }],
      },
    ];
    tools = [tools[1], tools[0], tools[2]];
    window.__QUICKBAR_MOCK_INVOKE__ = async function (cmd, args) {
      if (cmd === "list_tools") {
        const copy = JSON.parse(JSON.stringify(tools));
        if (window.__bumpUsage) {
          const sys = copy.find((t) => t.id === "system");
          if (sys) sys.usage_score = 9;
          copy.sort((a, b) => (b.usage_score || 0) - (a.usage_score || 0));
        }
        return copy;
      }
      if (cmd === "run_tool_action") {
        window.__lastRun = { ...args };
        window.__bumpUsage = true;
        const t = tools.find((x) => x.id === args.toolId);
        if (t) t.usage_score = (t.usage_score || 0) + 5;
        return { ok: true, message: "ok" };
      }
      if (cmd === "pin_tool") {
        const t = tools.find((x) => x.id === args.toolId);
        if (t) t.pinned = true;
        tools = [...tools].sort((a, b) => Number(b.pinned) - Number(a.pinned));
        return JSON.parse(JSON.stringify(tools));
      }
      if (cmd === "unpin_tool") {
        const t = tools.find((x) => x.id === args.toolId);
        if (t) t.pinned = false;
        return JSON.parse(JSON.stringify(tools));
      }
      if (cmd === "move_pinned_tool") return JSON.parse(JSON.stringify(tools));
      if (cmd === "hide_panel") return null;
      if (cmd === "resize_panel") {
        window.__resizeCalls.push(args);
        return null;
      }
      if (cmd === "reload_tools") return JSON.parse(JSON.stringify(tools));
      if (cmd === "get_app_version") return "0.2.5";
      return null;
    };
  });

  await page.goto(`http://127.0.0.1:${port}/index.html`, {
    waitUntil: "networkidle",
  });
  await page.waitForFunction(() => window.__QUICKBAR_UI__, null, { timeout: 10000 });

  const result = await page.evaluate(async () => {
    const fails = [];
    const ui = window.__QUICKBAR_UI__;
    const order = () =>
      [...document.querySelectorAll("[data-tool-id]")].map((el) =>
        el.getAttribute("data-tool-id")
      );
    const groupNames = () =>
      [...document.querySelectorAll(".tool-group")].map((el) =>
        el.getAttribute("data-group")
      );

    localStorage.removeItem("quickbar.toolExpanded");
    localStorage.removeItem("quickbar.groupCollapsed");
    await new Promise((r) => setTimeout(r, 80));

    if (order()[0] !== "links") fails.push("initial order expected links first got " + order());
    if (groupNames()[0] !== "链接" || groupNames().at(-1) !== "其他") {
      fails.push("group order expected 链接…其他 got " + groupNames());
    }

    ui.selectedIndex = 0;
    ui.selectedActionIndex = 0;
    document.getElementById("search-input")?.blur();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    await new Promise((r) => setTimeout(r, 20));
    const focused = document.querySelector(".kb-focused");
    if (!focused || focused.dataset.action !== "brew") {
      fails.push("ArrowRight should focus brew got " + focused?.dataset.action);
    }

    ui.selectedActionIndex = 0;
    ui.renderTools(ui.lastTools);
    const search = document.getElementById("search-input");
    search.focus();
    search.value = "ab";
    search.setSelectionRange(1, 1);
    const beforeAction = ui.selectedActionIndex;
    search.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    if (ui.selectedActionIndex !== beforeAction) {
      fails.push("ArrowRight in search should not move action focus");
    }
    search.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", bubbles: true }));
    if (ui.selectedActionIndex === beforeAction) {
      fails.push("Tab in search should move action focus");
    }
    search.blur();

    const hBefore = ui.measurePanelHeight();
    ui.setToolExpanded("links", false);
    await new Promise((r) => setTimeout(r, 50));
    if (!document.querySelector('.tool[data-tool-id="links"]')?.classList.contains("collapsed")) {
      fails.push("links should be collapsed");
    }
    const hAfter = ui.measurePanelHeight();
    if (!(hAfter <= hBefore)) fails.push("collapse should shrink height " + hBefore + "->" + hAfter);

    ui.setToolExpanded("system", false);
    ui.setSearch("取消静音");
    await new Promise((r) => setTimeout(r, 30));
    if (!ui.actionMatchList?.length) fails.push("action search should match 取消静音");
    if (!ui.isToolExpanded("system")) fails.push("action search should auto-expand system");
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await new Promise((r) => setTimeout(r, 80));
    if (!window.__lastRun || window.__lastRun.actionId !== "unmute") {
      fails.push("Enter after action search expected unmute got " + JSON.stringify(window.__lastRun));
    }

    ui.setSearch("");
    await new Promise((r) => setTimeout(r, 20));
    if (ui.sessionOrder?.[0] !== "links") {
      fails.push("sessionOrder freeze failed got " + ui.sessionOrder);
    }

    ui.forceReorder = true;
    ui.sessionOrder = null;
    const resorted = [
      { ...(ui.lastTools.find((t) => t.id === "system") || { id: "system", name: "系统工具", group: "系统", actions: [] }), usage_score: 99, pinned: false },
      { ...(ui.lastTools.find((t) => t.id === "links") || { id: "links", name: "常用网址", group: "链接", actions: [] }), usage_score: 0.1, pinned: false },
      { ...(ui.lastTools.find((t) => t.id === "orphan") || { id: "orphan", name: "未分组", actions: [] }), usage_score: 0, pinned: false },
    ];
    ui.renderTools(resorted, { reorder: true });
    await new Promise((r) => setTimeout(r, 40));
    if (order()[0] !== "system") fails.push("reorder reopen expected system first got " + order());

    ui.applyPanelResize();
    if (!ui.lastResizePanel?.height || ui.lastResizePanel.height < 160) {
      fails.push("resize height missing " + JSON.stringify(ui.lastResizePanel));
    }

    return fails.length ? "FAIL " + fails.join("; ") : "PASS svelte-panel-ux";
  });

  await browser.close();
  server.close();
  assert(String(result).startsWith("PASS"), "dom: " + result);
  console.log("PASS dom: " + result);
}

await domCheck();
console.log("ALL panel UX CHECKS OK");
