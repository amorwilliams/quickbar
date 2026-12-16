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
assert(store.includes("schedulePanelResize"), "store missing schedulePanelResize");
assert(
  store.includes("requestAnimationFrame") && store.includes("#lastAppliedHeight"),
  "schedulePanelResize should rAF + skip unchanged calibrate"
);
assert(
  !store.includes("setTimeout(run, 170)") && !/, 170\)/.test(store.match(/schedulePanelResize[\s\S]*?^\s{2}\}/m)?.[0] || ""),
  "schedulePanelResize should not dual-jump at 170ms"
);
assert(
  store.includes("#runHeightAnim") && store.includes("HEIGHT_ANIM_MS"),
  "store should drive synced height animation"
);
assert(
  store.includes('from "svelte/motion"') && store.includes("tweened"),
  "height anim should use svelte/motion tweened (no heavy anim libs)"
);
assert(
  !store.includes("gsap") && !store.includes("GSAP"),
  "must not introduce GSAP"
);
assert(
  store.includes("prefersReducedMotion"),
  "height anim should respect prefers-reduced-motion"
);
assert(
  store.includes("applyPanelResize") && /#runHeightAnim[\s\S]*applyPanelResize/.test(store),
  "height anim ticks should call applyPanelResize"
);
assert(
  existsSync(join(root, "web/src/panel/lib/heightAnim.ts")),
  "missing heightAnim helper"
);
assert(
  !read("web/src/panel/components/ToolCard.svelte").includes("grid-template-rows"),
  "ToolCard should not animate layout height via grid-template-rows"
);
assert(
  !read("web/src/panel/components/GroupSection.svelte").includes("grid-template-rows"),
  "GroupSection should not animate layout height via grid-template-rows"
);
assert(
  !/tool-body-in\s+120ms/.test(read("web/src/panel/components/ToolCard.svelte")),
  "tool height should not use CSS keyframe layout anim"
);
assert(
  !/group-body-in\s+120ms/.test(read("web/src/panel/components/GroupSection.svelte")),
  "group height should not use CSS keyframe layout anim"
);
assert(
  /setAllExpanded[\s\S]*#runHeightAnim|setAllExpanded[\s\S]*HEIGHT_ANIM/.test(store),
  "setAllExpanded should use height anim"
);
assert(store.includes("anyCollapsed"), "store missing anyCollapsed");
assert(
  store.includes("groupCollapsedMap") && /setAllExpanded[\s\S]*GROUP_COLLAPSED|setAllExpanded[\s\S]*groupCollapsedMap/.test(store),
  "setAllExpanded should update groupCollapsedMap"
);
assert(
  read("web/src/panel/components/Footer.svelte").includes("anyCollapsed") ||
    read("web/src/panel/components/Footer.svelte").includes("btn-expand-toggle"),
  "footer should host expand toggle"
);
assert(store.includes("Math.max(60") || store.includes("Math.max(60,"), "measure floor should be 60");

const appCss = read("web/src/panel/App.svelte");
assert(/\.panel-shell[\s\S]*height:\s*100%/.test(appCss), "panel-shell should height 100%");
assert(/\.panel-shell[\s\S]*min-height:\s*0/.test(appCss), "panel-shell should min-height 0");
assert(/\.tool-list[\s\S]*overflow:\s*auto/.test(appCss), "tool-list should overflow auto");
assert(/\.tool-list[\s\S]*min-height:\s*0/.test(appCss), "tool-list should min-height 0");
const footerCss = read("web/src/panel/components/Footer.svelte");
assert(footerCss.includes("margin-top: auto"), "footer should margin-top auto");
const tokens = read("web/src/shared/tokens.css");
assert(/#app[\s\S]*height:\s*100%/.test(tokens), "#app should height 100%");
assert(/#app[\s\S]*overflow:\s*hidden/.test(tokens), "#app should overflow hidden");
assert(/html,\s*body[\s\S]*height:\s*100%/.test(tokens), "html,body should height 100%");
const panelCmd = read("src-tauri/src/commands/panel.rs");
assert(
  panelCmd.includes("MIN_H: f64 = 64") ||
    read("src-tauri/src/lib.rs").includes("MIN_H: f64 = 64"),
  "resize_panel MIN_H should be 64"
);
assert(
  panelCmd.includes("MAX_CAP: f64 = 900") ||
    read("src-tauri/src/lib.rs").includes("MAX_CAP: f64 = 900"),
  "resize_panel MAX_CAP should be 900"
);
assert(
  read("src-tauri/tauri.conf.json").includes('"backgroundColor": "#15171c"'),
  "panel window should set dark backgroundColor matching --bg"
);
assert(
  read("src-tauri/src/lib.rs").includes("set_background_color") &&
    (read("src-tauri/src/lib.rs").includes("WINDOW_BG_DARK") ||
      read("src-tauri/src/lib.rs").includes("PANEL_BG")),
  "setup should set_background_color on panel webview"
);
assert(
  /#app[\s\S]*background:\s*var\(--bg\)/.test(tokens),
  "#app should paint dark --bg to avoid resize flash"
);
assert(
  read("vite.config.ts").includes('host: "127.0.0.1"') ||
    read("vite.config.ts").includes("host: '127.0.0.1'"),
  "vite server.host should be 127.0.0.1 for tauri.devUrl"
);

const styles = [
  read("web/src/panel/components/ToolCard.svelte"),
  tokens,
].join("\n");
{
  const tokWebkit = tokens.split("@-moz-document")[0];
  assert(
    tokens.includes("::-webkit-scrollbar") && tokens.includes("width: 6px"),
    "tokens missing 6px ::-webkit-scrollbar"
  );
  assert(
    !/\*\s*\{[^}]*scrollbar-width:/s.test(tokWebkit) &&
      !/\.scroll-stable\s*\{[^}]*scrollbar-width:/s.test(tokWebkit),
    "WebKit must not set scrollbar-width outside @-moz-document (causes bright native track)"
  );
  assert(
    tokens.includes("scrollbar-thumb") && tokens.includes("transparent"),
    "tokens missing transparent track / thumb tokens"
  );
}
assert(
  styles.includes("accent-soft") || styles.includes("--accent-soft") || styles.includes("rgba(124, 140, 255"),
  "soft kb-focused accent missing"
);
assert(
  styles.includes("--row-selected") || styles.includes("rgba(255, 255, 255, 0.035)"),
  "soft kb-selected missing"
);
assert(!styles.includes("outline: 2px solid #6ee7b7"), "thick outline must stay gone");
assert(tokens.includes("--radius-lg") || read("web/src/shared/tokens.css").includes("--radius-lg"), "radius tokens missing");
assert(read("web/src/shared/tokens.css").includes("prefers-reduced-motion"), "reduced-motion missing");
assert(read("web/src/shared/tokens.css").includes("#7c8cff") || read("web/src/shared/tokens.css").includes("--accent: #7c"), "indigo accent missing");
assert(!existsSync(join(root, "web/src/panel/components/Titlebar.svelte")), "Titlebar.svelte should be removed");
assert(read("web/src/panel/App.svelte").includes("SearchBar"), "spotlight should start with SearchBar");
assert(!read("web/src/panel/App.svelte").includes("Titlebar"), "App should not import Titlebar");
assert(styles.includes("tool-group") || read("web/src/panel/components/GroupSection.svelte").includes("tool-group"), "group styles missing");
assert(
  existsSync(join(root, "web/src/shared/icons/Icon.svelte")),
  "missing Icon.svelte"
);
assert(
  existsSync(join(root, "web/src/shared/icons/BrandMark.svelte")),
  "missing BrandMark.svelte"
);
assert(
  read("web/src/panel/components/Footer.svelte").includes("chevrons-up-down") ||
    read("web/src/panel/components/Footer.svelte").includes("settings"),
  "footer missing action icons"
);
assert(existsSync(join(root, "tools/splash.svg")), "splash.svg missing");
assert(existsSync(join(root, "tools/splash.yaml")), "splash.yaml missing");
assert(existsSync(join(root, "tools/examples/hello-bash/tool.yaml")), "hello-bash example missing");
assert(
  !existsSync(join(root, "tools/system")) &&
    !existsSync(join(root, "tools/links")) &&
    !existsSync(join(root, "tools/test")),
  "system/links/test should be removed from builtin tools/"
);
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
  } catch (err) {
    throw new Error(
      `playwright missing (add as devDependency / npm ci): ${err?.message || err}`
    );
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
  const page = await browser.newPage({ viewport: { width: 300, height: 560 } });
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
      if (cmd === "get_theme") {
        return { preference: "follow_system", preferenceId: "follow_system" };
      }
      if (cmd === "get_spotlight_opacity") return 93;
      if (cmd === "set_spotlight_opacity") return Number(args?.percent) || 93;
      if (cmd === "set_theme") {
        return {
          preference: args?.preference || "follow_system",
          preferenceId: args?.preference || "follow_system",
        };
      }
      if (cmd === "set_window_background") return null;
      return null;
    };
  });

  const consoleErrors = [];
  page.on("console", (msg) => {
    if (msg.type() === "error") consoleErrors.push(msg.text());
  });
  page.on("pageerror", (err) => {
    consoleErrors.push(String(err?.message || err));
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
    ui.expandFullTools?.();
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

    // Gap under footer relative to spotlight-body content box (body may have
    // outer margin for rounded corners/shadow; padding is intentional inset).
    const footerGap = () => {
      const footer = document.querySelector('[data-testid="footer"]');
      const body = document.querySelector('[data-testid="spotlight-body"]');
      const sh = document.querySelector('[data-testid="panel-shell"]');
      if (!footer) return 999;
      const box = body || sh;
      if (!box) return 999;
      if (body) {
        const st = getComputedStyle(body);
        const padB = parseFloat(st.paddingBottom) || 0;
        const borderB = parseFloat(st.borderBottomWidth) || 0;
        const contentBottom = body.getBoundingClientRect().bottom - borderB - padB;
        return contentBottom - footer.getBoundingClientRect().bottom;
      }
      return sh.getBoundingClientRect().bottom - footer.getBoundingClientRect().bottom;
    };
    const appH = document.getElementById("app")?.getBoundingClientRect().height || 0;
    if (appH < window.innerHeight - 2) {
      fails.push("#app should fill viewport height app=" + appH + " win=" + window.innerHeight);
    }
    // Tall viewport: footer must sit on the body content bottom (above body padding).
    if (footerGap() > 2) {
      fails.push("footer should stick to shell bottom, gap=" + footerGap());
    }

    const waitFrames = (n = 2) =>
      new Promise((resolve) => {
        const step = () => {
          n -= 1;
          if (n <= 0) resolve();
          else requestAnimationFrame(step);
        };
        requestAnimationFrame(step);
      });
    const waitAnim = () => new Promise((r) => setTimeout(r, 220));
    const sampleAnim = async (n = 6) => {
      const samples = [];
      for (let i = 0; i < n; i++) {
        await waitFrames(1);
        const measure = ui.measurePanelHeight();
        const resize = window.__resizeCalls.at(-1)?.height;
        const body = document.querySelector('.tool[data-tool-id="links"] .tool-body');
        samples.push({
          measure,
          resize,
          bodyClient: body?.clientHeight ?? 0,
          bodyScroll: body?.scrollHeight ?? 0,
        });
      }
      return samples;
    };
    const isMonotonic = (vals, dir) => {
      for (let i = 1; i < vals.length; i++) {
        if (dir === "down" && vals[i] > vals[i - 1] + 1.5) return false;
        if (dir === "up" && vals[i] < vals[i - 1] - 1.5) return false;
      }
      return true;
    };

    const hBefore = ui.measurePanelHeight();
    const resizeBefore = window.__resizeCalls.length;
    ui.setToolExpanded("links", false);
    const collapseSamples = await sampleAnim(6);
    if (!(window.__resizeCalls.length > resizeBefore)) {
      fails.push("collapse should invoke resize_panel during anim");
    }
    if (!isMonotonic(collapseSamples.map((s) => s.measure), "down")) {
      fails.push("collapse measure should be monotonic down " + collapseSamples.map((s) => s.measure).join(","));
    }
    for (const s of collapseSamples) {
      if (s.resize != null && Math.abs(s.resize - s.measure) > 2) {
        fails.push("collapse mid-frame resize!=measure " + s.resize + "/" + s.measure);
        break;
      }
      // Body may overflow:hidden mid-anim; window tracks measure so panel does not clip.
      if (s.bodyClient > s.bodyScroll + 2) {
        fails.push("collapse body client taller than scroll (unexpected)");
        break;
      }
    }
    await waitAnim();
    if (!document.querySelector('.tool[data-tool-id="links"]')?.classList.contains("collapsed")) {
      fails.push("links should be collapsed");
    }
    const linksBody = document.querySelector('.tool[data-tool-id="links"] .tool-body');
    if (linksBody && getComputedStyle(linksBody).display !== "none") {
      fails.push("collapsed tool-body should end display:none");
    }
    const hAfter = ui.measurePanelHeight();
    if (!(hAfter <= hBefore)) fails.push("collapse should shrink height " + hBefore + "->" + hAfter);
    const resizeAtCollapse = window.__resizeCalls.at(-1)?.height;
    if (resizeAtCollapse !== hAfter) {
      fails.push("collapse end resize should match measure " + resizeAtCollapse + " vs " + hAfter);
    }

    // Expand with synced height anim.
    const resizeBeforeExpand = window.__resizeCalls.length;
    ui.setToolExpanded("links", true);
    const expandSamples = await sampleAnim(6);
    if (!(window.__resizeCalls.length > resizeBeforeExpand)) {
      fails.push("expand should invoke resize_panel during anim");
    }
    if (!isMonotonic(expandSamples.map((s) => s.measure), "up")) {
      fails.push("expand measure should be monotonic up " + expandSamples.map((s) => s.measure).join(","));
    }
    for (const s of expandSamples) {
      if (s.resize != null && Math.abs(s.resize - s.measure) > 2) {
        fails.push("expand mid-frame resize!=measure " + s.resize + "/" + s.measure);
        break;
      }
    }
    await waitAnim();
    if (document.querySelector('.tool[data-tool-id="links"]')?.classList.contains("collapsed")) {
      fails.push("links should be expanded");
    }
    const bodyEl = document.querySelector('.tool[data-tool-id="links"] .tool-body');
    const bodyRect = bodyEl?.getBoundingClientRect();
    if (!bodyRect || bodyRect.height < 2) {
      fails.push("expanded tool-body should be visible after anim h=" + bodyRect?.height);
    }
    if (bodyEl && getComputedStyle(bodyEl).display === "none") {
      fails.push("expanded tool-body must not be display:none");
    }
    const toolEl = document.querySelector('.tool[data-tool-id="links"]');
    if (toolEl && bodyEl) {
      const tr = toolEl.getBoundingClientRect();
      const br = bodyEl.getBoundingClientRect();
      if (br.bottom > tr.bottom + 1.5) {
        fails.push("expanded tool-body clipped by tool bounds");
      }
    }
    const hExpanded = ui.measurePanelHeight();
    if (!(hExpanded >= hAfter)) {
      fails.push("expand should grow height " + hAfter + "->" + hExpanded);
    }
    const resizeAtExpand = window.__resizeCalls.at(-1)?.height;
    if (resizeAtExpand !== hExpanded) {
      fails.push("expand end resize should match measure " + resizeAtExpand + " vs " + hExpanded);
    }

    // Groups-only collapse: expand-all must restore tool visibility.
    ui.setAllExpanded(true);
    await waitAnim();
    for (const g of ["链接", "系统", "其他"]) {
      ui.setGroupCollapsed(g, true);
    }
    await waitAnim();
    for (const g of ["链接", "系统", "其他"]) {
      if (!ui.isGroupCollapsed(g)) fails.push("group should be collapsed: " + g);
      const el = document.querySelector(`.tool-group[data-group="${g}"]`);
      if (!el?.classList.contains("collapsed")) {
        fails.push("group DOM missing collapsed class: " + g);
      }
      const gb = el?.querySelector(".group-body");
      if (gb && getComputedStyle(gb).display !== "none") {
        fails.push("collapsed group-body should end display:none: " + g);
      }
    }
    if (!ui.anyCollapsed()) fails.push("anyCollapsed should be true when groups collapsed");
    const btn = document.querySelector('[data-testid="btn-expand-toggle"]');
    if (btn && btn.getAttribute("title") !== "全部展开") {
      fails.push("tooltip should be 全部展开 when groups collapsed, got " + btn.getAttribute("title"));
    }
    // Click footer expand control (same as user).
    btn?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await waitAnim();
    for (const g of ["链接", "系统", "其他"]) {
      if (ui.isGroupCollapsed(g)) fails.push("expand-all should uncollapse group " + g);
    }
    const visibleAfterExpand = [...document.querySelectorAll("[data-tool-id]")].filter(
      (el) => el.getBoundingClientRect().height > 2
    ).length;
    if (visibleAfterExpand < 3) {
      fails.push("expand-all should show tools after group collapse, visible=" + visibleAfterExpand);
    }
    if (ui.anyCollapsed()) fails.push("anyCollapsed should be false after expand-all");

    ui.setAllToolsExpanded(false);
    await waitAnim();
    const hCollapsed = ui.measurePanelHeight();
    if (!(hCollapsed <= hAfter)) {
      fails.push("all-collapse should shrink further " + hAfter + "->" + hCollapsed);
    }
    if (!ui.anyCollapsed()) fails.push("anyCollapsed should be true after all-collapse");
    // Fit viewport to measured content: still no blank under footer.
    // (Playwright cannot resize OS window; emulate by checking layout at content height.)
    const shell = document.querySelector('[data-testid="panel-shell"]');
    if (shell) {
      shell.style.minHeight = "0";
      shell.style.height = hCollapsed + "px";
      document.documentElement.style.height = hCollapsed + "px";
      document.body.style.height = hCollapsed + "px";
      const app = document.getElementById("app");
      if (app) app.style.height = hCollapsed + "px";
    }
    await new Promise((r) => setTimeout(r, 30));
    if (footerGap() > 2) {
      fails.push("collapsed content-height layout has footer gap " + footerGap());
    }
    const blankUnderFooter = footerGap();
    if (blankUnderFooter > 2) {
      fails.push("blank under footer after collapse fit " + blankUnderFooter);
    }

    // Restore flex fill for remaining tests.
    if (shell) {
      shell.style.minHeight = "";
      shell.style.height = "";
      document.documentElement.style.height = "";
      document.body.style.height = "";
      const app = document.getElementById("app");
      if (app) app.style.height = "";
    }

    ui.setToolExpanded("system", false);
    await waitAnim();
    ui.setSearch("取消静音");
    await waitAnim();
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
    if (!ui.lastResizePanel?.height || ui.lastResizePanel.height < 140) {
      fails.push("resize height missing " + JSON.stringify(ui.lastResizePanel));
    }

    // Content taller than max window: tool-list must scroll (not clip via body).
    const tallTools = Array.from({ length: 14 }, (_, i) => ({
      id: `tall-${i}`,
      name: `Tall Tool ${i}`,
      group: `组${i}`,
      busy: false,
      pinned: false,
      usage_score: 0,
      status: { kind: "unknown", label: "无状态" },
      models: [],
      actions: Array.from({ length: 6 }, (_, j) => ({
        id: `act-${j}`,
        label: `动作 ${j}`,
      })),
    }));
    ui.forceReorder = true;
    ui.sessionOrder = null;
    ui.renderTools(tallTools, { reorder: true });
    ui.setAllToolsExpanded(true);
    await waitAnim();
    const maxWin = 320;
    const measured = ui.measurePanelHeight();
    ui.applyPanelResize();
    if (!(measured > maxWin)) {
      fails.push("tall content measure should exceed maxWin " + measured);
    }
    // Emulate native clamp: window capped, flex chain fills, list scrolls.
    document.documentElement.style.height = maxWin + "px";
    document.body.style.height = maxWin + "px";
    const appEl = document.getElementById("app");
    if (appEl) appEl.style.height = maxWin + "px";
    if (shell) {
      shell.style.minHeight = "0";
      shell.style.height = maxWin + "px";
    }
    await new Promise((r) => setTimeout(r, 40));
    const list = document.getElementById("tool-list");
    if (!list) {
      fails.push("tool-list missing for scroll check");
    } else if (!(list.scrollHeight > list.clientHeight + 8)) {
      fails.push(
        "tool-list should scroll when content exceeds max height sh=" +
          list.scrollHeight +
          " ch=" +
          list.clientHeight
      );
    } else {
      list.scrollTop = 60;
      if (list.scrollTop < 20) {
        fails.push("tool-list scrollTop not applied");
      }
    }
    if (footerGap() > 2) {
      fails.push("footer should stay at bottom while list scrolls, gap=" + footerGap());
    }

    return fails.length ? "FAIL " + fails.join("; ") : "PASS svelte-panel-ux";
  });

  await browser.close();
  server.close();
  assert(String(result).startsWith("PASS"), "dom: " + result);
  assert(
    consoleErrors.length === 0,
    "console errors during panel ux: " + consoleErrors.join(" | ")
  );
  console.log("PASS dom: " + result);
}

await domCheck();
console.log("ALL panel UX CHECKS OK");
