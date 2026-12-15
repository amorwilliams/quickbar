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

const app = read("ui/app.js");
assert(app.includes("actionNeedsConfirm"), "panel confirm missing");
assert(app.includes("window.confirm"), "confirm dialog missing");

const settings = read("ui/settings.html");
assert(settings.includes("dep-node"), "settings node probe missing");
assert(settings.includes("dep-deno"), "settings deno probe missing");

const readme = read("README.md");
assert(readme.includes("type: script"), "README script docs missing");
assert(readme.includes("hello-bash"), "README example path missing");

console.log("PASS check-script-tools");
