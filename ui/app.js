const listEl = document.getElementById("tool-list");
const reloadBtn = document.getElementById("btn-reload");
const footerNote = document.getElementById("footer-note");

/** @type {Map<string, string>} toolId -> loading key */
const loading = new Map();
/** @type {Map<string, string>} toolId -> last error */
const errors = new Map();

let refreshInFlight = null;
let lastTools = [];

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

function statusClass(kind) {
  if (kind === "running") return "running";
  if (kind === "stopped") return "stopped";
  if (kind === "pending") return "pending";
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

/** Shorten long model directory names for compact buttons. */
function shortModelLabel(label) {
  const s = String(label || "");
  const m = s.match(/^([A-Za-z]+\d*(?:\.\d+)?)/);
  if (m) return m[1];
  return s.length > 12 ? `${s.slice(0, 11)}…` : s;
}

function renderTools(tools) {
  lastTools = tools;
  if (!tools || tools.length === 0) {
    listEl.innerHTML = `<p class="empty">tools/ 里还没有工具清单</p>`;
    return;
  }

  listEl.innerHTML = tools
    .map((tool) => {
      const busy = tool.busy || loading.has(tool.id);
      const activeKey = loading.get(tool.id);
      const progress = progressStatus(tool, activeKey);
      const statusText = progress ? progress.text : shortStatus(tool);
      const statusTitle = progress
        ? progress.title
        : tool.status?.detail
          ? `${tool.status.label || ""} · ${tool.status.detail}`
          : tool.status?.label || statusText;
      const dotKind = progress ? progress.kind : tool.status?.kind;
      const errText = errors.get(tool.id) || "";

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
        <section class="tool" data-tool-id="${escapeAttr(tool.id)}">
          <div class="tool-row">
            <div class="tool-name" title="${escapeAttr(tool.name)}">${escapeHtml(
              tool.name
            )}</div>
            <div class="status${progress ? " pending" : ""}" title="${escapeAttr(
              statusTitle
            )}">
              <span class="dot ${statusClass(dotKind)}"></span>
              <span class="status-text">${escapeHtml(statusText)}</span>
            </div>
          </div>
          <div class="actions">${modelBtns}${otherActions}</div>
          <div class="error" ${errText ? "" : "hidden"}>${escapeHtml(errText)}</div>
        </section>`;
    })
    .join("");

  listEl.querySelectorAll(".action-btn").forEach((btn) => {
    btn.addEventListener("click", () =>
      onAction(btn.dataset.tool, btn.dataset.action, btn.dataset.model)
    );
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
      const busyN = loading.size;
      footerNote.textContent =
        busyN > 0
          ? `${tools.length} 工具 · ${modelCount} 模型 · 执行中…`
          : `${tools.length} 工具 · ${modelCount} 模型`;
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

reloadBtn.addEventListener("click", async () => {
  try {
    await invoke("reload_tools");
  } catch (_) {
    /* ignore */
  }
  await refresh();
});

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
  await listen("tools-changed", () => {
    refresh();
  });
  // Poll keeps running during actions; renderTools prefers loading-map
  // progress copy so stale "运行中" probe results cannot overwrite it.
  setInterval(() => {
    refresh();
  }, 4000);
}

boot();
