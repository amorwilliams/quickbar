#!/usr/bin/env node
/** Build quickbar-daemon for host, or both Darwin triples when QUICKBAR_UNIVERSAL=1. */
import { execSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const manifest = path.join(root, "src-tauri/crates/quickbar-daemon/Cargo.toml");
const universal = process.env.QUICKBAR_UNIVERSAL === "1";

function run(cmd) {
  console.log(`build-daemon: ${cmd}`);
  execSync(cmd, { cwd: root, stdio: "inherit" });
}

if (universal) {
  run("rustup target add aarch64-apple-darwin x86_64-apple-darwin");
  run(
    `cargo build --manifest-path "${manifest}" --release --target aarch64-apple-darwin`
  );
  run(
    `cargo build --manifest-path "${manifest}" --release --target x86_64-apple-darwin`
  );
} else {
  run(`cargo build --manifest-path "${manifest}" --release`);
}
