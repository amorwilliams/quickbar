<script lang="ts">
  import BrandMark from "../../shared/icons/BrandMark.svelte";
  import Icon from "../../shared/icons/Icon.svelte";
  import { panel } from "../store.svelte";

  let {
    onreload,
  }: {
    onreload: () => void;
  } = $props();

  const anyCollapsed = $derived.by(() => {
    void panel.tick;
    return panel.anyCollapsed();
  });
</script>

<header class="titlebar" data-tauri-drag-region data-testid="titlebar">
  <div class="brand">
    <BrandMark size={13} />
    <span class="title">Quickbar</span>
  </div>
  <div class="title-actions">
    <button
      class="icon-btn"
      type="button"
      title={anyCollapsed ? "全部展开" : "全部收起"}
      aria-label="全部展开或收起"
      data-testid="btn-expand-toggle"
      onclick={() => panel.setAllExpanded(panel.anyCollapsed())}
    >
      <Icon name="chevrons-up-down" size={15} />
    </button>
    <button
      class="icon-btn"
      type="button"
      title="创建工具"
      aria-label="创建工具"
      data-testid="btn-creator"
      onclick={() => panel.openCreator()}
    >
      <Icon name="plus-circle" size={15} />
    </button>
    <button
      class="icon-btn"
      type="button"
      title="安装向导"
      aria-label="安装向导"
      data-testid="btn-wizard"
      onclick={() => panel.openWizard()}
    >
      <Icon name="sparkles" size={15} />
    </button>
    <button
      class="icon-btn"
      type="button"
      title="设置"
      aria-label="设置"
      data-testid="btn-settings"
      onclick={() => panel.openSettings()}
    >
      <Icon name="settings" size={15} />
    </button>
    <button
      class="icon-btn"
      type="button"
      title="重新加载工具"
      aria-label="重新加载工具"
      data-testid="btn-reload"
      onclick={onreload}
    >
      <Icon name="refresh-cw" size={15} />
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
    background: var(--bg);
    flex-shrink: 0;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }
  .title {
    font-size: var(--fs-base);
    font-weight: 650;
    letter-spacing: 0.01em;
  }
  .title-actions {
    display: inline-flex;
    align-items: center;
    gap: 1px;
    flex-shrink: 0;
  }
  .icon-btn {
    border: 0;
    background: transparent;
    color: var(--muted);
    width: 26px;
    height: 26px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition:
      background var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .icon-btn:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .icon-btn:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }
</style>
