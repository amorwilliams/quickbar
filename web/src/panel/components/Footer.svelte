<script lang="ts">
  import Icon from "../../shared/icons/Icon.svelte";
  import { panel } from "../store.svelte";

  async function onUpdateClick() {
    if (panel.pendingUpdate?.available) {
      await panel.runInstallUpdate();
    } else {
      await panel.runUpdateCheck();
    }
  }
</script>

<footer class="footer" data-testid="footer">
  <span id="footer-note" data-testid="footer-note">{panel.footerNote}</span>
  {#if panel.appVersion}
    <span class="app-version" title="当前版本" data-testid="app-version"
      >{panel.appVersion}</span
    >
  {/if}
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
    padding: 6px 10px 7px;
    color: var(--muted);
    font-size: var(--fs-sm);
    flex-shrink: 0;
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    background: var(--bg);
  }
  #footer-note {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .app-version {
    flex-shrink: 0;
    font-variant-numeric: tabular-nums;
    opacity: 0.9;
  }
  .update-btn {
    flex-shrink: 0;
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-sm);
    padding: 3px 8px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    transition:
      background var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .update-btn:hover {
    background: var(--surface-2);
  }
  .update-btn.available {
    border-color: rgba(234, 179, 8, 0.45);
    color: var(--status-warn);
    background: var(--status-warn-soft);
  }
  .update-btn:disabled {
    opacity: 0.55;
    cursor: default;
  }
  .update-btn:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }
</style>
