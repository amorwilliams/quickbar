<script lang="ts">
  import { onMount } from "svelte";
  import BrandMark from "../shared/icons/BrandMark.svelte";
  import Icon from "../shared/icons/Icon.svelte";
  import { wizard, WIZARD_STEPS } from "./store.svelte";

  onMount(() => {
    void wizard.boot();
  });

  function probeText(found: boolean | undefined, path?: string | null, version?: string | null) {
    if (found) {
      const bits = [version, path].filter(Boolean);
      return bits.length ? bits.join(" · ") : "已安装";
    }
    return "未安装";
  }
</script>

<header class="wiz-header" data-testid="wizard-header">
  <div class="brand">
    <BrandMark size={16} />
    <div>
      <div class="title">Quickbar 安装向导</div>
      <div class="sub">检测并安装运行依赖 · 可随时关闭稍后继续</div>
    </div>
  </div>
  <button
    class="btn ghost"
    type="button"
    data-testid="btn-wizard-skip-all"
    disabled={wizard.busy}
    onclick={() => wizard.finish(true)}
  >
    跳过并向后
  </button>
</header>

<nav class="steps" aria-label="向导步骤" data-testid="wizard-steps">
  {#each WIZARD_STEPS as s, i}
    <button
      type="button"
      class="step"
      class:active={wizard.stepIndex === i}
      class:done={i < wizard.stepIndex}
      data-testid={`wizard-step-${s.id}`}
      disabled={wizard.busy}
      onclick={() => wizard.goTo(s.id)}
    >
      <span class="idx">{i + 1}</span>
      <span class="label">{s.label}{#if s.optional}<span class="opt">可选</span>{/if}</span>
    </button>
  {/each}
</nav>

<main class="wiz-main" data-testid="wizard-main">
  {#if wizard.step.id === "detect"}
    <section class="card" data-testid="panel-detect">
      <h2>环境检测</h2>
      <p class="help">自动检测本机平台与依赖状态，可随时重新检测。</p>
      <div class="dep" data-testid="detect-platform">
        <strong>平台</strong>
        <span class="dep-detail"
          >{wizard.deps?.platform?.os || "?"} / {wizard.deps?.platform?.arch || "?"}{#if wizard.deps?.platform?.osVersion}
            · {wizard.deps.platform.osVersion}{/if}</span
        >
      </div>
      <div class="dep">
        <strong class="dep-name"
          ><Icon
            name={wizard.deps?.brew?.found ? "circle-check" : "circle-x"}
            size={13}
            class={wizard.deps?.brew?.found ? "ok" : "missing"}
          />
          Homebrew</strong
        >
        <span
          class="dep-detail"
          class:ok={wizard.deps?.brew?.found}
          class:missing={!wizard.deps?.brew?.found}
          data-testid="detect-brew"
          >{probeText(wizard.deps?.brew?.found, wizard.deps?.brew?.path, wizard.deps?.brew?.version)}</span
        >
      </div>
      <div class="dep">
        <strong class="dep-name"
          ><Icon
            name={wizard.deps?.splash?.found ? "circle-check" : "circle-x"}
            size={13}
            class={wizard.deps?.splash?.found ? "ok" : "missing"}
          />
          Splash</strong
        >
        <span
          class="dep-detail"
          class:ok={wizard.deps?.splash?.found}
          class:missing={!wizard.deps?.splash?.found}
          data-testid="detect-splash"
          >{probeText(
            wizard.deps?.splash?.found,
            wizard.deps?.splash?.path,
            wizard.deps?.splash?.version
          )}</span
        >
      </div>
      <div class="dep">
        <strong class="dep-name"
          ><Icon
            name={wizard.deps?.node?.found ? "circle-check" : "circle-x"}
            size={13}
            class={wizard.deps?.node?.found ? "ok" : "missing"}
          />
          Node</strong
        >
        <span
          class="dep-detail"
          class:ok={wizard.deps?.node?.found}
          class:missing={!wizard.deps?.node?.found}
          data-testid="detect-node"
          >{probeText(wizard.deps?.node?.found, wizard.deps?.node?.path, wizard.deps?.node?.version)}</span
        >
      </div>
      <div class="dep">
        <strong class="dep-name"
          ><Icon
            name={wizard.deps?.deno?.found ? "circle-check" : "circle-x"}
            size={13}
            class={wizard.deps?.deno?.found ? "ok" : "missing"}
          />
          Deno</strong
        >
        <span
          class="dep-detail"
          class:ok={wizard.deps?.deno?.found}
          class:missing={!wizard.deps?.deno?.found}
          data-testid="detect-deno"
          >{probeText(wizard.deps?.deno?.found, wizard.deps?.deno?.path, wizard.deps?.deno?.version)}</span
        >
      </div>
      <div class="actions">
        <button
          class="btn"
          type="button"
          data-testid="btn-redeetect"
          disabled={wizard.busy}
          onclick={() => wizard.refresh()}><Icon name="refresh-cw" size={13} /> 重新检测</button
        >
        <button
          class="btn primary"
          type="button"
          data-testid="btn-next"
          disabled={wizard.busy}
          onclick={() => wizard.go(1)}>下一步</button
        >
      </div>
    </section>
  {:else if wizard.step.id === "brew"}
    <section class="card" data-testid="panel-brew">
      <h2>安装 Homebrew</h2>
      {#if wizard.deps?.brew?.found}
        <p class="help ok-text" data-testid="brew-ready">
          已安装：{wizard.deps.brew.path || "brew"}
        </p>
        <div class="actions">
          <button class="btn" type="button" data-testid="btn-back" onclick={() => wizard.go(-1)}
            >上一步</button
          >
          <button class="btn primary" type="button" data-testid="btn-next" onclick={() => wizard.go(1)}
            >下一步</button
          >
        </div>
      {:else}
        <p class="help">
          Homebrew 用于安装 Splash / Node / Deno。官方说明：
          <code>{wizard.deps?.brewInstallUrl || "https://brew.sh"}</code>
        </p>
        <pre class="pre" data-testid="brew-cmd">{wizard.deps?.brewInstallCmd || ""}</pre>
        <p class="help">
          应用内会尝试非交互安装；若需要管理员密码，请复制上方命令到「终端」手动执行。
        </p>
        <div class="actions">
          <button class="btn" type="button" data-testid="btn-back" onclick={() => wizard.go(-1)}
            >上一步</button
          >
          <button
            class="btn primary"
            type="button"
            data-testid="btn-install-brew"
            disabled={wizard.busy}
            onclick={() => wizard.install("brew")}
            ><Icon name="download" size={13} /> 安装 Homebrew</button
          >
          <button class="btn ghost" type="button" data-testid="btn-skip" onclick={() => wizard.go(1)}
            >稍后 / 跳过</button
          >
        </div>
      {/if}
    </section>
  {:else if wizard.step.id === "splash"}
    <section class="card" data-testid="panel-splash-install">
      <h2>安装 Splash</h2>
      {#if wizard.deps?.splash?.found}
        <p class="help ok-text" data-testid="splash-ready">
          已安装：{wizard.deps.splash.path || "splash"}
        </p>
        <div class="actions">
          <button class="btn" type="button" data-testid="btn-back" onclick={() => wizard.go(-1)}
            >上一步</button
          >
          <button class="btn primary" type="button" data-testid="btn-next" onclick={() => wizard.go(1)}
            >下一步</button
          >
        </div>
      {:else}
        <p class="help">
          推荐 <code>{wizard.deps?.splashInstallCmd || "brew install incoai/tap/splash"}</code>
        </p>
        {#if wizard.deps?.platform?.splashBrewSupported === false}
          <p class="help error-text" data-testid="splash-blocker">
            {wizard.deps.platform.splashBrewBlocker || "当前平台不支持通过 Homebrew 安装 Splash"}
          </p>
        {:else if !wizard.deps?.brew?.found}
          <p class="help error-text">请先安装 Homebrew，再安装 Splash。</p>
        {/if}
        <div class="actions">
          <button class="btn" type="button" data-testid="btn-back" onclick={() => wizard.go(-1)}
            >上一步</button
          >
          <button
            class="btn primary"
            type="button"
            data-testid="btn-install-splash"
            disabled={wizard.busy ||
              !wizard.deps?.brew?.found ||
              wizard.deps?.platform?.splashBrewSupported === false}
            onclick={() => wizard.install("splash")}
            ><Icon name="download" size={13} /> 安装 Splash</button
          >
          <button class="btn ghost" type="button" data-testid="btn-skip" onclick={() => wizard.go(1)}
            >稍后 / 跳过</button
          >
        </div>
      {/if}
    </section>
  {:else if wizard.step.id === "runtimes"}
    <section class="card" data-testid="panel-runtimes">
      <h2>可选运行时 Node / Deno</h2>
      <p class="help">Node 用于脚本工具；Deno 可选，并支持沙箱权限声明。可跳过。</p>
      <div class="dep">
        <div>
          <strong>Node</strong>
          <span
            class="dep-detail"
            class:ok={wizard.deps?.node?.found}
            class:missing={!wizard.deps?.node?.found}
            data-testid="runtime-node"
            >{probeText(wizard.deps?.node?.found, wizard.deps?.node?.path, wizard.deps?.node?.version)}</span
          >
        </div>
        {#if !wizard.deps?.node?.found}
          <button
            class="btn"
            type="button"
            data-testid="btn-install-node"
            disabled={wizard.busy || !wizard.deps?.brew?.found}
            onclick={() => wizard.install("node")}><Icon name="download" size={13} /> 安装 Node</button
          >
        {/if}
      </div>
      <div class="dep">
        <div>
          <strong>Deno</strong>
          <span
            class="dep-detail"
            class:ok={wizard.deps?.deno?.found}
            class:missing={!wizard.deps?.deno?.found}
            data-testid="runtime-deno"
            >{probeText(wizard.deps?.deno?.found, wizard.deps?.deno?.path, wizard.deps?.deno?.version)}</span
          >
        </div>
        {#if !wizard.deps?.deno?.found}
          <button
            class="btn"
            type="button"
            data-testid="btn-install-deno"
            disabled={wizard.busy || !wizard.deps?.brew?.found}
            onclick={() => wizard.install("deno")}><Icon name="download" size={13} /> 安装 Deno</button
          >
        {/if}
      </div>
      <div class="actions">
        <button class="btn" type="button" data-testid="btn-back" onclick={() => wizard.go(-1)}
          >上一步</button
        >
        <button class="btn ghost" type="button" data-testid="btn-skip" onclick={() => wizard.go(1)}
          >跳过</button
        >
        <button class="btn primary" type="button" data-testid="btn-next" onclick={() => wizard.go(1)}
          >下一步</button
        >
      </div>
    </section>
  {:else if wizard.step.id === "models"}
    <section class="card" data-testid="panel-models">
      <h2>Splash 模型目录</h2>
      <p class="help">选择本机 GGUF 模型根目录；选完立即扫描。</p>
      <div class="row">
        <code class="path" data-testid="models-path">{wizard.status?.modelsRoot || "（未设置）"}</code>
        <button
          class="btn primary"
          type="button"
          data-testid="btn-pick-models"
          disabled={wizard.busy}
          onclick={() => wizard.pickModels()}><Icon name="folder-open" size={13} /> 选择目录…</button
        >
      </div>
      {#if wizard.status?.modelsError}
        <p class="help error-text" data-testid="models-error">{wizard.status.modelsError}</p>
      {:else if (wizard.status?.modelsCount ?? 0) > 0}
        <p class="help ok-text" data-testid="models-count">
          检测到 {wizard.status?.modelsCount} 个模型
        </p>
        <ul class="model-list" data-testid="model-names">
          {#each wizard.status?.modelNames || [] as name}
            <li>{name}</li>
          {/each}
        </ul>
      {:else if wizard.status?.modelsRoot}
        <p class="help error-text" data-testid="models-empty">目录里没找到模型</p>
      {/if}
      <div class="row" style="margin-top: 8px">
        <code class="path" data-testid="draft-path">{wizard.status?.draftRoot || "（draft 可选）"}</code>
        <button
          class="btn"
          type="button"
          data-testid="btn-pick-draft"
          disabled={wizard.busy}
          onclick={() => wizard.pickDraft()}>选择 draft…</button
        >
      </div>
      <div class="actions">
        <button class="btn" type="button" data-testid="btn-back" onclick={() => wizard.go(-1)}
          >上一步</button
        >
        <button class="btn ghost" type="button" data-testid="btn-skip" onclick={() => wizard.go(1)}
          >稍后设置</button
        >
        <button class="btn primary" type="button" data-testid="btn-next" onclick={() => wizard.go(1)}
          >下一步</button
        >
      </div>
    </section>
  {:else if wizard.step.id === "pi"}
    <section class="card" data-testid="panel-pi">
      <h2>Pi 集成（可选）</h2>
      <p class="help">将 Splash 写入 pi 的 models.json（providers.splash）。可跳过。</p>
      <div class="dep">
        <strong>pi</strong>
        <span
          class="dep-detail"
          class:ok={wizard.status?.pi?.pi?.found}
          class:missing={!wizard.status?.pi?.pi?.found}
          data-testid="pi-binary"
          >{probeText(
            wizard.status?.pi?.pi?.found,
            wizard.status?.pi?.pi?.path,
            wizard.status?.pi?.pi?.version
          )}</span
        >
      </div>
      <div class="dep">
        <strong>Splash 配置</strong>
        <span
          class="dep-detail"
          class:ok={wizard.status?.pi?.splashConfigured}
          class:missing={!wizard.status?.pi?.splashConfigured}
          data-testid="pi-configured"
          >{wizard.status?.pi?.splashConfigured
            ? `已配置（${wizard.status?.pi?.splashModelCount ?? 0} 模型）`
            : "未配置"}</span
        >
      </div>
      <div class="actions">
        <button class="btn" type="button" data-testid="btn-back" onclick={() => wizard.go(-1)}
          >上一步</button
        >
        <button
          class="btn primary"
          type="button"
          data-testid="btn-configure-pi"
          disabled={wizard.busy || !wizard.status?.pi?.pi?.found}
          onclick={() => wizard.configurePi()}><Icon name="cpu" size={13} /> 配置 Pi</button
        >
        <button class="btn ghost" type="button" data-testid="btn-skip" onclick={() => wizard.go(1)}
          >跳过</button
        >
        <button class="btn" type="button" data-testid="btn-next" onclick={() => wizard.go(1)}
          >下一步</button
        >
      </div>
    </section>
  {:else}
    <section class="card" data-testid="panel-done">
      <h2>完成</h2>
      <p class="help">可以开始使用 Quickbar。需要时也可在设置中重新运行向导。</p>
      <ul class="summary" data-testid="done-summary">
        <li>
          Homebrew：{wizard.deps?.brew?.found ? "就绪" : "缺失"}
        </li>
        <li>
          Splash：{wizard.deps?.splash?.found ? "就绪" : "缺失"}
        </li>
        <li>
          模型：{wizard.status?.modelsCount ?? 0} 个
        </li>
        <li>
          Pi：{wizard.status?.pi?.splashConfigured ? "已配置" : wizard.status?.pi?.pi?.found ? "未配置" : "未安装"}
        </li>
      </ul>
      {#if wizard.deps?.splash?.found}
        <p class="help">可在面板中启动 Splash 并切换模型。</p>
      {/if}
      <div class="actions">
        <button class="btn" type="button" data-testid="btn-back" onclick={() => wizard.go(-1)}
          >上一步</button
        >
        <button
          class="btn primary"
          type="button"
          data-testid="btn-finish"
          disabled={wizard.busy}
          onclick={() => wizard.finish(true)}><Icon name="check" size={13} /> 开始使用</button
        >
      </div>
    </section>
  {/if}

  {#if wizard.installOutput}
    <pre class="pre" data-testid="install-output">{wizard.installOutput}</pre>
  {/if}
  {#if wizard.note}
    <p class="status" class:error={wizard.noteError} role="status" data-testid="wizard-status">
      {wizard.note}
    </p>
  {/if}
</main>

<style>
  :global(body.wizard-body) {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
    user-select: text;
  }
  .wiz-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 16px 10px;
    border-bottom: 1px solid var(--line);
    background: var(--bg);
    flex-shrink: 0;
  }
  .brand {
    display: flex;
    gap: 10px;
    align-items: flex-start;
  }
  .title {
    font-size: 15px;
    font-weight: 650;
  }
  .sub {
    margin-top: 2px;
    font-size: 11px;
    color: var(--muted);
  }
  .steps {
    display: flex;
    gap: 4px;
    padding: 10px 12px;
    overflow-x: auto;
    border-bottom: 1px solid var(--line);
    flex-shrink: 0;
    background: var(--bg);
  }
  .step {
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 10px;
    padding: 5px 9px;
    border-radius: var(--radius-pill);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
    transition:
      background var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
  }
  .step:hover {
    color: var(--text);
    background: rgba(255, 255, 255, 0.04);
  }
  .step.active {
    color: #dfe4ff;
    border-color: var(--accent-border);
    background: var(--accent-soft);
  }
  .step.done .idx {
    background: var(--accent-dim);
    color: var(--text);
  }
  .idx {
    width: 16px;
    height: 16px;
    border-radius: var(--radius-pill);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: var(--surface-2);
    font-size: 9px;
  }
  .opt {
    margin-left: 4px;
    font-size: 9px;
    opacity: 0.7;
  }
  .wiz-main {
    flex: 1;
    overflow: auto;
    padding: 14px 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .card {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-xl);
    padding: 14px 16px;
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
    font-size: 13px;
    font-weight: 600;
  }
  .help {
    margin: 0;
    font-size: 11px;
    color: var(--muted);
    line-height: 1.45;
  }
  .ok-text {
    color: var(--status-ok);
  }
  .error-text {
    color: var(--danger);
  }
  .dep {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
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
  .dep-detail {
    display: block;
    font-size: 10px;
    color: var(--muted);
    margin-top: 2px;
    word-break: break-all;
    text-align: right;
  }
  .dep-detail.ok {
    color: var(--status-ok);
  }
  .dep-detail.missing {
    color: var(--danger);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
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
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 6px;
  }
  .btn {
    border: 1px solid var(--line);
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    font-size: 11px;
    padding: 6px 11px;
    border-radius: var(--radius-md);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    transition:
      background var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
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
  .pre {
    margin: 0;
    max-height: 160px;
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
  .model-list,
  .summary {
    margin: 0;
    padding-left: 18px;
    font-size: 11px;
    color: var(--text);
  }
  .status {
    margin: 0;
    font-size: 11px;
    color: var(--muted);
  }
  .status.error {
    color: var(--danger);
  }
</style>
