#!/usr/bin/env node
/**
 * Ensure every tauri::command in generate_handler! is allowed by quickbar.toml
 * and that allow-* identifiers used there appear in capabilities/default.json.
 */
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

const libRs = readFileSync(join(root, "src-tauri/src/lib.rs"), "utf8");
const perms = readFileSync(join(root, "src-tauri/permissions/quickbar.toml"), "utf8");
const caps = readFileSync(join(root, "src-tauri/capabilities/default.json"), "utf8");

const handlerMatch = libRs.match(
  /generate_handler!\s*\[\s*([\s\S]*?)\]/
);
assert(handlerMatch, "generate_handler! block not found in lib.rs");
const handlerCmds = handlerMatch[1]
  .split(/[,\s]+/)
  .map((s) => s.trim())
  .map((s) => s.replace(/^commands::/, ""))
  .filter((s) => s && /^[a-z][a-z0-9_]*$/i.test(s));
assert(handlerCmds.length > 10, "too few commands in generate_handler");

const allowed = new Set();
for (const m of perms.matchAll(/commands\.allow\s*=\s*\[([\s\S]*?)\]/g)) {
  for (const c of m[1].matchAll(/"([a-z0-9_]+)"/gi)) {
    allowed.add(c[1]);
  }
}

const missing = handlerCmds.filter((c) => !allowed.has(c));
assert(
  missing.length === 0,
  `commands in generate_handler missing from permissions: ${missing.join(", ")}`
);
console.log(`PASS permissions cover ${handlerCmds.length} handler commands`);

const obs = [
  "get_metrics",
  "get_permissions_report",
  "get_audit_tail",
  "open_audit_log",
  "open_daemon_log",
];
for (const c of obs) {
  assert(allowed.has(c), `observability command missing ACL: ${c}`);
}
assert(perms.includes('identifier = "allow-observability"'), "allow-observability missing");
assert(caps.includes("allow-observability"), "default.json missing allow-observability");
console.log("PASS allow-observability in permissions + capabilities");

const idents = [...perms.matchAll(/identifier\s*=\s*"(allow-[^"]+)"/g)].map(
  (m) => m[1]
);
const capMissing = idents.filter((id) => !caps.includes(`"${id}"`));
assert(
  capMissing.length === 0,
  `permission identifiers not in default.json: ${capMissing.join(", ")}`
);
console.log(`PASS ${idents.length} allow-* permissions referenced in default.json`);
console.log("ALL ACL CHECKS OK");
