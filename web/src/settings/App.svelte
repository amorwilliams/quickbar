<script lang="ts">
  import { onMount, tick } from "svelte";
  import BrandMark from "../shared/icons/BrandMark.svelte";
  import Icon from "../shared/icons/Icon.svelte";
  import type { IconName } from "../shared/icons/paths";
  import { invoke } from "../shared/tauri";
  import { settings, type TabId } from "./store.svelte";

  function toolManageInitial(name: string | undefined, id: string): string {
    const s = (name || id || "?").trim();
    return s ? [...s][0]! : "·";
  }

  const tabs: { id: TabId; label: string; icon: IconName }[] = [
    { id: "general", label: "通用", icon: "settings" },
    { id: "splash", label: "Splash", icon: "sparkles" },
    { id: "tools", label: "工具与目录", icon: "folder-open" },
    { id: "deps", label: "依赖", icon: "package" },
    { id: "pi", label: "Pi", icon: "cpu" },
    { id: "maintain", label: "维护", icon: "wrench" },
  ];

  let editNameInput = $state<HTMLInputElement | null>(null);

  onMount(() => {
    void settings.boot();
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      if (settings.deletingTool) {
        settings.cancelDeleteTool();
        ev.preventDefault();
      } else if (settings.editingToolId) {
        settings.cancelEditTool();
        ev.preventDefault();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  $effect(() => {
    if (!settings.editingToolId) return;
    void tick().then(() => {
      editNameInput?.focus();
      editNameInput?.select();
    });
  });

  async function pickModels() {
    settings.setStatus("选择文件夹…");
    try {
      const result = (await invoke("pick_splash_models_dir")) as {
        cancelled?: boolean;
        config?: unknown;
        models_error?: string;
        models_count?: number;
      };
      if (result?.cancelled) return settings.setStatus("已取消");
      settings.applyConfig(result.config as never);
      if (result.models_error) return settings.setStatus(result.models_error, true);
      settings.setStatus(
        typeof result.models_count === "number"
          ? `已保存模型目录，扫描到 ${result.models_count} 个模型`
          : "已保存"
      );
    } catch (err) {
      settings.setStatus(`选择失败：${err}`, true);
    }
  }

  async function pickDraft() {
    settings.setStatus("选择文件夹…");
    try {
      const result = (await invoke("pick_splash_draft_dir")) as {
        cancelled?: boolean;
        config?: unknown;
        models_error?: string;
        models_count?: number;
      };
      if (result?.cancelled) return settings.setStatus("已取消");
      settings.applyConfig(result.config as never);
      if (result.models_error) return settings.setStatus(result.models_error, true);
      settings.setStatus(
        typeof result.models_count === "number"
          ? `已保存 draft 目录（当前可扫到 ${result.models_count} 个模型）`
          : "已保存 draft 目录"
      );
    } catch (err) {
      settings.setStatus(`选择失败：${err}`, true);
    }
  }
</script>

<header class="settings-header" data-testid="settings-header">
  <div class="brand">
    <BrandMark size={15} />
    <span class="title">Quickbar 设置</span>
  </div>
  <span class="settings-version" data-testid="settings-version">{settings.version}</span>
</header>

<nav class="settings-tabs" role="tablist" aria-label="设置分类" data-testid="settings-tabs">
  {#each tabs as t}
    <button
      type="button"
      class="settings-tab"
      class:active={settings.tab === t.id}
      role="tab"
      aria-selected={settings.tab === t.id}
      data-tab={t.id}
      data-testid={`tab-${t.id}`}
      onclick={() => settings.setTab(t.id)}
    >
      <Icon name={t.icon} size={13} />
      <span>{t.label}</span>
    </button>
  {/each}
</nav>

<main class="settings-main scroll-stable" data-testid="settings-main">
  {#if settings.tab === "general"}
    <section class="card" data-testid="panel-appearance">
      <h2>外观</h2>
      <p class="help">
        默认跟随系统。当前生效：<strong data-testid="theme-resolved"
          >{settings.themeResolved === "light" ? "浅色" : "深色"}</strong
        >
      </p>
      <div class="theme-options" role="radiogroup" aria-label="外观主题" data-testid="theme-options">
        {#each [
          { id: "follow_system", label: "跟随系统" },
          { id: "light", label: "浅色" },
          { id: "dark", label: "深色" },
        ] as opt}
          <label class="theme-option" class:active={settings.themePreference === opt.id}>
            <input
              type="radio"
              name="theme"
              value={opt.id}
              checked={settings.themePreference === opt.id}
              data-testid={`theme-${opt.id}`}
              onchange={async () => {
                await settings.setThemePreference(opt.id);
              }}
            />
            <span>{opt.label}</span>
          </label>
        {/each}
      </div>
      <div class="opacity-row" data-testid="spotlight-opacity-row">
        <label class="opacity-label" for="spotlight-opacity">
          Spotlight 不透明度
          <strong data-testid="spotlight-opacity-value">{settings.spotlightOpacity}%</strong>
        </label>
        <input
          id="spotlight-opacity"
          class="opacity-slider"
          type="range"
          min="55"
          max="100"
          step="1"
          value={settings.spotlightOpacity}
          data-testid="spotlight-opacity"
          aria-valuemin={55}
          aria-valuemax={100}
          aria-valuenow={settings.spotlightOpacity}
          aria-label="Spotlight 不透明度"
          oninput={(e) => {
            const v = Number((e.currentTarget as HTMLInputElement).value);
            settings.spotlightOpacity = v;
            void settings.setSpotlightOpacityPercent(v);
          }}
        />
        <p class="help opacity-help">55% 更透 · 100% 不透明；拖动即时生效并保存。</p>
      </div>
    </section>

    <section class="card" data-testid="panel-semantic-rerank">
      <h2>本地语义重排</h2>
      <p class="help">
        SearchIndex 未强命中时，先用本地 embedding / lexical 向量重排已有动作（不调用 LLM）；仅低置信或「想新建工具」才走下方 AI 模型。
        默认开启；需要时会自动拉起本机 Ollama（不杀已有进程）；无 embedding 模型时用 lexical fallback，<strong>不会</strong>自动下载权重。
      </p>
      <label class="toggle" data-testid="semantic-rerank-toggle">
        <input
          type="checkbox"
          checked={settings.semanticRerank}
          onchange={async (e) => {
            const on = (e.currentTarget as HTMLInputElement).checked;
            settings.semanticRerank = on;
            await settings.setSemanticSettings({ enabled: on });
          }}
        />
        <span>启用本地语义重排（推荐）</span>
      </label>

      <div class="semantic-status" data-testid="semantic-status">
        <p class="help" data-testid="semantic-ollama-status">
          Ollama：
          {#if settings.ollamaRunning}
            运行中{settings.ollamaAutoStarted ? "（已自动拉起）" : ""}
          {:else if settings.ollamaBinaryFound}
            未就绪
          {:else}
            未安装 / 未找到二进制
          {/if}
          · 后端 <span data-testid="semantic-provider">{settings.semanticProvider}</span>
          {#if settings.semanticResolvedModel}
            · 模型 <code data-testid="semantic-resolved-model">{settings.semanticResolvedModel}</code>
          {/if}
          · keep_alive <code>{settings.semanticKeepAlive}</code>
        </p>
        {#if settings.ollamaDetail}
          <p class="help" data-testid="semantic-ollama-detail">{settings.ollamaDetail}</p>
        {/if}
        <div class="row">
          <button
            type="button"
            class="btn"
            data-testid="btn-semantic-redetect"
            disabled={settings.semanticDetectBusy || settings.semanticPullBusy}
            onclick={() => settings.redetectSemantic()}
          >
            {settings.semanticDetectBusy ? "检测中…" : "重新检测"}
          </button>
        </div>
      </div>

      <div class="ai-model-row" data-testid="semantic-model-row">
        <label class="ai-model-label" for="semantic-embedding-model">Embedding 模型</label>
        <div class="select-wrap">
          <select
            id="semantic-embedding-model"
            class="compact-select"
            data-testid="semantic-embedding-select"
            value={settings.semanticEmbeddingModel || ""}
            onchange={async (e) => {
              const v = (e.currentTarget as HTMLSelectElement).value;
              settings.semanticEmbeddingModel = v;
              await settings.setSemanticSettings({ embeddingModel: v });
            }}
          >
            <option value="">自动（Ollama 有则用 / 否则 lexical）</option>
            {#each settings.semanticModels as m}
              <option value={m}>{m}</option>
            {/each}
          </select>
        </div>
      </div>

      {#if !settings.semanticModels.length || settings.semanticProvider === "lexical"}
        <div class="semantic-guide" data-testid="semantic-install-guide">
          <p class="help">
            未检测到可用 embedding 模型时，可一键用 Ollama 下载推荐模型（仅在你点击后下载）：
          </p>
          <div class="row semantic-pull-actions">
            {#each settings.semanticRecommended as rec}
              <button
                type="button"
                class="btn"
                data-testid={`btn-pull-embedding-${rec.id}`}
                disabled={settings.semanticPullBusy || !settings.ollamaBinaryFound}
                onclick={() => settings.pullEmbeddingModel(rec.id)}
              >
                {#if settings.modelInstalled(rec.id)}
                  已安装 {rec.id}
                {:else}
                  下载 {rec.label}（{rec.sizeHint}）
                {/if}
              </button>
            {/each}
          </div>
          <div class="row" style="margin-top: 8px; gap: 8px; flex-wrap: wrap;">
            <input
              class="input"
              type="text"
              spellcheck="false"
              placeholder="自定义模型名，如 qwen3-embedding:0.6b"
              data-testid="semantic-custom-model-input"
              bind:value={settings.semanticCustomModel}
            />
            <button
              type="button"
              class="btn"
              data-testid="btn-pull-embedding-custom"
              disabled={settings.semanticPullBusy || !settings.semanticCustomModel.trim()}
              onclick={() => settings.pullEmbeddingModel(settings.semanticCustomModel)}
            >
              下载自定义
            </button>
          </div>
        </div>
      {:else}
        <div class="row semantic-pull-actions" data-testid="semantic-models-installed">
          {#each settings.semanticRecommended as rec}
            <button
              type="button"
              class="btn"
              data-testid={`btn-pull-embedding-${rec.id}`}
              disabled={settings.semanticPullBusy || settings.modelInstalled(rec.id)}
              onclick={() => settings.pullEmbeddingModel(rec.id)}
            >
              {settings.modelInstalled(rec.id) ? `已安装 ${rec.id}` : `下载 ${rec.id}（${rec.sizeHint}）`}
            </button>
          {/each}
        </div>
      {/if}

      {#if settings.semanticPullBusy || settings.semanticPullLog}
        <pre class="semantic-pull-log" data-testid="semantic-pull-log">{settings.semanticPullBusy ? "下载中…" : ""}{settings.semanticPullLog}</pre>
      {/if}
      {#if settings.semanticPullError}
        <p class="help" data-testid="semantic-pull-error" style="color: var(--danger);">{settings.semanticPullError}</p>
      {/if}
      {#if settings.semanticDetail}
        <p class="help" data-testid="semantic-detail">{settings.semanticDetail}</p>
      {/if}
    </section>

    <section class="card" data-testid="panel-ai-suggestions">
      <h2>AI 模型</h2>
      <p class="help">
        用于 Spotlight 第三段 AI 联想（语义低置信 / 自然语言新建；关闭时仍可用本地 SearchIndex + 语义重排）与「用 AI 创建工具」。
        可选本地 Splash，或 `pi --list-models` 中的模型（含 DeepSeek 等）；凭据由 pi 处理；不上传剪贴板；联想短超时不可用时静默降级。
      </p>
      <div class="ai-model-row" data-testid="ai-model-row">
        <label class="ai-model-label" for="ai-suggestions-model">
          AI 模型（联想与创建）
          {#if settings.aiSuggestionsLocality}
            <span class="help ai-model-locality"
              >{settings.aiSuggestionsLocality === "local" ? "本地" : "云端"}</span
            >
          {/if}
        </label>
        <div class="select-wrap" data-testid="ai-model-select-wrap">
          <select
            id="ai-suggestions-model"
            class="compact-select ai-model-select"
            data-testid="ai-suggestions-select"
            value={settings.aiSuggestions}
            onchange={async (e) => {
              const v = (e.currentTarget as HTMLSelectElement).value;
              settings.aiSuggestions = v;
              await settings.setAiSuggestions(v);
            }}
          >
            {#each settings.aiSuggestionModels.filter((o) => !o.group) as opt}
              <option
                value={opt.id}
                data-testid={`ai-suggestions-${opt.id}`}
                disabled={opt.id !== "off" && !opt.available}
              >
                {opt.label}{!opt.available && opt.id !== "off" ? "（不可用）" : ""}
              </option>
            {/each}
            {#each [...new Set(settings.aiSuggestionModels.map((o) => o.group).filter(Boolean))] as groupName}
              <optgroup label={groupName}>
                {#each settings.aiSuggestionModels.filter((o) => o.group === groupName) as opt}
                  <option
                    value={opt.id}
                    data-testid={`ai-suggestions-${opt.id}`}
                    disabled={!opt.available}
                  >
                    {opt.label}{opt.locality === "cloud" ? " · 云端" : opt.locality === "local" ? " · 本地" : ""}{!opt.available ? "（不可用）" : ""}
                  </option>
                {/each}
              </optgroup>
            {/each}
          </select>
        </div>
      </div>
      {#if settings.aiSuggestionsDetail}
        <p class="help" data-testid="ai-suggestions-detail">{settings.aiSuggestionsDetail}</p>
      {/if}
    </section>

    <section class="card" data-testid="panel-general">
      <h2>全局快捷键</h2>
      <p class="help">
        呼出/隐藏托盘面板。默认 <code>Cmd/Ctrl+Shift+Space</code>。创建工具窗口默认
        <code>Cmd/Ctrl+Shift+K</code>（可在下方改；冲突时软失败）。
      </p>
      <div class="row">
        <input
          class="input"
          type="text"
          spellcheck="false"
          placeholder={settings.shortcutPlaceholder}
          bind:value={settings.shortcut}
          data-testid="shortcut-input"
        />
        <button
          class="btn primary"
          type="button"
          data-testid="btn-save-shortcut"
          onclick={async () => {
            try {
              const st = (await invoke("set_global_shortcut", {
                accelerator: settings.shortcut.trim(),
                clear: false,
                restoreDefault: false,
              })) as Record<string, unknown>;
              settings.applyShortcutStatus(st);
              settings.setStatus(
                st.registered
                  ? `快捷键已保存并注册：${st.accelerator}`
                  : "快捷键已保存"
              );
            } catch (err) {
              settings.setStatus(`保存失败：${err}`, true);
            }
          }}>保存</button
        >
      </div>
      <div class="meta">
        <span
          class="meta-text"
          class:ok={settings.shortcutOk}
          class:missing={settings.shortcutMissing}
          data-testid="shortcut-status">{settings.shortcutStatus}</span
        >
        <button
          class="btn ghost"
          type="button"
          data-testid="btn-clear-shortcut"
          onclick={async () => {
            const st = (await invoke("set_global_shortcut", {
              clear: true,
            })) as Record<string, unknown>;
            settings.applyShortcutStatus(st);
            settings.setStatus("已清空快捷键");
          }}>清空</button
        >
        <button
          class="btn ghost"
          type="button"
          data-testid="btn-default-shortcut"
          onclick={async () => {
            const st = (await invoke("set_global_shortcut", {
              restoreDefault: true,
            })) as Record<string, unknown>;
            settings.applyShortcutStatus(st);
            settings.setStatus("已恢复默认快捷键");
          }}>恢复默认</button
        >
      </div>
    </section>

    <section class="card">
      <h2>开机自启</h2>
      <label class="toggle">
        <input
          type="checkbox"
          bind:checked={settings.autostart}
          disabled={settings.autostartDisabled}
          data-testid="chk-autostart"
          onchange={async () => {
            const want = settings.autostart;
            try {
              const st = (await invoke("set_autostart", {
                enabled: want,
              })) as { enabled?: boolean };
              settings.autostart = !!st?.enabled;
              settings.setStatus(st?.enabled ? "已开启开机自启" : "已关闭开机自启");
            } catch (err) {
              settings.autostart = !want;
              settings.setStatus(`自启设置失败：${err}`, true);
            }
          }}
        />
        <span>登录时自动启动 Quickbar（默认关）</span>
      </label>
    </section>

    <section class="card">
      <h2>更新</h2>
      <div class="row">
        <span class="meta-text" data-testid="update-status">{settings.updateStatus}</span>
        <button
          class="btn"
          type="button"
          data-testid="btn-check-update"
          onclick={async () => {
            try {
              const r = (await invoke("check_update")) as {
                available?: boolean;
                version?: string;
                currentVersion?: string;
              };
              if (r?.available) {
                settings.updateStatus = `有新版本 ${r.version}`;
                settings.setStatus(`发现新版本 ${r.version}`);
              } else {
                settings.updateStatus = `已是最新 · v${r?.currentVersion || "?"}`;
                settings.setStatus("已是最新");
              }
            } catch (err) {
              settings.setStatus(`检查更新失败：${err}`, true);
            }
          }}
        >
          <Icon name="refresh-cw" size={13} /> 检查更新
        </button>
      </div>
    </section>
  {:else if settings.tab === "splash"}
    <section class="card" data-testid="panel-splash">
      <h2>Splash 模型目录</h2>
      <p class="help">选择包含模型子目录的文件夹（每个子目录含 .gguf）。</p>
      <div class="row">
        <code class="path" title={settings.modelsPath} data-testid="models-path"
          >{settings.modelsPath}</code
        >
        <button class="btn primary" type="button" data-testid="btn-pick-models" onclick={pickModels}
          ><Icon name="folder-open" size={13} /> 选择目录…</button
        >
      </div>
      <div class="meta">
        <span class="meta-text" data-testid="models-source">{settings.modelsSource}</span>
        <button
          class="btn ghost"
          type="button"
          data-testid="btn-clear-models"
          onclick={async () => {
            try {
              const result = (await invoke("clear_splash_models_dir")) as {
                config?: unknown;
                models_count?: number;
              };
              settings.applyConfig(result.config as never);
              settings.setStatus(
                typeof result.models_count === "number"
                  ? `已恢复默认模型路径（当前 ${result.models_count} 个模型）`
                  : "已恢复默认模型路径"
              );
            } catch (err) {
              settings.setStatus(`恢复失败：${err}`, true);
            }
          }}>恢复默认</button
        >
      </div>
    </section>
    <section class="card">
      <h2>Splash Draft 目录</h2>
      <p class="help">可选：Hugging Face hub 缓存（DFlash draft）。</p>
      <div class="row">
        <code class="path" title={settings.draftPath} data-testid="draft-path"
          >{settings.draftPath}</code
        >
        <button class="btn primary" type="button" data-testid="btn-pick-draft" onclick={pickDraft}
          ><Icon name="folder-open" size={13} /> 选择目录…</button
        >
      </div>
      <div class="meta">
        <span class="meta-text">{settings.draftSource}</span>
        <button
          class="btn ghost"
          type="button"
          data-testid="btn-clear-draft"
          onclick={async () => {
            try {
              const result = (await invoke("clear_splash_draft_dir")) as {
                config?: unknown;
              };
              settings.applyConfig(result.config as never);
              settings.setStatus("已清除 draft 目录覆盖");
            } catch (err) {
              settings.setStatus(`清除失败：${err}`, true);
            }
          }}>清除</button
        >
      </div>
    </section>
    <section class="card">
      <h2>Splash 日志</h2>
      <p class="help">路径形如 <code>/tmp/splash-&lt;slug&gt;.log</code>。</p>
      <div class="row">
        <code class="path" title={settings.splashLogPath} data-testid="splash-log-path"
          >{settings.splashLogPath}</code
        >
        <button
          class="btn"
          type="button"
          disabled={!settings.splashLogReady}
          data-testid="btn-open-splash-log"
          onclick={async () => {
            if (!settings.diagLogPath && settings.splashLogPath.startsWith("/")) {
              await invoke("open_path", { path: settings.splashLogPath });
            } else if (settings.diagLogPath) {
              await invoke("open_path", { path: settings.diagLogPath });
            }
          }}
        >
          <Icon name="scroll-text" size={13} /> 打开日志
        </button>
      </div>
    </section>
  {:else if settings.tab === "tools"}
    <section class="card" data-testid="panel-tools">
      <h2>工具管理</h2>
      <p class="help">
        优先级：内置 &lt; 数据目录 &lt; 家目录（同 <code>id</code> 以高优先级为准）。内置只读；用户工具可编辑元数据或删除（先备份到
        <code>.quickbar-backup</code>）。
      </p>
      <div class="row">
        <code class="path" title={settings.homeToolsPath} data-testid="home-tools-path"
          >{settings.homeToolsPath}</code
        >
        <button
          class="btn primary"
          type="button"
          data-testid="btn-open-home-tools"
          onclick={async () => {
            try {
              await invoke("open_user_tools_dir");
            } catch (err) {
              settings.setStatus(String(err), true);
            }
          }}
        >
          <Icon name="folder-open" size={13} /> 打开家目录
        </button>
      </div>
      <p class="meta-text" data-testid="home-tools-meta">{settings.homeToolsMeta}</p>
      <div class="row" style="margin-top: 8px">
        <code class="path" title={settings.dataToolsPath} data-testid="data-tools-path"
          >{settings.dataToolsPath}</code
        >
        <button
          class="btn"
          type="button"
          data-testid="btn-open-data-tools"
          onclick={async () => {
            try {
              await invoke("open_data_tools_dir");
            } catch (err) {
              settings.setStatus(String(err), true);
            }
          }}><Icon name="folder-open" size={13} /> 打开数据目录</button
        >
      </div>
      <p class="meta-text" data-testid="data-tools-meta">{settings.dataToolsMeta}</p>

      <div class="tool-manage" data-testid="tool-manage-list">
        <div class="tool-manage-head">
          <h3>已安装工具</h3>
          <button
            class="btn ghost"
            type="button"
            data-testid="btn-refresh-tools"
            disabled={settings.managedToolsBusy}
            onclick={() => settings.refreshManagedTools()}
          >刷新</button>
        </div>
        {#if settings.managedTools.length === 0}
          <p class="meta-text">暂无工具</p>
        {:else}
          <ul class="tool-manage-ul">
            {#each settings.managedTools as tool (tool.id)}
              <li class="tool-manage-row" data-testid="tool-manage-row" data-tool-id={tool.id} data-source={tool.source}>
                <div class="tool-manage-main">
                  <span class="tool-manage-icon" aria-hidden="true" data-testid="tool-manage-icon">
                    {#if tool.iconUrl}
                      <img class="tool-manage-icon-img" src={tool.iconUrl} alt="" />
                    {:else if tool.iconGlyph}
                      <span class="tool-manage-icon-glyph">{tool.iconGlyph}</span>
                    {:else}
                      <span class="tool-manage-icon-glyph">{toolManageInitial(tool.name, tool.id)}</span>
                    {/if}
                  </span>
                  <div class="tool-manage-text">
                    <div class="tool-manage-title">
                      <strong>{tool.name}</strong>
                      <code class="tool-id">{tool.id}</code>
                      <span class="tool-source" data-testid="tool-source">{tool.source}</span>
                      {#if !tool.editable}
                        <span class="tool-ro">只读</span>
                      {/if}
                    </div>
                    <div class="tool-manage-meta">
                      {tool.group || "未分组"} · {tool.toolType || "—"}
                      {#if tool.description}
                        · {tool.description}
                      {/if}
                    </div>
                  </div>
                  <div class="tool-manage-actions">
                    <button
                      class="btn"
                      type="button"
                      data-testid="btn-edit-tool"
                      disabled={!tool.editable || settings.managedToolsBusy}
                      title={tool.editable ? "编辑元数据" : "内置工具不可编辑"}
                      onclick={() => settings.beginEditTool(tool)}
                    >编辑</button>
                    <button
                      class="btn danger"
                      type="button"
                      data-testid="btn-delete-tool"
                      disabled={!tool.editable || settings.managedToolsBusy}
                      title={tool.editable ? "删除并备份" : "内置工具不可删除"}
                      onclick={() => settings.beginDeleteTool(tool)}
                    >删除</button>
                  </div>
                </div>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    </section>
  {:else if settings.tab === "deps"}
    <section class="card" data-testid="panel-deps">
      <h2>依赖</h2>
      <p class="help">推荐 <code>brew install incoai/tap/splash</code>。也可打开安装向导逐步完成。</p>
      <div class="meta">
        <button
          class="btn primary"
          type="button"
          data-testid="btn-open-wizard"
          onclick={async () => {
            try {
              await invoke("open_wizard_window");
            } catch (err) {
              settings.setStatus(`打开向导失败：${err}`, true);
            }
          }}><Icon name="sparkles" size={13} /> 安装向导</button
        >
      </div>
      <div class="dep">
        <div>
          <strong class="dep-name"
            ><Icon name={settings.depSplashOk ? "circle-check" : "circle-x"} size={13} class={settings.depSplashOk ? "ok" : "missing"} />
            Splash</strong
          >
          <span class="dep-detail" class:ok={settings.depSplashOk} class:missing={!settings.depSplashOk} data-testid="dep-splash"
            >{settings.depSplash}</span
          >
        </div>
        <button
          class="btn primary"
          type="button"
          disabled={settings.installDisabled}
          data-testid="btn-install-splash"
          onclick={async () => {
            settings.depOutput = "安装中…";
            try {
              const out = await invoke("install_splash_dep");
              settings.depOutput = typeof out === "string" ? out : JSON.stringify(out, null, 2);
              await settings.refreshDeps();
              settings.setStatus("安装完成");
            } catch (err) {
              settings.depOutput = String(err);
              settings.setStatus(`安装失败：${err}`, true);
            }
          }}><Icon name="download" size={13} /> {settings.installLabel}</button
        >
      </div>
      <div class="dep">
        <div>
          <strong class="dep-name"
            ><Icon name={settings.depBrewOk ? "circle-check" : "circle-x"} size={13} class={settings.depBrewOk ? "ok" : "missing"} />
            Homebrew</strong
          >
          <span class="dep-detail" class:ok={settings.depBrewOk} class:missing={!settings.depBrewOk} data-testid="dep-brew"
            >{settings.depBrew}</span
          >
        </div>
      </div>
      <div class="dep">
        <div>
          <strong class="dep-name"
            ><Icon name={settings.depNodeOk ? "circle-check" : "circle-x"} size={13} class={settings.depNodeOk ? "ok" : "missing"} />
            Node</strong
          >
          <span class="dep-detail" class:ok={settings.depNodeOk} class:missing={!settings.depNodeOk} data-testid="dep-node"
            >{settings.depNode}</span
          >
        </div>
      </div>
      <div class="dep">
        <div>
          <strong class="dep-name"
            ><Icon name={settings.depDenoOk ? "circle-check" : "circle-x"} size={13} class={settings.depDenoOk ? "ok" : "missing"} />
            Deno</strong
          >
          <span class="dep-detail" class:ok={settings.depDenoOk} class:missing={!settings.depDenoOk} data-testid="dep-deno"
            >{settings.depDeno}</span
          >
        </div>
      </div>
      {#if settings.depBrewHint}<p class="help" data-testid="dep-brew-hint">{settings.depBrewHint}</p>{/if}
      {#if settings.depScriptHint}<p class="help">{settings.depScriptHint}</p>{/if}
      <div class="meta">
        <span class="meta-text" data-testid="dep-status">{settings.depStatus}</span>
        <button class="btn ghost" type="button" data-testid="btn-redeetect" onclick={() => settings.refreshDeps()}
          ><Icon name="refresh-cw" size={13} /> 重新检测</button
        >
      </div>
      {#if settings.depOutput}<pre class="pre" data-testid="dep-output">{settings.depOutput}</pre>{/if}
    </section>
  {:else if settings.tab === "pi"}
    <section class="card" data-testid="panel-pi">
      <h2>Pi 集成</h2>
      <p class="help">写入 pi 的 <code>models.json</code>（providers.splash）。</p>
      <div class="dep">
        <div>
          <strong>pi</strong>
          <span class="dep-detail" class:ok={settings.piBinaryOk} class:missing={!settings.piBinaryOk} data-testid="pi-binary"
            >{settings.piBinary}</span
          >
        </div>
        <button
          class="btn primary"
          type="button"
          data-testid="btn-configure-pi"
          onclick={async () => {
            try {
              const out = await invoke("configure_pi");
              settings.piOutput =
                typeof out === "string" ? out : JSON.stringify(out, null, 2);
              await settings.refreshPi();
              settings.setStatus("Pi 配置完成");
            } catch (err) {
              settings.piOutput = String(err);
              settings.setStatus(`配置失败：${err}`, true);
            }
          }}>配置 Pi</button
        >
      </div>
      <div class="dep">
        <div>
          <strong>models.json</strong>
          <span class="dep-detail" class:ok={settings.piModelsOk} class:missing={!settings.piModelsOk} data-testid="pi-models"
            >{settings.piModels}</span
          >
        </div>
      </div>
      <div class="meta">
        <span class="meta-text" data-testid="pi-status">{settings.piStatus}</span>
        <button class="btn ghost" type="button" data-testid="btn-redeetect-pi" onclick={() => settings.refreshPi()}
          ><Icon name="refresh-cw" size={13} /> 重新检测</button
        >
      </div>
      {#if settings.piOutput}<pre class="pre">{settings.piOutput}</pre>{/if}
    </section>
  {:else}
    <section class="card" data-testid="panel-maintain">
      <h2>安装向导</h2>
      <p class="help">重新检测并安装 Homebrew / Splash / 运行时，或配置模型目录与 Pi。</p>
      <div class="meta">
        <button
          class="btn primary"
          type="button"
          data-testid="btn-rerun-wizard"
          onclick={async () => {
            try {
              await invoke("set_wizard_completed", { completed: false });
              await invoke("open_wizard_window");
              settings.setStatus("已打开安装向导");
            } catch (err) {
              settings.setStatus(`打开向导失败：${err}`, true);
            }
          }}><Icon name="sparkles" size={13} /> 重新运行向导</button
        >
      </div>
    </section>
    <section class="card" data-testid="panel-maintain-observe">
      <h2>权限 / 审计 / 日志</h2>
      <p class="help">动作写入 <code>audit.jsonl</code>；daemon 日志在 <code>logs/daemon.log</code>。</p>
      <pre class="pre" data-testid="permissions-box">{settings.permissionsText}</pre>
      <pre class="pre" data-testid="audit-box">{settings.auditText}</pre>
      <pre class="pre" data-testid="metrics-box">{settings.metricsText}</pre>
      <div class="meta">
        <button class="btn" type="button" data-testid="btn-refresh-observe" onclick={() => settings.refreshObserve()}
          ><Icon name="refresh-cw" size={13} /> 刷新</button
        >
        <button
          class="btn ghost"
          type="button"
          data-testid="btn-open-audit"
          onclick={async () => {
            try {
              const p = await invoke<string>("open_audit_log");
              settings.setStatus(`已打开：${p}`);
            } catch (err) {
              settings.setStatus(`打开审计日志失败：${err}`, true);
            }
          }}><Icon name="scroll-text" size={13} /> 打开审计日志</button
        >
        <button
          class="btn ghost"
          type="button"
          data-testid="btn-open-daemon-log"
          onclick={async () => {
            try {
              const p = await invoke<string>("open_daemon_log");
              settings.setStatus(`已打开：${p}`);
            } catch (err) {
              settings.setStatus(`打开 daemon 日志失败：${err}`, true);
            }
          }}><Icon name="scroll-text" size={13} /> 打开 daemon 日志</button
        >
      </div>
    </section>
    <section class="card">
      <h2>诊断 / 维护</h2>
      <div class="row">
        <code class="path" data-testid="diag-data-dir">{settings.diagDataDir}</code>
        <button
          class="btn"
          type="button"
          data-testid="btn-open-data-dir"
          onclick={async () => {
            try {
              await invoke("open_data_dir");
            } catch (err) {
              settings.setStatus(String(err), true);
            }
          }}
        >
          <Icon name="folder-open" size={13} /> 打开
        </button>
      </div>
      <div class="row" style="margin-top: 6px">
        <code class="path">{settings.diagHomeTools}</code>
        <button class="btn ghost" type="button" onclick={() => invoke("open_user_tools_dir")}
          ><Icon name="folder-open" size={13} /> 打开</button
        >
      </div>
      <div class="row" style="margin-top: 6px">
        <code class="path">{settings.diagDataTools}</code>
        <button class="btn ghost" type="button" onclick={() => invoke("open_data_tools_dir")}
          ><Icon name="folder-open" size={13} /> 打开</button
        >
      </div>
      <div class="row" style="margin-top: 6px">
        <code class="path">{settings.diagSplashLog}</code>
        <button
          class="btn ghost"
          type="button"
          disabled={!settings.diagLogReady}
          onclick={async () => {
            if (settings.diagLogPath) await invoke("open_path", { path: settings.diagLogPath });
          }}><Icon name="scroll-text" size={13} /> 打开日志</button
        >
      </div>
      <div class="meta" style="margin-top: 8px">
        <button
          class="btn primary"
          type="button"
          data-testid="btn-export-diag"
          onclick={async () => {
            try {
              const p = await invoke<string>("export_diagnostics");
              settings.setStatus(`已导出：${p}`);
            } catch (err) {
              settings.setStatus(`导出失败：${err}`, true);
            }
          }}><Icon name="file-down" size={13} /> 导出诊断信息</button
        >
        <button
          class="btn ghost"
          type="button"
          data-testid="btn-reset-prefs"
          onclick={async () => {
            if (!window.confirm("确定重置 Quickbar 偏好？")) return;
            try {
              await invoke("reset_prefs");
              await settings.refreshAll();
              settings.setStatus("已重置偏好");
            } catch (err) {
              settings.setStatus(`重置失败：${err}`, true);
            }
          }}><Icon name="alert-triangle" size={13} /> 重置偏好…</button
        >
      </div>
    </section>
  {/if}

  {#if settings.status}
    <p class="status" class:error={settings.statusError} role="status" data-testid="settings-status">
      {settings.status}
    </p>
  {/if}
</main>

{#if settings.editingToolId}
  <!-- svelte-ignore a11y_no_static_element_interactions a11y_click_events_have_key_events -->
  <div
    class="modal-backdrop"
    data-testid="tool-edit-backdrop"
    onclick={(e) => {
      if (e.target === e.currentTarget) settings.cancelEditTool();
    }}
  >
    <div
      class="modal-panel"
      role="dialog"
      aria-modal="true"
      aria-labelledby="tool-edit-title"
      data-testid="tool-edit-modal"
      tabindex="-1"
    >
      <header class="modal-head">
        <h3 id="tool-edit-title">编辑工具 · {settings.editingToolId}</h3>
        <button
          class="btn ghost"
          type="button"
          data-testid="btn-close-edit-tool"
          aria-label="关闭"
          onclick={() => settings.cancelEditTool()}
        >×</button>
      </header>
      <div class="modal-body scroll-stable tool-edit-form" data-testid="tool-edit-form">
        <label>名称
          <input
            bind:this={editNameInput}
            data-testid="edit-tool-name"
            bind:value={settings.editName}
          />
        </label>
        <label>分组
          <input data-testid="edit-tool-group" bind:value={settings.editGroup} placeholder="可选" />
        </label>
        <label>图标
          <input data-testid="edit-tool-icon" bind:value={settings.editIcon} placeholder="emoji 或 icon.svg" />
        </label>
        <label class="span2">描述
          <input data-testid="edit-tool-description" bind:value={settings.editDescription} placeholder="可选" />
        </label>
        <label class="span2">关键词（逗号分隔）
          <input data-testid="edit-tool-keywords" bind:value={settings.editKeywords} />
        </label>
        <label class="span2">别名（逗号分隔）
          <input data-testid="edit-tool-aliases" bind:value={settings.editAliases} />
        </label>
        {#if settings.editError}
          <p class="modal-error span2" data-testid="tool-edit-error" role="alert">{settings.editError}</p>
        {/if}
      </div>
      <footer class="modal-foot">
        <button
          class="btn primary"
          type="button"
          data-testid="btn-save-tool"
          disabled={settings.managedToolsBusy}
          onclick={() => settings.saveEditTool()}
        >保存</button>
        <button
          class="btn"
          type="button"
          data-testid="btn-cancel-edit-tool"
          onclick={() => settings.cancelEditTool()}
        >取消</button>
      </footer>
    </div>
  </div>
{/if}

{#if settings.deletingTool}
  <!-- svelte-ignore a11y_no_static_element_interactions a11y_click_events_have_key_events -->
  <div
    class="modal-backdrop"
    data-testid="tool-delete-backdrop"
    onclick={(e) => {
      if (e.target === e.currentTarget) settings.cancelDeleteTool();
    }}
  >
    <div
      class="modal-panel modal-panel-sm"
      role="dialog"
      aria-modal="true"
      aria-labelledby="tool-delete-title"
      data-testid="tool-delete-modal"
      tabindex="-1"
    >
      <header class="modal-head">
        <h3 id="tool-delete-title">删除工具</h3>
      </header>
      <div class="modal-body scroll-stable">
        <p data-testid="tool-delete-message">
          确定删除工具「{settings.deletingTool.name}」({settings.deletingTool.id})？会先备份到
          .quickbar-backup，内置工具不可删除。
        </p>
      </div>
      <footer class="modal-foot">
        <button
          class="btn danger"
          type="button"
          data-testid="btn-confirm-delete-tool"
          disabled={settings.managedToolsBusy}
          onclick={() => settings.confirmDeleteTool()}
        >删除并备份</button>
        <button
          class="btn"
          type="button"
          data-testid="btn-cancel-delete-tool"
          onclick={() => settings.cancelDeleteTool()}
        >取消</button>
      </footer>
    </div>
  </div>
{/if}

<style>
  :global(body.settings-body) {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .settings-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--bg);
    flex-shrink: 0;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .title {
    font-size: 14px;
    font-weight: 650;
    letter-spacing: 0.01em;
  }
  .settings-version {
    font-size: 11px;
    color: var(--muted);
  }
  .settings-tabs {
    display: flex;
    gap: 4px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--line);
    flex-shrink: 0;
    overflow-x: auto;
    background: var(--bg);
  }
  .theme-options {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .theme-option {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--surface-2);
    color: var(--text);
    font-size: var(--fs-base);
    cursor: pointer;
    transition:
      background var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
  }
  .theme-option.active {
    border-color: var(--accent-border);
    background: var(--accent-soft);
  }
  .theme-option input {
    accent-color: var(--accent);
  }
  .opacity-row {
    margin-top: 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .opacity-label {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    font-size: var(--fs-base);
    color: var(--text);
  }
  .opacity-slider {
    width: 100%;
    accent-color: var(--accent);
  }
  .opacity-help {
    margin: 0;
  }
  .ai-model-row {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }
  .ai-model-label {
    display: inline-flex;
    align-items: baseline;
    gap: 8px;
    font-size: 13px;
    color: var(--text);
    flex-shrink: 0;
  }
  .ai-model-locality {
    font-weight: 400;
  }
  .select-wrap {
    position: relative;
    display: inline-block;
    max-width: 100%;
  }
  .select-wrap::after {
    content: "";
    position: absolute;
    right: 11px;
    top: 50%;
    width: 0;
    height: 0;
    border-left: 4px solid transparent;
    border-right: 4px solid transparent;
    border-top: 5px solid var(--muted);
    transform: translateY(-40%);
    pointer-events: none;
  }
  .compact-select,
  .ai-model-select {
    -webkit-appearance: none;
    appearance: none;
    box-sizing: border-box;
    width: 260px;
    max-width: 100%;
    height: 32px;
    margin: 0;
    padding: 0 28px 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: 13px;
    line-height: 1.2;
    cursor: pointer;
    outline: none;
    transition:
      border-color var(--dur-fast) var(--ease-out),
      box-shadow var(--dur-fast) var(--ease-out);
  }
  .compact-select:hover,
  .ai-model-select:hover {
    border-color: var(--line-strong);
  }
  .compact-select:focus,
  .compact-select:focus-visible,
  .ai-model-select:focus,
  .ai-model-select:focus-visible {
    outline: none;
    border-color: var(--accent-border);
    box-shadow: var(--focus-ring);
  }
  .settings-tab {
    border: 0;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 11px;
    padding: 6px 11px;
    border-radius: var(--radius-pill);
    cursor: pointer;
    white-space: nowrap;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    transition:
      background var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .settings-tab:hover {
    color: var(--text);
    background: var(--row-hover);
  }
  .settings-tab.active {
    color: var(--text);
    background: var(--accent-soft);
    color: #dfe4ff;
  }
  .settings-tab:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }
  .settings-main {
    flex: 1;
    overflow-y: scroll;
    padding: 12px 16px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .card {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    animation: card-in var(--dur) var(--ease-out);
  }
  @keyframes card-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
  h2 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
  }
  .help {
    margin: 0;
    font-size: 11px;
    color: var(--muted);
    line-height: 1.4;
  }
  .semantic-status {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 8px 0;
  }
  .semantic-guide {
    margin-top: 8px;
  }
  .semantic-pull-actions {
    flex-wrap: wrap;
    gap: 8px;
  }
  .semantic-pull-log {
    margin: 8px 0 0;
    max-height: 120px;
    overflow: auto;
    padding: 8px;
    font-size: 10px;
    line-height: 1.35;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 8px;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .meta-text {
    flex: 1;
    min-width: 0;
    font-size: 10px;
    color: var(--muted);
  }
  .meta-text.ok {
    color: var(--status-ok);
  }
  .meta-text.missing {
    color: var(--danger);
  }
  .path {
    flex: 1;
    min-width: 0;
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    padding: 6px 9px;
  }
  .input {
    flex: 1;
    min-width: 0;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--text);
    border-radius: var(--radius-sm);
    padding: 6px 9px;
    font: inherit;
    font-size: 11px;
    transition: border-color var(--dur-fast) var(--ease-out);
  }
  .input:focus {
    outline: none;
    border-color: var(--accent-border);
    box-shadow: var(--focus-ring);
  }
  .btn {
    border: 1px solid var(--line);
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: 10px;
    padding: 5px 10px;
    border-radius: var(--radius-md);
    cursor: pointer;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    transition:
      background var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
  }
  .dep-name {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .dep-name :global(.qb-icon.ok) {
    color: var(--status-ok);
  }
  .dep-name :global(.qb-icon.missing) {
    color: var(--danger);
  }
  .btn.primary {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: #dfe4ff;
  }
  .btn.ghost {
    color: var(--muted);
    background: transparent;
  }
  .btn:hover:not(:disabled) {
    background: var(--surface-hover);
  }
  .btn.primary:hover:not(:disabled) {
    background: rgba(124, 140, 255, 0.24);
  }
  .btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .btn:focus-visible {
    outline: none;
    box-shadow: var(--focus-ring);
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }
  .dep {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 0;
    border-bottom: 1px solid var(--line);
  }
  .dep:last-of-type {
    border-bottom: 0;
  }
  .dep strong {
    display: block;
    font-size: 11px;
  }
  .dep-detail {
    display: block;
    font-size: 10px;
    color: var(--muted);
    margin-top: 2px;
    word-break: break-all;
  }
  .dep-detail.ok {
    color: var(--status-ok);
  }
  .dep-detail.missing {
    color: var(--danger);
  }
  .pre {
    margin: 0;
    max-height: 140px;
    overflow: auto;
    font-size: 10px;
    line-height: 1.35;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    padding: 8px;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .status {
    margin: 0;
    font-size: 11px;
    color: var(--muted);
  }
  .status.error {
    color: var(--danger);
  }
  .tool-manage {
    margin-top: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .tool-manage-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .tool-manage-head h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
  }
  .tool-manage-ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .tool-manage-row {
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: var(--bg);
    padding: 8px 10px;
  }
  .tool-manage-main {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }
  .tool-manage-icon {
    flex: 0 0 auto;
    width: 24px;
    height: 24px;
    border-radius: 6px;
    overflow: hidden;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: var(--surface-2);
    color: var(--muted);
    font-size: 13px;
    line-height: 1;
  }
  .tool-manage-icon-img {
    width: 100%;
    height: 100%;
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    display: block;
  }
  .tool-manage-icon-glyph {
    max-width: 100%;
    max-height: 100%;
    overflow: hidden;
    text-overflow: clip;
    white-space: nowrap;
  }
  .tool-manage-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
  }
  .tool-manage-title {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px;
    font-size: 12px;
  }
  .tool-manage-title strong {
    font-weight: 600;
  }
  .tool-id {
    font-size: 10px;
    color: var(--muted);
    background: transparent;
    padding: 0;
  }
  .tool-source,
  .tool-ro {
    font-size: 10px;
    color: var(--muted);
    border: 1px solid var(--line);
    border-radius: var(--radius-pill);
    padding: 1px 6px;
  }
  .tool-ro {
    color: var(--danger);
    border-color: color-mix(in srgb, var(--danger) 35%, var(--line));
  }
  .tool-manage-meta {
    margin-top: 2px;
    font-size: 10px;
    color: var(--muted);
    line-height: 1.35;
    word-break: break-word;
  }
  .tool-manage-actions {
    display: flex;
    flex-shrink: 0;
    gap: 4px;
  }
  .btn.danger {
    color: var(--danger);
    border-color: color-mix(in srgb, var(--danger) 40%, var(--line));
  }
  .btn.danger:hover:not(:disabled) {
    background: color-mix(in srgb, var(--danger) 12%, transparent);
  }
  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px 16px;
    background: color-mix(in srgb, #000 46%, transparent);
  }
  .modal-panel {
    width: min(440px, 100%);
    max-height: min(78vh, 640px);
    display: flex;
    flex-direction: column;
    border-radius: var(--radius-lg);
    border: 1px solid var(--line-strong);
    background: var(--surface);
    box-shadow: var(--shadow);
    overflow: hidden;
  }
  .modal-panel-sm {
    width: min(380px, 100%);
  }
  .modal-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 12px 14px;
    border-bottom: 1px solid var(--line);
    flex-shrink: 0;
  }
  .modal-head h3 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .modal-body {
    padding: 12px 14px;
    overflow-y: scroll;
    min-height: 0;
  }
  .modal-body p {
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--text);
  }
  .modal-foot {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
    padding: 10px 14px;
    border-top: 1px solid var(--line);
    flex-shrink: 0;
  }
  .modal-error {
    margin: 0;
    font-size: 11px;
    color: var(--danger);
  }
  .tool-edit-form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .tool-edit-form label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 10px;
    color: var(--muted);
  }
  .tool-edit-form input {
    border: 1px solid color-mix(in srgb, var(--line) 75%, transparent);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: 11px;
    padding: 5px 8px;
  }
  .tool-edit-form .span2 {
    grid-column: 1 / -1;
  }
</style>
