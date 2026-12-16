<script lang="ts">
  import Icon from "../../shared/icons/Icon.svelte";
  import { panel } from "../store.svelte";
  import { invoke } from "../../shared/tauri";

  let {
    showExpand = false,
  }: {
    showExpand?: boolean;
  } = $props();

  const anyCollapsed = $derived.by(() => {
    void panel.tick;
    return panel.anyCollapsed();
  });

  async function onUpdateClick() {
    if (panel.pendingUpdate?.available) {
      await panel.runInstallUpdate();
    } else {
      await panel.runUpdateCheck();
    }
  }

  async function onReload() {
    try {
      await invoke("reload_tools");
    } catch {
      /* ignore */
    }
    await panel.refresh();
  }
</script>

<footer class="footer" data-testid="footer">
  <span id="footer-note" data-testid="footer-note">{panel.footerNote}</span>
  {#if panel.appVersion}
    <span class="app-version" title="当前版本" data-testid="app-version"
      >{panel.appVersion}</span
    >
  {/if}

  <div class="footer-actions" data-testid="footer-actions">
    {#if showExpand}
      <button
        class="icon-btn"
        type="button"
        title={anyCollapsed ? "全部展开" : "全部收起"}
        aria-label="全部展开或收起"
        data-testid="btn-expand-toggle"
        onclick={() => panel.setAllExpanded(panel.anyCollapsed())}
      >
        <Icon name="chevrons-up-down" size={14} />
      </button>
    {/if}
    <button
      class="icon-btn"
      type="button"
      title="重新加载工具"
      aria-label="重新加载工具"
      data-testid="btn-reload"
      onclick={onReload}
    >
      <Icon name="refresh-cw" size={14} />
    </button>
    <button
      class="icon-btn"
      type="button"
      title="安装向导"
      aria-label="安装向导"
      data-testid="btn-wizard"
      onclick={() => panel.openWizard()}
    >
      <Icon name="sparkles" size={14} />
    </button>
    <button
      class="icon-btn"
      type="button"
      title="设置"
      aria-label="设置"
      data-testid="btn-settings"
      onclick={() => panel.openSettings()}
    >
      <Icon name="settings" size={14} />
    </button>
  </div>

  <button
    id="btn-update"
    class="update-btn"
    class:available={!!panel.pendingUpdate?.available}
    type="button"
    title={panel.pendingUpdate?.notes || "检查更新"}
    disabled={panel.updateBusy}
    data-testid="btn-update"
    onclick={onUpdateClick}
  >
    <Icon
      name={panel.pendingUpdate?.available ? "download" : "refresh-cw"}
      size={12}
    />
    {#if panel.updateBusy}
      检查中…
    {:else if panel.pendingUpdate?.available}
      更新到 {panel.pendingUpdate.version}
    {:else}
      检查更新
    {/if}
  </button>
</footer>

<style>
  .footer {
    border-top: 1px solid var(--line);
    padding: 5px 12px 6px;
    color: var(--muted);
    font-size: var(--fs-sm);
    flex-shrink: 0;
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    background: transparent;
  }
  #footer-note {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    opacity: 0.85;
  }
  .app-version {
    flex-shrink: 0;
    font-variant-numeric: tabular-nums;
    opacity: 0.55;
  }
  .footer-actions {
    display: inline-flex;
    align-items: center;
    gap: 0;
    flex-shrink: 0;
  }
  .icon-btn {
    border: 0;
    background: transparent;
    color: var(--muted);
    width: 24px;
    height: 24px;
    border-radius: 7px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    opacity: 0.55;
    transition:
      background var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out),
      opacity var(--dur-fast) var(--ease-out);
  }
  .icon-btn:hover {
    background: var(--surface-2);
    color: var(--text);
    opacity: 1;
  }
  .icon-btn:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
    opacity: 1;
  }
  .update-btn {
    flex-shrink: 0;
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: var(--fs-sm);
    padding: 3px 7px;
    border-radius: 7px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    opacity: 0.75;
    transition:
      background var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out),
      opacity var(--dur-fast) var(--ease-out);
  }
  .update-btn:hover {
    background: var(--surface-2);
    opacity: 1;
  }
  .update-btn.available {
    border-color: rgba(234, 179, 8, 0.45);
    color: var(--status-warn);
    background: var(--status-warn-soft);
    opacity: 1;
  }
  .update-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .update-btn:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }
</style>
