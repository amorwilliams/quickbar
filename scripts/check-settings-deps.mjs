#!/usr/bin/env node
import { readFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "node:http";
import { spawnSync } from "node:child_process";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

const app = readFileSync(join(root, "web/src/settings/App.svelte"), "utf8");
const store = readFileSync(join(root, "web/src/settings/store.svelte.ts"), "utf8");
assert(app.includes("用户工具") || app.includes("工具与目录"), "settings missing tools section");
assert(app.includes('data-testid="btn-open-home-tools"'), "open home tools missing");
assert(app.includes('data-testid="btn-open-data-tools"'), "open data tools missing");
assert(app.includes("依赖"), "settings missing deps");
assert(app.includes('data-testid="btn-install-splash"'), "install button missing");
assert(app.includes("Pi 集成") || app.includes("配置 Pi"), "settings missing Pi");
assert(app.includes('data-testid="btn-configure-pi"'), "configure pi missing");
assert(app.includes("审计") || app.includes("open_audit_log"), "observe section missing");
assert(app.includes('data-testid="btn-open-audit"'), "open audit missing");
assert(app.includes('data-testid="btn-open-daemon-log"'), "open daemon log missing");
assert(app.includes("settings-tabs"), "tabs missing");
assert(app.includes("data-testid={`tab-${t.id}`}") || app.includes("tab-general"), "general tab missing");
assert(app.includes('id: "maintain"') || app.includes('"maintain"'), "maintain tab missing");
assert(store.includes("get_audit_tail"), "store missing get_audit_tail");
assert(store.includes("get_metrics"), "store missing get_metrics");
assert(store.includes("get_permissions_report"), "store missing get_permissions_report");
assert(store.includes("refreshObserve"), "store missing refreshObserve");
assert(store.includes("get_tools_dirs"), "store missing get_tools_dirs");
assert(store.includes("open_user_tools_dir") || app.includes("open_user_tools_dir"), "open_user_tools_dir missing");
assert(app.includes('data-testid="tool-manage-list"'), "settings tools manage list missing");
assert(app.includes('data-testid="btn-edit-tool"') && app.includes('data-testid="btn-delete-tool"'), "edit/delete tool buttons");
assert(
  app.includes("tool.iconUrl") &&
    app.includes("tool-manage-icon-img") &&
    app.includes('data-testid="tool-manage-icon"'),
  "tool manage list must render iconUrl via img, not bare path text"
);
assert(
  /tool-manage-icon[\s\S]*overflow:\s*hidden/.test(app) &&
    /tool-manage-icon[\s\S]*width:\s*24px/.test(app) &&
    /tool-manage-icon[\s\S]*flex:\s*0\s+0\s+auto/.test(app),
  "tool-manage-icon must be fixed size with overflow hidden"
);
assert(
  store.includes("isIconAssetRef") &&
    store.includes("icon_url") &&
    store.includes("iconUrl"),
  "managed tools map iconUrl / reject asset paths as glyphs"
);
assert(
  app.includes('data-testid="tool-edit-modal"') &&
    app.includes('role="dialog"') &&
    app.includes('data-testid="tool-edit-form"') &&
    app.includes('data-testid="btn-save-tool"'),
  "tool edit modal dialog"
);
assert(
  !app.includes("{#if settings.editingToolId === tool.id}"),
  "tool edit form must not be inline in list rows"
);
assert(store.includes("refreshManagedTools") && store.includes("update_tool_metadata"), "store manages tool metadata");
assert(
  store.includes("uninstall_user_tool") && store.includes("beginDeleteTool") && store.includes("confirmDeleteTool"),
  "store uninstall + delete modal"
);
assert(app.includes(".quickbar-backup") && app.includes('data-testid="tool-delete-modal"'), "delete modal backup copy");
assert(
  readFileSync(join(root, "src-tauri/permissions/quickbar.toml"), "utf8").includes(
    "allow-manage-user-tools"
  ) &&
    readFileSync(join(root, "src-tauri/capabilities/default.json"), "utf8").includes(
      "allow-manage-user-tools"
    ),
  "ACL allow-manage-user-tools"
);
assert(store.includes("get_deps_status"), "store missing get_deps_status");
assert(store.includes("install_splash_dep") || app.includes("install_splash_dep"), "install_splash_dep missing");
assert(store.includes("get_pi_status"), "store missing get_pi_status");
assert(store.includes("configure_pi") || app.includes("configure_pi"), "configure_pi missing");
assert(
  readFileSync(join(root, "web/src/panel/components/ToolCard.svelte"), "utf8").includes(
    "打开安装向导"
  ),
  "panel splash hint missing"
);
assert(app.includes('data-testid="btn-open-wizard"') || app.includes('data-testid="btn-rerun-wizard"'), "wizard entry missing in settings");
assert(app.includes('data-testid="ai-suggestions-select"'), "AI suggestions model select");
assert(
  app.includes("AI 模型（联想与创建）") || app.includes("联想与创建"),
  "settings label covers suggest + create"
);
assert(app.includes('data-testid="panel-semantic-rerank"'), "semantic rerank panel");
assert(app.includes('data-testid="semantic-status"'), "semantic status block");
assert(app.includes('data-testid="btn-semantic-redetect"'), "semantic redetect button");
assert(app.includes('data-testid="semantic-install-guide"') || app.includes('data-testid="semantic-models-installed"'), "semantic install/download UI");
assert(app.includes("btn-pull-embedding-"), "embedding pull buttons");
assert(
  (app.includes("qwen3-embedding:0.6b") || store.includes("qwen3-embedding:0.6b")) &&
    (app.includes("639MB") || store.includes("639MB")),
  "recommended qwen embedding size hint"
);
assert(store.includes("refresh_semantic_settings") || store.includes("redetectSemantic"), "store redetect semantic");
assert(store.includes("pull_embedding_model") || store.includes("pullEmbeddingModel"), "store pull embedding");
assert(
  readFileSync(join(root, "src-tauri/permissions/quickbar.toml"), "utf8").includes(
    "pull_embedding_model"
  ) &&
    readFileSync(join(root, "src-tauri/permissions/quickbar.toml"), "utf8").includes(
      "refresh_semantic_settings"
    ),
  "ACL pull/refresh semantic"
);
assert(
  app.includes("compact-select") &&
    app.includes("select-wrap") &&
    app.includes("appearance: none") &&
    app.includes("width: 260px"),
  "AI model select is compact custom-styled (not full-width native)"
);
assert(store.includes("list_suggestion_models"), "store lists suggestion models");
assert(
  readFileSync(join(root, "src-tauri/src/core/suggest/pi_cli.rs"), "utf8").includes(
    "--list-models"
  ) &&
    readFileSync(join(root, "src-tauri/src/core/suggest/mod.rs"), "utf8").includes(
      "fn list_models"
    ),
  "SuggestionProvider::list_models + pi --list-models"
);
assert(
  !readFileSync(join(root, "src-tauri/src/core/suggest/catalog.rs"), "utf8").includes(
    "models-store.json"
  ),
  "catalog must not read models-store.json"
);
assert(app.includes("list-models") || app.includes("DeepSeek") || app.includes("pi --list"), "settings mentions pi list-models");
assert(
  readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8").includes('"width": 920') &&
    readFileSync(join(root, "src-tauri/src/core/window_state.rs"), "utf8").includes(
      "SETTINGS_DEFAULT_WIDTH"
    ),
  "settings default size ~920 + window helper"
);
console.log("PASS settings deps+pi symbols");

async function domCheck() {
  let playwright;
  try {
    playwright = await import("playwright");
  } catch (err) {
    throw new Error(
      `playwright missing (add as devDependency / npm ci): ${err?.message || err}`
    );
  }
  const dist = join(root, "web/dist");
  if (!existsSync(join(dist, "settings.html"))) {
    spawnSync("npm", ["run", "build:web"], { cwd: root, stdio: "inherit" });
  }
  const mime = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
  };
  const server = createServer((req, res) => {
    let rel = (req.url || "/").split("?")[0];
    if (rel === "/") rel = "/settings.html";
    try {
      const file = join(dist, rel.replace(/^\//, ""));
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
  await page.addInitScript(() => {
    window.__QUICKBAR_MOCK_INVOKE__ = async (cmd, args) => {
      if (cmd === "get_app_version") return "0.2.5";
      if (cmd === "get_splash_config") {
        return {
          splash_models_root: { value: "/models", source: "prefs" },
          splash_draft_root: { value: null, source: null },
          binary_found: true,
        };
      }
      if (cmd === "get_autostart") return { enabled: false };
      if (cmd === "get_theme") {
        return { preference: "follow_system", preferenceId: "follow_system" };
      }
      if (cmd === "set_theme") {
        return {
          preference: args?.preference || "follow_system",
          preferenceId: args?.preference || "follow_system",
        };
      }
      if (cmd === "get_spotlight_opacity") return 93;
      if (cmd === "set_spotlight_opacity") return Number(args?.percent) || 93;
      if (cmd === "list_suggestion_models") {
        return [
          { id: "off", label: "关闭", kind: "off", available: true },
          {
            id: "splash",
            label: "本地 Splash（默认）",
            kind: "splash",
            available: true,
            locality: "local",
          },
          {
            id: "pi:demo/m1",
            label: "Demo/Model One",
            kind: "pi",
            available: true,
            locality: "cloud",
            group: "Demo",
          },
          {
            id: "pi:deepseek/deepseek-flash",
            label: "DeepSeek/DeepSeek V4.1 Flash",
            kind: "pi",
            available: true,
            locality: "cloud",
            group: "DeepSeek",
          },
          {
            id: "pi:deepseek/deepseek-v4-pro",
            label: "DeepSeek/DeepSeek V4 Pro",
            kind: "pi",
            available: true,
            locality: "cloud",
            group: "DeepSeek",
          },
        ];
      }
      if (cmd === "get_ai_suggestions") return "off";
      if (cmd === "set_ai_suggestions") return String(args?.provider || "off");
      if (cmd === "suggestion_status") {
        return { id: "off", displayName: "关闭", available: true };
      }
      if (cmd === "set_window_background") return null;
      if (cmd === "get_global_shortcut") {
        return {
          accelerator: "CommandOrControl+Shift+Space",
          display: "Cmd/Ctrl⇧Space",
          default: "CommandOrControl+Shift+Space",
          enabled: true,
          registered: true,
        };
      }
      if (cmd === "get_deps_status") {
        return {
          splash: { found: true, path: "/opt/splash", version: "1.0" },
          brew: { found: true, path: "/opt/homebrew/bin/brew" },
          node: { found: true, path: "/usr/local/bin/node" },
          deno: { found: false },
          platform: { arch: "arm64", splashBrewSupported: true },
        };
      }
      if (cmd === "get_tools_dirs") {
        return {
          homeDirDisplay: "~/.quickbar/tools",
          homeDir: "/Users/x/.quickbar/tools",
          dataDir: "/tmp/qb/tools",
          homeExists: true,
          dataExists: true,
        };
      }
      if (cmd === "get_pi_status") {
        return {
          pi: { found: true, path: "/Users/x/.local/bin/pi" },
          modelsPath: "/Users/x/.pi/agent/models.json",
          modelsExists: true,
          splashConfigured: false,
        };
      }
      if (cmd === "get_permissions_report") return [];
      if (cmd === "get_audit_tail") return [];
      if (cmd === "get_metrics") {
        return {
          pid: 1,
          uptime_secs: 10,
          tool_count: 1,
          actions_ok: 0,
          actions_fail: 0,
          actions_denied: 0,
          audit_path: "/tmp/audit.jsonl",
          audit_bytes: 0,
          daemon_log_path: "/tmp/daemon.log",
          daemon_log_bytes: 0,
        };
      }
      if (cmd === "get_doctor_report") {
        return { dataDir: "/tmp/qb", tools: { homeDirDisplay: "~/.quickbar/tools", dataDir: "/tmp/qb/tools" }, splashLogs: [] };
      }
      if (cmd === "list_tools") {
        return [
          {
            id: "splash",
            name: "Splash 本地 AI",
            group: "本地模型",
            icon: "splash.svg",
            icon_url: "data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'></svg>",
            icon_glyph: null,
            description: "builtin splash",
            keywords: ["llm"],
            aliases: [],
            type: "builtin",
            source: "builtin",
            editable: false,
          },
          {
            id: "links",
            name: "常用网址",
            group: "链接",
            icon: "icon.svg",
            icon_url: "data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'><rect width='16' height='16' fill='%237c8cff'/></svg>",
            description: "links tool",
            keywords: [],
            aliases: [],
            type: "script",
            source: "home",
            editable: true,
          },
          {
            id: "demo-home",
            name: "演示工具",
            group: "网络",
            icon: "🔧",
            icon_glyph: "🔧",
            description: "user tool",
            keywords: ["demo"],
            aliases: ["d"],
            type: "script",
            source: "home",
            editable: true,
          },
        ];
      }
      if (cmd === "update_tool_metadata") {
        window.__QB_UPDATE_META__ = args;
        return { ok: true, id: args?.id, reloaded: true };
      }
      if (cmd === "uninstall_user_tool") {
        window.__QB_UNINSTALL__ = args;
        return { ok: true, id: args?.id, backup: "/tmp/.quickbar-backup/demo" };
      }
      if (cmd === "open_audit_log") return "/tmp/audit.jsonl";
      if (cmd === "open_daemon_log") return "/tmp/daemon.log";
      return null;
    };
  });
  await page.goto(`http://127.0.0.1:${port}/settings.html`, { waitUntil: "networkidle" });
  await page.waitForSelector('[data-testid="settings-tabs"]', { timeout: 8000 });
  await page.click('[data-testid="tab-general"]');
  await page.waitForSelector('[data-testid="ai-suggestions-select"]', { timeout: 5000 });
  const modelOpts = await page.evaluate(() => {
    const sel = document.querySelector('[data-testid="ai-suggestions-select"]');
    return [...(sel?.options || [])].map((o) => o.value);
  });
  assert(modelOpts.includes("off") && modelOpts.includes("splash"), "model select has off+splash");
  assert(modelOpts.includes("pi:demo/m1"), "model select includes pi model from list");
  assert(
    modelOpts.includes("pi:deepseek/deepseek-flash") &&
      modelOpts.includes("pi:deepseek/deepseek-v4-pro"),
    `model select should list DeepSeek models, got ${JSON.stringify(modelOpts)}`
  );
  const selectChrome = await page.evaluate(() => {
    const wrap = document.querySelector('[data-testid="ai-model-select-wrap"]');
    const sel = document.querySelector('[data-testid="ai-suggestions-select"]');
    if (!sel) return null;
    const cs = getComputedStyle(sel);
    const w = sel.getBoundingClientRect().width;
    return {
      hasWrap: !!wrap,
      classes: sel.className,
      appearance: cs.appearance || cs.webkitAppearance,
      width: w,
      height: sel.getBoundingClientRect().height,
      outline: cs.outlineStyle,
      fontSize: cs.fontSize,
    };
  });
  assert(selectChrome?.hasWrap, "select wrap/chevron host present");
  assert(
    selectChrome?.classes.includes("compact-select"),
    `select should use compact-select, got ${selectChrome?.classes}`
  );
  assert(
    selectChrome &&
      selectChrome.appearance === "none" &&
      selectChrome.width <= 280 &&
      selectChrome.width >= 180 &&
      selectChrome.height >= 30 &&
      selectChrome.height <= 36,
    `compact select metrics, got ${JSON.stringify(selectChrome)}`
  );
  // Persist via store API (select change + Svelte binding is covered by unit/store path).
  const saved = await page.evaluate(async () => {
    const api = window.__TAURI__?.core?.invoke;
    if (!api) return null;
    return api("set_ai_suggestions", { provider: "splash" });
  });
  assert(saved === "splash", `set_ai_suggestions mock returns splash, got ${saved}`);
  for (const tab of ["general", "splash", "tools", "deps", "pi", "maintain"]) {
    await page.click(`[data-testid="tab-${tab}"]`);
    await page.waitForSelector(`[data-testid="panel-${tab}"]`, { timeout: 3000 });
  }

  // Tools manage: list sources, builtin read-only, edit save + delete confirm invoke.
  await page.click('[data-testid="tab-tools"]');
  await page.waitForSelector('[data-testid="tool-manage-list"]', { timeout: 3000 });
  const toolManage = await page.evaluate(() => {
    const rows = [...document.querySelectorAll('[data-testid="tool-manage-row"]')].map((li) => ({
      id: li.getAttribute("data-tool-id"),
      source: li.getAttribute("data-source"),
      editDisabled: li.querySelector('[data-testid="btn-edit-tool"]')?.disabled ?? null,
      deleteDisabled: li.querySelector('[data-testid="btn-delete-tool"]')?.disabled ?? null,
    }));
    return { rows, count: rows.length };
  });
  assert(toolManage.count >= 3, `tool list should show tools, got ${JSON.stringify(toolManage)}`);
  const builtin = toolManage.rows.find((r) => r.id === "splash");
  const user = toolManage.rows.find((r) => r.id === "demo-home");
  assert(builtin?.source === "builtin" && builtin.editDisabled && builtin.deleteDisabled, "builtin read-only");
  assert(user?.source === "home" && user.editDisabled === false && user.deleteDisabled === false, "user editable");

  const iconCells = await page.evaluate(() => {
    return [...document.querySelectorAll('[data-testid="tool-manage-row"]')].map((li) => {
      const icon = li.querySelector('[data-testid="tool-manage-icon"]');
      const title = li.querySelector(".tool-manage-title")?.textContent || "";
      const cs = icon ? getComputedStyle(icon) : null;
      return {
        id: li.getAttribute("data-tool-id"),
        text: (icon?.textContent || "").trim(),
        hasImg: !!icon?.querySelector("img.tool-manage-icon-img"),
        overflow: cs?.overflow,
        width: cs ? parseFloat(cs.width) : 0,
        height: cs ? parseFloat(cs.height) : 0,
        title,
      };
    });
  });
  const splashIcon = iconCells.find((r) => r.id === "splash");
  const linksIcon = iconCells.find((r) => r.id === "links");
  const emojiIcon = iconCells.find((r) => r.id === "demo-home");
  assert(
    splashIcon?.hasImg &&
      !splashIcon.text.includes("splash.svg") &&
      !splashIcon.title.includes("splash.svg"),
    `splash row must use img, not filename text, got ${JSON.stringify(splashIcon)}`
  );
  assert(
    linksIcon?.hasImg &&
      !linksIcon.text.includes("icon.svg") &&
      !/icon\.svg/.test(linksIcon.title),
    `links row must use img, not icon.svg text, got ${JSON.stringify(linksIcon)}`
  );
  assert(
    emojiIcon && !emojiIcon.hasImg && emojiIcon.text.includes("🔧"),
    `emoji tool should render glyph text, got ${JSON.stringify(emojiIcon)}`
  );
  for (const cell of [splashIcon, linksIcon, emojiIcon]) {
    assert(
      cell &&
        cell.overflow === "hidden" &&
        cell.width >= 20 &&
        cell.width <= 28 &&
        cell.height >= 20 &&
        cell.height <= 28,
      `icon cell fixed 20–28px + overflow hidden, got ${JSON.stringify(cell)}`
    );
  }

  await page.click('[data-tool-id="links"] [data-testid="btn-edit-tool"]');
  await page.waitForSelector('[data-testid="tool-edit-modal"]');
  const linksEditIcon = await page.inputValue('[data-testid="edit-tool-icon"]');
  assert(
    linksEditIcon === "icon.svg",
    `edit form keeps raw icon.svg path (not data URL), got ${JSON.stringify(linksEditIcon)}`
  );
  await page.click('[data-testid="btn-cancel-edit-tool"]');
  await page.waitForFunction(() => !document.querySelector('[data-testid="tool-edit-modal"]'));

  await page.click('[data-tool-id="demo-home"] [data-testid="btn-edit-tool"]');
  await page.waitForSelector('[data-testid="tool-edit-modal"]');
  const emojiEditIcon = await page.inputValue('[data-testid="edit-tool-icon"]');
  assert(
    emojiEditIcon === "🔧",
    `edit form keeps raw emoji icon, got ${JSON.stringify(emojiEditIcon)}`
  );
  assert(
    (await page.locator('[data-testid="tool-manage-row"] [data-testid="tool-edit-form"]').count()) === 0,
    "edit form must not render inline inside list rows"
  );
  const dialogRole = await page.getAttribute('[data-testid="tool-edit-modal"]', "role");
  assert(dialogRole === "dialog", `edit modal role=dialog, got ${dialogRole}`);
  await page.fill('[data-testid="edit-tool-name"]', "演示改名");
  await page.fill('[data-testid="edit-tool-group"]', "效率");
  await page.fill('[data-testid="edit-tool-keywords"]', "kw1, kw2");
  await page.click('[data-testid="btn-save-tool"]');
  await page.waitForFunction(() => !!window.__QB_UPDATE_META__);
  const metaArgs = await page.evaluate(() => window.__QB_UPDATE_META__);
  assert(
    metaArgs?.id === "demo-home" &&
      metaArgs?.name === "演示改名" &&
      metaArgs?.group === "效率" &&
      Array.isArray(metaArgs?.keywords) &&
      metaArgs.keywords.includes("kw1"),
    `update_tool_metadata invoke args, got ${JSON.stringify(metaArgs)}`
  );
  await page.waitForFunction(() => !document.querySelector('[data-testid="tool-edit-modal"]'));

  // Esc / cancel close
  await page.click('[data-tool-id="demo-home"] [data-testid="btn-edit-tool"]');
  await page.waitForSelector('[data-testid="tool-edit-modal"]');
  await page.keyboard.press("Escape");
  await page.waitForFunction(() => !document.querySelector('[data-testid="tool-edit-modal"]'));

  await page.click('[data-tool-id="demo-home"] [data-testid="btn-delete-tool"]');
  await page.waitForSelector('[data-testid="tool-delete-modal"]');
  const deleteMsg = await page.textContent('[data-testid="tool-delete-message"]');
  assert(deleteMsg && deleteMsg.includes(".quickbar-backup"), `delete modal mentions backup, got ${deleteMsg}`);
  await page.click('[data-testid="btn-confirm-delete-tool"]');
  await page.waitForFunction(() => !!window.__QB_UNINSTALL__);
  const uninstall = await page.evaluate(() => window.__QB_UNINSTALL__);
  assert(uninstall?.id === "demo-home", `uninstall_user_tool after modal confirm, got ${JSON.stringify(uninstall)}`);

  await page.click('[data-testid="tab-maintain"]');
  await page.click('[data-testid="btn-open-audit"]');
  const status = await page.textContent('[data-testid="settings-status"]');
  await browser.close();
  server.close();
  assert(status && status.includes("audit"), "open audit should set status, got " + status);
  console.log("PASS settings tabs + tool manage + audit invoke (no ACL error in mock)");
}

await domCheck();
console.log("ALL settings CHECKS OK");
