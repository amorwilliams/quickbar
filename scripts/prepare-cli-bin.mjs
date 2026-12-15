#!/usr/bin/env node
/**
 * Copy the release CLI into src-tauri/binaries/quickbar-cli-<triple>
 * so Tauri externalBin embeds it as Contents/MacOS/quickbar-cli.
 */
import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const host = execSync("rustc -vV", { encoding: "utf8" }).match(/host:\s+(\S+)/)?.[1];
if (!host) {
  console.error("prepare-cli-bin: could not detect rustc host triple");
  process.exit(1);
}

const srcCandidates = [
  path.join(root, "src-tauri/target/release/quickbar"),
  path.join(root, "src-tauri/target", host, "release/quickbar"),
];
const src = srcCandidates.find((p) => fs.existsSync(p));
if (!src) {
  console.error(
    "prepare-cli-bin: missing release CLI; run cargo build -p quickbar-cli --release first"
  );
  process.exit(1);
}

const destDir = path.join(root, "src-tauri/binaries");
fs.mkdirSync(destDir, { recursive: true });
const dest = path.join(destDir, `quickbar-cli-${host}`);
fs.copyFileSync(src, dest);
fs.chmodSync(dest, 0o755);
console.log(`prepare-cli-bin: ${src} -> ${dest}`);
