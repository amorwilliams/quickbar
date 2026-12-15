<script lang="ts">
  import { panel } from "../store.svelte";

  let {
    onreload,
  }: {
    onreload: () => void;
  } = $props();
</script>

<header class="titlebar" data-tauri-drag-region data-testid="titlebar">
  <div class="brand">
    <span class="logo" aria-hidden="true"></span>
    <span class="title">Quickbar</span>
  </div>
  <div class="title-actions">
    <button
      class="icon-btn"
      type="button"
      title={panel.anyToolCollapsed() ? "全部展开" : "全部收起"}
      aria-label="全部展开或收起"
      data-testid="btn-expand-toggle"
      onclick={() => panel.setAllToolsExpanded(panel.anyToolCollapsed())}
    >
      ⇅
    </button>
    <button
      class="icon-btn"
      type="button"
      title="设置"
      data-testid="btn-settings"
      onclick={() => panel.openSettings()}
    >
      ⚙
    </button>
    <button
      class="icon-btn"
      type="button"
      title="重新加载工具"
      data-testid="btn-reload"
      onclick={onreload}
    >
      ↻
    </button>
  </div>
</header>

<style>
  .titlebar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 10px;
    min-height: 32px;
    border-bottom: 1px solid var(--line);
    background: linear-gradient(180deg, #161922, var(--bg));
    flex-shrink: 0;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .logo {
    width: 12px;
    height: 12px;
    border-radius: 3px;
    flex-shrink: 0;
    background: linear-gradient(135deg, #5b8cff, #8b5cf6) padding-box;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.15);
  }
  .title {
    font-size: var(--fs-base);
    font-weight: 600;
    letter-spacing: 0.02em;
  }
  .title-actions {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }
  .icon-btn {
    border: 0;
    background: transparent;
    color: var(--muted);
    width: 24px;
    height: 24px;
    border-radius: 6px;
    cursor: pointer;
    font-size: 14px;
    flex-shrink: 0;
  }
  .icon-btn:hover {
    background: var(--btn);
    color: var(--text);
  }
</style>
