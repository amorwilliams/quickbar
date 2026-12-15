#!/usr/bin/env node
/**
 * Generate Tauri updater v2 static latest.json
 *
 * Usage:
 *   node scripts/generate-latest-json.mjs \
 *     --version 0.2.5 \
 *     --notes "..." \
 *     --platform darwin-aarch64 \
 *     --url https://github.com/.../Quickbar.app.tar.gz \
 *     --signature-file path/to/Quickbar.app.tar.gz.sig \
 *     --out dist/latest.json
 *
 * Multiple platforms (same url/signature for universal builds):
 *   --platforms darwin-aarch64,darwin-x86_64
 */
import fs from "node:fs";
import path from "node:path";

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  if (i >= 0 && process.argv[i + 1]) return process.argv[i + 1];
  return fallback;
}

const version = arg("version");
const notes = arg("notes", "");
const platform = arg("platform", "darwin-aarch64");
const platformsCsv = arg("platforms", "");
const url = arg("url");
const sigFile = arg("signature-file");
const out = arg("out", "latest.json");

if (!version || !url || !sigFile) {
  console.error(
    "usage: generate-latest-json.mjs --version X --url URL --signature-file FILE [--notes N] [--platform P | --platforms a,b] [--out O]"
  );
  process.exit(1);
}

if (!fs.existsSync(sigFile)) {
  console.error(`signature file not found: ${sigFile}`);
  process.exit(1);
}

const signature = fs.readFileSync(sigFile, "utf8").trim();
const pub_date = new Date().toISOString();
const platformKeys = (platformsCsv || platform)
  .split(",")
  .map((s) => s.trim())
  .filter(Boolean);

if (!platformKeys.length) {
  console.error("no platforms specified");
  process.exit(1);
}

const platforms = {};
for (const key of platformKeys) {
  platforms[key] = { signature, url };
}

const doc = {
  version: version.replace(/^v/, ""),
  notes,
  pub_date,
  platforms,
};

fs.mkdirSync(path.dirname(path.resolve(out)), { recursive: true });
fs.writeFileSync(out, JSON.stringify(doc, null, 2) + "\n");
console.log(`wrote ${out}`);
console.log(JSON.stringify(doc, null, 2));
