<script lang="ts">
  import { panel } from "../store.svelte";

  let inputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    panel.bindElements(
      document.getElementById("tool-list"),
      inputEl
    );
  });
</script>

<div class="search-row" data-testid="search-row">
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
</div>

<style>
  .search-row {
    padding: 6px 8px 0;
    flex-shrink: 0;
  }
  .search-input {
    width: 100%;
    height: 26px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg-elev);
    color: var(--text);
    padding: 0 8px;
    font-size: var(--fs-md);
    outline: none;
  }
  .search-input::placeholder {
    color: var(--muted);
  }
  .search-input:focus {
    border-color: var(--accent-dim);
  }
</style>
