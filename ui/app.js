const listEl = document.getElementById("tool-list");
const reloadBtn = document.getElementById("btn-reload");
const footerNote = document.getElementById("footer-note");

/** @type {Map<string, string>} toolId -> actionId currently loading */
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
      const activeAction = loading.get(tool.id);
      const statusLabel = tool.status?.label || "未知";
      const detail = tool.status?.detail ? ` · ${tool.status.detail}` : "";
      const actions = (tool.actions || [])
        .map((action) => {
          const isLoading = busy && activeAction === action.id;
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

      return `
        <section class="tool" data-tool-id="${escapeAttr(tool.id)}">
          <div class="tool-head">
            <div class="tool-name">${escapeHtml(tool.name)}</div>
            <div class="status">
              <span class="dot ${statusClass(tool.status?.kind)}"></span>
              <span>${escapeHtml(statusLabel)}${escapeHtml(detail)}</span>
            </div>
          </div>
          <div class="actions">${actions}</div>
          <div class="error" hidden></div>
        </section>`;
    })
    .join("");

  listEl.querySelectorAll(".action-btn").forEach((btn) => {
    btn.addEventListener("click", () =>
      onAction(btn.dataset.tool, btn.dataset.action, btn)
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
    // Preserve local loading flags over server busy.
    for (const tool of tools) {
      if (loading.has(tool.id)) tool.busy = true;
    }
    renderTools(tools);
    footerNote.textContent = `已加载 ${tools.length} 个工具 · 清单改动自动重载`;
  } catch (err) {
    listEl.innerHTML = `<p class="empty">加载失败：${escapeHtml(err)}</p>`;
  }
}

async function onAction(toolId, actionId, btn) {
  if (loading.has(toolId)) return;
  loading.set(toolId, actionId);
  const section = btn.closest(".tool");
  const errEl = section?.querySelector(".error");
  if (errEl) {
    errEl.hidden = true;
    errEl.textContent = "";
  }
  await refresh();

  try {
    await invoke("run_tool_action", { toolId, actionId });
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
  // Poll status so Splash start (~slow) eventually flips the green dot.
  setInterval(() => {
    if (loading.size === 0) refresh();
  }, 4000);
}

boot();
