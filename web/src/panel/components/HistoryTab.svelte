<script lang="ts">
  import { onMount, tick } from "svelte";
  import Icon from "../../shared/icons/Icon.svelte";
  import { invoke } from "../../shared/tauri";
  import { scrollRowIntoView } from "../lib/scrollIntoView";
  import { panel } from "../store.svelte";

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
  let listEl = $state<HTMLElement | null>(null);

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
    // Keep prior window height while loading — do not shrink to empty/loading chrome.
    try {
      const v = (await invoke("get_audit_tail", { limit: 80 })) as AuditRow[];
      rows = Array.isArray(v) ? v : [];
      selected = 0;
    } catch (e) {
      error = String(e);
      rows = [];
    }
    loading = false;
    await tick();
    panel.schedulePanelResize({ releaseHold: true });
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

  function selectRow(i: number) {
    if (!filtered.length) {
      selected = 0;
      scrollSelected(0);
      return;
    }
    selected = Math.max(0, Math.min(filtered.length - 1, i));
    scrollSelected(selected);
  }

  /** Sync when the row is already in the DOM; tick only if not yet rendered. */
  function scrollSelected(i: number) {
    if (!filtered.length) return;
    const row = listEl?.querySelector(`[data-history-index="${i}"]`);
    if (row) {
      scrollRowIntoView(row);
      return;
    }
    void tick().then(() => {
      scrollRowIntoView(listEl?.querySelector(`[data-history-index="${i}"]`));
    });
  }

  $effect(() => {
    const i = selected;
    void filtered.length;
    scrollSelected(i);
  });

  onMount(() => {
    void refresh();
    const onKey = (ev: KeyboardEvent) => {
      const t = ev.target as HTMLElement | null;
      const inField =
        !!t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable);
      // Nav keys still move the list while the filter / spotlight search is focused.
      const navKey =
        ev.key === "ArrowDown" || ev.key === "ArrowUp" || ev.key === "Enter";
      if (inField && !navKey && ev.key !== "Escape") return;
      if (ev.key === "ArrowDown") {
        ev.preventDefault();
        selectRow(selected + 1);
      } else if (ev.key === "ArrowUp") {
        ev.preventDefault();
        selectRow(selected - 1);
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
    <button
      class="history-refresh"
      class:spinning={loading}
      type="button"
      data-testid="history-refresh"
      title="刷新 (⌘R)"
      aria-label="刷新"
      disabled={loading}
      onclick={() => refresh()}
    >
      <Icon name="refresh-cw" size={14} />
    </button>
  </div>

  {#if error}
    <p class="empty bad">{error}</p>
  {:else if filtered.length === 0}
    <p class="empty" data-testid="history-empty">暂无执行记录 · 在「工具」里跑一次动作后再来</p>
  {:else}
    <ul class="history-list scroll-stable" data-testid="history-list" bind:this={listEl}>
      {#each filtered as row, i}
        <li
          class="history-row"
          class:selected={i === selected}
          class:ok={row.ok !== false}
          class:fail={row.ok === false}
          data-testid="history-row"
          data-history-index={i}
        >
          <button
            type="button"
            class="history-main"
            onclick={() => selectRow(i)}
            ondblclick={() => rerun(row)}
          >
            <span class="dot" aria-hidden="true"></span>
            <span class="meta">
              <span class="line1">{toolOf(row)} / {actionOf(row)}</span>
              <span class="line2">{fmtTime(row)} · {durOf(row)}ms · {row.source || "—"}</span>
            </span>
          </button>
          {#if i === selected}
            <button
              class="enter-btn"
              type="button"
              data-testid="history-rerun"
              title="重跑 (Enter)"
              aria-label="重跑 (Enter)"
              onclick={() => rerun(row)}
            >
              <span aria-hidden="true">↵</span>
            </button>
          {/if}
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
    gap: 8px;
    min-height: 0;
    flex: 1;
    padding: 0 2px 8px;
  }
  .history-toolbar {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 0 2px;
    min-height: 32px;
  }
  .history-search {
    flex: 1;
    min-width: 0;
    border: 1px solid var(--line, var(--border));
    background: var(--surface);
    color: var(--text, var(--fg));
    border-radius: 10px;
    padding: 6px 10px;
    font-size: 12px;
    height: 32px;
    box-sizing: border-box;
  }
  .history-refresh {
    flex: 0 0 auto;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 1px solid color-mix(in srgb, var(--line) 80%, transparent);
    border-radius: 10px;
    background: color-mix(in srgb, var(--surface) 55%, transparent);
    color: var(--muted);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    opacity: 0.9;
    transition:
      background var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      opacity var(--dur-fast) var(--ease-out);
  }
  .history-refresh:hover:not(:disabled) {
    color: var(--text, var(--fg));
    background: var(--surface-2, var(--surface));
    border-color: var(--line-strong, var(--line));
    opacity: 1;
  }
  .history-refresh:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
    opacity: 1;
  }
  .history-refresh:disabled {
    cursor: default;
    opacity: 0.55;
  }
  .history-refresh.spinning :global(.qb-icon) {
    animation: history-refresh-spin 0.85s linear infinite;
  }
  @keyframes history-refresh-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .history-refresh.spinning :global(.qb-icon) {
      animation: none;
    }
  }
  .history-list {
    list-style: none;
    margin: 0;
    padding: 0 2px 0 0;
    overflow-y: scroll;
    min-height: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .history-row {
    display: flex;
    align-items: center;
    gap: 2px;
    border-radius: 11px;
    border: 1px solid transparent;
    background: color-mix(in srgb, var(--surface) 88%, transparent);
    padding-right: 8px;
    min-height: 56px;
    max-height: 64px;
  }
  .history-row.selected {
    border-color: var(--accent-border, var(--accent));
    background: var(--row-selected, var(--surface));
  }
  .history-main {
    flex: 1;
    display: flex;
    gap: 8px;
    align-items: center;
    text-align: left;
    background: transparent;
    border: 0;
    color: inherit;
    padding: 8px 12px;
    cursor: pointer;
    min-width: 0;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--status-ok, var(--ok, #3ecf8e));
    flex: 0 0 auto;
  }
  .history-row.fail .dot {
    background: var(--danger, #f07178);
  }
  .meta {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .line1 {
    font-size: 13px;
    font-weight: 560;
    color: var(--text, var(--fg));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .line2 {
    font-size: 11.5px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .enter-btn {
    flex-shrink: 0;
    width: 24px;
    height: 24px;
    border: 1px solid color-mix(in srgb, var(--line) 80%, transparent);
    border-radius: 7px;
    background: transparent;
    color: var(--muted);
    font-size: 13px;
    line-height: 1;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    opacity: 0.85;
  }
  .enter-btn:hover {
    color: var(--accent);
    border-color: var(--accent-border, var(--accent));
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    opacity: 1;
  }
  .btn {
    border: 1px solid var(--line, var(--border));
    background: var(--surface-2, var(--surface));
    color: var(--text, var(--fg));
    border-radius: 8px;
    padding: 0 10px;
    height: 32px;
    font-size: 12px;
    cursor: pointer;
    box-sizing: border-box;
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
