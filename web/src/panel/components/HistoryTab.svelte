<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "../../shared/tauri";

  type AuditRow = {
    tool_id?: string;
    toolId?: string;
    action_id?: string;
    actionId?: string;
    ok?: boolean;
    duration_ms?: number;
    durationMs?: number;
    source?: string;
    ts_end?: number;
    tsEnd?: number;
    ts_start?: number;
    tsStart?: number;
    error?: string;
  };

  let rows = $state<AuditRow[]>([]);
  let query = $state("");
  let loading = $state(false);
  let error = $state<string | null>(null);
  let selected = $state(0);
  let confirmRow = $state<AuditRow | null>(null);

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return rows;
    return rows.filter((r) => {
      const tool = (r.toolId || r.tool_id || "").toLowerCase();
      const action = (r.actionId || r.action_id || "").toLowerCase();
      const source = (r.source || "").toLowerCase();
      return tool.includes(q) || action.includes(q) || source.includes(q);
    });
  });

  async function refresh() {
    loading = true;
    error = null;
    try {
      const v = (await invoke("get_audit_tail", { limit: 80 })) as AuditRow[];
      rows = Array.isArray(v) ? v : [];
      selected = 0;
    } catch (e) {
      error = String(e);
      rows = [];
    }
    loading = false;
  }

  function fmtTime(r: AuditRow): string {
    const ts = r.tsEnd || r.ts_end || r.tsStart || r.ts_start;
    if (!ts) return "—";
    const d = new Date(ts * 1000);
    return d.toLocaleString();
  }

  function toolOf(r: AuditRow) {
    return r.toolId || r.tool_id || "?";
  }
  function actionOf(r: AuditRow) {
    return r.actionId || r.action_id || "?";
  }
  function durOf(r: AuditRow) {
    return r.durationMs ?? r.duration_ms ?? 0;
  }

  async function rerun(r: AuditRow, confirmed = false) {
    try {
      await invoke("run_tool_action", {
        toolId: toolOf(r),
        actionId: actionOf(r),
        model: null,
        confirmed,
      });
      confirmRow = null;
      await refresh();
    } catch (e) {
      const msg = String(e);
      if (msg.toLowerCase().includes("confirm") && !confirmed) {
        confirmRow = r;
      } else {
        error = msg;
      }
    }
  }

  onMount(() => {
    void refresh();
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key === "ArrowDown") {
        ev.preventDefault();
        selected = Math.min(filtered.length - 1, selected + 1);
      } else if (ev.key === "ArrowUp") {
        ev.preventDefault();
        selected = Math.max(0, selected - 1);
      } else if (ev.key === "Enter" && filtered[selected]) {
        ev.preventDefault();
        void rerun(filtered[selected]);
      } else if (ev.key === "r" && (ev.metaKey || ev.ctrlKey)) {
        ev.preventDefault();
        void refresh();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
</script>

<div class="history-tab" data-testid="history-tab">
  <div class="history-toolbar">
    <input
      class="history-search"
      data-testid="history-search"
      placeholder="过滤工具 / 动作 / 来源"
      bind:value={query}
    />
    <button class="btn" type="button" data-testid="history-refresh" onclick={() => refresh()}>
      {loading ? "刷新中…" : "刷新"}
    </button>
  </div>

  {#if error}
    <p class="empty bad">{error}</p>
  {:else if filtered.length === 0}
    <p class="empty" data-testid="history-empty">暂无执行记录 · 在「工具」里跑一次动作后再来</p>
  {:else}
    <ul class="history-list" data-testid="history-list">
      {#each filtered as row, i}
        <li
          class="history-row"
          class:selected={i === selected}
          class:ok={row.ok !== false}
          class:fail={row.ok === false}
          data-testid="history-row"
        >
          <button type="button" class="history-main" onclick={() => { selected = i; }}>
            <span class="dot" aria-hidden="true"></span>
            <span class="meta">
              <span class="line1">{toolOf(row)} / {actionOf(row)}</span>
              <span class="line2">{fmtTime(row)} · {durOf(row)}ms · {row.source || "—"}</span>
            </span>
          </button>
          <button
            class="btn small"
            type="button"
            data-testid="history-rerun"
            onclick={() => rerun(row)}
          >重跑</button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if confirmRow}
    <div class="confirm" data-testid="history-confirm">
      <p>动作可能需要确认。重新执行 {toolOf(confirmRow)}/{actionOf(confirmRow)}？</p>
      <div class="actions">
        <button class="btn primary" type="button" onclick={() => rerun(confirmRow!, true)}>确认执行</button>
        <button class="btn" type="button" onclick={() => (confirmRow = null)}>取消</button>
      </div>
    </div>
  {/if}
</div>

<style>
  .history-tab {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    flex: 1;
    padding: 0 4px 8px;
  }
  .history-toolbar {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .history-search {
    flex: 1;
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--fg);
    border-radius: 10px;
    padding: 8px 12px;
    font-size: 13px;
  }
  .history-list {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow: auto;
    min-height: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .history-row {
    display: flex;
    align-items: center;
    gap: 8px;
    border-radius: 10px;
    border: 1px solid transparent;
    background: var(--surface);
  }
  .history-row.selected {
    border-color: var(--accent);
  }
  .history-main {
    flex: 1;
    display: flex;
    gap: 10px;
    align-items: center;
    text-align: left;
    background: transparent;
    border: 0;
    color: inherit;
    padding: 10px 12px;
    cursor: pointer;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--ok, #3ecf8e);
    flex: 0 0 auto;
  }
  .history-row.fail .dot {
    background: var(--danger, #f07178);
  }
  .meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .line1 {
    font-size: 13px;
    font-weight: 600;
  }
  .line2 {
    font-size: 11px;
    opacity: 0.65;
  }
  .btn {
    border: 1px solid var(--border);
    background: var(--surface-2, var(--surface));
    color: var(--fg);
    border-radius: 8px;
    padding: 6px 10px;
    font-size: 12px;
    cursor: pointer;
  }
  .btn.small {
    margin-right: 8px;
  }
  .btn.primary {
    background: var(--accent);
    border-color: transparent;
    color: #fff;
  }
  .empty {
    text-align: center;
    color: var(--muted);
    padding: 24px 12px;
    font-size: 13px;
  }
  .empty.bad {
    color: var(--danger, #f07178);
  }
  .confirm {
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 12px;
    background: var(--surface);
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }
</style>
