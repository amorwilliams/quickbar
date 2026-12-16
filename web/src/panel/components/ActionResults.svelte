<script lang="ts">
  import { tick } from "svelte";
  import type { ActionMatch } from "../../shared/types";
  import { toolInitial } from "../lib/helpers";
  import { scrollRowIntoView } from "../lib/scrollIntoView";

  let {
    results,
    selectedIndex,
    showAi,
    query,
    onselect,
    onrun,
    oncreate,
  }: {
    results: ActionMatch[];
    selectedIndex: number;
    showAi: boolean;
    query: string;
    onselect: (index: number) => void;
    onrun: (hit: ActionMatch) => void;
    oncreate: () => void;
  } = $props();

  const aiIndex = $derived(results.length);
  let rootEl = $state<HTMLElement | null>(null);

  function scrollSelected(i: number) {
    const row =
      rootEl?.querySelector(`[data-result-index="${i}"]`) ||
      rootEl?.querySelector(".result-row.selected");
    if (row) {
      scrollRowIntoView(row);
      return;
    }
    void tick().then(() => {
      const late =
        rootEl?.querySelector(`[data-result-index="${i}"]`) ||
        rootEl?.querySelector(".result-row.selected");
      scrollRowIntoView(late);
    });
  }

  $effect(() => {
    const i = selectedIndex;
    scrollSelected(i);
  });
</script>

<div
  class="action-results"
  data-testid="action-results"
  role="listbox"
  aria-label="动作搜索结果"
  bind:this={rootEl}
>
  {#each results as hit, i (hit.key + hit.toolId)}
    <button
      type="button"
      class="result-row"
      class:selected={selectedIndex === i}
      class:ai={hit.source === "ai"}
      role="option"
      aria-selected={selectedIndex === i}
      data-testid="action-result"
      data-result-index={i}
      data-tool-id={hit.toolId}
      data-action-id={hit.actionId}
      data-kind={hit.kind || ""}
      data-model={hit.model || ""}
      onclick={() => onrun(hit)}
      onmouseenter={() => onselect(i)}
    >
      <span class="icon" class:ai-ico={hit.source === "ai" || hit.kind === "create_tool"} aria-hidden="true">
        {#if hit.kind === "create_tool"}
          ✦
        {:else if hit.iconUrl}
          <img src={hit.iconUrl} alt="" />
        {:else}
          {hit.iconGlyph || toolInitial({ id: hit.toolId, name: hit.toolName || hit.toolId })}
        {/if}
      </span>
      <span class="main">
        <span class="label">{hit.label}</span>
        <span class="sub">
          {#if hit.source === "ai"}
            <span class="ai-tag" data-testid="ai-suggest-tag">AI 建议</span>
          {/if}
          {hit.toolName || hit.toolId}
          {#if hit.statusText && hit.source === "ai"}
            · {hit.statusText}
          {/if}
        </span>
      </span>
      {#if hit.statusKind && hit.statusKind !== "ai"}
        <span class="dot {hit.statusKind}" title={hit.statusText || ""}></span>
      {/if}
    </button>
  {/each}

  {#if showAi}
    <button
      type="button"
      class="result-row ai"
      class:selected={selectedIndex === aiIndex}
      role="option"
      aria-selected={selectedIndex === aiIndex}
      data-testid="ai-create-cta"
      data-result-index={aiIndex}
      onclick={oncreate}
      onmouseenter={() => onselect(aiIndex)}
    >
      <span class="icon ai-ico" aria-hidden="true">✦</span>
      <span class="main">
        <span class="label">用 AI 创建工具「{query}」</span>
        <span class="sub">跳到创建并预填需求</span>
      </span>
    </button>
  {:else if results.length === 0}
    <p class="empty" data-testid="action-results-empty">无匹配动作</p>
  {/if}
</div>

<style>
  .action-results {
    flex: 1 1 auto;
    min-height: 0;
    overflow: auto;
    padding: 4px 8px 4px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .result-row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    border: 0;
    background: transparent;
    color: var(--text);
    text-align: left;
    border-radius: 10px;
    padding: 8px 10px;
    cursor: pointer;
    font: inherit;
  }
  .result-row:hover,
  .result-row.selected {
    background: var(--row-selected, rgba(255, 255, 255, 0.06));
  }
  .result-row.selected {
    box-shadow: inset 0 0 0 1px var(--accent-border);
  }
  .icon {
    width: 28px;
    height: 28px;
    border-radius: 8px;
    background: var(--surface);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    font-size: 12px;
    overflow: hidden;
  }
  .icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .ai-ico {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .label {
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sub {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ai-tag {
    display: inline-block;
    margin-right: 4px;
    padding: 0 4px;
    border-radius: 4px;
    font-size: 10px;
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--status-idle);
  }
  .dot.running {
    background: var(--status-ok);
  }
  .dot.dormant {
    background: var(--status-warn);
  }
  .dot.stopped {
    background: var(--status-idle);
  }
  .dot.pending {
    background: var(--status-pending);
  }
  .empty {
    color: var(--muted);
    text-align: center;
    font-size: 12px;
    margin: 12px 8px;
  }
  .ai .label {
    color: var(--accent);
  }
</style>
