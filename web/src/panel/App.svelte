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
  /** Enter/exit chrome animation — only on window show/hide, not mode switches. */
  let shellPhase = $state<"idle" | "preparing" | "enter" | "exit">("idle");
  let enterGen = $state(0);
  let exitTimer: ReturnType<typeof setTimeout> | null = null;
  let revealing = false;
  /** Brief body enter motion on mode/tab change (not window show pop). */
  let bodyMotionOn = $state(false);

  function prefersReducedMotion(): boolean {
    return window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ?? false;
  }

  function bumpBodyMotion() {
    if (prefersReducedMotion()) return;
    bodyMotionOn = false;
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        bodyMotionOn = true;
      });
    });
  }

  function playSpotlightEnter() {
    if (exitTimer) {
      clearTimeout(exitTimer);
      exitTimer = null;
    }
    if (prefersReducedMotion()) {
      shellPhase = "idle";
      return;
    }
    // Drop class then re-add so keyframes replay on every show.
    // Double rAF: let the idle frame commit (cancel in-flight animation) first.
    shellPhase = "idle";
    enterGen += 1;
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        shellPhase = "enter";
      });
    });
  }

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
    queueMicrotask(() => {
      panel.schedulePanelResize();
    });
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
    bumpBodyMotion();
    resizeSoon();
  }

  function enterFull(tab: TabId = "tools") {
    shellMode = "full";
    panel.spotlightMode = "full";
    bumpBodyMotion();
    setTab(tab);
  }

  function setTab(tab: TabId) {
    const tabChanged = activeTab !== tab;
    activeTab = tab;
    // Tab switches: hold height until real content measures — no empty/loading shrink,
    // and no body-rise translate (opacity-only would still fight height; skip entirely).
    if (tabChanged && shellMode === "full") {
      panel.beginTabHeightHold();
    }
    if (tab === "tools") {
      queueMicrotask(() => {
        panel.focusSearch();
        panel.schedulePanelResize({ releaseHold: true });
      });
    } else if (tab === "create") {
      // Single resize after boot/bootstrap — do not schedule on empty create shell first.
      void creator.boot().then(async () => {
        await creator.refreshBootstrap();
        panel.schedulePanelResize({ releaseHold: true });
      });
    } else {
      // HistoryTab.refresh() releases hold after rows land; keep floor until then.
      queueMicrotask(() => {
        panel.schedulePanelResize({ allowShrink: false, skipCalibrate: true });
      });
    }
  }

  function syncResizeObservation() {
    void shellMode;
    void activeTab;
    void panel.tick;
    void creator.tick;
    queueMicrotask(() => {
      // Do not observe spotlight-body itself — window resize changes its box and loops.
      panel.setResizeObservationTargets([
        document.querySelector('[data-testid="action-results"]'),
        document.querySelector('[data-testid="tool-list"]'),
        document.querySelector('[data-testid="create-pane"]'),
        document.querySelector('[data-testid="history-pane"]'),
        document.querySelector('[data-testid="history-list"]'),
        document.querySelector('[data-testid="history-tab"]'),
        document.querySelector(".creator-shell"),
        document.querySelector(".creator-body-inner"),
        document.querySelector('[data-testid="creator-log"]'),
      ]);
    });
  }

  $effect(() => {
    syncResizeObservation();
  });

  function goCreateWithQuery(q?: string) {
    const query = (q ?? panel.searchQuery).trim();
    if (query) creator.setPrompt(query);
    enterFull("create");
  }

  /** Prefill create from search only when prompt is empty — never clobber a draft on tab switch. */
  function maybePrefillCreateFromSearch() {
    // CreateTab unmount must not leave us thinking there is no draft (bind:value used to clear).
    creator.restorePromptDraft();
    const q = panel.searchQuery.trim();
    if (!q || creator.prompt.trim()) return;
    creator.setPrompt(q);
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
    const doHide = () => {
      invoke("hide_panel").catch(() => {});
    };
    if (prefersReducedMotion() || shellPhase === "exit") {
      doHide();
      return;
    }
    shellPhase = "exit";
    if (exitTimer) clearTimeout(exitTimer);
    exitTimer = setTimeout(() => {
      exitTimer = null;
      doHide();
    }, 120);
  }

  function clearQueryToCollapsed() {
    panel.resetSpotlightSession();
    const el = document.getElementById("search-input") as HTMLInputElement | null;
    if (el) el.value = "";
    enterCollapsed();
  }

  /** Full reset used on hide / prepare-show — no stale expanded chrome on next reveal. */
  function resetSpotlightChrome(opts?: { preparing?: boolean }) {
    if (exitTimer) {
      clearTimeout(exitTimer);
      exitTimer = null;
    }
    panel.resetSpotlightSession();
    const el = document.getElementById("search-input") as HTMLInputElement | null;
    if (el) el.value = "";
    activeTab = "tools";
    resultsFocus = 0;
    shellMode = "collapsed";
    panel.spotlightMode = "collapsed";
    shellPhase = opts?.preparing ? "preparing" : "idle";
    document
      .querySelectorAll(
        '[data-testid="tool-list"], [data-testid="action-results"], [data-testid="history-list"], .tab-pane'
      )
      .forEach((node) => {
        try {
          (node as HTMLElement).scrollTop = 0;
        } catch {
          /* ignore */
        }
      });
    // While hidden / preparing, pin native height to the collapsed capsule.
    void invoke("resize_panel", { height: 72 }).catch(() => {});
    panel.schedulePanelResize();
  }

  function requestRevealSpotlight() {
    if (revealing) return;
    revealing = true;
    void invoke("reveal_spotlight")
      .catch(() => {
        /* headless / native timeout still reveals */
      })
      .finally(() => {
        revealing = false;
      });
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

  // Async AI rows / create CTA change the results list — grow the window.
  $effect(() => {
    void resultsCount;
    void showAiCreate;
    void actionResults.length;
    if (shellMode === "results") resizeSoon();
  });

  // Tools tab filter empty ↔ groups: remasure so no-match CTA isn't clipped under footer.
  $effect(() => {
    void emptyMatched;
    void emptyTools;
    void groups.length;
    void panel.searchQuery;
    if (shellMode === "full" && activeTab === "tools") resizeSoon();
  });

  onMount(() => {
    panel.expandFullToolsHandler = () => enterFull("tools");
    playSpotlightEnter();
    queueMicrotask(() => {
      const ui = window.__QUICKBAR_UI__;
      if (ui) ui.playSpotlightEnter = playSpotlightEnter;
    });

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
        if (tab === "create") maybePrefillCreateFromSearch();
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
      if (tab === "create") maybePrefillCreateFromSearch();
      enterFull(tab);
      queueMicrotask(() => {
        pendingFullTab = null;
      });
    }).then((u) => unsubs.push(u));

    void listen("spotlight-hidden", () => {
      resetSpotlightChrome();
    }).then((u) => unsubs.push(u));
    void listen("spotlight-prepare-show", () => {
      // Still hidden: collapsed + opacity 0, then ask native to show.
      resetSpotlightChrome({ preparing: true });
      requestRevealSpotlight();
    }).then((u) => unsubs.push(u));
    void listen("spotlight-shown", () => {
      playSpotlightEnter();
      queueMicrotask(() => {
        if (pendingFullTab) return;
        // Prepare already collapsed; keep capsule clean if shown without a tab.
        if (shellMode !== "collapsed") clearQueryToCollapsed();
        else panel.focusSearch();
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
      if (exitTimer) clearTimeout(exitTimer);
      panel.clearResizeObservation();
    };
  });
</script>

<div
  class="spotlight-shell panel-shell"
  class:is-entering={shellPhase === "enter"}
  class:is-exiting={shellPhase === "exit"}
  class:is-preparing={shellPhase === "preparing"}
  data-testid="panel-shell"
  data-tab={activeTab}
  data-mode={shellMode}
  data-enter-gen={enterGen}
  data-shell-phase={shellPhase}
>
  <SearchBar
    oninput={onSearchInput}
    onacceptghost={() => goCreateWithQuery()}
  />

  {#if shellMode !== "collapsed"}
    <div
      class="spotlight-body"
      class:is-body-motion={bodyMotionOn}
      class:mode-results={shellMode === "results"}
      class:mode-full={shellMode === "full"}
      data-testid="spotlight-body"
      data-panel-mode={shellMode}
    >
      {#if shellMode === "results"}
        <div class="spotlight-panel-inner" data-testid="spotlight-panel-inner">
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
      {:else}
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
              maybePrefillCreateFromSearch();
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

        <div class="spotlight-panel-inner" data-testid="spotlight-panel-inner" data-tab={activeTab}>
          {#if activeTab === "tools"}
            <main
              bind:this={listEl}
              id="tool-list"
              class="tool-list scroll-stable"
              aria-live="polite"
              data-testid="tool-list"
            >
              {#if emptyTools}
                <div class="tools-empty" data-testid="tools-empty">
                  <p class="empty">tools/ 里还没有工具清单</p>
                </div>
              {:else if emptyMatched}
                <div class="tools-empty" data-testid="tools-empty">
                  <p class="empty">无匹配「{panel.searchQuery.trim()}」</p>
                  <button
                    type="button"
                    class="ai-create"
                    data-testid="ai-create-cta"
                    onclick={() => goCreateWithQuery()}
                  >
                    ✦ 用 AI 创建「{panel.searchQuery.trim()}」
                  </button>
                </div>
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
    </div>
  {/if}

  <Toast />
</div>

<style>
  /* Outer shell is chrome-less: only the capsule / body panel paint. */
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
    /* Top-anchored pop: scale from the capsule, not the window center. */
    transform-origin: 50% 0;
  }
  .panel-shell[data-mode="collapsed"] {
    /* Capsule-only: no leftover blank band under the search field. */
    justify-content: flex-start;
  }
  .panel-shell.is-preparing {
    /* First painted frame after reveal matches pop keyframe 0% — no opaque stale chrome. */
    opacity: 0;
    transform: translateY(-10px) scale(0.92);
    pointer-events: none;
  }
  .panel-shell.is-entering {
    animation: spotlight-pop 260ms cubic-bezier(0.22, 1.45, 0.36, 1) both;
  }
  .panel-shell.is-exiting {
    animation: spotlight-out 120ms var(--ease-out) both;
  }
  .spotlight-body {
    flex: 1 1 auto;
    min-height: 0;
    /* Transparent inset so bottom radius is not clipped by the window edge. */
    margin: 8px;
    padding: 4px 10px 12px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    /* Readable translucent fill (no native blur). */
    background: var(--bg-spotlight, var(--bg));
    border-radius: 16px;
    border: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
    /* No outer box-shadow: large shadows clip at the window rect and look like a dark square frame. */
    box-shadow: none;
  }
  .spotlight-panel-inner {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .spotlight-body.is-body-motion {
    animation: body-rise 200ms var(--ease-out) both;
  }
  @keyframes body-rise {
    from {
      opacity: 0.72;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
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
    overflow-y: scroll;
    padding: 4px 4px 10px 2px;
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
    padding: 0 2px;
  }
  .create-pane :global(.creator-shell) {
    box-shadow: none;
    /* Intrinsic height so measurePanelHeight sees chips/textarea/actions; window clamp handles max. */
    height: auto;
    min-height: 0;
    overflow: visible;
  }
  .create-pane :global(.creator-body-inner) {
    flex: 0 1 auto;
    overflow: visible;
    min-height: 0;
  }
  .tools-empty {
    flex: 0 0 auto;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 10px;
    padding: 12px 8px 8px;
    box-sizing: border-box;
  }
  .empty {
    color: var(--muted);
    font-size: var(--fs-base);
    text-align: center;
    margin: 0;
  }
  .ai-create {
    margin: 0 16px;
    border: 1px dashed var(--accent);
    background: transparent;
    color: var(--accent);
    border-radius: 12px;
    padding: 12px 14px;
    cursor: pointer;
    font-size: 13px;
    flex: 0 0 auto;
  }
  .ai-create:hover {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  /* macOS Spotlight-like Q bounce on window show (not mode switches). */
  @keyframes spotlight-pop {
    0% {
      opacity: 0;
      transform: translateY(-10px) scale(0.92);
    }
    58% {
      opacity: 1;
      transform: translateY(2px) scale(1.025);
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }
  @keyframes spotlight-out {
    from {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
    to {
      opacity: 0;
      transform: translateY(-6px) scale(0.96);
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
    .panel-shell.is-entering,
    .panel-shell.is-exiting,
    .spotlight-body.is-body-motion {
      animation: none;
    }
  }
</style>
