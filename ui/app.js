const listEl = document.getElementById("tool-list");
const reloadBtn = document.getElementById("btn-reload");
const footerNote = document.getElementById("footer-note");

/** @type {Map<string, string>} toolId -> loading key */
const loading = new Map();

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
  return "unknown";
}

function renderTools(tools) {
  if (!tools || tools.length === 0) {
    listEl.innerHTML = `<p class="empty">tools/ 里还没有工具清单</p>`;
    return;
  }

  listEl.innerHTML = tools
    .map((tool) => {
      const busy = tool.busy || loading.has(tool.id);
      const activeKey = loading.get(tool.id);
      const statusLabel = tool.status?.label || "未知";
      const detail = tool.status?.detail ? ` · ${tool.status.detail}` : "";

      const modelBtns = (tool.models || [])
        .map((m) => {
          const key = `start:${m.id}`;
          const isLoading = busy && activeKey === key;
          const active = m.active ? " active" : "";
          const disabled = busy ? "disabled" : "";
          const cls = `action-btn model-btn${active}${isLoading ? " loading" : ""}`;
          const label = isLoading
            ? `启动 ${m.label}…`
            : m.active
              ? `● ${m.label}`
              : m.label;
          return `<button class="${cls}" data-tool="${escapeAttr(
            tool.id
          )}" data-action="start" data-model="${escapeAttr(
            m.id
          )}" ${disabled} type="button" title="${escapeAttr(m.model)}">${escapeHtml(
            label
          )}</button>`;
        })
        .join("");

      const otherActions = (tool.actions || [])
        .filter((a) => a.id !== "start")
        .map((action) => {
          const key = action.id;
          const isLoading = busy && activeKey === key;
          const disabled = busy ? "disabled" : "";
          const cls = isLoading ? "action-btn loading" : "action-btn";
          const label = isLoading ? `${action.label}…` : action.label;
          return `<button class="${cls}" data-tool="${escapeAttr(
            tool.id
          )}" data-action="${escapeAttr(action.id)}" ${disabled} type="button">${escapeHtml(
            label
          )}</button>`;
        })
        .join("");

      const modelsBlock = modelBtns
        ? `<div class="models-label">模型</div><div class="actions models">${modelBtns}</div>`
        : "";

      return `
        <section class="tool" data-tool-id="${escapeAttr(tool.id)}">
          <div class="tool-head">
            <div class="tool-name">${escapeHtml(tool.name)}</div>
            <div class="status">
              <span class="dot ${statusClass(tool.status?.kind)}"></span>
              <span>${escapeHtml(statusLabel)}${escapeHtml(detail)}</span>
            </div>
          </div>
          ${modelsBlock}
          <div class="actions">${otherActions}</div>
          <div class="error" hidden></div>
        </section>`;
    })
    .join("");

  listEl.querySelectorAll(".action-btn").forEach((btn) => {
    btn.addEventListener("click", () =>
      onAction(btn.dataset.tool, btn.dataset.action, btn.dataset.model, btn)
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
  try {
    const tools = await invoke("list_tools");
    for (const tool of tools) {
      if (loading.has(tool.id)) tool.busy = true;
    }
    renderTools(tools);
    const modelCount = tools.reduce((n, t) => n + (t.models?.length || 0), 0);
    footerNote.textContent = `已加载 ${tools.length} 个工具 · ${modelCount} 个模型 · 清单改动自动重载`;
  } catch (err) {
    listEl.innerHTML = `<p class="empty">加载失败：${escapeHtml(err)}</p>`;
  }
}

async function onAction(toolId, actionId, model, btn) {
  if (loading.has(toolId)) return;
  const key = model ? `start:${model}` : actionId;
  loading.set(toolId, key);
  const section = btn.closest(".tool");
  const errEl = section?.querySelector(".error");
  if (errEl) {
    errEl.hidden = true;
    errEl.textContent = "";
  }
  await refresh();

  try {
    const args = { toolId, actionId };
    if (model) args.model = model;
    await invoke("run_tool_action", args);
  } catch (err) {
    if (errEl) {
      errEl.hidden = false;
      errEl.textContent = String(err);
    }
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
  await refresh();
  await listen("tools-changed", () => {
    refresh();
  });
  setInterval(() => {
    if (loading.size === 0) refresh();
  }, 4000);
}

boot();
