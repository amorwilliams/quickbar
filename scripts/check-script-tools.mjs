#!/usr/bin/env node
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

assert(existsSync(join(root, "tools/examples/hello-bash/tool.yaml")), "hello-bash missing");
assert(existsSync(join(root, "tools/examples/hello-node/run.mjs")), "hello-node missing");
assert(existsSync(join(root, "tools/examples/hello-deno/run.ts")), "hello-deno missing");

const reg = read("src-tauri/src/core/registry.rs");
assert(reg.includes("ToolType::Script") || reg.includes("Script,"), "Script tool type missing");
assert(reg.includes("load_tools_from_dir_ex"), "nested loader missing");

const script = read("src-tauri/src/core/script.rs");
assert(script.includes("deno_allow_flags"), "deno flags missing");
assert(script.includes("QUICKBAR_TOOL_ID"), "env injection missing");
assert(script.includes("--no-prompt"), "deno --no-prompt missing");

const panelStore = read("web/src/panel/store.svelte.ts");
assert(panelStore.includes("actionNeedsConfirm"), "panel confirm missing");
assert(panelStore.includes("window.confirm"), "confirm dialog missing");

const settingsApp = read("web/src/settings/App.svelte");
assert(
  settingsApp.includes("dep-node") || settingsApp.includes('id: "node"'),
  "settings node probe missing"
);
assert(
  settingsApp.includes("dep-deno") || settingsApp.includes('id: "deno"'),
  "settings deno probe missing"
);

const readme = read("README.md");
assert(readme.includes("type: script"), "README script docs missing");
assert(readme.includes("hello-bash"), "README example path missing");

console.log("PASS check-script-tools");
