<script lang="ts">
  import { onMount } from "svelte";
  import { panel } from "./store.svelte";
  import Titlebar from "./components/Titlebar.svelte";
  import SearchBar from "./components/SearchBar.svelte";
  import GroupSection from "./components/GroupSection.svelte";
  import Footer from "./components/Footer.svelte";
  import Toast from "./components/Toast.svelte";
  import { invoke } from "../shared/tauri";

  let listEl = $state<HTMLElement | null>(null);

  const groups = $derived.by(() => {
    void panel.tick;
    return panel.displayGroups();
  });
  const emptyMatched = $derived.by(() => {
    void panel.tick;
    const q = panel.searchQuery.trim();
    return q && panel.displayGroups().length === 0 && panel.tools.length > 0;
  });
  const emptyTools = $derived.by(() => {
    void panel.tick;
    return panel.tools.length === 0;
  });

  $effect(() => {
    panel.bindElements(listEl, document.getElementById("search-input") as HTMLInputElement | null);
  });

  onMount(() => {
    const onKey = (ev: KeyboardEvent) => panel.onPanelKeydown(ev);
    document.addEventListener("keydown", onKey);
    void panel.boot();
    return () => document.removeEventListener("keydown", onKey);
  });
</script>

<div class="panel-shell" data-testid="panel-shell">
  <Titlebar
    onreload={async () => {
      try {
        await invoke("reload_tools");
      } catch {
        /* ignore */
      }
      await panel.refresh();
    }}
  />
  <SearchBar />
  <main
    bind:this={listEl}
    id="tool-list"
    class="tool-list"
    aria-live="polite"
    data-testid="tool-list"
  >
    {#if emptyTools}
      <p class="empty">tools/ 里还没有工具清单</p>
    {:else if emptyMatched}
      <p class="empty">无匹配「{panel.searchQuery.trim()}」</p>
    {:else}
      {#each groups as group (group.name)}
        <GroupSection {group} />
      {/each}
    {/if}
  </main>
  <Footer />
  <Toast />
</div>

<style>
  .panel-shell {
    display: flex;
    flex-direction: column;
    flex: 1 1 auto;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    background: var(--bg);
    box-shadow: var(--shadow);
    animation: panel-in var(--dur) var(--ease-out);
  }
  .tool-list {
    flex: 1 1 0;
    overflow: auto;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
  }
  .empty {
    color: var(--muted);
    font-size: var(--fs-base);
    text-align: center;
    margin: 16px 8px;
  }
  @keyframes panel-in {
    from {
      opacity: 0.72;
      transform: translateY(-4px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
</style>
