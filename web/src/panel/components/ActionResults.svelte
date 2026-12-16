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

  /** Visual/semantic category for result rows (tokens + badge text). */
  function resultCategory(
    hit: ActionMatch
  ): "local" | "ai" | "create" | "model" | "semantic" | "history" {
    if (hit.kind === "create_tool" || hit.actionId === "__create_tool__") return "create";
    if (hit.kind === "model" || (hit.actionId || "").startsWith("start:")) return "model";
    if (hit.source === "history" || hit.kind === "history" || hit.statusKind === "history") {
      return "history";
    }
    if (hit.source === "semantic") return "semantic";
    if (hit.source === "ai" || hit.kind === "ai_suggest" || hit.kind === "fill_args") return "ai";
    return "local";
  }

  function categoryBadge(cat: ReturnType<typeof resultCategory>): string | null {
    switch (cat) {
      case "ai":
        return "AI 建议";
      case "create":
        return "AI 新建";
      case "model":
        return "模型";
      case "semantic":
        return "本地语义";
      case "history":
        return "历史";
      default:
        return null;
    }
  }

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
  class="action-results scroll-stable"
  data-testid="action-results"
  role="listbox"
  aria-label="动作搜索结果"
  bind:this={rootEl}
>
  {#each results as hit, i (hit.key + hit.toolId)}
    {@const cat = resultCategory(hit)}
    {@const badge = categoryBadge(cat)}
    <button
      type="button"
      class="result-row cat-{cat}"
      class:selected={selectedIndex === i}
      role="option"
      aria-selected={selectedIndex === i}
      data-testid="action-result"
      data-result-index={i}
      data-tool-id={hit.toolId}
      data-action-id={hit.actionId}
      data-kind={hit.kind || ""}
      data-cat={cat}
      data-model={hit.model || ""}
      onclick={() => onrun(hit)}
      onmouseenter={() => onselect(i)}
    >
      <span class="icon" aria-hidden="true">
        {#if cat === "create"}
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
          {#if badge}
            <span class="cat-tag" data-testid="result-cat-tag">{badge}</span>
          {/if}
          {hit.toolName || hit.toolId}
          {#if hit.statusText && cat !== "local" && cat !== "semantic" && cat !== "history"}
            · {hit.statusText}
          {:else if hit.statusText && cat === "semantic" && hit.statusText !== "本地语义"}
            · {hit.statusText}
          {:else if hit.statusText && cat === "history" && hit.statusText !== "历史"}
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
      class="result-row cat-cta"
      class:selected={selectedIndex === aiIndex}
      role="option"
      aria-selected={selectedIndex === aiIndex}
      data-testid="ai-create-cta"
      data-cat="cta"
      data-result-index={aiIndex}
      onclick={oncreate}
      onmouseenter={() => onselect(aiIndex)}
    >
      <span class="icon" aria-hidden="true">✦</span>
      <span class="main">
        <span class="label">用 AI 创建工具「{query}」</span>
        <span class="sub">
          <span class="cat-tag" data-testid="result-cat-tag">AI 创建</span>
          跳到创建并预填需求
        </span>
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
    overflow-y: scroll;
    padding: 4px 2px 6px;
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
    padding: 8px 12px;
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
    background: var(--cat-local-soft);
    color: var(--cat-local);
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
  .cat-ai .icon {
    color: var(--cat-ai);
    background: var(--cat-ai-soft);
  }
  .cat-create .icon {
    color: var(--cat-create);
    background: var(--cat-create-soft);
  }
  .cat-cta .icon {
    color: var(--cat-cta);
    background: var(--cat-cta-soft);
  }
  .cat-model .icon {
    color: var(--cat-model);
    background: var(--cat-model-soft);
  }
  .cat-semantic .icon {
    color: var(--cat-semantic);
    background: var(--cat-semantic-soft);
  }
  .cat-history .icon {
    color: var(--cat-history);
    background: var(--cat-history-soft);
  }
  .cat-cta {
    border: 1px dashed var(--cat-cta-border);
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
  .cat-ai .label {
    color: var(--cat-ai);
  }
  .cat-create .label {
    color: var(--cat-create);
  }
  .cat-cta .label {
    color: var(--cat-cta);
  }
  .cat-model .label {
    color: var(--cat-model);
  }
  .cat-semantic .label {
    color: var(--cat-semantic);
  }
  .sub {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cat-tag {
    display: inline-block;
    margin-right: 4px;
    padding: 0 4px;
    border-radius: 4px;
    font-size: 10px;
    border: 1px solid transparent;
  }
  .cat-ai .cat-tag {
    color: var(--cat-ai);
    background: var(--cat-ai-soft);
    border-color: var(--cat-ai-border);
  }
  .cat-create .cat-tag {
    color: var(--cat-create);
    background: var(--cat-create-soft);
    border-color: var(--cat-create-border);
  }
  .cat-cta .cat-tag {
    color: var(--cat-cta);
    background: var(--cat-cta-soft);
    border-color: var(--cat-cta-border);
  }
  .cat-model .cat-tag {
    color: var(--cat-model);
    background: var(--cat-model-soft);
    border-color: var(--cat-model-border);
  }
  .cat-semantic .cat-tag {
    color: var(--cat-semantic);
    background: var(--cat-semantic-soft);
    border-color: var(--cat-semantic-border);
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
</style>
