<script lang="ts">
  import Icon from "../../shared/icons/Icon.svelte";
  import { panel } from "../store.svelte";

  let {
    oninput,
    onacceptghost,
  }: {
    oninput?: (value: string) => void;
    onacceptghost?: () => void;
  } = $props();

  let inputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    panel.bindElements(document.getElementById("tool-list"), inputEl);
  });

  const ghostVisible = $derived(
    !!panel.ghostSuffix &&
      panel.searchQuery.length > 0 &&
      !/\s$/.test(panel.searchQuery)
  );
</script>

<div class="search-hero" data-testid="search-row">
  <div class="search-capsule" class:has-ghost={ghostVisible}>
    <span class="search-icon" aria-hidden="true">
      <Icon name="search" size={16} />
    </span>
    {#if ghostVisible}
      <div class="ghost-layer" aria-hidden="true" data-testid="search-ghost">
        <span class="ghost-prefix">{panel.searchQuery}</span><span
          class="ghost-suffix"
          data-testid="search-ghost-suffix">{panel.ghostSuffix}</span
        >
      </div>
    {/if}
    <input
      bind:this={inputEl}
      id="search-input"
      class="search-input"
      class:ghost-active={ghostVisible}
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
        panel.searchFrozen = false;
        panel.aiSuggestions = [];
        panel.historySuggestions = [];
        panel.syncSearchMode({ resetAction: true });
        panel.bump();
        panel.schedulePanelResize();
        oninput?.(v);
      }}
      onkeydown={(e) => {
        if (e.key === "Tab" && panel.ghostSuffix && !e.shiftKey) {
          e.preventDefault();
          e.stopPropagation();
          const kind = panel.ghostKind;
          const ok = panel.acceptGhost();
          if (!ok) return;
          if (kind === "ai_create") onacceptghost?.();
          else oninput?.(panel.searchQuery);
        }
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
          panel.searchFrozen = false;
          panel.aiSuggestions = [];
          panel.historySuggestions = [];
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
    /* Symmetric inset around the capsule (no outer drop-shadow — avoids window-edge crop). */
    padding: 8px 12px;
    flex-shrink: 0;
  }
  .search-capsule {
    position: relative;
    display: flex;
    align-items: center;
    height: 44px;
    border-radius: 14px;
    /* Driven by --spotlight-opacity (settings); slight translucency only. */
    background: color-mix(
      in srgb,
      var(--surface) calc(var(--spotlight-opacity, 0.93) * 100%),
      transparent
    );
    border: 1px solid color-mix(in srgb, var(--line) 65%, transparent);
    /* No outer drop-shadow: clips to a dark rectangular window frame. */
    box-shadow: none;
    transition:
      background var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      box-shadow var(--dur-fast) var(--ease-out);
  }
  .search-capsule:focus-within {
    background: color-mix(
      in srgb,
      var(--surface-2) calc(min(1, var(--spotlight-opacity, 0.93) + 0.02) * 100%),
      transparent
    );
    /* Inset-only focus — never an outer shadow that fills the window margin. */
    box-shadow:
      inset 0 0 0 1px var(--accent-border),
      var(--focus-ring);
  }
  .search-icon {
    position: absolute;
    left: 14px;
    color: var(--muted);
    pointer-events: none;
    display: flex;
    opacity: 0.75;
    z-index: 4;
  }
  /* Above transparent input; pointer-events none so caret/selection stay on input. */
  .ghost-layer {
    position: absolute;
    left: 42px;
    right: 40px;
    top: 0;
    bottom: 0;
    display: flex;
    align-items: center;
    font-size: 16px;
    letter-spacing: 0.01em;
    line-height: 44px;
    pointer-events: none;
    white-space: pre;
    overflow: hidden;
    z-index: 3;
  }
  .ghost-prefix {
    color: transparent;
  }
  .ghost-suffix {
    color: color-mix(in srgb, var(--muted) 78%, transparent);
  }
  .search-input {
    position: relative;
    z-index: 2;
    width: 100%;
    height: 44px;
    border: 0;
    border-radius: 14px;
    /* Must stay transparent so ghost suffix (higher z-index) is not painted over. */
    background: transparent;
    color: var(--text);
    padding: 0 40px 0 42px;
    font-size: 16px;
    letter-spacing: 0.01em;
    outline: none;
    box-shadow: none;
    -webkit-appearance: none;
    appearance: none;
  }
  .search-input::-webkit-search-decoration,
  .search-input::-webkit-search-cancel-button,
  .search-input::-webkit-search-results-button,
  .search-input::-webkit-search-results-decoration {
    display: none;
  }
  .search-input::placeholder {
    color: var(--placeholder, color-mix(in srgb, var(--muted) 55%, transparent));
    opacity: 1;
  }
  .search-input.ghost-active::placeholder {
    color: transparent;
  }
  .search-input:focus {
    background: transparent;
    box-shadow: none;
  }
  .clear-btn {
    position: absolute;
    right: 10px;
    z-index: 5;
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
