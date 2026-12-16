<script lang="ts">
  import { onMount } from "svelte";
  import { panel } from "./store.svelte";
  import { creator } from "../creator/store.svelte";
  import SearchBar from "./components/SearchBar.svelte";
  import GroupSection from "./components/GroupSection.svelte";
  import Footer from "./components/Footer.svelte";
  import Toast from "./components/Toast.svelte";
  import CreateTab from "./components/CreateTab.svelte";
  import HistoryTab from "./components/HistoryTab.svelte";
  import ActionResults from "./components/ActionResults.svelte";
  import { listen, invoke } from "../shared/tauri";
  import { shouldShowAiCreate } from "./lib/actionSearch";
  import type { ActionMatch } from "../shared/types";
  import "../creator/creator.css";

  type TabId = "tools" | "create" | "history";
  type ShellMode = "collapsed" | "results" | "full";

  let listEl = $state<HTMLElement | null>(null);
  let activeTab = $state<TabId>("tools");
  let shellMode = $state<ShellMode>("collapsed");
  let resultsFocus = $state(0);
  let pendingFullTab: TabId | null = null;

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
  const createBadge = $derived.by(() => {
    void creator.tick;
    const p = creator.uiPhase;
    if (p === "running") return "run";
    if (p === "result" || p === "done") return "ready";
    return null;
  });
  const actionResults = $derived.by(() => {
    void panel.tick;
    return (panel.actionMatchList || []) as ActionMatch[];
  });
  const showAiCreate = $derived.by(() => {
    void panel.tick;
    return shouldShowAiCreate(panel.searchQuery, actionResults.length);
  });
  const resultsCount = $derived(
    actionResults.length + (showAiCreate ? 1 : 0)
  );

  function resizeSoon() {
    queueMicrotask(() => panel.schedulePanelResize());
  }

  function enterCollapsed() {
    shellMode = "collapsed";
    panel.spotlightMode = "collapsed";
    activeTab = "tools";
    resultsFocus = 0;
    resizeSoon();
    queueMicrotask(() => panel.focusSearch());
  }

  function enterResults() {
    shellMode = "results";
    panel.spotlightMode = "results";
    activeTab = "tools";
    resultsFocus = 0;
    panel.actionMatchIndex = 0;
    resizeSoon();
  }

  function enterFull(tab: TabId = "tools") {
    shellMode = "full";
    panel.spotlightMode = "full";
    setTab(tab);
  }

  function setTab(tab: TabId) {
    activeTab = tab;
    if (tab === "tools") {
      queueMicrotask(() => {
        panel.focusSearch();
        panel.schedulePanelResize();
      });
    } else if (tab === "create") {
      void creator.boot();
      queueMicrotask(() => void creator.fitHeight());
    } else {
      panel.schedulePanelResize();
    }
  }

  function goCreateWithQuery(q?: string) {
    const query = (q ?? panel.searchQuery).trim();
    if (query) creator.prompt = query;
    enterFull("create");
  }

  function onSearchInput(value: string) {
    const q = value.trim();
    if (shellMode === "full") {
      resizeSoon();
      return;
    }
    if (q) enterResults();
    else enterCollapsed();
  }

  function clampResultsFocus() {
    const n = resultsCount;
    if (n <= 0) {
      resultsFocus = 0;
      return;
    }
    if (resultsFocus < 0) resultsFocus = 0;
    if (resultsFocus >= n) resultsFocus = n - 1;
    if (resultsFocus < actionResults.length) {
      panel.actionMatchIndex = resultsFocus;
    }
  }

  function activateHit(hit: ActionMatch) {
    if (hit.kind === "create_tool" || hit.actionId === "__create_tool__") {
      goCreateWithQuery(hit.createPrompt || panel.searchQuery);
      return;
    }
    if (hit.argsHint) {
      panel.showToast(`将执行动作（运行时暂不套用参数提示：${hit.argsHint}）`, {
        ms: 3200,
      });
    }
    void panel.onAction(hit.toolId, hit.actionId, hit.model);
  }

  function runFocusedResult() {
    clampResultsFocus();
    if (showAiCreate && resultsFocus === actionResults.length) {
      goCreateWithQuery();
      return;
    }
    const hit = actionResults[resultsFocus];
    if (!hit) {
      if (showAiCreate) goCreateWithQuery();
      return;
    }
    activateHit(hit);
  }

  function hideWindow() {
    panel.sessionOrder = null;
    panel.forceReorder = true;
    invoke("hide_panel").catch(() => {});
  }

  function clearQueryToCollapsed() {
    panel.searchQuery = "";
    panel.actionMatchList = null;
    panel.actionMatchIndex = 0;
    const el = document.getElementById("search-input") as HTMLInputElement | null;
    if (el) el.value = "";
    panel.bump();
    enterCollapsed();
  }

  $effect(() => {
    panel.bindElements(
      listEl,
      document.getElementById("search-input") as HTMLInputElement | null
    );
  });

  // Keep shell mode in sync when search changes via store APIs (tests / setSearch).
  $effect(() => {
    void panel.tick;
    const q = panel.searchQuery.trim();
    if (shellMode === "full") return;
    if (q && shellMode !== "results") {
      shellMode = "results";
      resultsFocus = 0;
      resizeSoon();
    } else if (!q && shellMode === "results") {
      shellMode = "collapsed";
      resultsFocus = 0;
      resizeSoon();
    }
  });

  onMount(() => {
    panel.expandFullToolsHandler = () => enterFull("tools");

    const onKey = (ev: KeyboardEvent) => {
      const meta = ev.metaKey || ev.ctrlKey;

      if (meta && ev.key === ",") {
        ev.preventDefault();
        void panel.openSettings();
        return;
      }

      if (meta && (ev.key === "1" || ev.key === "2" || ev.key === "3")) {
        ev.preventDefault();
        const tab: TabId =
          ev.key === "1" ? "tools" : ev.key === "2" ? "create" : "history";
        if (tab === "create" && panel.searchQuery.trim()) {
          creator.prompt = panel.searchQuery.trim();
        }
        enterFull(tab);
        return;
      }

      if (shellMode === "full" && meta && (ev.key === "Tab" || ev.key === "]" || ev.key === "[")) {
        ev.preventDefault();
        const order: TabId[] = ["tools", "create", "history"];
        const i = order.indexOf(activeTab);
        const next =
          ev.key === "[" || (ev.key === "Tab" && ev.shiftKey)
            ? order[(i + 2) % 3]
            : order[(i + 1) % 3];
        setTab(next);
        return;
      }

      if (ev.key === "Escape") {
        ev.preventDefault();
        if (shellMode === "full") {
          clearQueryToCollapsed();
          return;
        }
        if (shellMode === "results" && panel.searchQuery.trim()) {
          clearQueryToCollapsed();
          return;
        }
        hideWindow();
        return;
      }

      if (shellMode === "collapsed") {
        if (ev.key === "ArrowDown" || (ev.key === "Tab" && !meta && !ev.shiftKey)) {
          ev.preventDefault();
          enterFull("tools");
          return;
        }
        return;
      }

      if (shellMode === "results") {
        if (ev.key === "ArrowDown") {
          ev.preventDefault();
          resultsFocus += 1;
          clampResultsFocus();
          panel.bump();
          return;
        }
        if (ev.key === "ArrowUp") {
          ev.preventDefault();
          resultsFocus -= 1;
          clampResultsFocus();
          panel.bump();
          return;
        }
        if (ev.key === "Enter") {
          ev.preventDefault();
          runFocusedResult();
          return;
        }
        if (ev.key === "Tab" && !meta) {
          ev.preventDefault();
          enterFull("tools");
          return;
        }
        return;
      }

      // full mode — tools tab uses panel keyboard nav
      if (activeTab === "tools") panel.onPanelKeydown(ev);
    };

    document.addEventListener("keydown", onKey);
    void panel.boot().then(() => {
      enterCollapsed();
    });
    void creator.boot();

    const unsubs: Array<() => void> = [];
    void listen("spotlight-open-tab", (ev) => {
      const t = String(ev.payload ?? "").toLowerCase();
      const tab: TabId =
        t === "create" || t === "creator"
          ? "create"
          : t === "history"
            ? "history"
            : "tools";
      pendingFullTab = tab;
      if (tab === "create" && panel.searchQuery.trim()) {
        creator.prompt = panel.searchQuery.trim();
      }
      enterFull(tab);
      queueMicrotask(() => {
        pendingFullTab = null;
      });
    }).then((u) => unsubs.push(u));

    void listen("spotlight-shown", () => {
      queueMicrotask(() => {
        if (pendingFullTab) return;
        clearQueryToCollapsed();
      });
    }).then((u) => unsubs.push(u));
    void listen("panel-shown", () => {
      queueMicrotask(() => {
        if (shellMode === "collapsed") panel.focusSearch();
      });
    }).then((u) => unsubs.push(u));

    return () => {
      document.removeEventListener("keydown", onKey);
      unsubs.forEach((u) => u());
    };
  });
</script>

<div
  class="spotlight-shell panel-shell"
  data-testid="panel-shell"
  data-tab={activeTab}
  data-mode={shellMode}
>
  <SearchBar
    oninput={onSearchInput}
    onacceptghost={() => goCreateWithQuery()}
  />

  {#if shellMode === "collapsed"}
    <div class="spotlight-hints" data-testid="spotlight-hints">
      <button type="button" class="hint" data-testid="hint-tools" onclick={() => enterFull("tools")}>
        ⌘1 工具
      </button>
      <span class="hint-sep" aria-hidden="true">·</span>
      <button type="button" class="hint" data-testid="hint-create" onclick={() => goCreateWithQuery()}>
        ⌘2 创建
      </button>
      <span class="hint-sep" aria-hidden="true">·</span>
      <button type="button" class="hint" data-testid="hint-history" onclick={() => enterFull("history")}>
        ⌘3 历史
      </button>
    </div>
  {/if}

  {#if shellMode === "results"}
    <div class="spotlight-body" data-testid="spotlight-body">
      <ActionResults
        results={actionResults}
        selectedIndex={resultsFocus}
        showAi={showAiCreate}
        query={panel.searchQuery.trim()}
        onselect={(i) => {
          resultsFocus = i;
          clampResultsFocus();
        }}
        onrun={(hit) => activateHit(hit)}
        oncreate={() => goCreateWithQuery()}
      />
    </div>
  {/if}

  {#if shellMode === "full"}
    <div class="spotlight-body" data-testid="spotlight-body">
      <nav class="tab-bar" data-testid="spotlight-tabs" aria-label="Spotlight tabs">
        <button
          type="button"
          class="tab"
          class:active={activeTab === "tools"}
          data-testid="tab-tools"
          onclick={() => setTab("tools")}
        >
          工具
          <kbd>⌘1</kbd>
        </button>
        <button
          type="button"
          class="tab"
          class:active={activeTab === "create"}
          data-testid="tab-create"
          onclick={() => {
            if (panel.searchQuery.trim()) creator.prompt = panel.searchQuery.trim();
            setTab("create");
          }}
        >
          创建
          {#if createBadge}
            <span class="badge" class:run={createBadge === "run"} data-testid="create-badge"></span>
          {/if}
          <kbd>⌘2</kbd>
        </button>
        <button
          type="button"
          class="tab"
          class:active={activeTab === "history"}
          data-testid="tab-history"
          onclick={() => setTab("history")}
        >
          历史
          <kbd>⌘3</kbd>
        </button>
      </nav>

      {#if activeTab === "tools"}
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
            <button
              type="button"
              class="ai-create"
              data-testid="ai-create-cta"
              onclick={() => goCreateWithQuery()}
            >
              ✦ 用 AI 创建「{panel.searchQuery.trim()}」
            </button>
          {:else}
            {#each groups as group (group.name)}
              <GroupSection {group} />
            {/each}
          {/if}
        </main>
        <Footer showExpand={true} />
      {:else if activeTab === "create"}
        <div class="tab-pane create-pane" data-testid="create-pane">
          <CreateTab />
        </div>
        <Footer />
      {:else}
        <div class="tab-pane" data-testid="history-pane">
          <HistoryTab />
        </div>
        <Footer />
      {/if}
    </div>
  {/if}

  <Toast />
</div>

<style>
  /* Outer shell is chrome-less: only the capsule (+hints) / body panel paint. */
  .panel-shell {
    display: flex;
    flex-direction: column;
    flex: 1 1 auto;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    background: transparent;
    box-shadow: none;
    border-radius: 0;
    border: 0;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    animation: panel-in var(--dur) var(--ease-out);
  }
  .spotlight-body {
    flex: 1 1 auto;
    min-height: 0;
    /* Top inset under capsule; flush bottom so footer sticks to shell edge. */
    margin: 8px 10px 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-spotlight, var(--bg));
    border-radius: 16px 16px 14px 14px;
    border: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
    box-shadow: var(--shadow-spotlight, 0 18px 48px rgba(0, 0, 0, 0.42));
    backdrop-filter: blur(20px) saturate(140%);
    -webkit-backdrop-filter: blur(20px) saturate(140%);
  }
  .spotlight-hints {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 6px 14px 10px;
    flex-shrink: 0;
  }
  .hint {
    border: 0;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 11px;
    opacity: 0.55;
    cursor: pointer;
    padding: 2px 4px;
    border-radius: 6px;
  }
  .hint:hover {
    opacity: 0.9;
    color: var(--text);
    background: var(--surface);
  }
  .hint-sep {
    opacity: 0.35;
    color: var(--muted);
    font-size: 11px;
  }
  .tab-bar {
    display: flex;
    gap: 2px;
    padding: 10px 14px 8px;
    justify-content: center;
  }
  .tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: transparent;
    color: var(--muted);
    border-radius: 999px;
    padding: 5px 12px;
    font-size: 12px;
    cursor: pointer;
    transition:
      background var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .tab.active {
    color: var(--fg, var(--text));
    background: var(--surface);
  }
  .tab kbd {
    font-size: 10px;
    opacity: 0.35;
    font-family: inherit;
    border: 0;
    padding: 0;
  }
  .badge {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }
  .badge.run {
    background: #f0b429;
    animation: pulse 1.2s ease-in-out infinite;
  }
  .tool-list {
    flex: 1 1 0;
    overflow: auto;
    padding: 4px 10px 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-height: 0;
  }
  .tab-pane {
    flex: 1 1 0;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
  }
  .create-pane :global(.creator-shell) {
    box-shadow: none;
    height: auto;
    min-height: 100%;
  }
  .empty {
    color: var(--muted);
    font-size: var(--fs-base);
    text-align: center;
    margin: 16px 8px 8px;
  }
  .ai-create {
    margin: 0 24px 16px;
    border: 1px dashed var(--accent);
    background: transparent;
    color: var(--accent);
    border-radius: 12px;
    padding: 12px 14px;
    cursor: pointer;
    font-size: 13px;
  }
  .ai-create:hover {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  @keyframes panel-in {
    from {
      opacity: 0;
      transform: translateY(-6px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
  @keyframes pulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.35;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .panel-shell {
      animation: none;
    }
    .spotlight-body {
      backdrop-filter: none;
      -webkit-backdrop-filter: none;
    }
  }
</style>
