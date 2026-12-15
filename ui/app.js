const listEl = document.getElementById("tool-list");
const reloadBtn = document.getElementById("btn-reload");
const settingsBtn = document.getElementById("btn-settings");
const footerNote = document.getElementById("footer-note");
const appVersionEl = document.getElementById("app-version");
const updateBtn = document.getElementById("btn-update");
const searchInput = document.getElementById("search-input");
const toastEl = document.getElementById("toast");

/** @type {{ available: boolean, version?: string } | null} */
let pendingUpdate = null;
/** @type {ReturnType<typeof setTimeout> | null} */
let toastTimer = null;
let updateBusy = false;

/** @type {Map<string, string>} toolId -> loading key */
const loading = new Map();
/** @type {Map<string, string>} toolId -> last error */
const errors = new Map();

let refreshInFlight = null;
/** @type {any[]} */
let lastTools = [];
let searchQuery = "";
/** Index into visibleTools() for keyboard selection; -1 = none. */
let selectedIndex = 0;
const FALLBACK_REFRESH_MS = 45000;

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
  const fallback = escapeHtml(tool.icon_glyph || toolInitial(tool));
  if (tool.icon_url) {
    return `<img class="tool-icon" src="${escapeAttr(
      tool.icon_url
    )}" alt="" width="16" height="16" data-fallback="${escapeAttr(
      tool.icon_glyph || toolInitial(tool)
    )}" onerror="this.onerror=null;var s=document.createElement('span');s.className='tool-icon-fallback';s.textContent=this.dataset.fallback||'?';this.replaceWith(s);" />`;
  }
  if (tool.icon_glyph) {
    return `<span class="tool-icon-fallback glyph" aria-hidden="true">${fallback}</span>`;
  }
  return `<span class="tool-icon-fallback" aria-hidden="true">${fallback}</span>`;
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

function clampSelectedIndex() {
  const n = visibleTools().length;
  if (n === 0) {
    selectedIndex = -1;
    return;
  }
  if (selectedIndex < 0) selectedIndex = 0;
  if (selectedIndex >= n) selectedIndex = n - 1;
}

function moveSelection(delta) {
  const n = visibleTools().length;
  if (n === 0) {
    selectedIndex = -1;
    return;
  }
  if (selectedIndex < 0) {
    selectedIndex = delta > 0 ? 0 : n - 1;
  } else {
    selectedIndex = (selectedIndex + delta + n) % n;
  }
  applySelectionHighlight();
  scrollSelectedIntoView();
}

function applySelectionHighlight() {
  if (!listEl) return;
  const visible = visibleTools();
  const selectedId =
    selectedIndex >= 0 && selectedIndex < visible.length
      ? visible[selectedIndex].id
      : null;
  listEl.querySelectorAll(".tool").forEach((el) => {
    const id = el.getAttribute("data-tool-id");
    el.classList.toggle("kb-selected", !!selectedId && id === selectedId);
  });
}

function scrollSelectedIntoView() {
  if (!listEl) return;
  const el = listEl.querySelector(".tool.kb-selected");
  if (el && typeof el.scrollIntoView === "function") {
    el.scrollIntoView({ block: "nearest" });
  }
}

function runSelectedAction() {
  const visible = visibleTools();
  if (!visible.length) return;
  clampSelectedIndex();
  const tool =
    selectedIndex >= 0 && selectedIndex < visible.length
      ? visible[selectedIndex]
      : visible[0];
  if (!tool) return;
  const def = defaultAction(tool);
  if (!def) return;
  onAction(tool.id, def.actionId, def.model);
}

function renderTools(tools) {
  lastTools = tools;
  if (!tools || tools.length === 0) {
    listEl.innerHTML = `<p class="empty">tools/ 里还没有工具清单</p>`;
    selectedIndex = -1;
    return;
  }

  const q = searchQuery.trim().toLowerCase();
  const matched = tools.filter((t) => toolMatches(t, q));
  if (q && matched.length === 0) {
    listEl.innerHTML = `<p class="empty">无匹配「${escapeHtml(searchQuery.trim())}」</p>`;
    selectedIndex = -1;
    return;
  }

  clampSelectedIndex();
  const visible = matched;
  const selectedId =
    selectedIndex >= 0 && selectedIndex < visible.length
      ? visible[selectedIndex].id
      : null;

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
      const kb =
        !hide && selectedId && tool.id === selectedId ? " kb-selected" : "";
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

      const modelsHint = (() => {
        if (!tool.models_hint || (tool.models || []).length) return "";
        const hint = String(tool.models_hint);
        const linkLabel = /未安装\s*splash|找不到.*splash/i.test(hint)
          ? "打开设置安装 Splash"
          : "打开设置选择模型目录";
        return `<p class="models-hint">${escapeHtml(hint)} <span class="hint-link" data-open-settings>${linkLabel}</span></p>`;
      })();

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

      const logBtn = tool.log_path
        ? `<button type="button" class="log-btn" data-log="${escapeAttr(
            tool.log_path
          )}" title="${escapeAttr(tool.log_path)}">日志</button>`
        : "";

      return `
        <section class="tool${hide ? " hidden-by-search" : ""}${kb}" data-tool-id="${escapeAttr(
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
            ${logBtn}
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
  listEl.querySelectorAll(".log-btn").forEach((btn) => {
    btn.addEventListener("click", () => openLog(btn.dataset.log));
  });
}

async function openLog(path) {
  if (!path) return;
  try {
    await invoke("open_path", { path });
  } catch (err) {
    footerNote.textContent = `打开日志失败：${err}`;
  }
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

function showToast(message, { error = false, ms = 2800 } = {}) {
  if (!toastEl) return;
  const text = String(message || "").trim();
  if (!text) return;
  toastEl.hidden = false;
  toastEl.textContent = text.length > 120 ? `${text.slice(0, 117)}…` : text;
  toastEl.classList.toggle("error", !!error);
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    toastEl.hidden = true;
    toastEl.classList.remove("error");
    toastTimer = null;
  }, ms);
}

function shortActionLabel(toolId, actionId, model) {
  const tool = lastTools.find((t) => t.id === toolId);
  if (model) {
    const m = (tool?.models || []).find((x) => x.id === model);
    return m?.label || model;
  }
  const action = (tool?.actions || []).find((a) => a.id === actionId);
  return action?.label || actionId;
}

function actionNeedsConfirm(toolId, actionId) {
  const tool = lastTools.find((t) => t.id === toolId);
  const action = (tool?.actions || []).find((a) => a.id === actionId);
  if (action?.requires_confirm || action?.confirm) return true;
  // First-run dangerous Deno permissions (tool-level).
  if (
    tool?.dangerous_permissions &&
    !tool?.permissions_acked &&
    !model
  ) {
    return true;
  }
  return false;
}

async function onAction(toolId, actionId, model) {
  if (loading.has(toolId)) return;
  let confirmed = false;
  if (!model && actionNeedsConfirm(toolId, actionId)) {
    const tool = lastTools.find((t) => t.id === toolId);
    const label = shortActionLabel(toolId, actionId, model);
    const perms = (tool?.permissions || []).join(", ");
    const danger =
      tool?.dangerous_permissions && !tool?.permissions_acked
        ? `\n\n此脚本声明了危险权限：${perms || "allow_all/write/run"}`
        : "";
    const ok = window.confirm(`确认执行「${label}」？${danger}`);
    if (!ok) return;
    confirmed = true;
  } else {
    confirmed = true; // no confirm required
  }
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
    const args = { toolId, actionId, confirmed };
    if (model) args.model = model;
    const result = await invoke("run_tool_action", args);
    errors.delete(toolId);
    const label = shortActionLabel(toolId, actionId, model);
    const msg =
      (result?.message && String(result.message).trim()) ||
      `已执行：${label}`;
    const toastMsg =
      msg === "ok" || msg.length > 80 ? `已执行：${label}` : msg;
    showToast(toastMsg, { error: false });
  } catch (err) {
    const text = String(err);
    errors.set(toolId, text);
    showToast(text, { error: true, ms: 4500 });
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
  clampSelectedIndex();
  applySelectionHighlight();
}

function onPanelKeydown(ev) {
  if (ev.key === "ArrowDown") {
    ev.preventDefault();
    moveSelection(1);
    return;
  }
  if (ev.key === "ArrowUp") {
    ev.preventDefault();
    moveSelection(-1);
    return;
  }
  if (ev.key === "Enter") {
    // Prefer selected item; fall back to first match (legacy rule).
    if (
      ev.target &&
      (ev.target.tagName === "BUTTON" || ev.target.tagName === "A")
    ) {
      return;
    }
    ev.preventDefault();
    runSelectedAction();
    return;
  }
  if (ev.key === "Escape") {
    ev.preventDefault();
    if (searchInput?.value) {
      searchInput.value = "";
      searchQuery = "";
      selectedIndex = 0;
      renderTools(lastTools);
    } else if (typeof window.__TAURI__?.core?.invoke === "function") {
      invoke("hide_panel").catch(() => {});
    }
  }
}

if (searchInput) {
  searchInput.addEventListener("input", () => {
    searchQuery = searchInput.value;
    selectedIndex = 0;
    renderTools(lastTools);
  });
}

document.addEventListener("keydown", onPanelKeydown);

reloadBtn.addEventListener("click", async () => {
  try {
    await invoke("reload_tools");
  } catch (_) {
    /* ignore */
  }
  await refresh();
});

async function openSettings() {
  try {
    await invoke("open_settings_window");
  } catch (err) {
    footerNote.textContent = `打开设置失败：${err}`;
  }
}

if (settingsBtn) {
  settingsBtn.addEventListener("click", () => {
    openSettings();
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
  try {
    const ver = await invoke("get_app_version");
    if (appVersionEl && ver) {
      appVersionEl.textContent = `v${ver}`;
    }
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
    selectedIndex = 0;
    refresh().then(() => focusSearch());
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
  // Event-driven refresh (tools-changed / panel-shown) + slow fallback.
  // Actions still refresh immediately; loading-map keeps busy UI correct.
  setInterval(() => {
    refresh();
  }, FALLBACK_REFRESH_MS);
  focusSearch();
}

boot();

// Expose helpers for headless preview checks.
window.__QUICKBAR_UI__ = {
  toolMatches,
  defaultAction,
  visibleTools,
  moveSelection,
  runSelectedAction,
  onPanelKeydown,
  get selectedIndex() {
    return selectedIndex;
  },
  set selectedIndex(v) {
    selectedIndex = v;
  },
  get lastTools() {
    return lastTools;
  },
  get fallbackRefreshMs() {
    return FALLBACK_REFRESH_MS;
  },
  setSearch(q) {
    searchQuery = q;
    selectedIndex = 0;
    if (searchInput) searchInput.value = q;
    renderTools(lastTools);
  },
  renderTools,
};
