function invoke(cmd, args = {}) {
  const api = window.__TAURI__;
  if (!api?.core?.invoke) {
    throw new Error("Tauri API unavailable");
  }
  return api.core.invoke(cmd, args);
}

function listen(event, handler) {
  const api = window.__TAURI__;
  if (!api?.event?.listen) return Promise.resolve(() => {});
  return api.event.listen(event, handler);
}

const modelsPathEl = document.getElementById("models-path");
const draftPathEl = document.getElementById("draft-path");
const modelsSourceEl = document.getElementById("models-source");
const draftSourceEl = document.getElementById("draft-source");
const statusEl = document.getElementById("settings-status");
const versionEl = document.getElementById("settings-version");
const updateStatusEl = document.getElementById("update-status");
const chkAutostart = document.getElementById("chk-autostart");
const shortcutInput = document.getElementById("shortcut-input");
const shortcutStatusEl = document.getElementById("shortcut-status");
const btnSaveShortcut = document.getElementById("btn-save-shortcut");
const btnClearShortcut = document.getElementById("btn-clear-shortcut");
const btnDefaultShortcut = document.getElementById("btn-default-shortcut");
const splashLogPathEl = document.getElementById("splash-log-path");
const btnOpenSplashLog = document.getElementById("btn-open-splash-log");
const diagDataDirEl = document.getElementById("diag-data-dir");
const diagHomeToolsEl = document.getElementById("diag-home-tools");
const diagDataToolsEl = document.getElementById("diag-data-tools");
const diagSplashLogEl = document.getElementById("diag-splash-log");
const btnOpenDataDir = document.getElementById("btn-open-data-dir");
const btnDiagOpenHomeTools = document.getElementById("btn-diag-open-home-tools");
const btnDiagOpenDataTools = document.getElementById("btn-diag-open-data-tools");
const btnDiagOpenLog = document.getElementById("btn-diag-open-log");
const btnExportDiag = document.getElementById("btn-export-diag");
const btnResetPrefs = document.getElementById("btn-reset-prefs");
const permissionsBox = document.getElementById("permissions-box");
const auditBox = document.getElementById("audit-box");
const metricsBox = document.getElementById("metrics-box");
const btnRefreshObserve = document.getElementById("btn-refresh-observe");
const btnOpenAudit = document.getElementById("btn-open-audit");
const btnOpenDaemonLog = document.getElementById("btn-open-daemon-log");
const btnPickModels = document.getElementById("btn-pick-models");
const btnPickDraft = document.getElementById("btn-pick-draft");
const btnClearModels = document.getElementById("btn-clear-models");
const btnClearDraft = document.getElementById("btn-clear-draft");
const btnCheckUpdate = document.getElementById("btn-check-update");
const depSplashEl = document.getElementById("dep-splash");
const depBrewEl = document.getElementById("dep-brew");
const depNodeEl = document.getElementById("dep-node");
const depDenoEl = document.getElementById("dep-deno");
const depBrewHintEl = document.getElementById("dep-brew-hint");
const depScriptHintEl = document.getElementById("dep-script-hint");
const depStatusEl = document.getElementById("dep-status");
const depOutputEl = document.getElementById("dep-output");
const btnInstallSplash = document.getElementById("btn-install-splash");
const btnRedetect = document.getElementById("btn-redeetect");
const homeToolsPathEl = document.getElementById("home-tools-path");
const homeToolsMetaEl = document.getElementById("home-tools-meta");
const dataToolsPathEl = document.getElementById("data-tools-path");
const dataToolsMetaEl = document.getElementById("data-tools-meta");
const btnOpenHomeTools = document.getElementById("btn-open-home-tools");
const btnOpenDataTools = document.getElementById("btn-open-data-tools");
// Back-compat aliases if old ids remain in previews.
const userToolsPathEl = homeToolsPathEl || document.getElementById("user-tools-path");
const userToolsMetaEl = homeToolsMetaEl || document.getElementById("user-tools-meta");
const btnOpenUserTools = btnOpenHomeTools || document.getElementById("btn-open-user-tools");
const piBinaryEl = document.getElementById("pi-binary");
const piModelsEl = document.getElementById("pi-models");
const piStatusEl = document.getElementById("pi-status");
const piOutputEl = document.getElementById("pi-output");
const btnConfigurePi = document.getElementById("btn-configure-pi");
const btnRedetectPi = document.getElementById("btn-redeetect-pi");

function setStatus(text, isError = false) {
  if (!statusEl) return;
  statusEl.textContent = text || "";
  statusEl.classList.toggle("error", !!isError);
}

function sourceLabel(source) {
  switch (source) {
    case "env":
      return "来源：环境变量";
    case "prefs":
      return "来源：用户设置";
    case "yaml":
      return "来源：tools/splash.yaml";
    default:
      return "来源：未设置";
  }
}

function applyConfig(cfg) {
  if (!cfg) return;
  const models = cfg.splash_models_root || {};
  const draft = cfg.splash_draft_root || {};
  const mv = models.value || "（未设置）";
  const dv = draft.value || "（未设置）";
  if (modelsPathEl) {
    modelsPathEl.textContent = mv;
    modelsPathEl.title = mv;
  }
  if (draftPathEl) {
    draftPathEl.textContent = dv;
    draftPathEl.title = dv;
  }
  if (modelsSourceEl) modelsSourceEl.textContent = sourceLabel(models.source);
  if (draftSourceEl) draftSourceEl.textContent = sourceLabel(draft.source);
  if (cfg.binary_found === false) {
    setStatus("未安装 splash，可在上方依赖区一键安装", true);
  }
}

function formatProbe(probe, missingLabel) {
  if (!probe || !probe.found) {
    return { text: missingLabel || "未安装", ok: false };
  }
  const bits = [];
  if (probe.path) bits.push(probe.path);
  if (probe.version) bits.push(probe.version);
  return { text: bits.join(" · ") || "已安装", ok: true };
}

function applyDeps(deps) {
  if (!deps) return;
  const splash = formatProbe(deps.splash, "未安装");
  const brew = formatProbe(deps.brew, "未安装");
  const node = formatProbe(deps.node, "未安装（脚本工具可选）");
  const deno = formatProbe(deps.deno, "未安装（脚本工具可选）");
  if (depSplashEl) {
    depSplashEl.textContent = splash.text;
    depSplashEl.classList.toggle("ok", splash.ok);
    depSplashEl.classList.toggle("missing", !splash.ok);
  }
  if (depBrewEl) {
    depBrewEl.textContent = brew.text;
    depBrewEl.classList.toggle("ok", brew.ok);
    depBrewEl.classList.toggle("missing", !brew.ok);
  }
  if (depNodeEl) {
    depNodeEl.textContent = node.text;
    depNodeEl.classList.toggle("ok", node.ok);
    depNodeEl.classList.toggle("missing", !node.ok);
  }
  if (depDenoEl) {
    depDenoEl.textContent = deno.text;
    depDenoEl.classList.toggle("ok", deno.ok);
    depDenoEl.classList.toggle("missing", !deno.ok);
  }
  const platform = deps.platform || {};
  const brewSupported = platform.splashBrewSupported !== false;
  const blocker = platform.splashBrewBlocker || "";
  if (depBrewHintEl) {
    if (!brew.ok) {
      depBrewHintEl.hidden = false;
      depBrewHintEl.textContent = `需要先安装 Homebrew：${deps.brewInstallUrl || "https://brew.sh"}`;
    } else if (!brewSupported && blocker) {
      depBrewHintEl.hidden = false;
      depBrewHintEl.textContent = blocker;
    } else {
      depBrewHintEl.hidden = true;
      depBrewHintEl.textContent = "";
    }
  }
  if (depScriptHintEl) {
    const hints = [];
    if (!node.ok) hints.push(deps.nodeInstallCmd || "brew install node");
    if (!deno.ok) hints.push(deps.denoInstallCmd || "brew install deno");
    if (hints.length) {
      depScriptHintEl.hidden = false;
      depScriptHintEl.textContent = `脚本工具运行时：${hints.join(" · ")}（Node 无强制沙箱；Deno 按 YAML permissions）`;
    } else {
      depScriptHintEl.hidden = true;
      depScriptHintEl.textContent = "";
    }
  }
  if (btnInstallSplash) {
    const canInstall = brew.ok && !splash.ok && brewSupported;
    btnInstallSplash.disabled = !canInstall;
    btnInstallSplash.textContent = splash.ok
      ? "已安装"
      : !brewSupported
        ? "无法用 brew 安装"
        : "安装 Splash";
  }
  if (depStatusEl) {
    const installCmd = deps.splashInstallCmd || "brew install incoai/tap/splash";
    const platBits = [platform.arch, platform.osVersion].filter(Boolean).join(" · ");
    depStatusEl.textContent = splash.ok
      ? "Splash 就绪"
      : !brew.ok
        ? "请先安装 Homebrew"
        : !brewSupported
          ? blocker || "当前系统不支持 brew 安装 Splash"
          : `可点击安装（${installCmd}${platBits ? ` · ${platBits}` : ""}）`;
  }
}

async function refreshDeps() {
  try {
    const deps = await invoke("get_deps_status");
    applyDeps(deps);
  } catch (err) {
    if (depStatusEl) depStatusEl.textContent = `检测失败：${err}`;
  }
}

function applyToolsDirs(dirs) {
  if (!dirs) return;
  const homeDisplay =
    dirs.homeDirDisplay || dirs.userDirDisplay || dirs.homeDir || dirs.userDir || "~/.quickbar/tools";
  const homePath = dirs.homeDir || dirs.userDir || homeDisplay;
  if (homeToolsPathEl || userToolsPathEl) {
    const el = homeToolsPathEl || userToolsPathEl;
    el.textContent = homeDisplay;
    el.title = homePath;
  }
  if (homeToolsMetaEl || userToolsMetaEl) {
    const el = homeToolsMetaEl || userToolsMetaEl;
    if (dirs.overrideOnly) {
      el.textContent = `QUICKBAR_TOOLS 覆盖中：${dirs.overrideDir || "?"}`;
    } else {
      const src =
        dirs.userDirSource === "env" ? "来源：环境变量" : "默认家目录";
      const exists = dirs.homeExists ?? dirs.userExists;
      el.textContent = `${src} · 最高优先级${exists ? " · 已创建" : ""}`;
    }
  }
  if (dataToolsPathEl) {
    const dataPath = dirs.dataDir || "（数据目录）/tools";
    dataToolsPathEl.textContent = dataPath;
    dataToolsPathEl.title = dataPath;
  }
  if (dataToolsMetaEl) {
    dataToolsMetaEl.textContent = dirs.overrideOnly
      ? "已被 QUICKBAR_TOOLS 禁用合并"
      : `低于家目录${dirs.dataExists ? " · 已创建" : " · 将自动创建"}`;
  }
}

async function refreshToolsDirs() {
  try {
    const dirs = await invoke("get_tools_dirs");
    applyToolsDirs(dirs);
  } catch (err) {
    if (homeToolsMetaEl || userToolsMetaEl) {
      (homeToolsMetaEl || userToolsMetaEl).textContent = `读取失败：${err}`;
    }
  }
}

function applyPiStatus(st) {
  if (!st) return;
  const pi = formatProbe(st.pi, "未检测到 pi（~/.local/bin/pi 或 PATH）");
  if (piBinaryEl) {
    piBinaryEl.textContent = pi.text;
    piBinaryEl.classList.toggle("ok", pi.ok);
    piBinaryEl.classList.toggle("missing", !pi.ok);
  }
  if (piModelsEl) {
    const path = st.modelsPath || "（未知）";
    const bits = [path];
    if (st.modelsExists) {
      bits.push(
        st.splashConfigured
          ? `已配置 splash · ${st.splashModelCount || 0} 模型`
          : "存在 · 未配置 splash"
      );
    } else {
      bits.push("尚未创建");
    }
    piModelsEl.textContent = bits.join(" · ");
    piModelsEl.classList.toggle("ok", !!st.splashConfigured);
    piModelsEl.classList.toggle("missing", !st.splashConfigured);
    piModelsEl.title = path;
  }
  if (piStatusEl) {
    if (st.error) {
      piStatusEl.textContent = st.error;
    } else if (!pi.ok) {
      piStatusEl.textContent = "未检测到 pi，仍可写入 models.json";
    } else if (st.splashConfigured) {
      piStatusEl.textContent = "Splash provider 已就绪";
    } else {
      piStatusEl.textContent = "可点击配置 Pi";
    }
  }
  if (btnConfigurePi) {
    btnConfigurePi.disabled = false;
  }
}

async function refreshPi() {
  try {
    const st = await invoke("get_pi_status");
    applyPiStatus(st);
  } catch (err) {
    if (piStatusEl) piStatusEl.textContent = `检测失败：${err}`;
  }
}

function applyPickResult(result, kind) {
  if (!result || result.cancelled) {
    setStatus("已取消");
    return;
  }
  applyConfig(result.config);
  if (result.models_error) {
    setStatus(result.models_error, true);
    return;
  }
  const n = result.models_count;
  if (kind === "models" && typeof n === "number") {
    setStatus(`已保存模型目录，扫描到 ${n} 个模型`);
  } else if (kind === "draft") {
    setStatus(
      typeof n === "number" ? `已保存 draft 目录（当前可扫到 ${n} 个模型）` : "已保存 draft 目录"
    );
  } else if (kind === "clear-models") {
    setStatus(
      typeof n === "number" ? `已恢复默认模型路径（当前 ${n} 个模型）` : "已恢复默认模型路径"
    );
  } else if (kind === "clear-draft") {
    setStatus("已清除 draft 目录覆盖");
  } else {
    setStatus("已保存");
  }
}

async function refreshConfig() {
  try {
    const cfg = await invoke("get_splash_config");
    applyConfig(cfg);
  } catch (err) {
    setStatus(`读取配置失败：${err}`, true);
  }
}

async function refreshAutostart() {
  if (!chkAutostart) return;
  try {
    const st = await invoke("get_autostart");
    chkAutostart.checked = !!st?.enabled;
  } catch (_) {
    chkAutostart.disabled = true;
  }
}

function applyShortcutStatus(st) {
  if (!st) return;
  if (shortcutInput) {
    shortcutInput.value = st.accelerator || "";
    shortcutInput.placeholder = st.default || "CommandOrControl+Shift+Space";
  }
  if (shortcutStatusEl) {
    if (!st.enabled) {
      shortcutStatusEl.textContent = "已禁用（清空后不会注册全局快捷键）";
      shortcutStatusEl.classList.remove("ok", "missing");
    } else if (st.registered) {
      shortcutStatusEl.textContent = `已注册 · ${st.display || st.accelerator}`;
      shortcutStatusEl.classList.add("ok");
      shortcutStatusEl.classList.remove("missing");
    } else {
      shortcutStatusEl.textContent =
        st.error || `未注册 · ${st.display || st.accelerator || "—"}`;
      shortcutStatusEl.classList.add("missing");
      shortcutStatusEl.classList.remove("ok");
    }
  }
}

async function refreshShortcut() {
  try {
    const st = await invoke("get_global_shortcut");
    applyShortcutStatus(st);
  } catch (err) {
    if (shortcutStatusEl) {
      shortcutStatusEl.textContent = `读取失败：${err}`;
      shortcutStatusEl.classList.add("missing");
    }
  }
}

async function refreshSplashLog() {
  if (!splashLogPathEl && !diagSplashLogEl) return;
  try {
    const tools = await invoke("list_tools");
    const splash = (tools || []).find(
      (t) => t.id === "splash" || t.log_path
    );
    const path = splash?.log_path || "";
    if (splashLogPathEl) {
      splashLogPathEl.textContent = path || "（暂无日志）";
      splashLogPathEl.title = path || "";
    }
    if (btnOpenSplashLog) {
      btnOpenSplashLog.disabled = !path;
      btnOpenSplashLog.dataset.path = path || "";
    }
    if (diagSplashLogEl) {
      diagSplashLogEl.textContent = path || "（暂无 /tmp/splash-*.log）";
      diagSplashLogEl.title = path || "";
    }
    if (btnDiagOpenLog) {
      btnDiagOpenLog.disabled = !path;
      btnDiagOpenLog.dataset.path = path || "";
    }
  } catch (_) {
    if (splashLogPathEl) splashLogPathEl.textContent = "（无法读取）";
    if (btnOpenSplashLog) btnOpenSplashLog.disabled = true;
    if (diagSplashLogEl) diagSplashLogEl.textContent = "（无法读取）";
    if (btnDiagOpenLog) btnDiagOpenLog.disabled = true;
  }
}

async function refreshObserve() {
  try {
    const [perms, audit, metrics] = await Promise.all([
      invoke("get_permissions_report"),
      invoke("get_audit_tail", { limit: 25 }),
      invoke("get_metrics"),
    ]);
    if (permissionsBox) {
      const rows = Array.isArray(perms) ? perms : [];
      if (!rows.length) {
        permissionsBox.textContent = "（无工具）";
      } else {
        permissionsBox.textContent = rows
          .map((r) => {
            const flag = r.dangerous
              ? r.acked
                ? "danger:acked"
                : "danger:need-confirm"
              : "ok";
            const p = (r.permissions || []).join(", ") || "-";
            return `${r.toolId || r.tool_id}  ${r.runtime || "-"}  ${flag}  ${p}`;
          })
          .join("\n");
      }
    }
    if (auditBox) {
      const rows = Array.isArray(audit) ? audit : [];
      if (!rows.length) {
        auditBox.textContent = "（暂无审计记录）";
      } else {
        auditBox.textContent = rows
          .map((r) => {
            const id = `${r.tool_id || "?"}/${r.action_id || "?"}`;
            const err = r.error ? `  err=${r.error}` : "";
            return `${r.ts_end || r.ts_start || "?"}  ${r.source || "?"}  ${r.outcome || "?"}  ${id}${err}`;
          })
          .join("\n");
      }
    }
    if (metricsBox && metrics) {
      metricsBox.textContent = [
        `pid=${metrics.pid} uptime=${metrics.uptimeSecs ?? metrics.uptime_secs}s tools=${metrics.toolCount ?? metrics.tool_count}`,
        `actions ok=${metrics.actionsOk ?? metrics.actions_ok} fail=${metrics.actionsFail ?? metrics.actions_fail} denied=${metrics.actionsDenied ?? metrics.actions_denied}`,
        `audit ${metrics.auditPath || metrics.audit_path} (${metrics.auditBytes ?? metrics.audit_bytes} B)`,
        `log ${metrics.daemonLogPath || metrics.daemon_log_path} (${metrics.daemonLogBytes ?? metrics.daemon_log_bytes} B)`,
      ].join("\n");
    }
  } catch (err) {
    if (permissionsBox) permissionsBox.textContent = `读取失败：${err}`;
    if (auditBox) auditBox.textContent = String(err);
    if (metricsBox) metricsBox.textContent = String(err);
  }
}

async function refreshDiagnostics() {
  try {
    const report = await invoke("get_doctor_report");
    if (diagDataDirEl) {
      diagDataDirEl.textContent = report?.dataDir || "（未知）";
      diagDataDirEl.title = report?.dataDir || "";
    }
    if (diagHomeToolsEl) {
      const home =
        report?.tools?.homeDirDisplay ||
        report?.tools?.userDirDisplay ||
        report?.tools?.homeDir ||
        "（未知）";
      diagHomeToolsEl.textContent = home;
      diagHomeToolsEl.title = home;
    }
    if (diagDataToolsEl) {
      const data = report?.tools?.dataDir || "（未知）";
      diagDataToolsEl.textContent = data;
      diagDataToolsEl.title = data;
    }
    const logs = report?.splashLogs || [];
    if (logs.length && diagSplashLogEl && !diagSplashLogEl.title) {
      const last = logs[logs.length - 1];
      diagSplashLogEl.textContent = last;
      diagSplashLogEl.title = last;
      if (btnDiagOpenLog) {
        btnDiagOpenLog.disabled = false;
        btnDiagOpenLog.dataset.path = last;
      }
    }
  } catch (err) {
    if (diagDataDirEl) diagDataDirEl.textContent = `读取失败：${err}`;
  }
  await refreshSplashLog();
}

async function refreshVersion() {
  try {
    const ver = await invoke("get_app_version");
    if (versionEl) versionEl.textContent = `v${ver}`;
    if (updateStatusEl) updateStatusEl.textContent = `当前版本 v${ver}`;
  } catch (_) {
    if (versionEl) versionEl.textContent = "";
  }
}

if (btnPickModels) {
  btnPickModels.addEventListener("click", async () => {
    btnPickModels.disabled = true;
    setStatus("选择文件夹…");
    try {
      const result = await invoke("pick_splash_models_dir");
      applyPickResult(result, "models");
    } catch (err) {
      setStatus(`选择失败：${err}`, true);
    } finally {
      btnPickModels.disabled = false;
    }
  });
}

if (btnPickDraft) {
  btnPickDraft.addEventListener("click", async () => {
    btnPickDraft.disabled = true;
    setStatus("选择文件夹…");
    try {
      const result = await invoke("pick_splash_draft_dir");
      applyPickResult(result, "draft");
    } catch (err) {
      setStatus(`选择失败：${err}`, true);
    } finally {
      btnPickDraft.disabled = false;
    }
  });
}

if (btnClearModels) {
  btnClearModels.addEventListener("click", async () => {
    try {
      const result = await invoke("clear_splash_models_dir");
      applyPickResult(result, "clear-models");
    } catch (err) {
      setStatus(`恢复失败：${err}`, true);
    }
  });
}

if (btnClearDraft) {
  btnClearDraft.addEventListener("click", async () => {
    try {
      const result = await invoke("clear_splash_draft_dir");
      applyPickResult(result, "clear-draft");
    } catch (err) {
      setStatus(`清除失败：${err}`, true);
    }
  });
}

if (chkAutostart) {
  chkAutostart.addEventListener("change", async () => {
    const want = !!chkAutostart.checked;
    try {
      const st = await invoke("set_autostart", { enabled: want });
      chkAutostart.checked = !!st?.enabled;
      setStatus(st?.enabled ? "已开启开机自启" : "已关闭开机自启");
    } catch (err) {
      chkAutostart.checked = !want;
      setStatus(`自启设置失败：${err}`, true);
    }
  });
}

if (btnSaveShortcut) {
  btnSaveShortcut.addEventListener("click", async () => {
    const value = (shortcutInput?.value || "").trim();
    try {
      const st = await invoke("set_global_shortcut", {
        accelerator: value,
        clear: false,
        restoreDefault: false,
      });
      applyShortcutStatus(st);
      setStatus(
        st.registered
          ? `快捷键已保存并注册：${st.accelerator}`
          : st.enabled
            ? st.error || "快捷键已保存但注册失败"
            : "快捷键已禁用"
      );
    } catch (err) {
      setStatus(`保存快捷键失败：${err}`, true);
    }
  });
}

if (btnClearShortcut) {
  btnClearShortcut.addEventListener("click", async () => {
    try {
      const st = await invoke("set_global_shortcut", {
        clear: true,
        restoreDefault: false,
      });
      applyShortcutStatus(st);
      setStatus("已清空全局快捷键");
    } catch (err) {
      setStatus(`清空失败：${err}`, true);
    }
  });
}

if (btnDefaultShortcut) {
  btnDefaultShortcut.addEventListener("click", async () => {
    try {
      const st = await invoke("set_global_shortcut", {
        restoreDefault: true,
        clear: false,
      });
      applyShortcutStatus(st);
      setStatus(
        st.registered
          ? `已恢复默认并注册：${st.accelerator}`
          : st.error || "已恢复默认"
      );
    } catch (err) {
      setStatus(`恢复默认失败：${err}`, true);
    }
  });
}

if (btnOpenSplashLog) {
  btnOpenSplashLog.addEventListener("click", async () => {
    const path = btnOpenSplashLog.dataset.path;
    if (!path) return;
    try {
      await invoke("open_path", { path });
      setStatus(`已打开 ${path}`);
    } catch (err) {
      setStatus(`打开日志失败：${err}`, true);
    }
  });
}

if (btnOpenDataDir) {
  btnOpenDataDir.addEventListener("click", async () => {
    try {
      const path = await invoke("open_data_dir");
      setStatus(`已打开 ${path}`);
    } catch (err) {
      setStatus(`打开数据目录失败：${err}`, true);
    }
  });
}

if (btnDiagOpenHomeTools) {
  btnDiagOpenHomeTools.addEventListener("click", () => {
    if (btnOpenHomeTools) btnOpenHomeTools.click();
    else if (btnOpenUserTools) btnOpenUserTools.click();
  });
}

if (btnDiagOpenDataTools) {
  btnDiagOpenDataTools.addEventListener("click", () => {
    if (btnOpenDataTools) btnOpenDataTools.click();
  });
}

if (btnDiagOpenLog) {
  btnDiagOpenLog.addEventListener("click", async () => {
    const path = btnDiagOpenLog.dataset.path;
    if (!path) return;
    try {
      await invoke("open_path", { path });
      setStatus(`已打开 ${path}`);
    } catch (err) {
      setStatus(`打开日志失败：${err}`, true);
    }
  });
}

if (btnExportDiag) {
  btnExportDiag.addEventListener("click", async () => {
    btnExportDiag.disabled = true;
    setStatus("正在导出诊断信息…");
    try {
      const result = await invoke("export_diagnostics");
      if (result?.cancelled) {
        setStatus("已取消导出");
      } else if (result?.path) {
        setStatus(`诊断已保存：${result.path}`);
      } else {
        setStatus("导出完成");
      }
    } catch (err) {
      setStatus(`导出失败：${err}`, true);
    } finally {
      btnExportDiag.disabled = false;
    }
  });
}

if (btnResetPrefs) {
  btnResetPrefs.addEventListener("click", async () => {
    const ok = window.confirm(
      "确定重置 Quickbar 偏好？\n将清空收藏、使用统计、Splash 目录覆盖与全局快捷键设置。\n不会删除工具文件、不会修改 pi、不会停止 Splash。"
    );
    if (!ok) return;
    try {
      await invoke("reset_prefs");
      setStatus("偏好已重置，面板将刷新");
      await refreshConfig();
      await refreshShortcut();
      await refreshDiagnostics();
    } catch (err) {
      setStatus(`重置失败：${err}`, true);
    }
  });
}

async function runUpdateCheck() {
  if (!btnCheckUpdate) return;
  btnCheckUpdate.disabled = true;
  if (updateStatusEl) updateStatusEl.textContent = "正在检查…";
  try {
    const result = await invoke("check_update");
    if (result?.available && result.version) {
      if (updateStatusEl) {
        updateStatusEl.textContent = `发现新版本 ${result.version}`;
      }
      const ok = window.confirm(`发现新版本 ${result.version}，是否立即安装并重启？`);
      if (ok) {
        if (updateStatusEl) updateStatusEl.textContent = "正在下载安装…";
        await invoke("install_update");
      }
    } else {
      if (updateStatusEl) {
        updateStatusEl.textContent = `已是最新 · v${result?.currentVersion || "?"}`;
      }
      setStatus("已是最新版本");
    }
  } catch (err) {
    if (updateStatusEl) updateStatusEl.textContent = `检查失败：${err}`;
    setStatus(`检查更新失败：${err}`, true);
  } finally {
    btnCheckUpdate.disabled = false;
  }
}

if (btnCheckUpdate) {
  btnCheckUpdate.addEventListener("click", () => runUpdateCheck());
}

if (btnRedetect) {
  btnRedetect.addEventListener("click", async () => {
    if (depStatusEl) depStatusEl.textContent = "重新检测中…";
    await refreshDeps();
    await refreshConfig();
    setStatus("依赖检测已刷新");
  });
}

if (btnOpenHomeTools || btnOpenUserTools) {
  (btnOpenHomeTools || btnOpenUserTools).addEventListener("click", async () => {
    try {
      const path = await invoke("open_user_tools_dir");
      setStatus(`已打开家目录工具：${path}`);
      await refreshToolsDirs();
    } catch (err) {
      setStatus(`打开失败：${err}`, true);
    }
  });
}

if (btnOpenDataTools) {
  btnOpenDataTools.addEventListener("click", async () => {
    try {
      const path = await invoke("open_data_tools_dir");
      setStatus(`已打开数据目录工具：${path}`);
      await refreshToolsDirs();
    } catch (err) {
      setStatus(`打开失败：${err}`, true);
    }
  });
}

if (btnRedetectPi) {
  btnRedetectPi.addEventListener("click", async () => {
    if (piStatusEl) piStatusEl.textContent = "重新检测中…";
    await refreshPi();
    setStatus("Pi 检测已刷新");
  });
}

if (btnConfigurePi) {
  btnConfigurePi.addEventListener("click", async () => {
    btnConfigurePi.disabled = true;
    btnConfigurePi.textContent = "配置中…";
    if (piStatusEl) piStatusEl.textContent = "正在写入 providers.splash…";
    if (piOutputEl) {
      piOutputEl.hidden = true;
      piOutputEl.textContent = "";
    }
    setStatus("正在配置 Pi…");
    try {
      const result = await invoke("configure_pi");
      if (result?.status) applyPiStatus(result.status);
      else await refreshPi();
      const lines = [];
      if (result?.message) lines.push(result.message);
      if (result?.backupPath) lines.push(`备份：${result.backupPath}`);
      if (Array.isArray(result?.modelIds) && result.modelIds.length) {
        lines.push(`模型：${result.modelIds.join(", ")}`);
      }
      if (piOutputEl && lines.length) {
        piOutputEl.hidden = false;
        piOutputEl.textContent = lines.join("\n");
      }
      if (result?.ok) {
        setStatus(result.message || "Pi 配置成功");
      } else {
        setStatus(result?.message || "配置失败", true);
      }
    } catch (err) {
      setStatus(`配置失败：${err}`, true);
      await refreshPi();
    } finally {
      btnConfigurePi.textContent = "配置 Pi";
      btnConfigurePi.disabled = false;
      await refreshPi();
    }
  });
}

if (btnInstallSplash) {
  btnInstallSplash.addEventListener("click", async () => {
    btnInstallSplash.disabled = true;
    btnInstallSplash.textContent = "安装中…";
    if (depStatusEl) depStatusEl.textContent = "正在 brew install incoai/tap/splash…";
    if (depOutputEl) {
      depOutputEl.hidden = true;
      depOutputEl.textContent = "";
    }
    setStatus("正在安装 Splash，请稍候…");
    try {
      const result = await invoke("install_splash_dep");
      if (result?.deps) applyDeps(result.deps);
      if (depOutputEl) {
        const chunks = [];
        if (result?.message) chunks.push(result.message);
        if (result?.outputTail) chunks.push(result.outputTail);
        if (chunks.length) {
          depOutputEl.hidden = false;
          depOutputEl.textContent = chunks.join("\n\n");
        }
      }
      if (result?.ok) {
        setStatus(result.message || "Splash 安装成功");
        await refreshConfig();
      } else {
        setStatus(result?.message || "安装失败", true);
      }
    } catch (err) {
      setStatus(`安装失败：${err}`, true);
      if (depOutputEl) {
        depOutputEl.hidden = false;
        depOutputEl.textContent = String(err);
      }
      await refreshDeps();
    } finally {
      await refreshDeps();
    }
  });
}

if (btnRefreshObserve) {
  btnRefreshObserve.addEventListener("click", () => {
    refreshObserve();
  });
}
if (btnOpenAudit) {
  btnOpenAudit.addEventListener("click", async () => {
    try {
      const p = await invoke("open_audit_log");
      setStatus(`已打开：${p}`);
    } catch (err) {
      setStatus(`打开审计失败：${err}`, true);
    }
  });
}
if (btnOpenDaemonLog) {
  btnOpenDaemonLog.addEventListener("click", async () => {
    try {
      const p = await invoke("open_daemon_log");
      setStatus(`已打开：${p}`);
    } catch (err) {
      setStatus(`打开日志失败：${err}`, true);
    }
  });
}

function switchSettingsTab(tabId) {
  const id = tabId || "general";
  document.querySelectorAll(".settings-tab").forEach((btn) => {
    const on = btn.dataset.tab === id;
    btn.classList.toggle("active", on);
    btn.setAttribute("aria-selected", on ? "true" : "false");
  });
  document.querySelectorAll(".settings-panel").forEach((panel) => {
    const on = panel.dataset.panel === id;
    panel.classList.toggle("active", on);
    if (on) panel.removeAttribute("hidden");
    else panel.setAttribute("hidden", "");
  });
  if (id === "maintain") refreshObserve();
  if (id === "deps") refreshDeps();
  if (id === "pi") refreshPi();
  if (id === "splash") {
    refreshConfig();
    refreshSplashLog();
  }
  if (id === "tools") refreshToolsDirs();
}

document.querySelectorAll(".settings-tab").forEach((btn) => {
  btn.addEventListener("click", () => switchSettingsTab(btn.dataset.tab));
});

async function boot() {
  switchSettingsTab("general");
  await refreshVersion();
  await refreshToolsDirs();
  await refreshDeps();
  await refreshPi();
  await refreshConfig();
  await refreshAutostart();
  await refreshShortcut();
  await refreshDiagnostics();
  await refreshObserve();
  await listen("tools-changed", () => {
    refreshConfig();
    refreshDeps();
    refreshPi();
    refreshToolsDirs();
    refreshDiagnostics();
    refreshObserve();
  });
  await listen("shortcut-status", (event) => {
    applyShortcutStatus(event?.payload || event);
  });
  await listen("settings-check-update", () => {
    runUpdateCheck();
  });
  await listen("update-available", (event) => {
    const payload = event?.payload || event;
    if (payload?.version && updateStatusEl) {
      updateStatusEl.textContent = `发现新版本 ${payload.version}`;
    }
  });
}

boot();

window.__QUICKBAR_SETTINGS__ = {
  applyConfig,
  applyPickResult,
  applyDeps,
  applyPiStatus,
  applyToolsDirs,
  applyShortcutStatus,
  formatProbe,
  sourceLabel,
  switchSettingsTab,
};
