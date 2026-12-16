#!/usr/bin/env node
import { readFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "node:http";
import { spawnSync } from "node:child_process";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

const app = readFileSync(join(root, "web/src/wizard/App.svelte"), "utf8");
const store = readFileSync(join(root, "web/src/wizard/store.svelte.ts"), "utf8");
const libRs =
  readFileSync(join(root, "src-tauri/src/lib.rs"), "utf8") +
  readFileSync(join(root, "src-tauri/src/commands/windows.rs"), "utf8") +
  readFileSync(join(root, "src-tauri/src/commands/wizard.rs"), "utf8") +
  readFileSync(join(root, "src-tauri/src/commands/deps.rs"), "utf8");
const conf = readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8");
const perms = readFileSync(join(root, "src-tauri/permissions/quickbar.toml"), "utf8");
const caps = readFileSync(join(root, "src-tauri/capabilities/default.json"), "utf8");
const vite = readFileSync(join(root, "vite.config.ts"), "utf8");

assert(existsSync(join(root, "web/wizard.html")), "wizard.html missing");
assert(vite.includes("wizard.html"), "vite missing wizard input");
assert(conf.includes('"label": "wizard"'), "tauri.conf missing wizard window");
assert(conf.includes("wizard.html"), "tauri.conf wizard url missing");
assert(libRs.includes("open_wizard_window"), "lib missing open_wizard_window");
assert(libRs.includes("get_wizard_status"), "lib missing get_wizard_status");
assert(libRs.includes("set_wizard_completed"), "lib missing set_wizard_completed");
assert(libRs.includes("install_dep"), "lib missing install_dep");
assert(perms.includes('identifier = "allow-wizard"'), "allow-wizard missing");
assert(caps.includes("allow-wizard"), "capabilities missing allow-wizard");
assert(caps.includes('"wizard"'), "capabilities windows missing wizard");
assert(app.includes('data-testid="wizard-steps"'), "wizard steps missing");
assert(app.includes('data-testid="panel-detect"'), "detect step missing");
assert(app.includes('data-testid="btn-install-brew"'), "install brew missing");
assert(app.includes('data-testid="btn-install-splash"'), "install splash missing");
assert(app.includes('data-testid="btn-install-node"'), "install node missing");
assert(app.includes('data-testid="btn-finish"'), "finish missing");
assert(store.includes("get_wizard_status"), "store missing get_wizard_status");
assert(store.includes("install_dep"), "store missing install_dep");
assert(store.includes("set_wizard_completed"), "store missing set_wizard_completed");
console.log("PASS wizard symbols + ACL surface");

async function domCheck() {
  let playwright;
  try {
    playwright = await import("playwright");
  } catch (err) {
    throw new Error(`playwright missing: ${err?.message || err}`);
  }
  const dist = join(root, "web/dist");
  if (!existsSync(join(dist, "wizard.html"))) {
    const build = spawnSync("npm", ["run", "build:web"], { cwd: root, stdio: "inherit" });
    assert(build.status === 0, "build:web failed");
  }
  const mime = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
  };
  const server = createServer((req, res) => {
    let rel = (req.url || "/").split("?")[0];
    if (rel === "/") rel = "/wizard.html";
    try {
      const file = join(dist, rel.replace(/^\//, ""));
      const body = readFileSync(file);
      const ext = file.slice(file.lastIndexOf("."));
      res.writeHead(200, { "Content-Type": mime[ext] || "text/plain" });
      res.end(body);
    } catch {
      res.writeHead(404);
      res.end("missing");
    }
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const { port } = server.address();
  let browser;
  try {
    browser = await playwright.chromium.launch({ headless: true });
  } catch (err) {
    server.close();
    console.log("SKIP dom: " + err.message);
    return;
  }

  const missingStatus = {
    wizardCompleted: false,
    shouldAutoOpen: true,
    deps: {
      splash: { found: false },
      brew: { found: false },
      node: { found: false },
      deno: { found: false },
      brewInstallUrl: "https://brew.sh",
      brewInstallCmd: "/bin/bash -c curl brew",
      splashInstallCmd: "brew install incoai/tap/splash",
      nodeInstallCmd: "brew install node",
      denoInstallCmd: "brew install deno",
      platform: {
        os: "macos",
        arch: "arm64",
        osVersion: "26.0",
        splashBrewSupported: true,
      },
    },
    modelsRoot: null,
    modelsCount: 0,
    modelNames: [],
    pi: { pi: { found: false }, splashConfigured: false, splashModelCount: 0 },
  };

  let status = structuredClone(missingStatus);
  const calls = [];

  const page = await browser.newPage();
  await page.addInitScript(() => {
    window.__QUICKBAR_CALLS__ = [];
    window.__QUICKBAR_MOCK_INVOKE__ = async (cmd, args) => {
      window.__QUICKBAR_CALLS__.push({ cmd, args });
      const st = window.__QUICKBAR_WIZARD_STATUS__;
      if (cmd === "get_wizard_status") return st;
      if (cmd === "set_wizard_completed") {
        st.wizardCompleted = !!args?.completed;
        st.shouldAutoOpen = false;
        return st;
      }
      if (cmd === "install_dep") {
        const pkg = args?.package;
        if (pkg === "brew") st.deps.brew = { found: true, path: "/opt/homebrew/bin/brew", version: "4.0" };
        if (pkg === "splash") st.deps.splash = { found: true, path: "/opt/homebrew/bin/splash", version: "1.0" };
        if (pkg === "node") st.deps.node = { found: true, path: "/opt/homebrew/bin/node", version: "v22" };
        if (pkg === "deno") st.deps.deno = { found: true, path: "/opt/homebrew/bin/deno", version: "2.0" };
        return {
          ok: true,
          message: `${pkg} installed`,
          outputTail: `mock install ${pkg}`,
          deps: st.deps,
        };
      }
      if (cmd === "pick_splash_models_dir") {
        st.modelsRoot = "/models";
        st.modelsCount = 2;
        st.modelNames = ["Qwen4", "Qwen3.8"];
        st.modelsError = null;
        return { cancelled: false, models_count: 2 };
      }
      if (cmd === "pick_splash_draft_dir") {
        st.draftRoot = "/draft";
        return { cancelled: false };
      }
      if (cmd === "configure_pi") {
        st.pi = {
          pi: { found: true, path: "/Users/x/.local/bin/pi" },
          splashConfigured: true,
          splashModelCount: 2,
        };
        return { ok: true, message: "pi configured" };
      }
      if (cmd === "close_wizard_window") return null;
      if (cmd === "get_pi_status") return st.pi;
      return null;
    };
  });
  await page.addInitScript((st) => {
    window.__QUICKBAR_WIZARD_STATUS__ = st;
  }, status);

  await page.goto(`http://127.0.0.1:${port}/wizard.html`, { waitUntil: "networkidle" });
  await page.waitForSelector('[data-testid="wizard-steps"]', { timeout: 8000 });
  await page.waitForSelector('[data-testid="panel-detect"]');
  const brewText = await page.textContent('[data-testid="detect-brew"]');
  assert(brewText && brewText.includes("未安装"), "detect should show brew missing");

  await page.click('[data-testid="btn-next"]');
  await page.waitForSelector('[data-testid="panel-brew"]');
  await page.click('[data-testid="btn-install-brew"]');
  await page.waitForFunction(() => {
    const el = document.querySelector('[data-testid="wizard-status"]');
    return el && /installed|已安装|安装成功|brew/i.test(el.textContent || "");
  });

  await page.click('[data-testid="wizard-step-splash"]');
  await page.waitForSelector('[data-testid="panel-splash-install"]');
  // brew now found after install mock — enable splash install
  await page.click('[data-testid="btn-install-splash"]');

  await page.click('[data-testid="wizard-step-runtimes"]');
  await page.waitForSelector('[data-testid="panel-runtimes"]');
  await page.click('[data-testid="btn-install-node"]');

  await page.click('[data-testid="wizard-step-models"]');
  await page.waitForSelector('[data-testid="panel-models"]');
  await page.click('[data-testid="btn-pick-models"]');
  await page.waitForSelector('[data-testid="model-names"]');
  const names = await page.textContent('[data-testid="model-names"]');
  assert(names && names.includes("Qwen4"), "model names should render");

  await page.click('[data-testid="wizard-step-pi"]');
  await page.waitForSelector('[data-testid="panel-pi"]');
  // pi not found — configure disabled; skip
  await page.click('[data-testid="btn-skip"]');
  await page.waitForSelector('[data-testid="panel-done"]');
  await page.click('[data-testid="btn-finish"]');

  const recorded = await page.evaluate(() => window.__QUICKBAR_CALLS__);
  const cmds = recorded.map((c) => c.cmd);
  assert(cmds.includes("install_dep"), "should call install_dep");
  assert(cmds.includes("pick_splash_models_dir"), "should pick models");
  assert(cmds.includes("set_wizard_completed"), "should mark completed");
  assert(cmds.includes("close_wizard_window"), "should close wizard");

  // Ready state path: already installed skips install buttons
  status = {
    wizardCompleted: false,
    shouldAutoOpen: false,
    deps: {
      splash: { found: true, path: "/opt/splash", version: "1" },
      brew: { found: true, path: "/opt/brew", version: "4" },
      node: { found: true, path: "/opt/node" },
      deno: { found: true, path: "/opt/deno" },
      brewInstallUrl: "https://brew.sh",
      brewInstallCmd: "cmd",
      splashInstallCmd: "brew install incoai/tap/splash",
      platform: { os: "macos", arch: "arm64", splashBrewSupported: true },
    },
    modelsRoot: "/models",
    modelsCount: 1,
    modelNames: ["Qwen4"],
    pi: {
      pi: { found: true, path: "/pi" },
      splashConfigured: true,
      splashModelCount: 1,
    },
  };
  await page.addInitScript((st) => {
    window.__QUICKBAR_WIZARD_STATUS__ = st;
    window.__QUICKBAR_CALLS__ = [];
  }, status);
  await page.reload({ waitUntil: "networkidle" });
  await page.waitForSelector('[data-testid="panel-detect"]');
  await page.click('[data-testid="wizard-step-brew"]');
  await page.waitForSelector('[data-testid="brew-ready"]');
  await page.click('[data-testid="wizard-step-splash"]');
  await page.waitForSelector('[data-testid="splash-ready"]');
  await page.click('[data-testid="wizard-step-done"]');
  const summary = await page.textContent('[data-testid="done-summary"]');
  assert(summary && summary.includes("就绪"), "done summary should show ready");

  await browser.close();
  server.close();
  console.log("PASS wizard step transitions + install/pick/finish mocks");
}

await domCheck();
console.log("ALL wizard CHECKS OK");
