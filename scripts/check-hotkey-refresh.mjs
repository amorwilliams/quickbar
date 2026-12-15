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

const appJs = read("ui/app.js");
assert(appJs.includes("ArrowDown"), "app.js missing ArrowDown nav");
assert(appJs.includes("ArrowUp"), "app.js missing ArrowUp nav");
assert(appJs.includes("kb-selected"), "app.js missing kb-selected");
assert(appJs.includes("kb-focused"), "app.js missing kb-focused");
assert(appJs.includes("runSelectedAction"), "app.js missing runSelectedAction");
assert(appJs.includes("moveActionSelection"), "app.js missing moveActionSelection");
assert(appJs.includes("sessionOrder"), "app.js missing sessionOrder freeze");
assert(appJs.includes("FALLBACK_REFRESH_MS"), "app.js missing slow fallback");
assert(!appJs.includes("4000"), "app.js should not poll every 4s");
assert(appJs.includes("tools-changed"), "app.js must listen tools-changed");
assert(appJs.includes("panel-shown"), "app.js must listen panel-shown");
assert(appJs.includes("open_path"), "app.js missing open_path for logs");
assert(appJs.includes("log-btn") || appJs.includes("log_path"), "app.js missing log UI");
console.log("PASS app.js keyboard / refresh / log symbols");

const styles = read("ui/styles.css");
assert(styles.includes(".tool.kb-selected"), "styles missing kb-selected");
assert(styles.includes(".log-btn"), "styles missing log-btn");
console.log("PASS styles selection + log button");

const libRs = read("src-tauri/src/lib.rs");
assert(
  libRs.includes("tauri_plugin_global_shortcut"),
  "lib.rs missing global-shortcut plugin"
);
assert(libRs.includes("apply_global_shortcut"), "lib.rs missing apply_global_shortcut");
assert(libRs.includes("get_global_shortcut"), "lib.rs missing get_global_shortcut");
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

const settingsHtml = read("ui/settings.html");
assert(settingsHtml.includes("全局快捷键"), "settings missing shortcut section");
assert(settingsHtml.includes("Splash 日志"), "settings missing splash log section");
const settingsJs = read("ui/settings.js");
assert(settingsJs.includes("get_global_shortcut"), "settings.js missing shortcut get");
assert(settingsJs.includes("set_global_shortcut"), "settings.js missing shortcut set");
console.log("PASS settings shortcut + log UI");

const cli = read("src-tauri/cli/src/main.rs");
assert(cli.includes("Logs"), "CLI missing Logs command");
assert(cli.includes("splash-"), "CLI missing splash log listing");
console.log("PASS CLI logs splash");

const caps = read("src-tauri/capabilities/default.json");
assert(caps.includes("allow-global-shortcut"), "capabilities missing allow-global-shortcut");
assert(caps.includes("allow-open-path"), "capabilities missing allow-open-path");
console.log("PASS capabilities");

const readme = read("README.md");
assert(readme.includes("全局快捷键"), "README missing hotkey docs");
assert(readme.includes("logs splash"), "README missing logs splash");
assert(readme.includes("0.2.5"), "README version should stay 0.2.5");
console.log("PASS README");

assert(existsSync(join(root, "src-tauri/permissions/quickbar.toml")));
console.log("ALL check-hotkey-refresh checks passed");
