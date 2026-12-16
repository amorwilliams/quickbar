<script lang="ts">
  import Icon from "../../shared/icons/Icon.svelte";
  import { panel } from "../store.svelte";

  let inputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    panel.bindElements(document.getElementById("tool-list"), inputEl);
  });
</script>

<div class="search-row" data-testid="search-row">
  <span class="search-icon" aria-hidden="true">
    <Icon name="search" size={13} />
  </span>
  <input
    bind:this={inputEl}
    id="search-input"
    class="search-input"
    type="search"
    placeholder="搜索工具 / 动作 · 回车执行"
    autocomplete="off"
    spellcheck="false"
    data-testid="search-input"
    value={panel.searchQuery}
    oninput={(e) => {
      panel.searchQuery = (e.currentTarget as HTMLInputElement).value;
      panel.selectedIndex = 0;
      panel.actionMatchIndex = 0;
      panel.syncSearchMode({ resetAction: true });
      panel.bump();
      panel.schedulePanelResize();
    }}
  />
  {#if panel.searchQuery}
    <button
      type="button"
      class="clear-btn"
      title="清空搜索"
      aria-label="清空搜索"
      data-testid="btn-clear-search"
      onclick={() => {
        panel.searchQuery = "";
        panel.selectedIndex = 0;
        panel.actionMatchIndex = 0;
        panel.syncSearchMode({ resetAction: true });
        panel.bump();
        panel.focusSearch();
        panel.schedulePanelResize();
      }}
    >
      <Icon name="x" size={13} />
    </button>
  {/if}
</div>

<style>
  .search-row {
    position: relative;
    padding: 6px 8px 0;
    flex-shrink: 0;
  }
  .search-icon {
    position: absolute;
    left: 16px;
    top: 50%;
    transform: translateY(calc(-50% + 3px));
    color: var(--muted);
    pointer-events: none;
    display: flex;
  }
  .search-input {
    width: 100%;
    height: 28px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text);
    padding: 0 28px;
    font-size: var(--fs-md);
    outline: none;
    transition:
      border-color var(--dur-fast) var(--ease-out),
      background var(--dur-fast) var(--ease-out);
  }
  .search-input::placeholder {
    color: var(--muted);
  }
  .search-input:focus {
    border-color: var(--accent-border);
    background: var(--surface-2);
    box-shadow: var(--focus-ring);
  }
  .clear-btn {
    position: absolute;
    right: 12px;
    top: 50%;
    transform: translateY(calc(-50% + 3px));
    border: 0;
    background: transparent;
    color: var(--muted);
    width: 20px;
    height: 20px;
    border-radius: var(--radius-xs);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    transition:
      background var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .clear-btn:hover {
    color: var(--text);
    background: var(--surface-2);
  }
</style>
