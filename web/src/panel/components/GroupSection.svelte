<script lang="ts">
  import type { ToolGroup } from "../../shared/types";
  import { panel } from "../store.svelte";
  import ToolCard from "./ToolCard.svelte";

  let { group }: { group: ToolGroup } = $props();
  const collapsed = $derived.by(() => {
    void panel.tick;
    return panel.isGroupCollapsed(group.name);
  });
</script>

<div
  class="tool-group"
  class:collapsed
  data-group={group.name}
  data-testid={`group-${group.name}`}
>
  <button
    type="button"
    class="group-header"
    tabindex="-1"
    aria-expanded={!collapsed}
    data-testid={`group-toggle-${group.name}`}
    onclick={() => panel.setGroupCollapsed(group.name, !collapsed)}
  >
    <span class="group-chevron">{collapsed ? "▸" : "▾"}</span>
    <span class="group-name">{group.name}</span>
    <span class="group-count">{group.tools.length}</span>
  </button>
  <div class="group-body">
    {#each group.tools as tool (tool.id)}
      <ToolCard {tool} />
    {/each}
  </div>
</div>

<style>
  .tool-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .group-header {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 100%;
    border: 0;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: var(--fs-sm);
    letter-spacing: 0.04em;
    padding: 2px 4px;
    border-radius: 4px;
    cursor: pointer;
    text-align: left;
  }
  .group-header:hover {
    color: var(--text);
    background: rgba(255, 255, 255, 0.04);
  }
  .group-chevron {
    width: 12px;
    flex-shrink: 0;
    font-size: 9px;
    opacity: 0.8;
  }
  .group-name {
    flex: 1;
    min-width: 0;
    font-weight: 500;
  }
  .group-count {
    flex-shrink: 0;
    opacity: 0.7;
    font-variant-numeric: tabular-nums;
  }
  .tool-group.collapsed .group-body {
    display: none;
  }
  .group-body {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
</style>
