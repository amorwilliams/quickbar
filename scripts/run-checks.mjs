#!/usr/bin/env node
/**
 * Run all static + headless UI check scripts in a fixed order.
 * Expects `web/dist` to exist (CI runs `npm run build:web` first) and
 * `playwright` to be installed as a devDependency.
 */
import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

const checks = [
  "check-acl.mjs",
  "check-script-tools.mjs",
  "check-hotkey-refresh.mjs",
  "check-m3.mjs",
  "check-panel-ux.mjs",
  "check-pending-status.mjs",
  "check-settings-deps.mjs",
  "check-wizard.mjs",
  "check-theme.mjs",
  "check-creator.mjs",
  "check-spotlight.mjs",
];

let failed = 0;
for (const name of checks) {
  const script = join(root, "scripts", name);
  console.log(`\n===== ${name} =====`);
  const r = spawnSync(process.execPath, [script], {
    cwd: root,
    stdio: "inherit",
    env: process.env,
  });
  if (r.status !== 0) {
    failed += 1;
    console.error(`${name} failed with status ${r.status}`);
  }
}

if (failed) {
  console.error(`\ncheck:ui failed (${failed}/${checks.length})`);
  process.exit(1);
}
console.log(`\nALL ${checks.length} checks OK`);
