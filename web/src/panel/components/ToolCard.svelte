<script lang="ts">
  import { onMount } from "svelte";
  import type { Tool } from "../../shared/types";
  import Icon from "../../shared/icons/Icon.svelte";
  import { panel } from "../store.svelte";
  import { snapCollapsed } from "../lib/heightAnim";
  import {
    progressStatus,
    shortModelLabel,
    shortStatus,
    statusClass,
    statusTooltip,
    toolGroupName,
    toolInitial,
  } from "../lib/helpers";

  let {
    tool,
  }: {
    tool: Tool;
  } = $props();

  let bodyEl: HTMLElement | undefined = $state();

  const busy = $derived.by(() => {
    void panel.tick;
    return !!(tool.busy || panel.loading.has(tool.id));
  });
  const activeKey = $derived.by(() => {
    void panel.tick;
    return panel.loading.get(tool.id);
  });
  const progress = $derived(progressStatus(tool, activeKey));
  const statusText = $derived(progress ? progress.text : shortStatus(tool));
  const statusTitle = $derived(
    progress ? progress.title : statusTooltip(tool, statusText)
  );
  const dotKind = $derived(progress ? progress.kind : tool.status?.kind);
  const dotClass = $derived(statusClass(dotKind, progress ? null : tool.status));
  const errText = $derived.by(() => {
    void panel.tick;
    return panel.errors.get(tool.id) || "";
  });
  const expanded = $derived.by(() => {
    void panel.tick;
    return panel.isToolExpanded(tool.id);
  });
  const selected = $derived.by(() => {
    void panel.tick;
    return panel.selectedToolId() === tool.id;
  });
  const focusKey = $derived.by(() => {
    void panel.tick;
    return panel.currentFocusKey();
  });
  const pinned = $derived(!!tool.pinned);

  function modelsHintLink(hint: string): string {
    return /未安装\s*splash|找不到.*splash/i.test(hint)
      ? "打开安装向导"
      : "打开设置选择模型目录";
  }

  function onModelsHintClick(hint: string) {
    if (/未安装\s*splash|找不到.*splash/i.test(hint)) {
      void panel.openWizard();
    } else {
      void panel.openSettings();
    }
  }

  // Initial collapsed state without animation (height anim is store-driven).
  onMount(() => {
    if (!panel.isToolExpanded(tool.id)) snapCollapsed(bodyEl);
  });
</script>

<section
  class="tool"
  class:collapsed={!expanded}
  class:kb-selected={selected}
  data-tool-id={tool.id}
  data-group={toolGroupName(tool)}
  data-testid={`tool-${tool.id}`}
>
  <div class="tool-row tool-header">
    <button
      type="button"
      class="collapse-btn"
      tabindex="-1"
      title={expanded ? "收起" : "展开"}
      aria-label={expanded ? "收起" : "展开"}
      aria-expanded={expanded}
      data-testid={`collapse-${tool.id}`}
      onclick={() => panel.setToolExpanded(tool.id, !expanded)}
    >
      <Icon name={expanded ? "chevron-down" : "chevron-right"} size={13} />
    </button>
    <button
      type="button"
      class="pin-btn"
      class:pinned
      tabindex="-1"
      title={pinned ? "取消收藏" : "收藏"}
      aria-label={pinned ? "取消收藏" : "收藏"}
      data-testid={`pin-${tool.id}`}
      onclick={() => panel.onTogglePin(tool.id)}
    >
      <Icon name="star" size={13} filled={pinned} />
    </button>
    {#if tool.icon_url}
      <img
        class="tool-icon"
        src={tool.icon_url}
        alt=""
        width="16"
        height="16"
        onerror={(e) => {
          const el = e.currentTarget as HTMLImageElement;
          const s = document.createElement("span");
          s.className = "tool-icon-fallback";
          s.textContent = toolInitial(tool);
          el.replaceWith(s);
        }}
      />
    {:else if tool.icon_glyph && !/[\u{1F300}-\u{1FAFF}]/u.test(tool.icon_glyph)}
      <span class="tool-icon-fallback glyph" aria-hidden="true">{tool.icon_glyph}</span>
    {:else}
      <span class="tool-icon-fallback" aria-hidden="true">{toolInitial(tool)}</span>
    {/if}
    <div
      class="tool-name"
      title={tool.name}
      role="button"
      tabindex="-1"
      onclick={() => panel.setToolExpanded(tool.id, !expanded)}
    >
      {tool.name}
    </div>
    <div
      class="status"
      class:pending={!!progress}
      class:dormant={!progress && !!tool.status?.weights_released}
      title={statusTitle}
    >
      <span class="dot {dotClass}"></span>
      <span class="status-text">{statusText}</span>
    </div>
    {#if tool.log_path}
      <button
        type="button"
        class="log-btn"
        class:kb-focused={selected && focusKey === "log"}
        tabindex="-1"
        title={tool.log_path}
        data-tool={tool.id}
        data-testid={`log-${tool.id}`}
        aria-label="打开日志"
        onclick={() => panel.openLog(tool.log_path)}
      >
        <Icon name="scroll-text" size={12} />
        <span>日志</span>
      </button>
    {/if}
  </div>
  <div class="tool-body" bind:this={bodyEl}>
    <div class="tool-body-inner">
    <div class="actions">
      {#if pinned}
        <span class="pin-controls">
          <button
            type="button"
            class="pin-move"
            tabindex="-1"
            title="上移"
            aria-label="上移"
            data-testid={`pin-up-${tool.id}`}
            onclick={() => panel.onMovePin(tool.id, "up")}
          >
            <Icon name="arrow-up" size={12} />
          </button>
          <button
            type="button"
            class="pin-move"
            tabindex="-1"
            title="下移"
            aria-label="下移"
            data-testid={`pin-down-${tool.id}`}
            onclick={() => panel.onMovePin(tool.id, "down")}
          >
            <Icon name="arrow-down" size={12} />
          </button>
        </span>
      {/if}
      {#each tool.models || [] as m (m.id)}
        {@const key = `start:${m.id}`}
        {@const isLoading = busy && activeKey === key}
        {@const short = shortModelLabel(m.label)}
        <button
          type="button"
          class="action-btn model-btn"
          class:active={!!m.active}
          class:loading={isLoading}
          class:kb-focused={selected && focusKey === key}
          tabindex="-1"
          disabled={busy}
          data-tool={tool.id}
          data-action="start"
          data-model={m.id}
          title={`${m.label} (${m.model || m.id})`}
          data-testid={`action-${tool.id}-start-${m.id}`}
          onclick={() => panel.onAction(tool.id, "start", m.id)}
        >
          {isLoading ? `${short}…` : m.active ? `● ${short}` : short}
        </button>
      {/each}
      {#each (tool.actions || []).filter((a) => a.id !== "start") as action (action.id)}
        {@const isLoading = busy && activeKey === action.id}
        <button
          type="button"
          class="action-btn"
          class:stop={action.id === "stop"}
          class:loading={isLoading}
          class:kb-focused={selected && focusKey === action.id}
          tabindex="-1"
          disabled={busy}
          data-tool={tool.id}
          data-action={action.id}
          data-testid={`action-${tool.id}-${action.id}`}
          onclick={() => panel.onAction(tool.id, action.id)}
        >
          {isLoading ? `${action.label}…` : action.label}
        </button>
      {/each}
    </div>
    {#if tool.models_hint && !(tool.models || []).length}
      <p class="models-hint">
        {tool.models_hint}
        <span
          class="hint-link"
          role="button"
          tabindex="-1"
          data-testid="hint-open-wizard"
          onclick={() => onModelsHintClick(tool.models_hint)}
        >
          {modelsHintLink(tool.models_hint)}
        </span>
      </p>
    {/if}
    {#if errText}
      <div class="error">{errText}</div>
    {/if}
    </div>
  </div>
</section>

<style>
  .tool {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    padding: 8px 10px;
    transition:
      background var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
  }
  .tool.kb-selected {
    border-color: var(--line-strong);
    box-shadow: none;
    background: var(--row-selected);
  }
  .tool-row {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  /* Height open/close is JS rAF-driven (synced with resize_panel); no CSS height transition. */
  .tool-body {
    transform-origin: top center;
  }
  .tool-body-inner {
    min-height: 0;
    padding-top: 6px;
  }
  .collapse-btn,
  .pin-btn,
  .pin-move {
    border: 0;
    background: transparent;
    color: var(--muted);
    width: 18px;
    height: 18px;
    padding: 0;
    border-radius: var(--radius-xs);
    cursor: pointer;
    line-height: 1;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition:
      background var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .collapse-btn:hover,
  .pin-btn:hover,
  .pin-move:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .pin-btn.pinned {
    color: var(--status-pending);
  }
  .pin-controls {
    display: inline-flex;
    align-items: center;
    gap: 0;
    flex-shrink: 0;
    margin-right: 2px;
  }
  .tool-icon,
  .tool-icon-fallback {
    width: 16px;
    height: 16px;
    border-radius: var(--radius-xs);
    flex-shrink: 0;
  }
  .tool-icon {
    object-fit: cover;
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .tool-icon-fallback {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 9px;
    font-weight: 650;
    letter-spacing: 0.02em;
    color: var(--icon-on-surface);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .tool-icon-fallback.glyph {
    font-size: 11px;
    font-weight: 500;
    background: transparent;
    border: 0;
  }
  .tool-name {
    flex: 1 1 auto;
    min-width: 3.5em;
    font-size: var(--fs-base);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    line-height: 1.25;
    cursor: pointer;
  }
  .status {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: 0 1 auto;
    min-width: 0;
    max-width: 28%;
    font-size: var(--fs-sm);
    color: var(--muted);
    line-height: 1.25;
  }
  .status-text {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--status-idle);
    flex-shrink: 0;
  }
  .dot.running {
    background: var(--status-ok);
    box-shadow: 0 0 0 2px var(--status-ok-soft);
  }
  .dot.dormant {
    background: transparent;
    border: 1.5px solid var(--status-warn);
    box-shadow: 0 0 0 2px var(--status-warn-soft);
    box-sizing: border-box;
  }
  .status.dormant .status-text {
    color: var(--status-warn);
  }
  .dot.pending {
    background: var(--status-pending);
    animation: pulse 1s ease-in-out infinite;
  }
  .status.pending .status-text {
    color: var(--status-pending);
  }
  @keyframes pulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.45;
    }
  }
  .log-btn {
    flex-shrink: 0;
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: var(--fs-xs);
    line-height: 1;
    padding: 2px 5px;
    border-radius: var(--radius-xs);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    transition:
      background var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .log-btn:hover {
    color: var(--text);
    background: var(--surface-2);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }
  .action-btn {
    border: 1px solid var(--line);
    background: var(--surface-2);
    color: var(--text);
    border-radius: var(--radius-sm);
    height: 24px;
    padding: 0 8px;
    font-size: var(--fs-md);
    line-height: 1;
    cursor: pointer;
    white-space: nowrap;
    transition:
      background var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .action-btn:hover:not(:disabled) {
    background: var(--surface-hover);
  }
  .action-btn:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  .action-btn.loading,
  .model-btn.active {
    border-color: var(--accent-border);
    color: var(--accent);
    background: var(--accent-soft);
  }
  .action-btn.stop {
    margin-left: auto;
  }
  .action-btn.kb-focused,
  .log-btn.kb-focused {
    outline: none;
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--text);
    box-shadow: none;
  }
  .models-hint {
    margin: 4px 0 0;
    font-size: var(--fs-sm);
    color: var(--muted);
    line-height: 1.35;
  }
  .hint-link {
    color: var(--accent);
    cursor: pointer;
    text-decoration: underline;
  }
  .error {
    margin-top: 4px;
    color: var(--danger);
    font-size: var(--fs-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
