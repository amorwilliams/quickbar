import { invoke, listen } from "../shared/tauri";
import {
  clearCreatorPromptDraft,
  loadCreatorPromptDraft,
  saveCreatorPromptDraft,
} from "./promptDraft";

export type DraftPhase =
  | "idle"
  | "running"
  | "validating"
  | "ready"
  | "failed"
  | "installed"
  | "discarded";

export type CreatorEvent = {
  kind: string;
  message?: string;
  stream?: string;
  line?: string;
  name?: string;
  detail?: string;
  path?: string;
  ok?: boolean;
  errors?: string[];
  warnings?: string[];
  summary?: string;
};

export type ProviderStatus = {
  id: string;
  displayName: string;
  available: boolean;
  model?: string;
  modelLabel?: string;
  detail?: string;
  hints: { code: string; message: string; action?: string }[];
};

export type DraftView = {
  id: string;
  provider: string;
  prompt: string;
  phase: DraftPhase;
  events: CreatorEvent[];
  files: string[];
  validate?: {
    ok: boolean;
    errors: string[];
    warnings: string[];
    toolId?: string;
    toolName?: string;
  };
  preview?: {
    id: string;
    name: string;
    group?: string;
    icon?: string;
    toolType: string;
    runtime?: string;
    actions: { id: string; label: string; confirm: boolean }[];
    permissions: string[];
    dangerousPermissions: boolean;
    files: { path: string; name: string; content: string }[];
  };
  test?: {
    ok: boolean;
    message: string;
    output?: string;
    error?: string;
    durationMs: number;
  };
  install?: { ok: boolean; id: string; path: string; backup?: string };
  draftDir: string;
  relatedTools?: Array<{
    toolId: string;
    name: string;
    description?: string;
    actions?: string[];
    score?: number;
  }>;
  error?: string;
};

export type Bootstrap = {
  providers: ProviderStatus[];
  defaultProvider: string;
  draft?: DraftView | null;
  examplePrompts: string[];
  defaultTimeoutSecs: number;
  creatorShortcutDefault: string;
};

class CreatorStore {
  tick = $state(0);
  prompt = $state("");
  runtime = $state("auto");
  toolId = $state("");
  name = $state("");
  bootstrap = $state<Bootstrap | null>(null);
  draft = $state<DraftView | null>(null);
  busy = $state(false);
  error = $state<string | null>(null);
  activeFile = $state(0);
  confirmInstall = $state(false);
  #listening = false;
  #saveTimer: ReturnType<typeof setTimeout> | null = null;

  get provider(): ProviderStatus | null {
    const list = this.bootstrap?.providers || [];
    return list.find((p) => p.id === "pi") || list[0] || null;
  }

  get uiPhase(): "input" | "running" | "result" | "done" {
    const p = this.draft?.phase;
    if (!p || p === "idle" || p === "discarded") return "input";
    if (p === "running" || p === "validating") return "running";
    if (p === "installed") return "done";
    return "result";
  }

  bump() {
    this.tick++;
  }

  /** Restore local draft without clobbering in-memory prompt the user already typed. */
  restorePromptDraft() {
    if (this.prompt.trim()) return;
    const draft = loadCreatorPromptDraft();
    if (draft) this.prompt = draft;
  }

  scheduleSavePrompt() {
    if (this.#saveTimer) clearTimeout(this.#saveTimer);
    this.#saveTimer = setTimeout(() => {
      this.#saveTimer = null;
      saveCreatorPromptDraft(this.prompt);
    }, 200);
  }

  /** Explicit set (e.g. AI create CTA) — overwrite and persist immediately. */
  setPrompt(value: string) {
    this.prompt = value;
    saveCreatorPromptDraft(value);
    this.bump();
  }

  async boot() {
    this.restorePromptDraft();
    try {
      const b = (await invoke("get_creator_bootstrap")) as Bootstrap;
      this.bootstrap = b;
      if (b.draft && b.draft.phase !== "discarded") {
        this.draft = b.draft;
        // Prefer local draft; only fill from server draft when prompt is still empty.
        if (!this.prompt.trim() && b.draft.prompt) {
          this.prompt = b.draft.prompt;
          saveCreatorPromptDraft(this.prompt);
        }
      }
      this.bump();
    } catch (e) {
      this.error = String(e);
      this.bump();
    }
    if (this.#listening) return;
    this.#listening = true;
    await listen("creator-event", () => {
      void this.refreshDraft();
    });
    await listen("creator-opened", () => {
      void this.refreshBootstrap();
    });
    await listen("tools-changed", () => {
      void this.refreshBootstrap();
    });
    await listen("ai-suggestions-changed", () => {
      void this.refreshBootstrap();
    });
  }

  async refreshBootstrap() {
    try {
      const b = (await invoke("get_creator_bootstrap")) as Bootstrap;
      this.bootstrap = b;
      if (b.draft && b.draft.phase !== "discarded") this.draft = b.draft;
      this.bump();
    } catch {
      /* ignore */
    }
  }

  async refreshDraft() {
    try {
      const d = (await invoke("get_creator_draft")) as DraftView | null;
      this.draft = d;
      this.busy = d?.phase === "running" || d?.phase === "validating";
      this.bump();
      void this.fitHeight();
    } catch {
      /* ignore */
    }
  }

  async fitHeight() {
    try {
      const el =
        (document.querySelector(".spotlight-shell") as HTMLElement | null) ||
        (document.querySelector(".creator-shell") as HTMLElement | null);
      if (!el) return;
      const h = Math.min(900, Math.max(320, el.scrollHeight + 12));
      await invoke("resize_panel", { height: h });
    } catch {
      /* ignore */
    }
  }

  async start() {
    const prompt = this.prompt.trim();
    if (!prompt) {
      this.error = "请先描述要创建的工具";
      this.bump();
      return;
    }
    this.error = null;
    this.busy = true;
    this.bump();
    try {
      const d = (await invoke("creator_start", {
        prompt,
        provider: "pi",
        runtime: this.runtime === "auto" ? null : this.runtime,
        toolId: this.toolId.trim() || null,
        name: this.name.trim() || null,
        model: null,
        timeoutSecs: this.bootstrap?.defaultTimeoutSecs ?? 180,
        retryErrors: null,
      })) as DraftView;
      this.draft = d;
    } catch (e) {
      this.error = String(e);
      this.busy = false;
    }
    this.bump();
    void this.fitHeight();
  }

  async cancel() {
    try {
      this.draft = (await invoke("creator_cancel")) as DraftView | null;
    } catch (e) {
      this.error = String(e);
    }
    this.busy = false;
    this.bump();
  }

  async discard() {
    try {
      await invoke("creator_discard");
      this.draft = null;
      this.confirmInstall = false;
      this.activeFile = 0;
    } catch (e) {
      this.error = String(e);
    }
    this.busy = false;
    this.bump();
    void this.fitHeight();
  }

  async retry() {
    this.busy = true;
    this.bump();
    try {
      this.draft = (await invoke("creator_retry")) as DraftView;
    } catch (e) {
      this.error = String(e);
      this.busy = false;
    }
    this.bump();
  }

  async test() {
    try {
      this.draft = (await invoke("creator_test", { action: null })) as DraftView;
    } catch (e) {
      this.error = String(e);
    }
    this.bump();
  }

  async install(force = false) {
    try {
      this.draft = (await invoke("creator_install", { force })) as DraftView;
      this.confirmInstall = false;
    } catch (e) {
      const msg = String(e);
      if (msg.includes("already exists")) {
        this.confirmInstall = true;
      }
      this.error = msg;
    }
    this.bump();
    void this.fitHeight();
  }

  async close() {
    try {
      await invoke("hide_panel");
    } catch {
      try {
        await invoke("close_creator_window");
      } catch {
        /* ignore */
      }
    }
  }

  async configurePi() {
    try {
      await invoke("configure_pi");
      await this.refreshBootstrap();
    } catch (e) {
      this.error = String(e);
      this.bump();
    }
  }

  async openSettings() {
    try {
      await invoke("open_settings_window");
    } catch {
      /* ignore */
    }
  }

  resetForAnother() {
    this.draft = null;
    this.prompt = "";
    clearCreatorPromptDraft();
    this.error = null;
    this.confirmInstall = false;
    this.activeFile = 0;
    this.bump();
    void this.fitHeight();
  }
}

export const creator = new CreatorStore();
