<script lang="ts">
  import Icon from "../../shared/icons/Icon.svelte";
  import { panel } from "../store.svelte";

  let {
    oninput,
  }: {
    oninput?: (value: string) => void;
  } = $props();

  let inputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    panel.bindElements(document.getElementById("tool-list"), inputEl);
  });
</script>

<div class="search-hero" data-testid="search-row">
  <div class="search-capsule">
    <span class="search-icon" aria-hidden="true">
      <Icon name="search" size={16} />
    </span>
    <input
      bind:this={inputEl}
      id="search-input"
      class="search-input"
      type="search"
      placeholder="搜索工具 / 动作… 输入需求可创建工具"
      autocomplete="off"
      spellcheck="false"
      data-testid="search-input"
      value={panel.searchQuery}
      oninput={(e) => {
        const v = (e.currentTarget as HTMLInputElement).value;
        panel.searchQuery = v;
        panel.selectedIndex = 0;
        panel.actionMatchIndex = 0;
        panel.syncSearchMode({ resetAction: true });
        panel.bump();
        panel.schedulePanelResize();
        oninput?.(v);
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
          oninput?.("");
        }}
      >
        <Icon name="x" size={14} />
      </button>
    {/if}
  </div>
</div>

<style>
  .search-hero {
    padding: 12px 14px 0;
    flex-shrink: 0;
  }
  .search-capsule {
    position: relative;
    display: flex;
    align-items: center;
  }
  .search-icon {
    position: absolute;
    left: 14px;
    color: var(--muted);
    pointer-events: none;
    display: flex;
    opacity: 0.75;
  }
  .search-input {
    width: 100%;
    height: 44px;
    border: 0;
    border-radius: 14px;
    background: var(--surface);
    color: var(--text);
    padding: 0 40px 0 42px;
    font-size: 16px;
    letter-spacing: 0.01em;
    outline: none;
    transition:
      background var(--dur-fast) var(--ease-out),
      box-shadow var(--dur-fast) var(--ease-out);
  }
  .search-input::placeholder {
    color: var(--muted);
  }
  .search-input:focus {
    background: var(--surface-2);
    box-shadow: inset 0 0 0 1px var(--accent-border), var(--focus-ring);
  }
  .clear-btn {
    position: absolute;
    right: 10px;
    border: 0;
    background: transparent;
    color: var(--muted);
    width: 26px;
    height: 26px;
    border-radius: 8px;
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
    background: color-mix(in srgb, var(--fg, var(--text)) 8%, transparent);
  }
</style>
