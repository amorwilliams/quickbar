import { invoke, listen, installMockInvokeIfNeeded } from "../shared/tauri";
import {
  getResolvedTheme,
  normalizePreference,
  setThemePreference,
  type ThemePreference,
  type ResolvedTheme,
} from "../shared/theme";
import {
  DEFAULT_SPOTLIGHT_OPACITY,
  applySpotlightOpacity,
  setSpotlightOpacity,
} from "../shared/spotlightOpacity";

export type TabId =
  | "general"
  | "splash"
  | "tools"
  | "deps"
  | "pi"
  | "maintain";

export type ManagedToolRow = {
  id: string;
  name: string;
  group?: string | null;
  /** Raw YAML icon field (path / emoji / URL) — keep for the edit form. */
  icon?: string | null;
  /** Resolved data URL / https for list rendering. */
  iconUrl?: string | null;
  /** Short emoji / glyph when icon is not a file asset. */
  iconGlyph?: string | null;
  description?: string | null;
  keywords?: string[];
  aliases?: string[];
  toolType?: string;
  type?: string;
  source: string;
  editable: boolean;
};

/** True when `icon` is a file path / URL — must not render as list text. */
export function isIconAssetRef(value: string | null | undefined): boolean {
  const s = String(value || "").trim();
  if (!s) return false;
  if (/^(https?:|data:|file:)/i.test(s)) return true;
  if (s.includes("/") || s.includes("\\")) return true;
  return /\.(svg|png|jpe?g|webp|ico|gif)(\?|#|$)/i.test(s);
}

/** Short glyph / emoji suitable for a text icon cell. */
export function isIconGlyphText(value: string | null | undefined): boolean {
  const s = String(value || "").trim();
  if (!s || isIconAssetRef(s)) return false;
  return s.length <= 8;
}

type PathValue = { value?: string | null; source?: string };
type SplashConfig = {
  splash_models_root?: PathValue;
  splash_draft_root?: PathValue;
  binary_found?: boolean;
};

function sourceLabel(source?: string): string {
  switch (source) {
    case "env":
      return "来源：环境变量";
    case "prefs":
      return "来源：用户设置";
    case "yaml":
      return "来源：tools/splash.yaml";
    default:
      return "来源：未设置";
  }
}

function formatProbe(
  probe: { found?: boolean; path?: string; version?: string } | null | undefined,
  missingLabel: string
) {
  if (!probe || !probe.found) return { text: missingLabel, ok: false };
  const bits = [];
  if (probe.path) bits.push(probe.path);
  if (probe.version) bits.push(probe.version);
  return { text: bits.join(" · ") || "已安装", ok: true };
}

class SettingsStore {
  tab: TabId = $state("general");
  status = $state("");
  statusError = $state(false);
  version = $state("…");

  modelsPath = $state("（未设置）");
  modelsSource = $state("");
  draftPath = $state("（未设置）");
  draftSource = $state("");
  splashLogPath = $state("（暂无日志）");
  splashLogReady = $state(false);

  autostart = $state(false);
  autostartDisabled = $state(false);
  themePreference: ThemePreference = $state("follow_system");
  themeResolved: ResolvedTheme = $state("dark");
  spotlightOpacity = $state(DEFAULT_SPOTLIGHT_OPACITY);
  aiSuggestions = $state("off");
  aiSuggestionsDetail = $state("");
  aiSuggestionsLocality = $state("");
  aiSuggestionModels: {
    id: string;
    label: string;
    kind: string;
    available: boolean;
    detail?: string;
    locality?: string;
    group?: string;
  }[] = $state([
    { id: "off", label: "关闭", kind: "off", available: true },
    { id: "splash", label: "本地 Splash（默认）", kind: "splash", available: true },
  ]);
  semanticRerank = $state(true);
  semanticEmbeddingModel = $state("");
  semanticResolvedModel = $state("");
  semanticProvider = $state("lexical");
  semanticDetail = $state("");
  semanticModels: string[] = $state([]);
  semanticRecommended: { id: string; label: string; sizeHint: string }[] = $state([
    { id: "qwen3-embedding:0.6b", label: "Qwen3 Embedding 0.6B（推荐）", sizeHint: "约 639MB" },
    { id: "bge-m3", label: "BGE-M3", sizeHint: "约 1.2GB" },
  ]);
  semanticKeepAlive = $state("30m");
  ollamaRunning = $state(false);
  ollamaBinaryFound = $state(false);
  ollamaAutoStarted = $state(false);
  ollamaDetail = $state("");
  semanticPullBusy = $state(false);
  semanticPullLog = $state("");
  semanticPullError = $state("");
  semanticDetectBusy = $state(false);
  semanticCustomModel = $state("");
  shortcut = $state("");
  shortcutPlaceholder = $state("CommandOrControl+Shift+Space");
  shortcutStatus = $state("检测中…");
  shortcutOk = $state(false);
  shortcutMissing = $state(false);

  updateStatus = $state("当前版本加载中…");

  homeToolsPath = $state("~/.quickbar/tools");
  homeToolsMeta = $state("最高优先级");
  dataToolsPath = $state("…/tools");
  dataToolsMeta = $state("低于家目录");

  managedTools: ManagedToolRow[] = $state([]);
  managedToolsBusy = $state(false);
  editingToolId: string | null = $state(null);
  editingToolName = $state("");
  editName = $state("");
  editGroup = $state("");
  editIcon = $state("");
  editDescription = $state("");
  editKeywords = $state("");
  editAliases = $state("");
  editError = $state("");
  deletingTool: ManagedToolRow | null = $state(null);

  depSplash = $state("检测中…");
  depBrew = $state("检测中…");
  depNode = $state("检测中…");
  depDeno = $state("检测中…");
  depSplashOk = $state(false);
  depBrewOk = $state(false);
  depNodeOk = $state(false);
  depDenoOk = $state(false);
  depBrewHint = $state("");
  depScriptHint = $state("");
  depStatus = $state("");
  depOutput = $state("");
  installLabel = $state("安装 Splash");
  installDisabled = $state(true);

  piBinary = $state("检测中…");
  piModels = $state("检测中…");
  piStatus = $state("");
  piOutput = $state("");
  piBinaryOk = $state(false);
  piModelsOk = $state(false);

  permissionsText = $state("加载权限…");
  auditText = $state("加载审计…");
  metricsText = $state("加载指标…");

  diagDataDir = $state("数据目录…");
  diagHomeTools = $state("家目录 tools…");
  diagDataTools = $state("数据目录 tools…");
  diagSplashLog = $state("Splash 日志…");
  diagLogReady = $state(false);
  diagLogPath = $state("");

  setStatus(text: string, isError = false) {
    this.status = text || "";
    this.statusError = !!isError;
  }

  setTab(id: TabId) {
    this.tab = id;
  }

  applyConfig(cfg: SplashConfig | null | undefined) {
    if (!cfg) return;
    const models = cfg.splash_models_root || {};
    const draft = cfg.splash_draft_root || {};
    this.modelsPath = models.value || "（未设置）";
    this.draftPath = draft.value || "（未设置）";
    this.modelsSource = sourceLabel(models.source);
    this.draftSource = sourceLabel(draft.source);
    if (cfg.binary_found === false) {
      this.setStatus("未安装 splash，可在上方依赖区一键安装", true);
    }
  }

  applyDeps(deps: Record<string, unknown> | null | undefined) {
    if (!deps) return;
    const splash = formatProbe(deps.splash as never, "未安装");
    const brew = formatProbe(deps.brew as never, "未安装");
    const node = formatProbe(deps.node as never, "未安装（脚本工具可选）");
    const deno = formatProbe(deps.deno as never, "未安装（脚本工具可选）");
    this.depSplash = splash.text;
    this.depBrew = brew.text;
    this.depNode = node.text;
    this.depDeno = deno.text;
    this.depSplashOk = splash.ok;
    this.depBrewOk = brew.ok;
    this.depNodeOk = node.ok;
    this.depDenoOk = deno.ok;
    const platform = (deps.platform || {}) as Record<string, unknown>;
    const brewSupported = platform.splashBrewSupported !== false;
    const blocker = String(platform.splashBrewBlocker || "");
    if (!brew.ok) {
      this.depBrewHint = `需要先安装 Homebrew：${deps.brewInstallUrl || "https://brew.sh"}`;
    } else if (!brewSupported && blocker) {
      this.depBrewHint = blocker;
    } else {
      this.depBrewHint = "";
    }
    const hints: string[] = [];
    if (!node.ok) hints.push(String(deps.nodeInstallCmd || "brew install node"));
    if (!deno.ok) hints.push(String(deps.denoInstallCmd || "brew install deno"));
    this.depScriptHint = hints.length
      ? `脚本工具运行时：${hints.join(" · ")}（Node 无强制沙箱；Deno 按 YAML permissions）`
      : "";
    const canInstall = brew.ok && !splash.ok && brewSupported;
    this.installDisabled = !canInstall;
    this.installLabel = splash.ok
      ? "已安装"
      : !brewSupported
        ? "无法用 brew 安装"
        : "安装 Splash";
    const installCmd = String(deps.splashInstallCmd || "brew install incoai/tap/splash");
    const platBits = [platform.arch, platform.osVersion].filter(Boolean).join(" · ");
    this.depStatus = splash.ok
      ? "Splash 就绪"
      : !brew.ok
        ? "请先安装 Homebrew"
        : !brewSupported
          ? blocker || "当前系统不支持 brew 安装 Splash"
          : `可点击安装（${installCmd}${platBits ? ` · ${platBits}` : ""}）`;
  }

  applyToolsDirs(dirs: Record<string, unknown> | null | undefined) {
    if (!dirs) return;
    const homeDisplay = String(
      dirs.homeDirDisplay ||
        dirs.userDirDisplay ||
        dirs.homeDir ||
        dirs.userDir ||
        "~/.quickbar/tools"
    );
    this.homeToolsPath = homeDisplay;
    if (dirs.overrideOnly) {
      this.homeToolsMeta = `QUICKBAR_TOOLS 覆盖中：${dirs.overrideDir || "?"}`;
    } else {
      const src =
        dirs.userDirSource === "env" ? "来源：环境变量" : "默认家目录";
      const exists = dirs.homeExists ?? dirs.userExists;
      this.homeToolsMeta = `${src} · 最高优先级${exists ? " · 已创建" : ""}`;
    }
    this.dataToolsPath = String(dirs.dataDir || "（数据目录）/tools");
    this.dataToolsMeta = dirs.overrideOnly
      ? "已被 QUICKBAR_TOOLS 禁用合并"
      : `低于家目录${dirs.dataExists ? " · 已创建" : " · 将自动创建"}`;
  }

  applyPiStatus(st: Record<string, unknown> | null | undefined) {
    if (!st) return;
    const pi = formatProbe(st.pi as never, "未检测到 pi（~/.local/bin/pi 或 PATH）");
    this.piBinary = pi.text;
    this.piBinaryOk = pi.ok;
    const path = String(st.modelsPath || "（未知）");
    const bits = [path];
    if (st.modelsExists) {
      bits.push(
        st.splashConfigured
          ? `已配置 splash · ${st.splashModelCount || 0} 模型`
          : "存在 · 未配置 splash"
      );
    } else {
      bits.push("尚未创建");
    }
    this.piModels = bits.join(" · ");
    this.piModelsOk = !!st.splashConfigured;
    if (st.error) this.piStatus = String(st.error);
    else if (!pi.ok) this.piStatus = "未检测到 pi，仍可写入 models.json";
    else if (st.splashConfigured) this.piStatus = "Splash provider 已就绪";
    else this.piStatus = "可点击配置 Pi";
  }

  applyShortcutStatus(st: Record<string, unknown> | null | undefined) {
    if (!st) return;
    this.shortcut = String(st.accelerator || "");
    this.shortcutPlaceholder = String(
      st.default || "CommandOrControl+Shift+Space"
    );
    if (!st.enabled) {
      this.shortcutStatus = "已禁用（清空后不会注册全局快捷键）";
      this.shortcutOk = false;
      this.shortcutMissing = false;
    } else if (st.registered) {
      this.shortcutStatus = `已注册 · ${st.display || st.accelerator}`;
      this.shortcutOk = true;
      this.shortcutMissing = false;
    } else {
      this.shortcutStatus =
        String(st.error || "") ||
        `未注册 · ${st.display || st.accelerator || "—"}`;
      this.shortcutOk = false;
      this.shortcutMissing = true;
    }
  }

  async refreshAll() {
    installMockInvokeIfNeeded();
    await Promise.all([
      this.refreshVersion(),
      this.refreshConfig(),
      this.refreshAutostart(),
      this.refreshTheme(),
      this.refreshSpotlightOpacity(),
      this.refreshAiSuggestions(),
      this.refreshSemanticSettings(),
      this.refreshShortcut(),
      this.refreshDeps(),
      this.refreshToolsDirs(),
      this.refreshManagedTools(),
      this.refreshPi(),
      this.refreshObserve(),
      this.refreshDiagnostics(),
    ]);
  }

  async refreshManagedTools() {
    try {
      const tools = (await invoke("list_tools")) as Array<Record<string, unknown>>;
      this.managedTools = (tools || []).map((t) => {
        const source = String(t.source || "builtin");
        const editable =
          t.editable === true || source === "home" || source === "data";
        const icon = (t.icon as string) || null;
        const iconUrl =
          (t.iconUrl as string) || (t.icon_url as string) || null;
        const iconGlyphRaw =
          (t.iconGlyph as string) || (t.icon_glyph as string) || null;
        const iconGlyph =
          iconGlyphRaw && isIconGlyphText(iconGlyphRaw)
            ? iconGlyphRaw
            : icon && isIconGlyphText(icon)
              ? icon
              : null;
        return {
          id: String(t.id || ""),
          name: String(t.name || t.id || ""),
          group: (t.group as string) || null,
          icon,
          iconUrl,
          iconGlyph,
          description: (t.description as string) || null,
          keywords: Array.isArray(t.keywords) ? (t.keywords as string[]) : [],
          aliases: Array.isArray(t.aliases) ? (t.aliases as string[]) : [],
          toolType: String(t.type || t.tool_type || t.toolType || ""),
          source,
          editable,
        };
      });
    } catch (err) {
      this.managedTools = [];
      this.setStatus(`读取工具列表失败：${err}`, true);
    }
  }

  beginEditTool(tool: ManagedToolRow) {
    if (!tool.editable) return;
    this.editingToolId = tool.id;
    this.editingToolName = tool.name || tool.id;
    this.editError = "";
    this.editName = tool.name || "";
    this.editGroup = tool.group || "";
    // Edit form keeps the raw YAML value (icon.svg / emoji), never a data URL.
    this.editIcon = tool.icon || "";
    this.editDescription = tool.description || "";
    this.editKeywords = (tool.keywords || []).join(", ");
    this.editAliases = (tool.aliases || []).join(", ");
  }

  cancelEditTool() {
    this.editingToolId = null;
    this.editingToolName = "";
    this.editError = "";
  }

  async saveEditTool() {
    const id = this.editingToolId;
    if (!id) return;
    const name = this.editName.trim();
    if (!name) {
      this.editError = "名称不能为空";
      return;
    }
    const split = (s: string) =>
      s
        .split(/[,，]/)
        .map((x) => x.trim())
        .filter(Boolean);
    this.managedToolsBusy = true;
    this.editError = "";
    try {
      await invoke("update_tool_metadata", {
        id,
        name,
        group: this.editGroup.trim() || null,
        icon: this.editIcon.trim() || null,
        description: this.editDescription.trim() || null,
        keywords: split(this.editKeywords),
        aliases: split(this.editAliases),
      });
      this.editingToolId = null;
      this.editingToolName = "";
      await this.refreshManagedTools();
      this.setStatus(`已保存 ${id}`);
    } catch (err) {
      this.editError = `保存失败：${err}`;
    }
    this.managedToolsBusy = false;
  }

  beginDeleteTool(tool: ManagedToolRow) {
    if (!tool.editable) return;
    this.deletingTool = tool;
  }

  cancelDeleteTool() {
    this.deletingTool = null;
  }

  async confirmDeleteTool() {
    const tool = this.deletingTool;
    if (!tool?.editable) return;
    this.managedToolsBusy = true;
    try {
      await invoke("uninstall_user_tool", { id: tool.id });
      if (this.editingToolId === tool.id) this.cancelEditTool();
      this.deletingTool = null;
      await this.refreshManagedTools();
      this.setStatus(`已删除 ${tool.id}（已备份）`);
    } catch (err) {
      this.setStatus(`删除失败：${err}`, true);
    }
    this.managedToolsBusy = false;
  }

  async refreshTheme() {
    try {
      const st = (await invoke("get_theme")) as {
        preference?: string;
        preferenceId?: string;
      };
      this.themePreference = normalizePreference(
        st?.preferenceId || st?.preference
      );
      this.themeResolved = getResolvedTheme();
    } catch {
      this.themePreference = "follow_system";
      this.themeResolved = getResolvedTheme();
    }
  }

  async setThemePreference(preference: string) {
    const result = await setThemePreference(normalizePreference(preference));
    this.themePreference = result.preference;
    this.themeResolved = result.resolved;
    const label =
      result.preference === "light"
        ? "浅色"
        : result.preference === "dark"
          ? "深色"
          : "跟随系统";
    this.setStatus(`外观已设为${label}（当前 ${result.resolved === "light" ? "浅色" : "深色"}）`);
  }

  async refreshSpotlightOpacity() {
    try {
      const percent = await invoke<number>("get_spotlight_opacity");
      const n = Number(percent);
      this.spotlightOpacity = applySpotlightOpacity(
        Number.isFinite(n) && n > 0 ? n : DEFAULT_SPOTLIGHT_OPACITY
      );
    } catch {
      this.spotlightOpacity = applySpotlightOpacity(DEFAULT_SPOTLIGHT_OPACITY);
    }
  }

  /** Live preview while dragging; persists on input/change. */
  async setSpotlightOpacityPercent(percent: number) {
    try {
      const next = await setSpotlightOpacity(percent);
      this.spotlightOpacity = next;
    } catch (err) {
      this.setStatus(`设置 Spotlight 不透明度失败：${err}`, true);
    }
  }

  async refreshAiSuggestions() {
    try {
      const models = (await invoke<
        {
          id: string;
          label: string;
          kind: string;
          available: boolean;
          detail?: string;
          locality?: string;
          group?: string;
        }[]
      >("list_suggestion_models")) || [];
      if (Array.isArray(models) && models.length) {
        this.aiSuggestionModels = models;
      }
      const provider = (await invoke<string>("get_ai_suggestions")) || "off";
      this.aiSuggestions = provider;
      const selected =
        this.aiSuggestionModels.find((m) => m.id === provider) ||
        this.aiSuggestionModels.find((m) => m.id === "off");
      this.aiSuggestionsLocality = selected?.locality || "";
      const st = (await invoke("suggestion_status")) as {
        available?: boolean;
        detail?: string;
        displayName?: string;
      };
      if (provider === "off") {
        this.aiSuggestionsDetail =
          "联想关闭：仅本地 SearchIndex / ghost 补全；创建工具仍可用本地 Splash。";
      } else if (!selected?.available || st?.available === false) {
        this.aiSuggestionsDetail =
          st?.detail || selected?.detail || "所选模型当前不可用，建议会静默跳过";
      } else {
        this.aiSuggestionsDetail =
          st?.detail ||
          selected?.detail ||
          `${st?.displayName || selected?.label || provider} 可用`;
      }
    } catch {
      this.aiSuggestions = "off";
      this.aiSuggestionsDetail = "";
      this.aiSuggestionsLocality = "";
    }
  }

  async setAiSuggestions(provider: string) {
    const prev = this.aiSuggestions;
    this.aiSuggestions = provider;
    try {
      const next = (await invoke<string>("set_ai_suggestions", { provider })) || "off";
      this.aiSuggestions = next;
      await this.refreshAiSuggestions();
      const label =
        this.aiSuggestionModels.find((m) => m.id === next)?.label || next;
      this.setStatus(
        next === "off" ? "已关闭 AI 建议" : `AI 建议模型：${label}`
      );
    } catch (err) {
      this.aiSuggestions = prev;
      this.setStatus(`设置 AI 建议失败：${err}`, true);
      await this.refreshAiSuggestions();
    }
  }

  applySemanticSettings(st: {
    enabled?: boolean;
    embeddingModel?: string;
    resolvedModel?: string;
    provider?: string;
    availableModels?: string[];
    recommendedModels?: { id: string; label: string; sizeHint?: string; size_hint?: string }[];
    keepAlive?: string;
    ollamaRunning?: boolean;
    ollamaBinaryFound?: boolean;
    ollamaAutoStarted?: boolean;
    ollamaDetail?: string;
    detail?: string;
  }) {
    this.semanticRerank = st.enabled !== false;
    this.semanticEmbeddingModel = st.embeddingModel || "";
    this.semanticResolvedModel = st.resolvedModel || "";
    this.semanticProvider = st.provider || "lexical";
    this.semanticModels = Array.isArray(st.availableModels)
      ? st.availableModels
      : [];
    if (Array.isArray(st.recommendedModels) && st.recommendedModels.length) {
      this.semanticRecommended = st.recommendedModels.map((m) => ({
        id: m.id,
        label: m.label,
        sizeHint: m.sizeHint || m.size_hint || "",
      }));
    }
    this.semanticKeepAlive = st.keepAlive || "30m";
    this.ollamaRunning = !!st.ollamaRunning;
    this.ollamaBinaryFound = !!st.ollamaBinaryFound;
    this.ollamaAutoStarted = !!st.ollamaAutoStarted;
    this.ollamaDetail = st.ollamaDetail || "";
    this.semanticDetail = st.detail || "";
  }

  async refreshSemanticSettings() {
    try {
      const st = (await invoke("get_semantic_settings")) as Record<string, unknown>;
      this.applySemanticSettings((st || {}) as Parameters<typeof this.applySemanticSettings>[0]);
    } catch {
      this.semanticRerank = true;
      this.semanticEmbeddingModel = "";
      this.semanticResolvedModel = "";
      this.semanticProvider = "lexical";
      this.semanticModels = [];
      this.semanticDetail = "";
      this.ollamaRunning = false;
      this.ollamaBinaryFound = false;
      this.ollamaAutoStarted = false;
      this.ollamaDetail = "";
    }
  }

  async redetectSemantic() {
    this.semanticDetectBusy = true;
    try {
      const st = (await invoke("refresh_semantic_settings")) as Record<string, unknown>;
      this.applySemanticSettings((st || {}) as Parameters<typeof this.applySemanticSettings>[0]);
      this.setStatus(
        this.ollamaRunning
          ? `Ollama 已检测${this.ollamaAutoStarted ? "（刚自动拉起）" : ""} · ${this.semanticProvider}`
          : "Ollama 未就绪 · lexical fallback"
      );
    } catch (err) {
      this.setStatus(`重新检测失败：${err}`, true);
    } finally {
      this.semanticDetectBusy = false;
    }
  }

  async setSemanticSettings(partial: {
    enabled?: boolean;
    embeddingModel?: string;
  }) {
    try {
      const st = (await invoke("set_semantic_settings", {
        enabled: partial.enabled,
        embeddingModel: partial.embeddingModel,
      })) as Record<string, unknown>;
      this.applySemanticSettings((st || {}) as Parameters<typeof this.applySemanticSettings>[0]);
      this.setStatus(
        this.semanticRerank
          ? `本地语义：${this.semanticProvider === "ollama" ? "Ollama" : "lexical fallback"}`
          : "已关闭本地语义重排"
      );
    } catch (err) {
      this.setStatus(`设置本地语义失败：${err}`, true);
      await this.refreshSemanticSettings();
    }
  }

  modelInstalled(id: string): boolean {
    const needle = id.toLowerCase();
    return this.semanticModels.some(
      (m) => m.toLowerCase() === needle || m.toLowerCase().startsWith(`${needle}`)
    );
  }

  async pullEmbeddingModel(model: string) {
    const name = (model || "").trim();
    if (!name) {
      this.setStatus("请填写模型名", true);
      return;
    }
    this.semanticPullBusy = true;
    this.semanticPullError = "";
    this.semanticPullLog = `正在下载 ${name}…\n`;
    try {
      const out = (await invoke("pull_embedding_model", { model: name })) as {
        ok?: boolean;
        model?: string;
        log?: string;
        error?: string;
      };
      this.semanticPullLog = out?.log || this.semanticPullLog;
      if (out?.ok) {
        this.setStatus(`已安装 embedding 模型：${out.model || name}`);
        await this.redetectSemantic();
      } else {
        this.semanticPullError = out?.error || "下载失败";
        this.setStatus(this.semanticPullError, true);
      }
    } catch (err) {
      this.semanticPullError = String(err);
      this.setStatus(`下载失败：${err}`, true);
    } finally {
      this.semanticPullBusy = false;
    }
  }

  async refreshVersion() {
    try {
      const ver = await invoke<string>("get_app_version");
      this.version = `v${ver}`;
      this.updateStatus = `当前版本 v${ver}`;
    } catch {
      this.version = "";
    }
  }

  async refreshConfig() {
    try {
      const cfg = await invoke<SplashConfig>("get_splash_config");
      this.applyConfig(cfg);
    } catch (err) {
      this.setStatus(`读取配置失败：${err}`, true);
    }
  }

  async refreshAutostart() {
    try {
      const st = (await invoke("get_autostart")) as { enabled?: boolean };
      this.autostart = !!st?.enabled;
    } catch {
      this.autostartDisabled = true;
    }
  }

  syncThemeResolved() {
    this.themeResolved = getResolvedTheme();
  }

  async refreshShortcut() {
    try {
      const st = (await invoke("get_global_shortcut")) as Record<string, unknown>;
      this.applyShortcutStatus(st);
    } catch (err) {
      this.shortcutStatus = `读取失败：${err}`;
      this.shortcutMissing = true;
    }
  }

  async refreshDeps() {
    try {
      const deps = (await invoke("get_deps_status")) as Record<string, unknown>;
      this.applyDeps(deps);
    } catch (err) {
      this.depStatus = `检测失败：${err}`;
    }
  }

  async refreshToolsDirs() {
    try {
      const dirs = (await invoke("get_tools_dirs")) as Record<string, unknown>;
      this.applyToolsDirs(dirs);
    } catch (err) {
      this.homeToolsMeta = `读取失败：${err}`;
    }
  }

  async refreshPi() {
    try {
      const st = (await invoke("get_pi_status")) as Record<string, unknown>;
      this.applyPiStatus(st);
    } catch (err) {
      this.piStatus = `检测失败：${err}`;
    }
  }

  async refreshSplashLog() {
    try {
      const tools = (await invoke("list_tools")) as Array<{
        id?: string;
        log_path?: string;
      }>;
      const splash = (tools || []).find((t) => t.id === "splash" || t.log_path);
      const path = splash?.log_path || "";
      this.splashLogPath = path || "（暂无日志）";
      this.splashLogReady = !!path;
      this.diagSplashLog = path || "（暂无 /tmp/splash-*.log）";
      this.diagLogReady = !!path;
      this.diagLogPath = path;
    } catch {
      this.splashLogPath = "（无法读取）";
      this.splashLogReady = false;
      this.diagLogReady = false;
    }
  }

  async refreshObserve() {
    try {
      const [perms, audit, metrics] = await Promise.all([
        invoke("get_permissions_report"),
        invoke("get_audit_tail", { limit: 25 }),
        invoke("get_metrics"),
      ]);
      const rows = Array.isArray(perms) ? perms : [];
      this.permissionsText = rows.length
        ? rows
            .map((r: Record<string, unknown>) => {
              const flag = r.dangerous
                ? r.acked
                  ? "danger:acked"
                  : "danger:need-confirm"
                : "ok";
              const p = ((r.permissions as string[]) || []).join(", ") || "-";
              return `${r.toolId || r.tool_id}  ${r.runtime || "-"}  ${flag}  ${p}`;
            })
            .join("\n")
        : "（无工具）";
      const audits = Array.isArray(audit) ? audit : [];
      this.auditText = audits.length
        ? audits
            .map((r: Record<string, unknown>) => {
              const id = `${r.tool_id || "?"}/${r.action_id || "?"}`;
              const err = r.error ? `  err=${r.error}` : "";
              return `${r.ts_end || r.ts_start || "?"}  ${r.source || "?"}  ${r.outcome || "?"}  ${id}${err}`;
            })
            .join("\n")
        : "（暂无审计记录）";
      if (metrics && typeof metrics === "object") {
        const m = metrics as Record<string, unknown>;
        this.metricsText = [
          `pid=${m.pid} uptime=${m.uptimeSecs ?? m.uptime_secs}s tools=${m.toolCount ?? m.tool_count}`,
          `actions ok=${m.actionsOk ?? m.actions_ok} fail=${m.actionsFail ?? m.actions_fail} denied=${m.actionsDenied ?? m.actions_denied}`,
          `audit ${m.auditPath || m.audit_path} (${m.auditBytes ?? m.audit_bytes} B)`,
          `log ${m.daemonLogPath || m.daemon_log_path} (${m.daemonLogBytes ?? m.daemon_log_bytes} B)`,
        ].join("\n");
      }
    } catch (err) {
      this.permissionsText = `读取失败：${err}`;
      this.auditText = String(err);
      this.metricsText = String(err);
    }
  }

  async refreshDiagnostics() {
    try {
      const report = (await invoke("get_doctor_report")) as Record<
        string,
        unknown
      >;
      this.diagDataDir = String(report?.dataDir || "（未知）");
      const tools = (report?.tools || {}) as Record<string, unknown>;
      this.diagHomeTools = String(
        tools.homeDirDisplay ||
          tools.userDirDisplay ||
          tools.homeDir ||
          "（未知）"
      );
      this.diagDataTools = String(tools.dataDir || "（未知）");
      const logs = (report?.splashLogs as string[]) || [];
      if (logs.length && !this.diagLogPath) {
        const last = logs[logs.length - 1];
        this.diagSplashLog = last;
        this.diagLogPath = last;
        this.diagLogReady = true;
      }
    } catch (err) {
      this.diagDataDir = `读取失败：${err}`;
    }
    await this.refreshSplashLog();
  }

  async boot() {
    await this.refreshAll();
    await listen("tools-changed", () => {
      this.refreshSplashLog();
      this.refreshObserve();
      void this.refreshManagedTools();
    });
  }
}

export const settings = new SettingsStore();
