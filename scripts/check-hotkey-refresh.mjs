#!/usr/bin/env node
/**
 * Static / light checks for global-shortcut wiring, panel keyboard nav,
 * event-driven refresh, and Splash log entry points (no bump / no push).
 */
import { readFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

function read(rel) {
  return readFileSync(join(root, rel), "utf8");
}

const store = read("web/src/panel/store.svelte.ts");
const helpers = read("web/src/panel/lib/helpers.ts");
const card = read("web/src/panel/components/ToolCard.svelte");
assert(store.includes("ArrowDown"), "store missing ArrowDown nav");
assert(store.includes("ArrowUp"), "store missing ArrowUp nav");
assert(card.includes("kb-selected"), "ToolCard missing kb-selected");
assert(card.includes("kb-focused"), "ToolCard missing kb-focused");
assert(store.includes("runSelectedAction"), "store missing runSelectedAction");
assert(store.includes("moveActionSelection"), "store missing moveActionSelection");
assert(store.includes("sessionOrder"), "store missing sessionOrder freeze");
assert(helpers.includes("FALLBACK_REFRESH_MS"), "helpers missing slow fallback");
assert(!store.includes("setInterval(() => {\n    refresh();\n  }, 4000)"), "should not poll every 4s");
assert(store.includes("tools-changed"), "store must listen tools-changed");
assert(store.includes("panel-shown"), "store must listen panel-shown");
assert(store.includes("open_path"), "store missing open_path for logs");
assert(card.includes("log-btn") || store.includes("log_path"), "missing log UI");
console.log("PASS web panel keyboard / refresh / log symbols");

assert(card.includes("kb-selected"), "styles missing kb-selected");
assert(card.includes("log-btn"), "styles missing log-btn");
console.log("PASS styles selection + log button");

const libRs = read("src-tauri/src/lib.rs");
const hotkeyRs = read("src-tauri/src/commands/hotkey.rs");
assert(
  libRs.includes("tauri_plugin_global_shortcut"),
  "lib.rs missing global-shortcut plugin"
);
assert(
  libRs.includes("apply_global_shortcut") || hotkeyRs.includes("apply_global_shortcut"),
  "lib.rs missing apply_global_shortcut"
);
assert(
  libRs.includes("get_global_shortcut") || hotkeyRs.includes("get_global_shortcut"),
  "lib.rs missing get_global_shortcut"
);
assert(
  read("src-tauri/src/core/prefs.rs").includes("DEFAULT_GLOBAL_SHORTCUT"),
  "prefs missing DEFAULT_GLOBAL_SHORTCUT"
);
assert(
  read("src-tauri/src/core/prefs.rs").includes("CommandOrControl+Shift+Space"),
  "prefs missing default accelerator string"
);
assert(
  read("src-tauri/Cargo.toml").includes("tauri-plugin-global-shortcut"),
  "Cargo.toml missing global-shortcut dep"
);
console.log("PASS Rust global-shortcut registration surface");

const splash = read("src-tauri/src/plugins/splash/mod.rs");
assert(splash.includes("invalidate_discover_cache"), "splash missing cache invalidate");
assert(splash.includes("DISCOVER_CACHE"), "splash missing DISCOVER_CACHE");
assert(splash.includes("models_mtime"), "splash missing mtime gate");
assert(splash.includes("discover_models_reuses_mtime_cache"), "splash missing cache test");
assert(splash.includes("impl ToolPlugin for SplashPlugin"), "splash missing ToolPlugin impl");
assert(
  read("src-tauri/src/core/plugin.rs").includes("trait ToolPlugin"),
  "core missing ToolPlugin trait"
);
console.log("PASS splash discover mtime cache + plugin surface");

const settingsApp = read("web/src/settings/App.svelte");
const settingsStore = read("web/src/settings/store.svelte.ts");
assert(settingsApp.includes("全局快捷键"), "settings missing shortcut section");
assert(settingsApp.includes("Splash 日志"), "settings missing splash log section");
assert(settingsStore.includes("get_global_shortcut"), "settings store missing shortcut get");
assert(settingsApp.includes("set_global_shortcut"), "settings missing shortcut set");
console.log("PASS settings shortcut + log UI");

const cli = read("src-tauri/cli/src/main.rs");
const cliLogs = read("src-tauri/cli/src/commands/logs.rs");
const cliArgs = read("src-tauri/cli/src/args.rs");
assert(
  cli.includes("Logs") || cliArgs.includes("Logs {") || cliArgs.includes("enum LogsCmd"),
  "CLI missing Logs command"
);
assert(
  cli.includes("splash-") || cliLogs.includes("splash-"),
  "CLI missing splash log listing"
);
console.log("PASS CLI logs splash");

const caps = read("src-tauri/capabilities/default.json");
assert(caps.includes("allow-global-shortcut"), "capabilities missing allow-global-shortcut");
assert(caps.includes("allow-open-path"), "capabilities missing allow-open-path");
console.log("PASS capabilities");

const readme = read("README.md");
assert(readme.includes("全局快捷键"), "README missing hotkey docs");
assert(readme.includes("logs splash"), "README missing logs splash");
assert(readme.includes("0.4.0"), "README version should be 0.4.0");
console.log("PASS README");

assert(existsSync(join(root, "src-tauri/permissions/quickbar.toml")));
console.log("ALL check-hotkey-refresh checks passed");
