#!/usr/bin/env node
/**
 * Copy the release CLI into src-tauri/binaries/quickbar-cli-<triple>
 * so Tauri externalBin embeds it (macOS Contents/MacOS/quickbar-cli, Linux too).
 *
 * Default: host triple from `rustc -vV` (e.g. aarch64-apple-darwin,
 * x86_64-apple-darwin, x86_64-unknown-linux-gnu) — required before
 * `cargo test`/`tauri build` so build.rs finds the resource.
 *
 * Set QUICKBAR_UNIVERSAL=1 to prepare aarch64 + x86_64 Darwin triples and lipo
 * them into `quickbar-cli-universal-apple-darwin` (required for
 * `tauri build --target universal-apple-darwin`).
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
  return dest;
}

function lipoUniversal(arm64Bin, x64Bin) {
  const dest = path.join(destDir, "quickbar-cli-universal-apple-darwin");
  execSync(`lipo -create "${arm64Bin}" "${x64Bin}" -output "${dest}"`, {
    stdio: "inherit",
  });
  fs.chmodSync(dest, 0o755);
  const fileOut = execSync(`file "${dest}"`, { encoding: "utf8" }).trim();
  console.log(`prepare-cli-bin: lipo -> ${dest}`);
  console.log(`prepare-cli-bin: ${fileOut}`);
  const ok =
    /universal/i.test(fileOut) ||
    (/arm64/i.test(fileOut) && /x86_64/i.test(fileOut));
  if (!ok) {
    console.error(
      "prepare-cli-bin: expected universal (arm64+x86_64) binary after lipo"
    );
    process.exit(1);
  }
  const arches = execSync(`lipo -archs "${dest}"`, { encoding: "utf8" }).trim();
  console.log(`prepare-cli-bin: lipo -archs ${arches}`);
  if (!/\barm64\b/.test(arches) || !/\bx86_64\b/.test(arches)) {
    console.error(`prepare-cli-bin: lipo arches missing arm64/x86_64: ${arches}`);
    process.exit(1);
  }
  return dest;
}

const universal = process.env.QUICKBAR_UNIVERSAL === "1";
if (universal) {
  const arm64 = copyTriple("aarch64-apple-darwin");
  const x64 = copyTriple("x86_64-apple-darwin");
  lipoUniversal(arm64, x64);
} else {
  copyTriple(hostTriple());
}
