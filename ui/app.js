const listEl = document.getElementById("tool-list");
const reloadBtn = document.getElementById("btn-reload");
const autostartBtn = document.getElementById("btn-autostart");
const settingsBtn = document.getElementById("btn-settings");
const settingsPanel = document.getElementById("settings-panel");
const inputModelsRoot = document.getElementById("input-models-root");
const inputDraftRoot = document.getElementById("input-draft-root");
const settingsMeta = document.getElementById("settings-meta");
const btnSettingsSave = document.getElementById("btn-settings-save");
const btnSettingsCancel = document.getElementById("btn-settings-cancel");
const btnSettingsClear = document.getElementById("btn-settings-clear");
const footerNote = document.getElementById("footer-note");
const updateBtn = document.getElementById("btn-update");
const searchInput = document.getElementById("search-input");

/** @type {{ available: boolean, version?: string } | null} */
let pendingUpdate = null;
let updateBusy = false;

/** @type {Map<string, string>} toolId -> loading key */
const loading = new Map();
/** @type {Map<string, string>} toolId -> last error */
const errors = new Map();

let refreshInFlight = null;
/** @type {any[]} */
let lastTools = [];
let searchQuery = "";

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

function statusClass(kind, status) {
  if (kind === "pending") return "pending";
  if (kind === "running" && status?.weights_released) return "dormant";
  if (kind === "running") return "running";
  if (kind === "stopped") return "stopped";
  return "unknown";
}

/**
 * Status shown while an action is in flight.
 * Prefer loading-map key over stale probe results from refresh.
 */
function progressStatus(tool, loadingKey) {
  if (!loadingKey) return null;
  if (loadingKey === "stop") {
    return { kind: "pending", text: "停止中…", title: "正在停止 Splash" };
  }
  if (loadingKey === "start" || loadingKey.startsWith("start:")) {
    const wasRunning = tool.status?.kind === "running";
    const target = loadingKey.startsWith("start:")
      ? loadingKey.slice("start:".length)
      : "";
    const text = wasRunning ? "切换中…" : "启动中…";
    const title = target
      ? `${text} → ${target}`
      : wasRunning
        ? "正在切换模型"
        : "正在启动 Splash";
    return { kind: "pending", text, title };
  }
  return { kind: "pending", text: "执行中…", title: "动作执行中" };
}

/** Compact one-line status: model slug or short label. */
function shortStatus(tool) {
  const st = tool.status || {};
  if (st.kind === "running") {
    if (st.weights_released) return "已休眠";
    const model = (st.model || "").replace(/^local\//, "");
    if (model) return model;
    if (st.detail) {
      const first = String(st.detail).split("·")[0].trim();
      return first.replace(/^local\//, "") || "运行中";
    }
    return "运行中";
  }
  if (st.kind === "stopped") return "已停止";
  return st.label || "未知";
}

function statusTooltip(tool, fallbackText) {
  const st = tool.status || {};
  if (st.weights_released && st.kind === "running") {
    const detail = st.detail ? ` · ${st.detail}` : "";
    return `已休眠 · 权重已释放：默认闲置约 10 分钟后释放内存，下次请求自动恢复${detail}`;
  }
  if (st.detail) return `${st.label || ""} · ${st.detail}`;
  return st.label || fallbackText;
}

/** Shorten long model directory names for compact buttons. */
function shortModelLabel(label) {
  const s = String(label || "");
  const m = s.match(/^([A-Za-z]+\d*(?:\.\d+)?)/);
  if (m) return m[1];
  return s.length > 12 ? `${s.slice(0, 11)}…` : s;
}

function toolInitial(tool) {
  const s = String(tool.name || tool.id || "?").trim();
  return (s[0] || "?").toUpperCase();
}

function toolIconHtml(tool) {
  if (tool.icon_url) {
    return `<img class="tool-icon" src="${escapeAttr(
      tool.icon_url
    )}" alt="" width="16" height="16" />`;
  }
  return `<span class="tool-icon-fallback" aria-hidden="true">${escapeHtml(
    toolInitial(tool)
  )}</span>`;
}

function toolMatches(tool, q) {
  if (!q) return true;
  const hay = [
    tool.id,
    tool.name,
    ...(tool.actions || []).map((a) => a.label),
    ...(tool.actions || []).map((a) => a.id),
    ...(tool.models || []).map((m) => m.label),
    ...(tool.models || []).map((m) => m.id),
  ]
    .join(" ")
    .toLowerCase();
  return hay.includes(q);
}

/**
 * Default action for Enter on a filtered tool:
 * - Splash / tools with models: start the first model (prefer inactive if one is active).
 * - Else first non-stop action, else first action.
 */
function defaultAction(tool) {
  const models = tool.models || [];
  if (models.length) {
    const inactive = models.find((m) => !m.active);
    const pick = inactive || models[0];
    return { actionId: "start", model: pick.id };
  }
  const actions = tool.actions || [];
  const prefer = actions.find((a) => a.id !== "stop") || actions[0];
  if (!prefer) return null;
  return { actionId: prefer.id, model: prefer.model || undefined };
}

function visibleTools() {
  const q = searchQuery.trim().toLowerCase();
  return lastTools.filter((t) => toolMatches(t, q));
}

function renderTools(tools) {
  lastTools = tools;
  if (!tools || tools.length === 0) {
    listEl.innerHTML = `<p class="empty">tools/ 里还没有工具清单</p>`;
    return;
  }

  const q = searchQuery.trim().toLowerCase();
  const matched = tools.filter((t) => toolMatches(t, q));
  if (q && matched.length === 0) {
    listEl.innerHTML = `<p class="empty">无匹配「${escapeHtml(searchQuery.trim())}」</p>`;
    return;
  }

  listEl.innerHTML = tools
    .map((tool) => {
      const hide = q && !toolMatches(tool, q);
      const busy = tool.busy || loading.has(tool.id);
      const activeKey = loading.get(tool.id);
      const progress = progressStatus(tool, activeKey);
      const statusText = progress ? progress.text : shortStatus(tool);
      const statusTitle = progress
        ? progress.title
        : statusTooltip(tool, statusText);
      const dotKind = progress ? progress.kind : tool.status?.kind;
      const dotClass = statusClass(dotKind, progress ? null : tool.status);
      const errText = errors.get(tool.id) || "";
      const pinned = !!tool.pinned;
      const pinControls = pinned
        ? `<span class="pin-controls">
            <button type="button" class="pin-move" data-move="up" data-tool="${escapeAttr(
              tool.id
            )}" title="上移">↑</button>
            <button type="button" class="pin-move" data-move="down" data-tool="${escapeAttr(
              tool.id
            )}" title="下移">↓</button>
          </span>`
        : "";

      const modelBtns = (tool.models || [])
        .map((m) => {
          const key = `start:${m.id}`;
          const isLoading = busy && activeKey === key;
          const active = m.active ? " active" : "";
          const disabled = busy ? "disabled" : "";
          const cls = `action-btn model-btn${active}${isLoading ? " loading" : ""}`;
          const short = shortModelLabel(m.label);
          const label = isLoading ? `${short}…` : m.active ? `● ${short}` : short;
          return `<button class="${cls}" data-tool="${escapeAttr(
            tool.id
          )}" data-action="start" data-model="${escapeAttr(
            m.id
          )}" ${disabled} type="button" title="${escapeAttr(
            `${m.label} (${m.model})`
          )}">${escapeHtml(label)}</button>`;
        })
        .join("");

      const modelsHint =
        tool.models_hint && !(tool.models || []).length
          ? `<p class="models-hint">${escapeHtml(tool.models_hint)} <span class="hint-link" data-open-settings>打开设置</span></p>`
          : "";

      const otherActions = (tool.actions || [])
        .filter((a) => a.id !== "start")
        .map((action) => {
          const key = action.id;
          const isLoading = busy && activeKey === key;
          const disabled = busy ? "disabled" : "";
          const stopCls = action.id === "stop" ? " stop" : "";
          const cls = `action-btn${stopCls}${isLoading ? " loading" : ""}`;
          const label = isLoading ? `${action.label}…` : action.label;
          return `<button class="${cls}" data-tool="${escapeAttr(
            tool.id
          )}" data-action="${escapeAttr(action.id)}" ${disabled} type="button">${escapeHtml(
            label
          )}</button>`;
        })
        .join("");

      return `
        <section class="tool${hide ? " hidden-by-search" : ""}" data-tool-id="${escapeAttr(
          tool.id
        )}">
          <div class="tool-row">
            <button type="button" class="pin-btn${pinned ? " pinned" : ""}" data-tool="${escapeAttr(
              tool.id
            )}" title="${pinned ? "取消收藏" : "收藏"}">${pinned ? "★" : "☆"}</button>
            ${pinControls}
            ${toolIconHtml(tool)}
            <div class="tool-name" title="${escapeAttr(tool.name)}">${escapeHtml(
              tool.name
            )}</div>
            <div class="status${progress ? " pending" : ""}${
              !progress && tool.status?.weights_released ? " dormant" : ""
            }" title="${escapeAttr(statusTitle)}">
              <span class="dot ${dotClass}"></span>
              <span class="status-text">${escapeHtml(statusText)}</span>
            </div>
          </div>
          <div class="actions">${modelBtns}${otherActions}</div>
          ${modelsHint}
          <div class="error" ${errText ? "" : "hidden"}>${escapeHtml(errText)}</div>
        </section>`;
    })
    .join("");

  listEl.querySelectorAll(".action-btn").forEach((btn) => {
    btn.addEventListener("click", () =>
      onAction(btn.dataset.tool, btn.dataset.action, btn.dataset.model)
    );
  });
  listEl.querySelectorAll(".pin-btn").forEach((btn) => {
    btn.addEventListener("click", () => onTogglePin(btn.dataset.tool));
  });
  listEl.querySelectorAll(".pin-move").forEach((btn) => {
    btn.addEventListener("click", () => onMovePin(btn.dataset.tool, btn.dataset.move));
  });
  listEl.querySelectorAll("[data-open-settings]").forEach((el) => {
    el.addEventListener("click", () => openSettings());
  });
}

function escapeHtml(s) {
  return String(s)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function escapeAttr(s) {
  return escapeHtml(s).replaceAll("'", "&#39;");
}

async function refresh() {
  // Coalesce concurrent refreshes; never block the UI thread on the Rust side.
  if (refreshInFlight) return refreshInFlight;
  refreshInFlight = (async () => {
    try {
      const tools = await invoke("list_tools");
      for (const tool of tools) {
        if (loading.has(tool.id)) tool.busy = true;
      }
      renderTools(tools);
      const modelCount = tools.reduce((n, t) => n + (t.models?.length || 0), 0);
      const pinnedN = tools.filter((t) => t.pinned).length;
      const busyN = loading.size;
      const filterNote = searchQuery.trim()
        ? ` · 过滤 ${visibleTools().length}/${tools.length}`
        : "";
      footerNote.textContent =
        busyN > 0
          ? `${tools.length} 工具 · ${pinnedN} 收藏 · 执行中…${filterNote}`
          : `${tools.length} 工具 · ${pinnedN} 收藏 · ${modelCount} 模型${filterNote}`;
    } catch (err) {
      // Keep last render if a refresh fails mid-action.
      if (!lastTools.length) {
        listEl.innerHTML = `<p class="empty">加载失败：${escapeHtml(err)}</p>`;
      }
    } finally {
      refreshInFlight = null;
    }
  })();
  return refreshInFlight;
}

async function onAction(toolId, actionId, model) {
  if (loading.has(toolId)) return;
  const key = model ? `start:${model}` : actionId;
  loading.set(toolId, key);
  errors.delete(toolId);
  // Paint loading state immediately from cached tools (no await required).
  if (lastTools.length) {
    const painted = lastTools.map((t) =>
      t.id === toolId ? { ...t, busy: true } : { ...t }
    );
    renderTools(painted);
  }
  // Soft refresh in background (non-blocking once Rust side is async).
  refresh();

  try {
    const args = { toolId, actionId };
    if (model) args.model = model;
    await invoke("run_tool_action", args);
    errors.delete(toolId);
  } catch (err) {
    errors.set(toolId, String(err));
  } finally {
    loading.delete(toolId);
    await refresh();
  }
}

async function onTogglePin(toolId) {
  const tool = lastTools.find((t) => t.id === toolId);
  try {
    const tools = tool?.pinned
      ? await invoke("unpin_tool", { toolId })
      : await invoke("pin_tool", { toolId });
    for (const t of tools) {
      if (loading.has(t.id)) t.busy = true;
    }
    renderTools(tools);
  } catch (err) {
    errors.set(toolId, String(err));
    renderTools(lastTools);
  }
}

async function onMovePin(toolId, direction) {
  try {
    const tools = await invoke("move_pinned_tool", { toolId, direction });
    for (const t of tools) {
      if (loading.has(t.id)) t.busy = true;
    }
    renderTools(tools);
  } catch (err) {
    errors.set(toolId, String(err));
    renderTools(lastTools);
  }
}

function focusSearch() {
  if (!searchInput) return;
  searchInput.focus();
  searchInput.select();
}

if (searchInput) {
  searchInput.addEventListener("input", () => {
    searchQuery = searchInput.value;
    renderTools(lastTools);
  });
  searchInput.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      ev.preventDefault();
      if (searchInput.value) {
        searchInput.value = "";
        searchQuery = "";
        renderTools(lastTools);
      } else if (typeof window.__TAURI__?.core?.invoke === "function") {
        invoke("hide_panel").catch(() => {});
      }
      return;
    }
    if (ev.key === "Enter") {
      ev.preventDefault();
      const first = visibleTools()[0];
      if (!first) return;
      const def = defaultAction(first);
      if (!def) return;
      onAction(first.id, def.actionId, def.model);
    }
  });
}

reloadBtn.addEventListener("click", async () => {
  try {
    await invoke("reload_tools");
  } catch (_) {
    /* ignore */
  }
  await refresh();
});

function fillSettingsForm(cfg) {
  const models = cfg?.splash_models_root || {};
  const draft = cfg?.splash_draft_root || {};
  if (inputModelsRoot) {
    inputModelsRoot.value =
      models.source === "prefs" ? models.value || "" : models.value || "";
    // Show effective path; prefs override is what we edit — prefer prefs stored via get
    if (models.source === "yaml" || models.source === "env") {
      inputModelsRoot.placeholder = models.value
        ? `当前生效 [${models.source}]: ${models.value}`
        : "含 .gguf 子目录的路径（支持 ~）";
      inputModelsRoot.value = "";
    } else {
      inputModelsRoot.value = models.value || "";
    }
  }
  if (inputDraftRoot) {
    if (draft.source === "yaml" || draft.source === "env") {
      inputDraftRoot.placeholder = draft.value
        ? `当前生效 [${draft.source}]: ${draft.value}`
        : "HF hub 缓存，可留空";
      inputDraftRoot.value = "";
    } else {
      inputDraftRoot.value = draft.value || "";
    }
  }
  if (settingsMeta) {
    const bits = [
      `models: ${models.value || "(未设置)"} [${models.source || "?"}]`,
      `draft: ${draft.value || "(未设置)"} [${draft.source || "?"}]`,
    ];
    if (cfg && cfg.binary_found === false) {
      bits.push("未找到 splash（brew install splash）");
    } else if (cfg?.binary) {
      bits.push(`splash: ${cfg.binary}`);
    }
    settingsMeta.textContent = bits.join(" · ");
  }
}

async function openSettings() {
  if (!settingsPanel) return;
  settingsPanel.hidden = false;
  try {
    const cfg = await invoke("get_splash_config");
    fillSettingsForm(cfg);
  } catch (err) {
    if (settingsMeta) settingsMeta.textContent = `读取失败：${err}`;
  }
}

function closeSettings() {
  if (settingsPanel) settingsPanel.hidden = true;
}

if (settingsBtn) {
  settingsBtn.addEventListener("click", async () => {
    if (settingsPanel && !settingsPanel.hidden) {
      closeSettings();
    } else {
      await openSettings();
    }
  });
}

if (btnSettingsCancel) {
  btnSettingsCancel.addEventListener("click", () => closeSettings());
}

if (btnSettingsClear) {
  btnSettingsClear.addEventListener("click", async () => {
    try {
      const cfg = await invoke("set_splash_config", {
        modelsRoot: null,
        draftRoot: null,
        clearModelsRoot: true,
        clearDraftRoot: true,
      });
      fillSettingsForm(cfg);
      footerNote.textContent = "已恢复 YAML/环境变量默认路径";
      await refresh();
    } catch (err) {
      footerNote.textContent = `清除失败：${err}`;
    }
  });
}

if (btnSettingsSave) {
  btnSettingsSave.addEventListener("click", async () => {
    const models = (inputModelsRoot?.value || "").trim();
    const draft = (inputDraftRoot?.value || "").trim();
    try {
      const cfg = await invoke("set_splash_config", {
        modelsRoot: models || null,
        draftRoot: draft || null,
        clearModelsRoot: !models,
        clearDraftRoot: !draft,
      });
      fillSettingsForm(cfg);
      footerNote.textContent = "已保存模型目录，正在刷新…";
      closeSettings();
      await refresh();
      footerNote.textContent = "模型目录已更新";
    } catch (err) {
      footerNote.textContent = `保存失败：${err}`;
    }
  });
}

async function refreshAutostart() {
  if (!autostartBtn) return;
  try {
    const st = await invoke("get_autostart");
    const on = !!st?.enabled;
    autostartBtn.classList.toggle("active", on);
    autostartBtn.setAttribute("aria-pressed", on ? "true" : "false");
    autostartBtn.title = on
      ? "开机自启：已开启（点击关闭）"
      : "开机自启：已关闭（点击开启）";
  } catch (_) {
    autostartBtn.title = "开机自启（当前环境不可用）";
  }
}

if (autostartBtn) {
  autostartBtn.addEventListener("click", async () => {
    const wantOn = !autostartBtn.classList.contains("active");
    try {
      const st = await invoke("set_autostart", { enabled: wantOn });
      const on = !!st?.enabled;
      autostartBtn.classList.toggle("active", on);
      autostartBtn.setAttribute("aria-pressed", on ? "true" : "false");
      autostartBtn.title = on
        ? "开机自启：已开启（点击关闭）"
        : "开机自启：已关闭（点击开启）";
    } catch (err) {
      footerNote.textContent = `自启失败：${err}`;
    }
  });
}

function setUpdateButton(state) {
  if (!updateBtn) return;
  updateBtn.hidden = false;
  updateBtn.disabled = !!updateBusy;
  if (state?.available && state.version) {
    pendingUpdate = state;
    updateBtn.classList.add("available");
    updateBtn.textContent = `更新到 ${state.version}`;
    updateBtn.title = state.notes || `有新版本 ${state.version}`;
    footerNote.textContent = `发现新版本 ${state.version}`;
  } else {
    pendingUpdate = null;
    updateBtn.classList.remove("available");
    updateBtn.textContent = "检查更新";
    updateBtn.title = "检查更新";
  }
}

async function runUpdateCheck({ installIfAvailable = false } = {}) {
  if (!updateBtn || updateBusy) return;
  updateBusy = true;
  updateBtn.disabled = true;
  updateBtn.textContent = "检查中…";
  try {
    const result = await invoke("check_update");
    if (result?.available && result.version) {
      setUpdateButton(result);
      if (installIfAvailable) {
        await runInstallUpdate();
      }
    } else {
      setUpdateButton({ available: false });
      footerNote.textContent = `已是最新 · v${result?.currentVersion || "?"}`;
    }
  } catch (err) {
    setUpdateButton({ available: false });
    footerNote.textContent = `检查更新失败：${err}`;
  } finally {
    updateBusy = false;
    if (updateBtn) {
      updateBtn.disabled = false;
      if (!pendingUpdate?.available) {
        updateBtn.textContent = "检查更新";
      } else {
        updateBtn.textContent = `更新到 ${pendingUpdate.version}`;
      }
    }
  }
}

async function runInstallUpdate() {
  if (!updateBtn || updateBusy) return;
  updateBusy = true;
  updateBtn.disabled = true;
  updateBtn.textContent = "安装中…";
  footerNote.textContent = "正在下载并安装更新…";
  try {
    await invoke("install_update");
    footerNote.textContent = "更新完成，正在重启…";
  } catch (err) {
    footerNote.textContent = `安装失败：${err}`;
    updateBusy = false;
    updateBtn.disabled = false;
    if (pendingUpdate?.available) {
      updateBtn.textContent = `更新到 ${pendingUpdate.version}`;
    } else {
      updateBtn.textContent = "检查更新";
    }
  }
}

if (updateBtn) {
  updateBtn.addEventListener("click", async () => {
    if (pendingUpdate?.available) {
      await runInstallUpdate();
    } else {
      await runUpdateCheck();
    }
  });
}

async function boot() {
  if (Array.isArray(window.__QUICKBAR_MOCK_TOOLS__)) {
    renderTools(window.__QUICKBAR_MOCK_TOOLS__);
    footerNote.textContent = "预览 · mock 数据";
    return;
  }
  // Optional mock delayed invoke for headless UI responsiveness checks.
  if (typeof window.__QUICKBAR_MOCK_INVOKE__ === "function") {
    const real = window.__TAURI__;
    window.__TAURI__ = {
      core: {
        invoke: (cmd, args) => window.__QUICKBAR_MOCK_INVOKE__(cmd, args, real),
      },
      event: real?.event,
    };
  }

  await refresh();
  await refreshAutostart();
  try {
    const ver = await invoke("get_app_version");
    if (updateBtn) {
      updateBtn.hidden = false;
      updateBtn.title = `当前 v${ver} · 点击检查更新`;
    }
  } catch (_) {
    /* ignore */
  }
  await listen("tools-changed", () => {
    refresh();
  });
  await listen("panel-shown", () => {
    refresh();
    refreshAutostart();
    focusSearch();
  });
  await listen("update-available", (event) => {
    setUpdateButton(event?.payload || event);
  });
  await listen("update-check-result", (event) => {
    const payload = event?.payload || event;
    if (payload?.available) {
      setUpdateButton(payload);
    } else if (payload?.notes) {
      setUpdateButton({ available: false });
      footerNote.textContent = payload.notes;
    } else {
      setUpdateButton({ available: false });
      footerNote.textContent = `已是最新 · v${payload?.currentVersion || "?"}`;
    }
  });
  // Poll keeps running during actions; renderTools prefers loading-map
  // progress copy so stale "运行中" probe results cannot overwrite it.
  setInterval(() => {
    refresh();
  }, 4000);
}

boot();

// Expose helpers for headless preview checks.
window.__QUICKBAR_UI__ = {
  toolMatches,
  defaultAction,
  visibleTools,
  get lastTools() {
    return lastTools;
  },
  setSearch(q) {
    searchQuery = q;
    if (searchInput) searchInput.value = q;
    renderTools(lastTools);
  },
};
