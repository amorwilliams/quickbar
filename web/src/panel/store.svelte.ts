import { cubicOut } from "svelte/easing";
import { tweened } from "svelte/motion";
import type { Unsubscriber } from "svelte/store";
import { invoke, listen, installMockInvokeIfNeeded } from "../shared/tauri";
import type { ActionMatch, Tool, ToolGroup } from "../shared/types";
import {
  FALLBACK_REFRESH_MS,
  LS_GROUP_COLLAPSED,
  LS_TOOL_EXPANDED,
  actionTargets,
  applySessionOrder,
  collectActionMatches,
  defaultAction,
  defaultActionIndex,
  groupToolsInOrder,
  loadJsonMap,
  looksLikeNaturalLanguage,
  progressStatus,
  sameIdSet,
  saveJsonMap,
  shortModelLabel,
  shortStatus,
  statusClass,
  statusTooltip,
  toolGroupName,
  toolInitial,
  toolMatches,
  toolNameMatches,
} from "./lib/helpers";
import {
  loadSearchHistory,
  pushActionHistory,
  pushSearchHistory,
} from "./lib/searchHistory";
import { scrollRowIntoView } from "./lib/scrollIntoView";
import {
  HEIGHT_ANIM_ALL_MS,
  HEIGHT_ANIM_MS,
  WINDOW_HEIGHT_ANIM_MS,
  WINDOW_HEIGHT_ANIM_SHORT_MS,
  type HeightAnimItem,
  applyHeightFrame,
  finishClose,
  finishOpen,
  prepareCloseFrame,
  prepareOpenFrame,
  prefersReducedMotion,
  snapCollapsed,
  snapExpanded,
} from "./lib/heightAnim";
type ToastState = { message: string; error: boolean } | null;
type UpdateState = { available: boolean; version?: string; notes?: string } | null;

function focusableActionTargets(tool: Tool) {
  return actionTargets(tool, (id) => panel.isToolExpanded(id), {
    visibleOnly: true,
  });
}

class PanelStore {
  tools: Tool[] = $state([]);
  searchQuery = $state("");
  selectedIndex = $state(0);
  selectedActionIndex = $state(0);
  actionMatchList: ActionMatch[] | null = $state(null);
  actionMatchIndex = $state(0);
  sessionOrder: string[] | null = $state(null);
  forceReorder = $state(false);
  loading = $state(new Map<string, string>());
  errors = $state(new Map<string, string>());
  footerNote = $state("点击动作运行 · 清单改动自动重载");
  appVersion = $state("");
  pendingUpdate: UpdateState = $state(null);
  updateBusy = $state(false);
  toast: ToastState = $state(null);
  lastResizePanel: { height: number } | null = $state(null);
  tick = $state(0);
  /** Set by App.svelte — expands collapsed Spotlight into full tools tab. */
  expandFullToolsHandler: (() => void) | null = null;
  spotlightMode: "collapsed" | "results" | "full" = $state("collapsed");

  toolExpandedMap: Record<string, unknown> = loadJsonMap(LS_TOOL_EXPANDED);
  groupCollapsedMap: Record<string, unknown> = loadJsonMap(LS_GROUP_COLLAPSED);

  #refreshInFlight: Promise<void> | null = null;
  #toastTimer: ReturnType<typeof setTimeout> | null = null;
  #resizeRaf = 0;
  #resizeCalibrateTimer: ReturnType<typeof setTimeout> | null = null;
  #searchTimer: ReturnType<typeof setTimeout> | null = null;
  #searchGen = 0;
  /** Ghost-text remainder (suffix after current query). */
  ghostSuffix = $state("");
  /** Tab accepts ghost into the input without running. */
  ghostKind: "match" | "history" | "ai_create" | null = $state(null);
  searchFrozen = $state(false);
  aiSuggestions: ActionMatch[] = $state([]);
  /** Spotlight history hits from search_history (NL / empty local). */
  historySuggestions: ActionMatch[] = $state([]);
  #suggestTimer: ReturnType<typeof setTimeout> | null = null;
  #suggestGen = 0;
  #historyTimer: ReturnType<typeof setTimeout> | null = null;
  #historyGen = 0;
  #lastAppliedHeight = 0;
  #heightAnimGen = 0;
  #heightAnimating = false;
  #heightAnimItems: HeightAnimItem[] = [];
  #heightUnsub: Unsubscriber | null = null;
  #heightProgress = tweened(0, { duration: HEIGHT_ANIM_MS, easing: cubicOut });
  /** Window height tween (mode / tab / content), separate from tool-card body expand. */
  #winAnimGen = 0;
  #winAnimating = false;
  #winUnsub: Unsubscriber | null = null;
  #winProgress = tweened(0, { duration: WINDOW_HEIGHT_ANIM_MS, easing: cubicOut });
  #winFrom = 0;
  #winTo = 0;
  #winCurrent = 0;
  #listEl: HTMLElement | null = null;
  #searchEl: HTMLInputElement | null = null;
  #contentRo: ResizeObserver | null = null;
  #observedEls = new Set<Element>();
  /** While > 0, schedulePanelResize will not animate below this height (tab load hold). */
  #resizeFloor = 0;
  /** Ignore ResizeObserver while we are applying our own window height. */
  #ignoreContentRo = false;

  bump() {
    this.tick++;
  }

  /** Clear search/AI/results so the next show starts from a clean collapsed capsule. */
  resetSpotlightSession() {
    this.searchQuery = "";
    this.actionMatchList = null;
    this.actionMatchIndex = 0;
    this.aiSuggestions = [];
    this.historySuggestions = [];
    this.ghostSuffix = "";
    this.ghostKind = null;
    this.selectedIndex = 0;
    this.selectedActionIndex = 0;
    this.searchFrozen = false;
    this.#lastAppliedHeight = 0;
    invoke("suggest_cancel").catch(() => {});
    this.bump();
  }

  bindElements(listEl: HTMLElement | null, searchEl: HTMLInputElement | null) {
    this.#listEl = listEl;
    this.#searchEl = searchEl;
  }

  isToolExpanded(toolId: string): boolean {
    return this.toolExpandedMap[toolId] !== false;
  }

  #toolBodyEl(toolId: string): HTMLElement | null {
    return document.querySelector(
      `.tool[data-tool-id="${CSS.escape(toolId)}"] .tool-body`
    ) as HTMLElement | null;
  }

  #groupBodyEl(name: string): HTMLElement | null {
    return document.querySelector(
      `.tool-group[data-group="${CSS.escape(name)}"] .group-body`
    ) as HTMLElement | null;
  }

  #writeToolExpanded(toolId: string, expanded: boolean) {
    if (expanded) delete this.toolExpandedMap[toolId];
    else this.toolExpandedMap[toolId] = false;
    saveJsonMap(LS_TOOL_EXPANDED, this.toolExpandedMap);
    this.toolExpandedMap = { ...this.toolExpandedMap };
    this.bump();
  }

  #writeGroupCollapsed(name: string, collapsed: boolean) {
    if (collapsed) this.groupCollapsedMap[name] = true;
    else delete this.groupCollapsedMap[name];
    saveJsonMap(LS_GROUP_COLLAPSED, this.groupCollapsedMap);
    this.groupCollapsedMap = { ...this.groupCollapsedMap };
    this.bump();
  }

  #cancelHeightAnim(finalize = false) {
    this.#heightAnimGen += 1;
    this.#heightAnimating = false;
    if (this.#heightUnsub) {
      this.#heightUnsub();
      this.#heightUnsub = null;
    }
    void this.#heightProgress.set(0, { duration: 0 });
    if (finalize) {
      for (const it of this.#heightAnimItems) {
        if (it.to <= 0) finishClose(it.el);
        else finishOpen(it.el);
      }
    }
    this.#heightAnimItems = [];
  }

  #cancelWinHeightAnim() {
    this.#winAnimGen += 1;
    this.#winAnimating = false;
    if (this.#winUnsub) {
      this.#winUnsub();
      this.#winUnsub = null;
    }
    void this.#winProgress.set(0, { duration: 0 });
  }

  #cancelScheduledResize() {
    if (this.#resizeRaf) {
      cancelAnimationFrame(this.#resizeRaf);
      this.#resizeRaf = 0;
    }
    if (this.#resizeCalibrateTimer) {
      clearTimeout(this.#resizeCalibrateTimer);
      this.#resizeCalibrateTimer = null;
    }
  }

  /** Begin a new synced height anim; finalizes any in-flight targets first. */
  #beginHeightAnim() {
    this.#cancelScheduledResize();
    this.#cancelWinHeightAnim();
    this.#cancelHeightAnim(true);
  }

  /**
   * Height animation via svelte/motion tweened: each tick updates body height
   * and resize_panel so the window tracks content (no clip / double jump).
   * Caller must #beginHeightAnim() then prepare frames before calling this.
   */
  #runHeightAnim(
    items: HeightAnimItem[],
    durationMs: number,
    onDone?: () => void
  ) {
    const gen = this.#heightAnimGen;
    this.#heightAnimItems = items;
    const reduced = prefersReducedMotion() || durationMs <= 0;
    if (!items.length || reduced) {
      for (const it of items) {
        if (it.to <= 0) finishClose(it.el);
        else finishOpen(it.el);
      }
      this.#heightAnimItems = [];
      onDone?.();
      this.applyPanelResize();
      return;
    }

    let finished = false;
    const complete = () => {
      if (finished || gen !== this.#heightAnimGen) return;
      finished = true;
      this.#heightAnimating = false;
      if (this.#heightUnsub) {
        this.#heightUnsub();
        this.#heightUnsub = null;
      }
      this.#heightAnimItems = [];
      for (const it of items) {
        if (it.to <= 0) finishClose(it.el);
        else finishOpen(it.el);
      }
      onDone?.();
      this.applyPanelResize();
    };

    this.#heightAnimating = true;
    this.#heightUnsub = this.#heightProgress.subscribe((p) => {
      if (gen !== this.#heightAnimGen) return;
      for (const it of items) {
        const h = it.from + (it.to - it.from) * p;
        const opening = it.to > it.from;
        applyHeightFrame(it.el, h, opening ? p : 1 - p);
      }
      this.applyPanelResize();
      if (p >= 1) complete();
    });

    void this.#heightProgress.set(0, { duration: 0 }).then(() => {
      if (gen !== this.#heightAnimGen) return;
      return this.#heightProgress.set(1, {
        duration: durationMs,
        easing: cubicOut,
      });
    });
  }

  setToolExpanded(toolId: string, expanded: boolean) {
    if (expanded === this.isToolExpanded(toolId)) return;
    const el = this.#toolBodyEl(toolId);
    if (!el) {
      this.#writeToolExpanded(toolId, expanded);
      this.schedulePanelResize();
      return;
    }
    this.#beginHeightAnim();
    if (expanded) {
      this.#writeToolExpanded(toolId, true);
      const to = prepareOpenFrame(el);
      this.#runHeightAnim([{ el, from: 0, to }], HEIGHT_ANIM_MS);
    } else {
      const from = prepareCloseFrame(el);
      this.#writeToolExpanded(toolId, false);
      this.#runHeightAnim([{ el, from, to: 0 }], HEIGHT_ANIM_MS);
    }
  }

  isGroupCollapsed(name: string): boolean {
    return !!this.groupCollapsedMap[name];
  }

  setGroupCollapsed(name: string, collapsed: boolean) {
    if (collapsed === this.isGroupCollapsed(name)) return;
    const el = this.#groupBodyEl(name);
    if (!el) {
      this.#writeGroupCollapsed(name, collapsed);
      this.schedulePanelResize();
      return;
    }
    this.#beginHeightAnim();
    if (collapsed) {
      const from = prepareCloseFrame(el);
      this.#writeGroupCollapsed(name, true);
      this.#runHeightAnim([{ el, from, to: 0 }], HEIGHT_ANIM_MS);
    } else {
      this.#writeGroupCollapsed(name, false);
      const to = prepareOpenFrame(el);
      this.#runHeightAnim([{ el, from: 0, to }], HEIGHT_ANIM_MS);
    }
  }

  anyToolCollapsed(): boolean {
    return this.tools.some((t) => !this.isToolExpanded(t.id));
  }

  /** True if any group is collapsed or any tool card is collapsed. */
  anyCollapsed(): boolean {
    const groups = new Set(this.tools.map((t) => toolGroupName(t)));
    const anyGroup = [...groups].some((g) => this.isGroupCollapsed(g));
    return anyGroup || this.anyToolCollapsed();
  }

  /** Expand/collapse all groups and tool cards together. */
  setAllExpanded(expanded: boolean) {
    const groups = [...new Set(this.tools.map((t) => toolGroupName(t)))];
    const wasGroupCollapsed = Object.fromEntries(
      groups.map((g) => [g, this.isGroupCollapsed(g)])
    );
    const wasToolCollapsed = Object.fromEntries(
      this.tools.map((t) => [t.id, !this.isToolExpanded(t.id)])
    );

    for (const t of this.tools) {
      if (expanded) delete this.toolExpandedMap[t.id];
      else this.toolExpandedMap[t.id] = false;
    }
    if (expanded) {
      for (const g of groups) delete this.groupCollapsedMap[g];
    } else {
      for (const g of groups) this.groupCollapsedMap[g] = true;
    }
    saveJsonMap(LS_TOOL_EXPANDED, this.toolExpandedMap);
    saveJsonMap(LS_GROUP_COLLAPSED, this.groupCollapsedMap);
    this.toolExpandedMap = { ...this.toolExpandedMap };
    this.groupCollapsedMap = { ...this.groupCollapsedMap };
    this.bump();

    // Next frame: DOM class state is current; measure once, then rAF-sync resize.
    requestAnimationFrame(() => {
      this.#beginHeightAnim();
      const items: HeightAnimItem[] = [];
      if (expanded) {
        for (const t of this.tools) {
          const el = this.#toolBodyEl(t.id);
          if (!el) continue;
          const groupName = toolGroupName(t);
          if (wasToolCollapsed[t.id] && !wasGroupCollapsed[groupName]) {
            const to = prepareOpenFrame(el);
            if (to > 0) items.push({ el, from: 0, to });
          } else {
            snapExpanded(el);
          }
        }
        for (const g of groups) {
          if (!wasGroupCollapsed[g]) continue;
          const el = this.#groupBodyEl(g);
          if (!el) continue;
          const to = prepareOpenFrame(el);
          if (to > 0) items.push({ el, from: 0, to });
        }
      } else {
        // Animate open groups only (avoids nested tool+group double height).
        // Tools stay mounted until the group finishes so measured height is stable.
        for (const g of groups) {
          if (wasGroupCollapsed[g]) {
            snapCollapsed(this.#groupBodyEl(g));
            continue;
          }
          const el = this.#groupBodyEl(g);
          if (!el) continue;
          const from = prepareCloseFrame(el);
          if (from > 0) items.push({ el, from, to: 0 });
          else snapCollapsed(el);
        }
      }

      this.#runHeightAnim(items, HEIGHT_ANIM_ALL_MS, () => {
        if (!expanded) {
          for (const t of this.tools) snapCollapsed(this.#toolBodyEl(t.id));
          for (const g of groups) snapCollapsed(this.#groupBodyEl(g));
        }
      });
    });
  }

  /** @deprecated Prefer setAllExpanded — kept for tests/UI helpers. */
  setAllToolsExpanded(expanded: boolean) {
    this.setAllExpanded(expanded);
  }

  visibleTools(): Tool[] {
    const q = this.searchQuery.trim().toLowerCase();
    return this.tools.filter((t) => {
      if (!toolMatches(t, q)) return false;
      if (this.isGroupCollapsed(toolGroupName(t))) return false;
      return true;
    });
  }

  displayGroups(): ToolGroup[] {
    const q = this.searchQuery.trim().toLowerCase();
    const matched = this.tools.filter((t) => toolMatches(t, q));
    if (q && matched.length === 0) return [];
    return groupToolsInOrder(q ? matched : this.tools);
  }

  selectedToolId(): string | null {
    const visible = this.visibleTools();
    if (this.selectedIndex < 0 || this.selectedIndex >= visible.length) return null;
    return visible[this.selectedIndex].id;
  }

  currentFocusKey(): string | null {
    if (this.actionMatchList?.length) {
      return this.actionMatchList[this.actionMatchIndex]?.key || null;
    }
    const visible = this.visibleTools();
    if (!visible.length || this.selectedIndex < 0) return null;
    const tool = visible[this.selectedIndex];
    const targets = focusableActionTargets(tool);
    if (
      this.selectedActionIndex < 0 ||
      this.selectedActionIndex >= targets.length
    ) {
      return null;
    }
    return targets[this.selectedActionIndex].key;
  }

  syncSearchMode(opts: { resetAction?: boolean; immediate?: boolean } = {}) {
    const raw = this.searchQuery;
    const q = raw.trim();
    if (!q) {
      this.#searchGen += 1;
      this.#suggestGen += 1;
      this.#historyGen += 1;
      if (this.#searchTimer) clearTimeout(this.#searchTimer);
      this.#searchTimer = null;
      if (this.#suggestTimer) clearTimeout(this.#suggestTimer);
      this.#suggestTimer = null;
      if (this.#historyTimer) clearTimeout(this.#historyTimer);
      this.#historyTimer = null;
      this.searchFrozen = false;
      this.aiSuggestions = [];
      this.historySuggestions = [];
      this.clearGhost();
      this.applyActionMatches(null, opts);
      invoke("suggest_cancel").catch(() => {});
      return;
    }
    // Optimistic local ranking so UI tests / offline stay snappy.
    this.applyActionMatches(
      collectActionMatches(this.tools, q.toLowerCase(), (id) =>
        this.isToolExpanded(id)
      ),
      opts
    );
    this.updateGhost(raw);
    const delay = opts.immediate ? 0 : 100;
    const gen = ++this.#searchGen;
    if (this.#searchTimer) clearTimeout(this.#searchTimer);
    this.#searchTimer = setTimeout(() => {
      void this.#fetchBackendSearch(q, gen, opts);
      this.#scheduleAiSuggest(q, gen);
      this.#scheduleHistorySearch(q, gen);
    }, delay);
  }

  applyActionMatches(
    matches: ActionMatch[] | null,
    opts: { resetAction?: boolean } = {}
  ) {
    const prevActionMode = !!(this.actionMatchList && this.actionMatchList.length);
    // When frozen (user navigating), still allow AI rows to append without resetting focus.
    if (this.searchFrozen && this.actionMatchList?.length) {
      const existingKeys = new Set(this.actionMatchList.map((m) => m.key));
      const extras = [...(this.aiSuggestions || []), ...(this.historySuggestions || [])].filter(
        (m) => !existingKeys.has(m.key)
      );
      if (extras.length) {
        this.actionMatchList = [...this.actionMatchList, ...extras];
        this.schedulePanelResize();
      }
      return;
    }
    const merged = this.#mergeAiInto(matches);
    this.actionMatchList = merged;
    if (this.actionMatchList?.length) {
      if (
        this.actionMatchIndex < 0 ||
        this.actionMatchIndex >= this.actionMatchList.length
      ) {
        this.actionMatchIndex = 0;
      }
      const hit = this.actionMatchList[this.actionMatchIndex];
      const tool = this.tools.find((t) => t.id === hit.toolId);
      if (tool) {
        this.setGroupCollapsed(toolGroupName(tool), false);
        this.setToolExpanded(hit.toolId, true);
      } else if (hit.toolId) {
        this.setToolExpanded(hit.toolId, true);
      }
      const visible = this.visibleTools();
      this.selectedIndex = visible.findIndex((t) => t.id === hit.toolId);
      if (tool) {
        const targets = focusableActionTargets(tool);
        this.selectedActionIndex = targets.findIndex((t) => t.key === hit.key);
        if (this.selectedActionIndex < 0) this.selectedActionIndex = 0;
      }
    } else {
      this.actionMatchList = null;
      if (opts.resetAction || prevActionMode) {
        const visible = this.visibleTools();
        if (visible.length) {
          if (this.selectedIndex < 0 || this.selectedIndex >= visible.length) {
            this.selectedIndex = 0;
          }
          this.selectedActionIndex = defaultActionIndex(
            visible[this.selectedIndex],
            (id) => this.isToolExpanded(id)
          );
        }
      }
    }
    this.updateGhost(this.searchQuery);
    // Async search / AI rows change list height — remeasure after DOM paints.
    this.schedulePanelResize();
  }

  #mergeAiInto(matches: ActionMatch[] | null): ActionMatch[] | null {
    const base = matches ? [...matches] : [];
    const keys = new Set(base.map((m) => m.key));
    for (const ai of this.aiSuggestions) {
      if (!keys.has(ai.key)) {
        keys.add(ai.key);
        base.push(ai);
      }
    }
    for (const h of this.historySuggestions) {
      if (!keys.has(h.key)) {
        keys.add(h.key);
        base.push(h);
      }
    }
    return base.length ? base : null;
  }

  async #fetchBackendSearch(
    query: string,
    gen: number,
    opts: { resetAction?: boolean } = {}
  ) {
    try {
      const hits = (await invoke<
        Array<{
          toolId: string;
          toolName?: string;
          actionId: string;
          modelId?: string | null;
          label: string;
          score?: number;
          matchKind?: string;
        }>
      >("search_tools", { query, limit: 40 })) as unknown;
      if (gen !== this.#searchGen) return;
      if (!Array.isArray(hits)) return;
      const mapped: ActionMatch[] = hits.map((h) => {
        const tool = this.tools.find((t) => t.id === h.toolId);
        const model = h.modelId || undefined;
        const kind = model ? "model" : "action";
        const key = model ? `start:${model}` : h.actionId;
        return {
          toolId: h.toolId,
          toolName: h.toolName || tool?.name || h.toolId,
          iconUrl: tool?.icon_url || null,
          iconGlyph: tool?.icon_glyph || null,
          actionId: h.actionId,
          model,
          label: h.label,
          key,
          kind,
          score: h.score,
          pinned: !!tool?.pinned,
          usageScore: Number(tool?.usage_score) || 0,
          statusKind: tool
            ? statusClass(tool.status?.kind, tool.status)
            : undefined,
          statusText: tool ? shortStatus(tool) : undefined,
          source: "index" as const,
        };
      });
      this.applyActionMatches(mapped.length ? mapped : null, opts);
      this.bump();
    } catch {
      // Keep optimistic local matches.
    }
  }

  #scheduleAiSuggest(query: string, searchGen: number) {
    if (this.#suggestTimer) clearTimeout(this.#suggestTimer);
    const q = query.trim();
    if (!q) {
      this.aiSuggestions = [];
      return;
    }
    const weak =
      !(this.actionMatchList && this.actionMatchList.length) ||
      looksLikeNaturalLanguage(q);
    if (!weak) return;
    const gen = ++this.#suggestGen;
    this.#suggestTimer = setTimeout(() => {
      void this.#fetchAiSuggestions(q, gen, searchGen);
    }, 350);
  }

  #scheduleHistorySearch(query: string, searchGen: number) {
    if (this.#historyTimer) clearTimeout(this.#historyTimer);
    const q = query.trim();
    if (!q) {
      this.historySuggestions = [];
      return;
    }
    // Plan P2: NL or empty local index → append a few history hits.
    const emptyLocal = !(this.actionMatchList && this.actionMatchList.length);
    if (!emptyLocal && !looksLikeNaturalLanguage(q)) {
      this.historySuggestions = [];
      return;
    }
    const gen = ++this.#historyGen;
    this.#historyTimer = setTimeout(() => {
      void this.#fetchHistorySuggestions(q, gen, searchGen);
    }, 280);
  }

  async #fetchHistorySuggestions(query: string, gen: number, searchGen: number) {
    try {
      const res = (await invoke<{
        items?: Array<{
          toolId?: string;
          tool_id?: string;
          toolName?: string;
          actionId?: string;
          action_id?: string;
          actionLabel?: string;
          model?: string;
          score?: number;
          matchKind?: string;
          occurrences?: number;
        }>;
      }>("search_history", { query, limit: 3 })) as unknown;
      if (gen !== this.#historyGen || searchGen !== this.#searchGen) return;
      const rawItems = (res as { items?: unknown } | null)?.items;
      const items = Array.isArray(rawItems) ? rawItems : [];
      const mapped: ActionMatch[] = [];
      for (const row of items) {
        const h = row as {
          toolId?: string;
          tool_id?: string;
          toolName?: string;
          actionId?: string;
          action_id?: string;
          actionLabel?: string;
          model?: string;
          score?: number;
          occurrences?: number;
        };
        const toolId = h.toolId || h.tool_id || "";
        const actionId = h.actionId || h.action_id || "";
        if (!toolId || !actionId) continue;
        const tool = this.tools.find((t) => t.id === toolId);
        const name = h.toolName || tool?.name || toolId;
        const labelBase = h.actionLabel || `${name} / ${actionId}`;
        const occ =
          h.occurrences && h.occurrences > 1 ? ` ×${h.occurrences}` : "";
        mapped.push({
          toolId,
          toolName: name,
          iconUrl: tool?.icon_url || null,
          iconGlyph: tool?.icon_glyph || null,
          actionId,
          model: h.model || undefined,
          label: `重跑：${labelBase}${occ}`,
          key: `history:${toolId}:${actionId}:${h.model || ""}`,
          kind: "history",
          score: (h.score || 0) * 100,
          statusText: "历史",
          statusKind: "history",
          source: "history",
        });
      }
      this.historySuggestions = mapped;
      const isExtra = (m: ActionMatch) =>
        m.source === "ai" || m.source === "semantic" || m.source === "history";
      if (!this.searchFrozen) {
        const local = collectActionMatches(this.tools, query.toLowerCase(), (id) =>
          this.isToolExpanded(id)
        );
        const base =
          this.actionMatchList?.filter((m) => !isExtra(m)) || local;
        this.applyActionMatches(base, {});
        this.bump();
      } else if (mapped.length) {
        this.applyActionMatches(
          this.actionMatchList?.filter((m) => m.source !== "history") || null,
          {}
        );
        this.bump();
      }
    } catch {
      // Ollama/lexical/IPC failure — silent; History tab still works.
      this.historySuggestions = [];
    }
  }

  async #fetchAiSuggestions(query: string, gen: number, searchGen: number) {
    try {
      const rows = (await invoke<
        Array<{
          kind: string;
          toolId?: string;
          actionId?: string;
          modelId?: string;
          args?: unknown;
          label: string;
          reason?: string;
          confidence?: number;
          source?: string;
        }>
      >("suggest_tools", { query })) as unknown;
      if (gen !== this.#suggestGen || searchGen !== this.#searchGen) return;
      if (!Array.isArray(rows)) return;
      this.aiSuggestions = rows.flatMap((r) => {
        const kind = (r.kind || "").toLowerCase();
        const src =
          r.source === "semantic" ? ("semantic" as const) : ("ai" as const);
        const reason =
          r.reason || (src === "semantic" ? "本地语义" : "AI 建议");
        const score = (r.confidence || 0) * 100;
        if (kind === "create_tool") {
          const prompt = (r.label && r.label.trim()) || query;
          return [
            {
              toolId: "",
              toolName: "创建工具",
              actionId: "__create_tool__",
              label: r.label || `用 AI 创建「${query}」`,
              key: `ai:create:${prompt}`,
              kind: "create_tool",
              score,
              statusText: reason,
              statusKind: "ai",
              source: "ai" as const,
              createPrompt: prompt,
            } satisfies ActionMatch,
          ];
        }
        if (
          (kind === "run_action" || kind === "fill_args") &&
          r.toolId &&
          r.actionId
        ) {
          const tool = this.tools.find((t) => t.id === r.toolId);
          const model = r.modelId || undefined;
          const argsHint =
            kind === "fill_args" && r.args != null
              ? typeof r.args === "string"
                ? r.args
                : JSON.stringify(r.args)
              : undefined;
          const label =
            kind === "fill_args" && argsHint
              ? `${r.label}（参数提示）`
              : r.label;
          return [
            {
              toolId: r.toolId,
              toolName: tool?.name || r.toolId,
              iconUrl: tool?.icon_url || null,
              iconGlyph: tool?.icon_glyph || null,
              actionId: r.actionId,
              model,
              label,
              key: `${src}:${kind}:${r.toolId}:${r.actionId}:${model || ""}`,
              kind:
                src === "semantic"
                  ? "ai_suggest"
                  : kind === "fill_args"
                    ? "fill_args"
                    : "ai_suggest",
              score,
              statusText: argsHint ? `${reason} · ${argsHint}` : reason,
              statusKind: src === "semantic" ? "semantic" : "ai",
              source: src,
              argsHint,
            } satisfies ActionMatch,
          ];
        }
        return [];
      });
      const isSuggestRow = (m: ActionMatch) =>
        m.source === "ai" || m.source === "semantic";
      if (!this.searchFrozen) {
        const local = collectActionMatches(this.tools, query.toLowerCase(), (id) =>
          this.isToolExpanded(id)
        );
        // Prefer current backend list if present; drop prior suggest rows before merge
        // (keep history rows via historySuggestions merge).
        const base =
          this.actionMatchList?.filter(
            (m) => !isSuggestRow(m) && m.source !== "history"
          ) || local;
        this.applyActionMatches(base, {});
        this.bump();
      } else if (this.aiSuggestions.length) {
        // Frozen: append suggest rows without resetting focus.
        this.applyActionMatches(
          this.actionMatchList?.filter((m) => !isSuggestRow(m)) || null,
          {}
        );
        this.bump();
      }
    } catch {
      // Splash down / feature off / prompt missing — silent in UI.
    }
  }

  clearGhost() {
    this.ghostSuffix = "";
    this.ghostKind = null;
  }

  updateGhost(rawQuery: string) {
    const q = rawQuery;
    if (!q || /\s$/.test(q)) {
      this.clearGhost();
      return;
    }
    const needle = q.toLowerCase();
    // History prefix first.
    const hist = loadSearchHistory().find(
      (h) => h.toLowerCase().startsWith(needle) && h.length > q.length
    );
    if (hist) {
      this.ghostSuffix = hist.slice(q.length);
      this.ghostKind = "history";
      return;
    }
    const hits = this.actionMatchList || [];
    const best = hits.find((h) => {
      const label = (h.label || "").toLowerCase();
      const name = (h.toolName || "").toLowerCase();
      return (
        (label.startsWith(needle) && label.length > needle.length) ||
        (name.startsWith(needle) && name.length > needle.length)
      );
    });
    if (best) {
      const label = best.label || best.toolName || "";
      const src = label.toLowerCase().startsWith(needle) ? label : best.toolName || label;
      this.ghostSuffix = src.slice(q.length);
      this.ghostKind = "match";
      return;
    }
    if (looksLikeNaturalLanguage(q) || hits.length === 0) {
      this.ghostSuffix = " · 用 AI 创建工具…";
      this.ghostKind = "ai_create";
      return;
    }
    this.clearGhost();
  }

  acceptGhost(): boolean {
    if (!this.ghostSuffix || !this.ghostKind) return false;
    if (this.ghostKind === "ai_create") {
      return true; // App.svelte routes to create tab
    }
    this.searchQuery = this.searchQuery + this.ghostSuffix;
    if (this.#searchEl) this.#searchEl.value = this.searchQuery;
    this.clearGhost();
    this.syncSearchMode({ resetAction: true, immediate: true });
    this.bump();
    return true;
  }

  recordSearchHistory(query: string) {
    const q = query.trim();
    if (!q || q.length < 2) return;
    pushSearchHistory(q);
  }

  recordActionHistory(toolId: string, actionId: string, model?: string) {
    const label = this.shortActionLabel(toolId, actionId, model);
    pushActionHistory({ toolId, actionId, label, model });
  }

  clampSelectedIndex() {
    const n = this.visibleTools().length;
    if (n === 0) {
      this.selectedIndex = -1;
      this.selectedActionIndex = -1;
      return;
    }
    if (this.selectedIndex < 0) this.selectedIndex = 0;
    if (this.selectedIndex >= n) this.selectedIndex = n - 1;
    const tool = this.visibleTools()[this.selectedIndex];
    const targets = focusableActionTargets(tool);
    if (!targets.length) {
      this.selectedActionIndex = -1;
      return;
    }
    if (this.selectedActionIndex < 0) {
      this.selectedActionIndex = this.isToolExpanded(tool.id)
        ? defaultActionIndex(tool, (id) => this.isToolExpanded(id))
        : Math.max(
            0,
            targets.findIndex((t) => t.kind === "log")
          );
    }
    if (this.selectedActionIndex >= targets.length) {
      this.selectedActionIndex = targets.length - 1;
    }
  }

  applyTools(incoming: Tool[], { reorder = false }: { reorder?: boolean } = {}) {
    if (reorder) this.forceReorder = true;
    if (
      this.sessionOrder &&
      this.tools.length &&
      !sameIdSet(this.tools, incoming)
    ) {
      this.forceReorder = true;
    }
    const result = applySessionOrder(
      incoming,
      this.sessionOrder,
      this.forceReorder,
      reorder
    );
    this.tools = result.ordered;
    this.sessionOrder = result.sessionOrder;
    this.forceReorder = result.forceReorder;
    this.syncSearchMode();
    this.clampSelectedIndex();
    this.bump();
    this.schedulePanelResize();
  }

  moveSelection(delta: number) {
    if (this.actionMatchList?.length) {
      const n = this.actionMatchList.length;
      this.actionMatchIndex = (this.actionMatchIndex + delta + n) % n;
      this.searchFrozen = true;
      const hit = this.actionMatchList[this.actionMatchIndex];
      if (hit?.toolId) {
        const tool = this.tools.find((t) => t.id === hit.toolId);
        if (tool) {
          this.setGroupCollapsed(toolGroupName(tool), false);
          this.setToolExpanded(hit.toolId, true);
          const visible = this.visibleTools();
          this.selectedIndex = visible.findIndex((t) => t.id === hit.toolId);
          const targets = focusableActionTargets(tool);
          this.selectedActionIndex = targets.findIndex((t) => t.key === hit.key);
          if (this.selectedActionIndex < 0) this.selectedActionIndex = 0;
        }
      }
      this.bump();
      queueMicrotask(() => this.scrollSelectedIntoView());
      return;
    }
    const n = this.visibleTools().length;
    if (n === 0) {
      this.selectedIndex = -1;
      return;
    }
    if (this.selectedIndex < 0) {
      this.selectedIndex = delta > 0 ? 0 : n - 1;
    } else {
      this.selectedIndex = (this.selectedIndex + delta + n) % n;
    }
    const tool = this.visibleTools()[this.selectedIndex];
    this.selectedActionIndex = this.isToolExpanded(tool.id)
      ? defaultActionIndex(tool, (id) => this.isToolExpanded(id))
      : 0;
    this.bump();
    queueMicrotask(() => this.scrollSelectedIntoView());
  }

  moveActionSelection(delta: number) {
    if (this.actionMatchList?.length) {
      this.moveSelection(delta);
      return;
    }
    const visible = this.visibleTools();
    if (!visible.length) return;
    this.clampSelectedIndex();
    const tool = visible[this.selectedIndex];
    if (!this.isToolExpanded(tool.id) && delta > 0) {
      this.setToolExpanded(tool.id, true);
      this.selectedActionIndex = defaultActionIndex(tool, (id) =>
        this.isToolExpanded(id)
      );
      this.bump();
      return;
    }
    const targets = focusableActionTargets(tool);
    if (!targets.length) return;
    if (this.selectedActionIndex < 0) this.selectedActionIndex = 0;
    this.selectedActionIndex =
      (this.selectedActionIndex + delta + targets.length) % targets.length;
    this.bump();
    queueMicrotask(() => this.scrollSelectedIntoView());
  }

  toggleSelectedToolExpanded() {
    const visible = this.visibleTools();
    if (!visible.length || this.selectedIndex < 0) return;
    const tool = visible[this.selectedIndex];
    const next = !this.isToolExpanded(tool.id);
    this.setToolExpanded(tool.id, next);
    this.selectedActionIndex = next
      ? defaultActionIndex(tool, (id) => this.isToolExpanded(id))
      : 0;
  }

  scrollSelectedIntoView() {
    const root = this.#listEl;
    if (!root) return;
    const focused =
      root.querySelector(".kb-focused") ||
      root.querySelector(".tool.kb-selected") ||
      root.querySelector('[data-testid="tool-card"].kb-selected');
    if (focused && focused instanceof HTMLElement) {
      scrollRowIntoView(focused);
    }
  }

  setSearch(q: string) {
    this.searchQuery = q;
    this.selectedIndex = 0;
    this.actionMatchIndex = 0;
    this.searchFrozen = false;
    this.aiSuggestions = [];
    if (this.#searchEl) this.#searchEl.value = q;
    this.syncSearchMode({ resetAction: true, immediate: true });
    this.bump();
    this.schedulePanelResize();
  }

  async refresh() {
    if (this.#refreshInFlight) return this.#refreshInFlight;
    this.#refreshInFlight = (async () => {
      try {
        const tools = (await invoke<Tool[]>("list_tools")) || [];
        for (const tool of tools) {
          if (this.loading.has(tool.id)) tool.busy = true;
        }
        this.applyTools(tools);
        const modelCount = tools.reduce((n, t) => n + (t.models?.length || 0), 0);
        const pinnedN = tools.filter((t) => t.pinned).length;
        const busyN = this.loading.size;
        const filterNote = this.searchQuery.trim()
          ? ` · 过滤 ${this.visibleTools().length}/${tools.length}`
          : "";
        this.footerNote =
          busyN > 0
            ? `${tools.length} 工具 · ${pinnedN} 收藏 · 执行中…${filterNote}`
            : `${tools.length} 工具 · ${pinnedN} 收藏 · ${modelCount} 模型${filterNote}`;
      } catch (err) {
        if (!this.tools.length) {
          this.footerNote = `加载失败：${err}`;
        }
      } finally {
        this.#refreshInFlight = null;
      }
    })();
    return this.#refreshInFlight;
  }

  showToast(message: string, { error = false, ms = 2800 } = {}) {
    const text = String(message || "").trim();
    if (!text) return;
    this.toast = {
      message: text.length > 120 ? `${text.slice(0, 117)}…` : text,
      error,
    };
    this.schedulePanelResize();
    if (this.#toastTimer) clearTimeout(this.#toastTimer);
    this.#toastTimer = setTimeout(() => {
      this.toast = null;
      this.#toastTimer = null;
      this.schedulePanelResize();
    }, ms);
  }

  shortActionLabel(toolId: string, actionId: string, model?: string) {
    const tool = this.tools.find((t) => t.id === toolId);
    if (model) {
      const m = (tool?.models || []).find((x) => x.id === model);
      return m?.label || model;
    }
    const action = (tool?.actions || []).find((a) => a.id === actionId);
    return action?.label || actionId;
  }

  actionNeedsConfirm(toolId: string, actionId: string, model?: string) {
    const tool = this.tools.find((t) => t.id === toolId);
    const action = (tool?.actions || []).find((a) => a.id === actionId);
    if (action?.requires_confirm || action?.confirm) return true;
    if (model) return false;
    if (tool?.dangerous_permissions && !tool?.permissions_acked) return true;
    return false;
  }

  async openLog(path: string | null | undefined) {
    if (!path) return;
    try {
      await invoke("open_path", { path });
    } catch (err) {
      this.footerNote = `打开日志失败：${err}`;
    }
  }

  async onAction(toolId: string, actionId: string, model?: string) {
    if (!toolId || actionId === "__create_tool__") return;
    if (this.loading.has(toolId)) return;
    let confirmed = false;
    if (!model && this.actionNeedsConfirm(toolId, actionId, model)) {
      const tool = this.tools.find((t) => t.id === toolId);
      const label = this.shortActionLabel(toolId, actionId, model);
      const perms = (tool?.permissions || []).join(", ");
      const danger =
        tool?.dangerous_permissions && !tool?.permissions_acked
          ? `\n\n此脚本声明了危险权限：${perms || "allow_all/write/run"}`
          : "";
      const ok = window.confirm(`确认执行「${label}」？${danger}`);
      if (!ok) return;
      confirmed = true;
    } else {
      confirmed = true;
    }
    const key = model ? `start:${model}` : actionId;
    const nextLoading = new Map(this.loading);
    nextLoading.set(toolId, key);
    this.loading = nextLoading;
    const nextErrors = new Map(this.errors);
    nextErrors.delete(toolId);
    this.errors = nextErrors;
    if (this.tools.length) {
      this.applyTools(
        this.tools.map((t) =>
          t.id === toolId ? { ...t, busy: true } : { ...t }
        )
      );
    }
    this.refresh();
    try {
      const args: Record<string, unknown> = { toolId, actionId, confirmed };
      if (model) args.model = model;
      const result = (await invoke("run_tool_action", args)) as {
        message?: string;
      };
      const errs = new Map(this.errors);
      errs.delete(toolId);
      this.errors = errs;
      const label = this.shortActionLabel(toolId, actionId, model);
      const msg =
        (result?.message && String(result.message).trim()) || `已执行：${label}`;
      const toastMsg =
        msg === "ok" || msg.length > 80 ? `已执行：${label}` : msg;
      this.showToast(toastMsg, { error: false });
      this.recordActionHistory(toolId, actionId, model);
      if (this.searchQuery.trim()) this.recordSearchHistory(this.searchQuery);
    } catch (err) {
      const errs = new Map(this.errors);
      errs.set(toolId, String(err));
      this.errors = errs;
      this.showToast(String(err), { error: true, ms: 4500 });
    } finally {
      const next = new Map(this.loading);
      next.delete(toolId);
      this.loading = next;
      await this.refresh();
    }
  }

  async onTogglePin(toolId: string) {
    const tool = this.tools.find((t) => t.id === toolId);
    try {
      const tools = tool?.pinned
        ? await invoke<Tool[]>("unpin_tool", { toolId })
        : await invoke<Tool[]>("pin_tool", { toolId });
      for (const t of tools) {
        if (this.loading.has(t.id)) t.busy = true;
      }
      this.applyTools(tools, { reorder: true });
    } catch (err) {
      const errs = new Map(this.errors);
      errs.set(toolId, String(err));
      this.errors = errs;
      this.bump();
    }
  }

  async onMovePin(toolId: string, direction: string) {
    try {
      const tools = await invoke<Tool[]>("move_pinned_tool", {
        toolId,
        direction,
      });
      for (const t of tools) {
        if (this.loading.has(t.id)) t.busy = true;
      }
      this.applyTools(tools, { reorder: true });
    } catch (err) {
      const errs = new Map(this.errors);
      errs.set(toolId, String(err));
      this.errors = errs;
      this.bump();
    }
  }

  runSelectedAction() {
    if (this.actionMatchList?.length) {
      const hit = this.actionMatchList[this.actionMatchIndex];
      if (!hit) return;
      this.setToolExpanded(hit.toolId, true);
      void this.onAction(hit.toolId, hit.actionId, hit.model);
      return;
    }
    const visible = this.visibleTools();
    if (!visible.length) return;
    this.clampSelectedIndex();
    const tool =
      this.selectedIndex >= 0 && this.selectedIndex < visible.length
        ? visible[this.selectedIndex]
        : visible[0];
    if (!tool) return;
    if (!this.isToolExpanded(tool.id)) {
      const targets = focusableActionTargets(tool);
      const t =
        this.selectedActionIndex >= 0 &&
        this.selectedActionIndex < targets.length
          ? targets[this.selectedActionIndex]
          : null;
      if (t?.kind === "log") {
        void this.openLog(tool.log_path);
        return;
      }
      const def = defaultAction(tool);
      if (!def) return;
      void this.onAction(tool.id, def.actionId, def.model);
      return;
    }
    const targets = focusableActionTargets(tool);
    if (!targets.length) {
      const def = defaultAction(tool);
      if (!def) return;
      void this.onAction(tool.id, def.actionId, def.model);
      return;
    }
    const idx =
      this.selectedActionIndex >= 0 &&
      this.selectedActionIndex < targets.length
        ? this.selectedActionIndex
        : defaultActionIndex(tool, (id) => this.isToolExpanded(id));
    const t = targets[idx];
    if (!t) return;
    if (t.kind === "log") {
      void this.openLog(tool.log_path);
      return;
    }
    void this.onAction(tool.id, t.actionId, t.model);
  }

  onPanelKeydown(ev: KeyboardEvent) {
    const searchInput = this.#searchEl;
    const inSearch =
      !!searchInput &&
      (document.activeElement === searchInput || ev.target === searchInput);
    const onNativeControl =
      !inSearch &&
      ev.target instanceof HTMLElement &&
      (ev.target.tagName === "BUTTON" || ev.target.tagName === "A");

    if (ev.key === "ArrowDown") {
      ev.preventDefault();
      this.moveSelection(1);
      return;
    }
    if (ev.key === "ArrowUp") {
      ev.preventDefault();
      this.moveSelection(-1);
      return;
    }
    if (ev.key === " " || ev.code === "Space") {
      if (onNativeControl) return;
      if (inSearch) return;
      ev.preventDefault();
      this.toggleSelectedToolExpanded();
      return;
    }
    if (ev.key === "ArrowRight") {
      if (inSearch) return;
      ev.preventDefault();
      this.moveActionSelection(1);
      return;
    }
    if (ev.key === "ArrowLeft") {
      if (inSearch) return;
      ev.preventDefault();
      this.moveActionSelection(-1);
      return;
    }
    if (ev.key === "Tab" && !ev.shiftKey) {
      ev.preventDefault();
      this.moveActionSelection(1);
      return;
    }
    if (ev.key === "Tab" && ev.shiftKey) {
      ev.preventDefault();
      this.moveActionSelection(-1);
      return;
    }
    if (ev.key === "Enter") {
      if (onNativeControl) return;
      ev.preventDefault();
      const q = this.searchQuery.trim();
      if (q && this.displayGroups().length === 0 && this.tools.length > 0) {
        void this.openCreatorWithQuery(q);
        return;
      }
      this.runSelectedAction();
      return;
    }
    if (ev.key === "Escape") {
      ev.preventDefault();
      if (searchInput?.value) {
        searchInput.value = "";
        this.searchQuery = "";
        this.actionMatchList = null;
        this.selectedIndex = 0;
        this.selectedActionIndex = 0;
        this.bump();
        this.schedulePanelResize();
      } else if (typeof window.__TAURI__?.core?.invoke === "function") {
        this.sessionOrder = null;
        this.forceReorder = true;
        invoke("hide_panel").catch(() => {});
      }
    }
  }

  measurePanelHeight(): number {
    // Sum visible chrome + intrinsic content height (not flex-stretched viewport).
    // Walk constrained overflow/flex children so create/history aren't clipped to
    // the current window size. Native resize_panel clamps to ~70% of the monitor —
    // do not add a smaller artificial cap here.
    const contentHeight = (
      el: HTMLElement | null,
      cap = Infinity,
      depth = 0
    ): number => {
      if (!el || getComputedStyle(el).display === "none") return 0;
      const style = getComputedStyle(el);
      const pad =
        (parseFloat(style.paddingTop) || 0) +
        (parseFloat(style.paddingBottom) || 0);
      const gap = parseFloat(style.rowGap || style.gap) || 0;
      const kids = [...el.children].filter((c) => {
        return getComputedStyle(c).display !== "none";
      }) as HTMLElement[];
      if (kids.length === 0) {
        // Flex/overflow boxes stretch to the window — don't treat that as content.
        const oy = style.overflowY;
        const flexy = (parseFloat(style.flexGrow) || 0) > 0 || style.minHeight === "0px";
        if (flexy || oy === "auto" || oy === "scroll" || oy === "hidden") {
          return Math.min(pad, cap);
        }
        return Math.min(el.offsetHeight || el.scrollHeight || 0, cap);
      }
      let h = pad;
      kids.forEach((c, i) => {
        const cs = getComputedStyle(c);
        const oy = cs.overflowY;
        // offsetHeight excludes margins; flex layouts still reserve them.
        const mt = parseFloat(cs.marginTop) || 0;
        const mb = parseFloat(cs.marginBottom) || 0;
        const constrained =
          depth < 8 &&
          c.children.length > 0 &&
          (oy === "auto" ||
            oy === "scroll" ||
            oy === "hidden" ||
            cs.overflow === "auto" ||
            cs.minHeight === "0px" ||
            cs.height === "100%" ||
            (parseFloat(cs.flexGrow) || 0) > 0);
        let ch = c.offsetHeight;
        if (constrained) {
          // Prefer intrinsic kids; scrollHeight of a flex-filled pane is the window, not content.
          const inner = contentHeight(c, Infinity, depth + 1);
          ch = inner > 0 ? inner : Math.min(c.scrollHeight || 0, c.offsetHeight || 0);
        } else if ((c.scrollHeight || 0) > ch + 2 && c.children.length > 0 && depth < 8) {
          ch = Math.max(ch, contentHeight(c, Infinity, depth + 1));
        } else if (!constrained && (c.scrollHeight || 0) > ch + 2) {
          // Leaf / non-flex content (empty copy, CTA): prefer scrollHeight over clipped offset.
          ch = Math.max(ch, c.scrollHeight || 0);
        }
        h += ch + mt + mb;
        if (i > 0) h += gap;
      });
      return Math.min(h, cap);
    };

    const search = document.querySelector(".search-hero, .search-row") as HTMLElement | null;
    const hints = document.querySelector(".spotlight-hints") as HTMLElement | null;
    const tabs = document.querySelector(".tab-bar") as HTMLElement | null;
    const footer = document.querySelector(".footer") as HTMLElement | null;
    const results = document.querySelector(
      '[data-testid="action-results"]'
    ) as HTMLElement | null;
    const bodyWrap = document.querySelector(
      '[data-testid="spotlight-body"]'
    ) as HTMLElement | null;
    const list = this.#listEl;
    const pane = document.querySelector(
      ".tab-pane:not([hidden]), [data-testid='create-pane'], [data-testid='history-pane']"
    ) as HTMLElement | null;

    const chrome =
      (search?.offsetHeight || 0) +
      (hints && getComputedStyle(hints).display !== "none"
        ? hints.offsetHeight
        : 0) +
      (tabs && getComputedStyle(tabs).display !== "none" ? tabs.offsetHeight : 0) +
      (footer && getComputedStyle(footer).display !== "none"
        ? footer.offsetHeight
        : 0);

    let body = 0;
    if (results && getComputedStyle(results).display !== "none") {
      // Prefer intrinsic row stack — avoid flex-stretched scrollHeight from a tall window.
      const byKids = contentHeight(results);
      body = byKids > 0 ? byKids : results.scrollHeight || 0;
    } else if (list && getComputedStyle(list).display !== "none") {
      // Always prefer intrinsic kids (empty/CTA/groups) — never flex-stretched list box.
      const byKids = contentHeight(list);
      body = byKids > 0 ? byKids : Math.max(list.scrollHeight || 0, 0);
    } else if (pane && getComputedStyle(pane).display !== "none") {
      const creatorShell = pane.querySelector(".creator-shell") as HTMLElement | null;
      const historyTab = pane.querySelector(".history-tab") as HTMLElement | null;
      const root = creatorShell || historyTab || pane;
      // Prefer intrinsic kids height. Avoid max(scrollHeight) — a flex-filled
      // chat-pane used to stretch to the window and inflate running views.
      const byKids = contentHeight(root);
      body = byKids > 0 ? byKids : root.scrollHeight || 0;
    }

    let bodyFrame = 0;
    if (bodyWrap && getComputedStyle(bodyWrap).display !== "none") {
      const st = getComputedStyle(bodyWrap);
      bodyFrame =
        (parseFloat(st.marginTop) || 0) +
        (parseFloat(st.marginBottom) || 0) +
        (parseFloat(st.paddingTop) || 0) +
        (parseFloat(st.paddingBottom) || 0) +
        (parseFloat(st.borderTopWidth) || 0) +
        (parseFloat(st.borderBottomWidth) || 0);
    }

    const raw = Math.ceil(chrome + body + bodyFrame);
    // Collapsed capsule-only ≈ 8+44+8; expanded includes body margin/padding.
    return Math.max(60, raw);
  }

  /** Hold current window height until real tab content is measured (no empty/loading shrink). */
  beginTabHeightHold() {
    const cur = Math.max(
      this.#winCurrent || 0,
      this.#lastAppliedHeight || 0,
      this.#winAnimating ? this.#winTo : 0
    );
    if (cur > 0) this.#resizeFloor = Math.max(this.#resizeFloor, cur);
  }

  clearTabHeightHold() {
    this.#resizeFloor = 0;
  }

  /** Watch content boxes so async loads (history/AI/create) remasure the window. */
  setResizeObservationTargets(els: Array<Element | null | undefined>) {
    if (typeof ResizeObserver === "undefined") return;
    if (!this.#contentRo) {
      this.#contentRo = new ResizeObserver(() => {
        if (this.#ignoreContentRo || this.#heightAnimating) return;
        const next = this.measurePanelHeight();
        // During window tween compare against target, not the in-between height.
        const baseline = this.#winAnimating ? this.#winTo : this.#lastAppliedHeight;
        if (Math.abs(next - baseline) < 2) return;
        // Under a tab hold, only grow — never chase a temporary empty/loading shrink.
        if (this.#resizeFloor > 0 && next + 2 < this.#resizeFloor) return;
        this.schedulePanelResize({
          allowShrink: this.#resizeFloor <= 0,
          skipCalibrate: this.#resizeFloor > 0,
        });
      });
    }
    const next = new Set(
      els.filter((el): el is Element => !!el && el instanceof Element)
    );
    for (const el of this.#observedEls) {
      if (!next.has(el)) {
        try {
          this.#contentRo.unobserve(el);
        } catch {
          /* ignore */
        }
      }
    }
    for (const el of next) {
      if (!this.#observedEls.has(el)) {
        try {
          this.#contentRo.observe(el);
        } catch {
          /* ignore */
        }
      }
    }
    this.#observedEls = next;
  }

  clearResizeObservation() {
    this.#contentRo?.disconnect();
    this.#contentRo = null;
    this.#observedEls = new Set();
  }

  /** Instant window height (tool expand ticks, reduced-motion, prepare/reveal). */
  #setWindowHeight(height: number) {
    if (height === this.#lastAppliedHeight && this.#lastAppliedHeight > 0) {
      return;
    }
    this.#lastAppliedHeight = height;
    this.#winCurrent = height;
    this.#ignoreContentRo = true;
    const syncLog = (payload: Record<string, unknown>) => {
      this.lastResizePanel = payload as { height: number };
      try {
        window.__QUICKBAR_ON_RESIZE_PANEL__?.(payload as { height: number });
      } catch {
        /* ignore */
      }
    };
    syncLog({ height, anchorTop: true });
    try {
      if (window.__TAURI__?.core?.invoke) {
        void invoke<{
          height?: number;
          x?: number;
          y?: number;
          anchorTop?: boolean;
        }>("resize_panel", { height })
          .then((res) => {
            if (res && typeof res === "object") {
              syncLog({
                height: res.height ?? height,
                x: res.x,
                y: res.y,
                anchorTop: res.anchorTop !== false,
              });
            }
          })
          .catch(() => {
            /* headless / deny */
          })
          .finally(() => {
            queueMicrotask(() => {
              this.#ignoreContentRo = false;
            });
          });
      } else {
        queueMicrotask(() => {
          this.#ignoreContentRo = false;
        });
      }
    } catch {
      this.#ignoreContentRo = false;
    }
  }

  applyPanelResize() {
    this.#cancelWinHeightAnim();
    this.#setWindowHeight(this.measurePanelHeight());
  }

  /** Tween window height to target; redirectable if a new target arrives mid-flight. */
  #animateWindowTo(target: number) {
    let to = Math.round(target);
    if (this.#resizeFloor > 0) to = Math.max(to, this.#resizeFloor);
    const from = this.#winAnimating ? this.#winCurrent : this.#lastAppliedHeight || to;
    const delta = Math.abs(to - from);
    if (prefersReducedMotion() || delta < 4 || from <= 0) {
      this.#cancelWinHeightAnim();
      this.#setWindowHeight(to);
      if (this.#resizeFloor > 0 && to + 2 >= this.#resizeFloor) this.#resizeFloor = 0;
      return;
    }
    if (this.#winAnimating && Math.abs(to - this.#winTo) < 2) {
      return;
    }
    // Redirect mid-flight from the live height — never restart via an old midpoint.
    const duration =
      delta > 80
        ? WINDOW_HEIGHT_ANIM_MS
        : delta > 24
          ? Math.round((WINDOW_HEIGHT_ANIM_MS + WINDOW_HEIGHT_ANIM_SHORT_MS) / 2)
          : WINDOW_HEIGHT_ANIM_SHORT_MS;

    this.#cancelWinHeightAnim();
    const gen = this.#winAnimGen;
    this.#winFrom = from;
    this.#winTo = to;
    this.#winCurrent = from;
    this.#winAnimating = true;

    this.#winUnsub = this.#winProgress.subscribe((p) => {
      if (gen !== this.#winAnimGen) return;
      const h = Math.round(this.#winFrom + (this.#winTo - this.#winFrom) * p);
      this.#winCurrent = h;
      this.#setWindowHeight(h);
      if (p >= 1) {
        this.#winAnimating = false;
        if (this.#winUnsub) {
          this.#winUnsub();
          this.#winUnsub = null;
        }
        // Content may grow during the tween; never reverse-shrink at settle (avoids bounce).
        const finalH = this.measurePanelHeight();
        const settled = Math.max(finalH, this.#resizeFloor || 0);
        if (settled > h + 2) this.#setWindowHeight(settled);
        if (this.#resizeFloor > 0 && Math.max(h, settled) + 2 >= this.#resizeFloor) {
          this.#resizeFloor = 0;
        }
      }
    });

    void this.#winProgress.set(0, { duration: 0 }).then(() => {
      if (gen !== this.#winAnimGen) return;
      return this.#winProgress.set(1, { duration, easing: cubicOut });
    });
  }

  /**
   * Coalesce height remasures into one tween. Same-frame callers share one double-rAF.
   * `allowShrink: false` (or an active tab hold floor) keeps height from dipping on empty/loading.
   */
  schedulePanelResize(opts?: { allowShrink?: boolean; skipCalibrate?: boolean; releaseHold?: boolean }) {
    // Tool-card height anim owns per-tick resize_panel; don't fight it.
    if (this.#heightAnimating) return;
    if (opts?.releaseHold) this.#resizeFloor = 0;
    const allowShrink = opts?.allowShrink !== false && this.#resizeFloor <= 0;
    const skipCalibrate = opts?.skipCalibrate === true;
    if (this.#resizeRaf) cancelAnimationFrame(this.#resizeRaf);
    if (this.#resizeCalibrateTimer) {
      clearTimeout(this.#resizeCalibrateTimer);
      this.#resizeCalibrateTimer = null;
    }
    this.#resizeRaf = requestAnimationFrame(() => {
      this.#resizeRaf = requestAnimationFrame(() => {
        this.#resizeRaf = 0;
        if (this.#heightAnimating) return;
        let target = this.measurePanelHeight();
        if (!allowShrink || this.#resizeFloor > 0) {
          const floor = Math.max(
            this.#resizeFloor,
            this.#winCurrent || 0,
            this.#lastAppliedHeight || 0
          );
          if (target < floor) target = floor;
        }
        const baseline = this.#winAnimating ? this.#winTo : this.#lastAppliedHeight;
        if (Math.abs(target - baseline) < 2) {
          if (opts?.releaseHold || (this.#resizeFloor > 0 && target + 2 >= this.#resizeFloor)) {
            this.#resizeFloor = 0;
          }
          return;
        }
        this.#animateWindowTo(target);
        // Recalibrate after fonts/AI rows settle — grow only (never reverse-shrink).
        if (skipCalibrate) return;
        this.#resizeCalibrateTimer = setTimeout(() => {
          this.#resizeCalibrateTimer = null;
          if (this.#heightAnimating) return;
          const h = this.measurePanelHeight();
          const base = this.#winAnimating ? this.#winTo : this.#lastAppliedHeight;
          if (h > base + 2) this.#animateWindowTo(h);
        }, 130);
      });
    });
  }

  focusSearch() {
    const el = this.#searchEl;
    if (!el) return;
    el.focus();
    el.select();
    this.clampSelectedIndex();
    this.bump();
  }

  async openSettings() {
    try {
      await invoke("open_settings_window");
    } catch (err) {
      this.footerNote = `打开设置失败：${err}`;
    }
  }

  async openWizard() {
    try {
      await invoke("open_wizard_window");
    } catch (err) {
      this.footerNote = `打开安装向导失败：${err}`;
    }
  }

  async openCreator() {
    try {
      await invoke("open_spotlight_tab", { tab: "create" });
    } catch {
      try {
        await invoke("open_creator_window");
      } catch (err) {
        this.footerNote = `打开创建工具失败：${err}`;
      }
    }
  }

  async openCreatorWithQuery(query: string) {
    const { creator } = await import("../creator/store.svelte");
    if (query.trim()) creator.setPrompt(query.trim());
    await this.openCreator();
  }

  async runUpdateCheck({ installIfAvailable = false } = {}) {
    if (this.updateBusy) return;
    this.updateBusy = true;
    try {
      const result = (await invoke("check_update")) as {
        available?: boolean;
        version?: string;
        currentVersion?: string;
        notes?: string;
      };
      if (result?.available && result.version) {
        this.pendingUpdate = result;
        this.footerNote = `发现新版本 ${result.version}`;
        if (installIfAvailable) await this.runInstallUpdate();
      } else {
        this.pendingUpdate = null;
        this.footerNote = `已是最新 · v${result?.currentVersion || "?"}`;
      }
    } catch (err) {
      this.pendingUpdate = null;
      this.footerNote = `检查更新失败：${err}`;
    } finally {
      this.updateBusy = false;
    }
  }

  async runInstallUpdate() {
    if (this.updateBusy) return;
    this.updateBusy = true;
    this.footerNote = "正在下载并安装更新…";
    try {
      await invoke("install_update");
      this.footerNote = "更新完成，正在重启…";
    } catch (err) {
      this.footerNote = `安装失败：${err}`;
      this.updateBusy = false;
    }
  }

  async boot() {
    installMockInvokeIfNeeded();
    if (Array.isArray(window.__QUICKBAR_MOCK_TOOLS__)) {
      this.applyTools(window.__QUICKBAR_MOCK_TOOLS__ as Tool[]);
      this.footerNote = "预览 · mock 数据";
      this.exposeUi();
      return;
    }
    await this.refresh();
    try {
      const ver = await invoke<string>("get_app_version");
      if (ver) this.appVersion = `v${ver}`;
    } catch {
      /* ignore */
    }
    await listen("tools-changed", () => {
      this.refresh();
    });
    await listen("panel-shown", () => {
      this.selectedIndex = 0;
      this.selectedActionIndex = 0;
      this.actionMatchList = null;
      this.forceReorder = true;
      this.sessionOrder = null;
      this.refresh().then(() => this.focusSearch());
    });
    await listen("update-available", (event) => {
      this.pendingUpdate = (event?.payload || event) as UpdateState;
    });
    await listen("update-check-result", (event) => {
      const payload = (event?.payload || event) as {
        available?: boolean;
        version?: string;
        currentVersion?: string;
        notes?: string;
      };
      if (payload?.available) {
        this.pendingUpdate = payload;
      } else if (payload?.notes) {
        this.pendingUpdate = null;
        this.footerNote = payload.notes;
      } else {
        this.pendingUpdate = null;
        this.footerNote = `已是最新 · v${payload?.currentVersion || "?"}`;
      }
    });
    setInterval(() => this.refresh(), FALLBACK_REFRESH_MS);
    this.focusSearch();
    this.exposeUi();
  }

  exposeUi() {
    const self = this;
    window.__QUICKBAR_UI__ = {
      toolMatches,
      toolNameMatches,
      defaultAction,
      actionTargets: (tool: Tool, opts?: { visibleOnly?: boolean }) =>
        actionTargets(tool, (id) => self.isToolExpanded(id), opts),
      focusableActionTargets,
      collectActionMatches: (q: string) =>
        collectActionMatches(self.tools, q, (id) => self.isToolExpanded(id)),
      loadSearchHistory,
      pushSearchHistory,
      pushActionHistory,
      recordActionHistory: (toolId: string, actionId: string, model?: string) =>
        self.recordActionHistory(toolId, actionId, model),
      visibleTools: () => self.visibleTools(),
      moveSelection: (d: number) => self.moveSelection(d),
      moveActionSelection: (d: number) => self.moveActionSelection(d),
      runSelectedAction: () => self.runSelectedAction(),
      onPanelKeydown: (ev: KeyboardEvent) => self.onPanelKeydown(ev),
      applySessionOrder: (tools: Tool[], opts?: { reset?: boolean }) => {
        const r = applySessionOrder(
          tools,
          self.sessionOrder,
          self.forceReorder,
          opts?.reset
        );
        self.sessionOrder = r.sessionOrder;
        self.forceReorder = r.forceReorder;
        return r.ordered;
      },
      groupToolsInOrder,
      toolGroupName,
      isToolExpanded: (id: string) => self.isToolExpanded(id),
      setToolExpanded: (id: string, e: boolean) => self.setToolExpanded(id, e),
      isGroupCollapsed: (n: string) => self.isGroupCollapsed(n),
      setGroupCollapsed: (n: string, c: boolean) => self.setGroupCollapsed(n, c),
      toggleSelectedToolExpanded: () => self.toggleSelectedToolExpanded(),
      setAllToolsExpanded: (e: boolean) => self.setAllExpanded(e),
      setAllExpanded: (e: boolean) => self.setAllExpanded(e),
      anyCollapsed: () => self.anyCollapsed(),
      anyToolCollapsed: () => self.anyToolCollapsed(),
      measurePanelHeight: () => self.measurePanelHeight(),
      applyPanelResize: () => self.applyPanelResize(),
      schedulePanelResize: (opts?: {
        allowShrink?: boolean;
        skipCalibrate?: boolean;
        releaseHold?: boolean;
      }) => self.schedulePanelResize(opts),
      beginTabHeightHold: () => self.beginTabHeightHold(),
      clearTabHeightHold: () => self.clearTabHeightHold(),
      setResizeObservationTargets: (els: Array<Element | null | undefined>) =>
        self.setResizeObservationTargets(els),
      clearResizeObservation: () => self.clearResizeObservation(),
      get selectedIndex() {
        return self.selectedIndex;
      },
      set selectedIndex(v: number) {
        self.selectedIndex = v;
      },
      get selectedActionIndex() {
        return self.selectedActionIndex;
      },
      set selectedActionIndex(v: number) {
        self.selectedActionIndex = v;
      },
      get actionMatchList() {
        return self.actionMatchList;
      },
      get sessionOrder() {
        return self.sessionOrder;
      },
      set sessionOrder(v: string[] | null) {
        self.sessionOrder = v;
      },
      get forceReorder() {
        return self.forceReorder;
      },
      set forceReorder(v: boolean) {
        self.forceReorder = !!v;
      },
      get lastTools() {
        return self.tools;
      },
      get lastResizePanel() {
        return self.lastResizePanel;
      },
      get fallbackRefreshMs() {
        return FALLBACK_REFRESH_MS;
      },
      setSearch: (q: string) => self.setSearch(q),
      expandFullTools: () => self.expandFullToolsHandler?.(),
      get spotlightMode() {
        return self.spotlightMode;
      },
      renderTools: (tools: Tool[], opts?: { reorder?: boolean }) =>
        self.applyTools(tools, opts),
      progressStatus,
      shortStatus,
      statusTooltip,
      statusClass,
      shortModelLabel,
      toolInitial,
    };
  }
}

export const panel = new PanelStore();
