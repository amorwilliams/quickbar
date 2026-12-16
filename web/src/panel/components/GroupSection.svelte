<script lang="ts">
  import { onMount } from "svelte";
  import type { ToolGroup } from "../../shared/types";
  import Icon from "../../shared/icons/Icon.svelte";
  import { panel } from "../store.svelte";
  import { snapCollapsed } from "../lib/heightAnim";
  import ToolCard from "./ToolCard.svelte";

  let { group }: { group: ToolGroup } = $props();

  let bodyEl: HTMLElement | undefined = $state();

  const collapsed = $derived.by(() => {
    void panel.tick;
    return panel.isGroupCollapsed(group.name);
  });

  onMount(() => {
    if (panel.isGroupCollapsed(group.name)) snapCollapsed(bodyEl);
  });
</script>

<section
  class="tool-group"
  class:collapsed
  data-group={group.name}
  data-testid={`group-${group.name}`}
>
  <button
    type="button"
    class="group-header"
    aria-expanded={!collapsed}
    data-testid={`group-toggle-${group.name}`}
    onclick={() => panel.setGroupCollapsed(group.name, !collapsed)}
  >
    <span class="group-chevron" aria-hidden="true">
      <Icon name={collapsed ? "chevron-right" : "chevron-down"} size={13} />
    </span>
    <span class="group-name">{group.name}</span>
    <span class="group-count">{group.tools.length}</span>
  </button>
  <div class="group-body" bind:this={bodyEl}>
    <div class="group-body-inner">
      {#each group.tools as tool (tool.id)}
        <ToolCard {tool} />
      {/each}
    </div>
  </div>
</section>

<style>
  .tool-group {
    margin: 0;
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
    font-size: var(--fs-xs);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    padding: 6px 8px 3px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    text-align: left;
    transition:
      color var(--dur-fast) var(--ease-out),
      background var(--dur-fast) var(--ease-out);
  }
  .group-header:hover {
    color: var(--text);
    background: rgba(255, 255, 255, 0.03);
  }
  .group-chevron {
    display: inline-flex;
    color: var(--muted);
    transition: transform var(--dur-fast) var(--ease-out);
  }
  .group-name {
    flex: 1;
    min-width: 0;
  }
  .group-count {
    opacity: 0.7;
    font-variant-numeric: tabular-nums;
  }
  /* Height open/close is JS rAF-driven (synced with resize_panel); no CSS height transition. */
  .group-body {
    transform-origin: top center;
  }
  .group-body-inner {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 0 6px 4px;
  }
</style>
