<script lang="ts">
  import "../../creator/creator.css";
  import { onMount } from "svelte";
  import { creator } from "../../creator/store.svelte";
  import { eventsToChatLines } from "../../creator/eventChat";
  import { panel } from "../store.svelte";

  let textareaEl = $state<HTMLTextAreaElement | null>(null);

  const phase = $derived.by(() => {
    void creator.tick;
    return creator.uiPhase;
  });
  const provider = $derived.by(() => {
    void creator.tick;
    return creator.provider;
  });
  const draft = $derived.by(() => {
    void creator.tick;
    return creator.draft;
  });

  onMount(() => {
    void creator.boot().then(async () => {
      creator.restorePromptDraft();
      await creator.refreshBootstrap();
      textareaEl?.focus();
      panel.schedulePanelResize({ releaseHold: true });
    });
    const onKey = (ev: KeyboardEvent) => {
      // Escape handled by Spotlight shell (tab / hide).
      if (ev.key === "Enter" && !ev.shiftKey && phase === "input") {
        const t = ev.target as HTMLElement | null;
        if (t && t.tagName === "TEXTAREA") {
          ev.preventDefault();
          void creator.start();
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  function pillClass() {
    if (!provider) return "creator-pill";
    if (provider.available) return "creator-pill ok";
    return "creator-pill warn";
  }

  function pillText() {
    if (!provider) return "检测中…";
    const model = provider.modelLabel || provider.model || "";
    if (provider.available) {
      return model ? `Pi · ${model}` : "Pi 就绪";
    }
    const hint = provider.hints?.[0]?.message || provider.detail || "不可用";
    return `Pi · ${hint}`;
  }

  const chatLines = $derived.by(() => {
    void creator.tick;
    return eventsToChatLines(draft?.events || []);
  });

  const relatedTools = $derived.by(() => {
    void creator.tick;
    return draft?.relatedTools || [];
  });

  function openRelatedTool(toolId: string) {
    panel.searchQuery = toolId;
    panel.syncSearchMode({ immediate: true, resetAction: true });
    // Jump to tools tab so the user can run the existing tool.
    const toolsBtn = document.querySelector(
      '[data-testid="tab-tools"]'
    ) as HTMLButtonElement | null;
    toolsBtn?.click();
  }
</script>

<div class="creator-shell" data-testid="creator-shell" data-phase={phase}>
  <header class="creator-top">
    <span class="creator-title">用 AI 创建工具</span>
    <span class={pillClass()} data-testid="provider-pill" title={pillText()}>{pillText()}</span>
  </header>

  <div class="creator-body-inner scroll-stable">
    {#if creator.error}
      <div class="validate-box bad" data-testid="creator-error">{creator.error}</div>
    {/if}

    {#if phase === "input"}
      <textarea
        bind:this={textareaEl}
        class="creator-textarea"
        data-testid="creator-prompt"
        placeholder="帮我做一个清理 Xcode 缓存的工具，先显示占用再确认清理"
        value={creator.prompt}
        oninput={(e) => {
          creator.prompt = e.currentTarget.value;
          creator.scheduleSavePrompt();
        }}
      ></textarea>

      {#if relatedTools.length}
        <div class="related-tools" data-testid="creator-related-tools">
          <span class="related-label">已有相关工具</span>
          {#each relatedTools as t}
            <button
              class="related-chip"
              type="button"
              data-testid="creator-related-chip"
              title={t.description || t.name}
              onclick={() => openRelatedTool(t.toolId)}
            >{t.name}</button>
          {/each}
        </div>
      {/if}

      {#if provider && !provider.available}
        <div class="hint-row" data-testid="provider-hints">
          {#each provider.hints as h}
            <span>{h.message}</span>
            {#if h.action === "configure_pi"}
              <button class="btn" type="button" onclick={() => creator.configurePi()}>配置 Pi</button>
            {:else if h.action === "start_splash"}
              <span>请在「工具」tab 启动 Splash 模型</span>
            {:else if h.action === "open_settings"}
              <button class="btn" type="button" onclick={() => creator.openSettings()}>打开设置</button>
            {/if}
          {/each}
        </div>
      {/if}

      <details class="no-drag">
        <summary style="font-size:12px;opacity:.75;cursor:pointer">高级选项</summary>
        <div class="advanced" style="margin-top:8px">
          <label>运行时
            <select bind:value={creator.runtime}>
              <option value="auto">自动</option>
              <option value="bash">bash</option>
              <option value="node">node</option>
              <option value="deno">deno</option>
            </select>
          </label>
          <label>工具 id
            <input bind:value={creator.toolId} placeholder="可选" />
          </label>
          <label>名称
            <input bind:value={creator.name} placeholder="可选" />
          </label>
        </div>
      </details>

      <div class="actions-row actions-row-end" data-testid="creator-actions">
        <span class="hint-keys">Enter 提交 · Shift+Enter 换行</span>
        <span class="creator-spacer"></span>
        <button
          class="btn primary"
          type="button"
          data-testid="creator-generate"
          disabled={creator.busy || !creator.prompt.trim() || !(provider?.available)}
          onclick={() => creator.start()}
        >生成</button>
      </div>
    {:else if phase === "running"}
      <div class="prompt-summary" data-testid="running-summary">{draft?.prompt}</div>
      {#if relatedTools.length}
        <div class="related-tools" data-testid="creator-related-tools">
          <span class="related-label">参考已有</span>
          {#each relatedTools as t}
            <span class="related-chip static" data-testid="creator-related-chip">{t.name}</span>
          {/each}
        </div>
      {/if}
      <div class="actions-row">
        <span class="spinner" aria-hidden="true"></span>
        <span style="font-size:12px">{draft?.phase === "validating" ? "校验中…" : "生成中…"}</span>
        <span class="creator-spacer"></span>
        <button class="btn" type="button" data-testid="creator-cancel" onclick={() => creator.cancel()}>取消</button>
      </div>
      <div class="chat-pane scroll-stable" data-testid="creator-log">
        {#if chatLines.length === 0}
          <div class="chat-line system">正在连接模型…</div>
        {:else}
          {#each chatLines as line, i (i)}
            <div
              class="chat-line"
              class:assistant={line.role === "assistant"}
              class:system={line.role === "system"}
              class:err={line.role === "error"}
            >
              {line.text}
            </div>
          {/each}
        {/if}
      </div>
    {:else if phase === "result"}
      <div class="prompt-summary">{draft?.prompt}</div>
      {#if relatedTools.length}
        <div class="related-tools" data-testid="creator-related-tools">
          <span class="related-label">已有相关工具</span>
          {#each relatedTools as t}
            <button
              class="related-chip"
              type="button"
              data-testid="creator-related-chip"
              title={t.description || t.name}
              onclick={() => openRelatedTool(t.toolId)}
            >{t.name}</button>
          {/each}
        </div>
      {/if}

      {#if draft?.validate}
        <div class="validate-box" class:ok={draft.validate.ok} class:bad={!draft.validate.ok} data-testid="validate-box">
          {#if draft.validate.ok}
            校验通过
          {:else}
            校验失败
            <ul>
              {#each draft.validate.errors as err}
                <li>{err}</li>
              {/each}
            </ul>
            <button class="btn" type="button" data-testid="retry-with-errors" onclick={() => creator.retry()}>带错误重试</button>
          {/if}
        </div>
      {/if}

      {#if draft?.preview}
        <div class="preview-card" data-testid="preview-card">
          <div class="preview-head">
            <span class="preview-icon">{draft.preview.icon || "🧰"}</span>
            <div class="preview-meta">
              <span class="preview-name">{draft.preview.name}</span>
              <span class="preview-id">{draft.preview.id} · {draft.preview.runtime || draft.preview.toolType}{draft.preview.group ? ` · ${draft.preview.group}` : ""}</span>
            </div>
            {#if draft.preview.dangerousPermissions}
              <span class="badge-danger">危险权限</span>
            {/if}
          </div>
          <div style="font-size:12px;opacity:.85">
            动作：
            {#each draft.preview.actions as a}
              <span>{a.label}{#if a.confirm}（需确认）{/if} </span>
            {/each}
          </div>
          {#if draft.preview.permissions.length}
            <div style="font-size:11px;opacity:.75">权限：{draft.preview.permissions.join(" · ")}</div>
          {/if}

          {#if draft.preview.files.length}
            <div class="tabs">
              {#each draft.preview.files as f, i}
                <button class="tab" class:active={creator.activeFile === i} type="button" onclick={() => { creator.activeFile = i; creator.bump(); }}>{f.name}</button>
              {/each}
            </div>
            <pre class="code" data-testid="file-preview">{draft.preview.files[creator.activeFile]?.content || ""}</pre>
          {/if}
        </div>
      {/if}

      {#if draft?.test}
        <div class="validate-box" class:ok={draft.test.ok} class:bad={!draft.test.ok} data-testid="test-result">
          测试：{draft.test.ok ? "成功" : "失败"} · {draft.test.message}
        </div>
      {/if}

      {#if creator.confirmInstall}
        <div class="validate-box bad" data-testid="install-confirm">
          同名工具已存在。确认覆盖并备份？
          <div class="actions-row" style="margin-top:8px">
            <button class="btn primary" type="button" onclick={() => creator.install(true)}>覆盖安装</button>
            <button class="btn" type="button" onclick={() => { creator.confirmInstall = false; creator.bump(); }}>取消</button>
          </div>
        </div>
      {/if}

      <div class="actions-row">
        <button class="btn" type="button" data-testid="discard" onclick={() => creator.discard()}>丢弃</button>
        <button class="btn" type="button" data-testid="test-run" disabled={!draft?.validate?.ok} onclick={() => creator.test()}>测试运行</button>
        <button class="btn" type="button" data-testid="regenerate" onclick={() => creator.retry()}>重新生成</button>
        <button class="btn primary" type="button" data-testid="install" disabled={!draft?.validate?.ok} onclick={() => creator.install(false)}>安装并启用</button>
      </div>
    {:else if phase === "done"}
      <div class="done-box" data-testid="done-box">
        <h2>已安装</h2>
        <p style="margin:0;opacity:.8;font-size:13px">
          {draft?.install?.id || draft?.preview?.id} 可在「工具」tab 使用
        </p>
        {#if draft?.install?.path}
          <p style="margin:0;font-size:11px;opacity:.55;font-family:ui-monospace,Menlo,monospace">{draft.install.path}</p>
        {/if}
        <div class="actions-row">
          <button class="btn" type="button" data-testid="create-another" onclick={() => creator.resetForAnother()}>再创建一个</button>
          <button class="btn primary" type="button" data-testid="done-close" onclick={() => creator.close()}>完成并关闭</button>
        </div>
      </div>
    {/if}
  </div>
</div>
