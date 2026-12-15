#!/usr/bin/env node
/**
 * Copy the release CLI into src-tauri/binaries/quickbar-cli-<triple>
 * so Tauri externalBin embeds it as Contents/MacOS/quickbar-cli.
 *
 * Set QUICKBAR_UNIVERSAL=1 to prepare both aarch64 and x86_64 triples
 * (required for `tauri build --target universal-apple-darwin`).
 */
import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const destDir = path.join(root, "src-tauri/binaries");
fs.mkdirSync(destDir, { recursive: true });

function hostTriple() {
  const host = execSync("rustc -vV", { encoding: "utf8" }).match(/host:\s+(\S+)/)?.[1];
  if (!host) {
    console.error("prepare-cli-bin: could not detect rustc host triple");
    process.exit(1);
  }
  return host;
}

function findCli(triple) {
  const candidates = [
    path.join(root, "src-tauri/target", triple, "release/quickbar"),
    // Host builds may land without the triple subdir.
    ...(triple === hostTriple()
      ? [path.join(root, "src-tauri/target/release/quickbar")]
      : []),
  ];
  return candidates.find((p) => fs.existsSync(p));
}

function copyTriple(triple) {
  const src = findCli(triple);
  if (!src) {
    console.error(
      `prepare-cli-bin: missing release CLI for ${triple}; build with --target ${triple} first`
    );
    process.exit(1);
  }
  const dest = path.join(destDir, `quickbar-cli-${triple}`);
  fs.copyFileSync(src, dest);
  fs.chmodSync(dest, 0o755);
  console.log(`prepare-cli-bin: ${src} -> ${dest}`);
}

const universal = process.env.QUICKBAR_UNIVERSAL === "1";
if (universal) {
  for (const triple of ["aarch64-apple-darwin", "x86_64-apple-darwin"]) {
    copyTriple(triple);
  }
} else {
  copyTriple(hostTriple());
}
