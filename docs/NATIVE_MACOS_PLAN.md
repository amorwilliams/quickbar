# Quickbar macOS 原生 UI 迁移规划

> **Phase 5 已完成（0.6.0）**：自研 Swift 更新器、universal 打包（`scripts/package-macos.sh`）、CI tag Release 双签名、旧 0.5.0 minisign/shim 兼容。下文为历史规划原文，细节以当前仓库与 README 为准。  
> 只读检查基准：`~/Work/quickbar`，`main`，v0.5.0，提交 `eacc6cb`。以下原为规划，未修改代码、未提交、未 push。  
> 结论先行：**Rust `core/` + `plugins/` 对 Tauri 零依赖，可以整体保留并拆成独立 `quickbar-core` crate + `quickbar-daemon` 二进制；CLI 保持薄壳和旧 JSON-lines 协议；Swift 用纯 AppKit + SwiftUI 重写展示层，先补 daemon IPC/事件协议，再逐阶段替换 UI。**  
> **Phase 6 结构清理已提前执行**：仓库布局为 `macos/` + `rust/{quickbar-core,quickbar-daemon,quickbar-cli}`；`src-tauri/` / `web/` / Node 前端已删除；路径与构建命令以新布局为准（见 README / SWIFT_DEV）。Swift 功能仍按 Phase 3/4 迁移。

---

## 1. 现状盘点

### 1.1 保留的 Rust core/daemon/IPC/plugin 模块

核心目录 `src-tauri/src/core/` 与 `src-tauri/src/plugins/` **没有 `use tauri::...`**（已用 `grep -rn 'tauri'` 确认，仅有注释/`CARGO_MANIFEST_DIR` 路径注释），可直接剥离。

| 模块 | 路径 | 职责 | 迁移处理 |
|---|---|---|---|
| Daemon 状态机 | `src-tauri/src/core/daemon.rs` | `Daemon`：registry/search_index/creator/suggest_gate/semantic_index/history_index/related_index；工具运行、prefs、config、deps、wizard、pi、audit、metrics、creator 生命周期 | 直接保留，移入 `quickbar-core` |
| IPC | `src-tauri/src/core/ipc.rs` | Unix socket 监听、每连接线程、NDJSON `{method,params}` → `{ok,result/error}` | 保留并扩展订阅/事件/id/限制 |
| 运行时文件 | `core/runtime.rs` | `runtime.json`、pid、socket、`daemon_reachable()`、`ping_socket()` | 保留；daemon 单例逻辑复用 |
| 路径 | `core/paths.rs` | 数据目录 `Application Support/com.quickbar.app`、socket、prefs、builtin/data/home tools 目录 | 保留；修正 `CARGO_MANIFEST_DIR` 层级 |
| 偏好 | `core/prefs.rs` | `preferences.json`、pinned/usage/theme/opacity/shortcut/ai_suggestions/semantic/wizard 等 | 保留，daemon 成为唯一写者 |
| 注册表/搜索 | `core/registry.rs`, `core/search/` | YAML 加载、SearchIndex、拼音首字母/全拼 | 保留 |
| 动作/审计/日志 | `core/actions.rs`, `core/audit.rs`, `core/logging.rs`, `core/rotate.rs` | 动作执行、审计 JSONL、daemon.log、crash.log | 保留 |
| 插件/运行时 | `core/plugin.rs`, `plugins/{splash,script,declarative}`, `core/script.rs`, `core/platform.rs` | 内置 Splash、脚本/声明式工具、PATH 探测 | 保留 |
| 工具开发 | `core/tooldev/*`, `core/seed.rs` | validate/test/install/uninstall/scaffold/metadata/seed | 保留 |
| 创建工具 | `core/creator/*` | `CreatorService`、`ToolGenerationProvider`、PiProvider、draft 验证/安装 | 保留；事件改接 EventBus |
| 建议/语义/历史 | `core/suggest/*`, `core/embed/*`, `core/history/*` | SearchIndex→Semantic→LLM 管线、Ollama、历史语义搜索、Tool RAG | 保留 |
| 状态/图标 | `core/status.rs`, `core/icons.rs`, `core/deps.rs`, `core/pi.rs`, `core/autostart.rs`, `core/window_state.rs`, `core/detach.rs` | 状态探测、图标、依赖检测/安装、Pi、自启动、窗口几何、setsid | 保留；`autostart` 需改目标为 Swift `Quickbar.app` |
| 资源 | `tools/`, `prompts/`, `skills/quickbar-tool-maker/` | 工具清单、creator prompt、skill | 保留；打包进 `Contents/Resources/` |

CLI 现状：`src-tauri/cli` 是独立二进制 `quickbar`，只做 clap 参数、`QUICKBAR_DATA`/`runtime.json`、Unix socket 调用、人类/JSON 输出；已调用方法包括 `ping/list_tools/search_tools/suggest_tools/status/models/run/pin/unpin/move/stats/permissions/audit/audit_clear/metrics/config_*/deps_*/doctor/pi_*/autostart_*/theme_*/search_history/tooldev_*` 等。**旧协议必须继续可用**。

### 1.2 Tauri 耦合点（精确清单）

主要耦合集中在 `src-tauri/src/lib.rs`、`src-tauri/src/commands/*` 和构建配置，core/plugins 不耦合：

| 位置 | 耦合内容 |
|---|---|
| `src-tauri/src/lib.rs` | `run()` 中的 `tauri::Builder`、`.plugin(shell/dialog/updater/global-shortcut)`、`invoke_handler!`（全部命令注册）、`setup()` 的 tray `TrayIconBuilder`、菜单项、`app.global_shortcut()`、`WebviewWindow` show/hide/focus、`app.emit`（`tools-changed`/`creator-event`/`spotlight-*`/`panel-shown`/`update-*`/`shortcut-status` 等）、`start_tools_watcher` 内 `app.emit`、`set_activation_policy(Accessory/Regular)`、窗口事件（blur 隐藏、settings/wizard 几何/CloseRequested）、`updater.check()` / `spawn_silent_update_check`、启动单实例/清 runtime/seed/semantic warmup |
| `src-tauri/src/main.rs` | `quickbar_lib::run()`，二进制 `quickbar-app` |
| `src-tauri/src/commands/` | `tools.rs`, `creator.rs`, `panel.rs`, `hotkey.rs`, `theme.rs`, `splash.rs`, `windows.rs`, `wizard.rs`, `deps.rs`, `observability.rs`, `pi.rs`, `update.rs`, `autostart.rs`；既有 Tauri command，也有直接对 `Prefs`/`open`/`AppHandle`/文件对话框/updater 的操作 |
| `src-tauri/Cargo.toml` | `[workspace] members=[".","cli"]`；`[package] quickbar`；`[lib] quickbar_lib` crate-type `staticlib/cdylib/rlib`；`[[bin]] quickbar-app`；依赖 `tauri` (tray-icon/image-png/macos-private-api)、`tauri-plugin-shell/dialog/updater/global-shortcut`、`tauri-build`、`notify`（当前仅 lib watcher 用） |
| `src-tauri/build.rs` | `tauri_build::build()` |
| `src-tauri/tauri.conf.json` | `productName Quickbar`、`identifier com.quickbar.desktop`、3 个窗口（spotlight/settings/wizard）、CSP、bundle resources（`tools`/`skills`/`prompts`）、`externalBin: binaries/quickbar-cli`、macOS min 11.0、updater pubkey/endpoints |
| `src-tauri/capabilities/default.json` | 窗口/event/tray/shell/dialog/updater 权限和自定义 permission 列表 |
| `src-tauri/permissions/quickbar.toml` | 每个 Tauri command 的 ACL 组（`allow-list-tools`、`allow-creator` 等） |
| `src-tauri/gen/schemas/*` | Tauri 生成的 ACL/schema 文件（被 gitignore） |
| `web/` | Svelte 5 MPA：`web/src/panel/*`、`settings/*`、`wizard/*`、`creator/*`；`web/src/shared/tauri.ts` 直接 `window.__TAURI__.core.invoke/event.listen`；`web/*.html` |
| `scripts/` | `build-cli.mjs`, `prepare-cli-bin.mjs`, `build-macos.sh`, `ensure-macos-artifacts.sh`, `generate-latest-json.mjs`, `run-checks.mjs`, `check-*.mjs`（Playwright/静态 UI 检查），`gen_icons.py` |
| `package.json` | `@tauri-apps/cli`、Svelte/Vite/Playwright、`build:web/build:cli/prepare-cli-bin/build:universal/check:ui` |
| `.github/workflows/build.yml` | `ui-checks` Ubuntu 安装 Tauri GTK/WebKit 依赖、`npm run build:web`、Playwright；`macos` 用 `tauri build`、Tauri externalBin、Tauri updater artifacts、`ensure-macos-artifacts.sh`、Node 生成 latest.json |

注意两个 ID/路径不一致，迁移时必须保持兼容：
- Tauri `identifier` = `com.quickbar.desktop`（bundle id、签名 identifier、autostart 名称）。
- 实际数据目录 = `~/Library/Application Support/com.quickbar.app`（`core/paths.rs` 硬编码，**不能改**，否则丢 prefs/tools/audit/drafts）。
- 旧 localStorage 键：`quickbar.themePreference`、`quickbar.spotlightOpacity`、`quickbar.creatorPromptDraft`、`quickbar.searchHistory`、`quickbar.toolExpanded`、`quickbar.groupCollapsed`。

### 1.3 Swift UI 需要的全部 IPC 方法

#### A. 现有 `core/ipc.rs` 已实现方法（保持兼容）

```text
ping
list_tools
search_tools              {query|q, limit?}
suggest_tools             {query|q}
suggest_cancel
ai_suggestions_get / get_ai_suggestions
ai_suggestions_set / set_ai_suggestions {provider|value}
list_suggestion_models / suggestion_models
suggestion_status
get_semantic_settings / semantic_settings_get
refresh_semantic_settings / semantic_settings_refresh
set_semantic_settings / semantic_settings_set {enabled?, embeddingModel?, embeddingKeepAlive?}
pull_embedding_model / ollama_pull_embedding {model}
status                    {tool?}
models                    {tool?}
run                       {tool, action, model?, confirmed?, source?}
audit                     {limit?}
audit_clear
search_history            {query?, limit?, sinceTs?}
metrics
permissions
pin / unpin / move        {tool, direction?}
stats / stats_clear
prefs                     // 目前仅返回 data_dir/prefs 路径
config_get / config_set / config_unset
deps_status
doctor
deps_install              {package?}
wizard_status / wizard_complete {completed?}
pi_status / pi_configure
tools_dirs
autostart_get / autostart_set {enabled}
theme_get / theme_set {preference|theme}
spotlight_opacity_get / get_spotlight_opacity
spotlight_opacity_set / set_spotlight_opacity {percent|opacity}
reload
load_errors
tooldev_validate / tooldev_test / tooldev_install
tooldev_uninstall / uninstall_user_tool
update_tool_metadata
tooldev_templates / tooldev_scaffold
```

#### B. 目前仅通过 Tauri command 暴露、Swift 需要补齐/迁移的方法

| 领域 | Tauri command / 现状 | 新架构处理 |
|---|---|---|
| Creator 全套 | `get_creator_bootstrap`, `get_creator_providers`, `get_creator_draft`, `creator_start`, `creator_cancel`, `creator_discard`, `creator_retry`, `creator_test`, `creator_install`（**IPC 完全缺失**） | **全部新增 daemon IPC 方法**，名称保持不变；`creator_start` 参数兼容 `provider/prompt/runtime/toolId/name/model/timeoutSecs/retryErrors` 及 snake_case 别名 |
| 快捷键 | `get_global_shortcut`, `set_global_shortcut`, `get_creator_shortcut`, `set_creator_shortcut`（直接改 `Prefs`，注册由 `tauri-plugin-global-shortcut` 做） | 新增 `shortcut_get` / `shortcut_set`（`kind: "global"|"creator"`）或兼容旧名；daemon 只持久化 prefs + 返回解析后的 accelerator/display/default/enabled，**注册由 Swift Carbon 完成**；变更广播 `prefs-changed` |
| 重置偏好 | `reset_prefs`（daemon 已有 `reset_prefs()`，IPC 未暴露） | 新增 `reset_prefs` / `prefs_reset` |
| 版本/应用信息 | `get_app_version` | 扩展 `ping` 返回 `{service, version, protocol, pid}`；Swift 也可读 `Bundle.main`；`diagnostics_text` 接收 `appVersion` |
| Splash 配置批操作 | `set_splash_config {modelsRoot,draftRoot,clearModelsRoot,clearDraftRoot}` | 新增 `splash_config_set`（内部调 `config_set/unset`，返回 `SplashConfigView` 并广播 `tools-changed`）；已有 `config_*` 仍兼容 |
| 诊断导出 | `export_diagnostics`（Tauri 里同时弹保存面板） | 拆为 `diagnostics_text {appVersion?}` 返回纯文本；保存面板由 Swift `NSSavePanel` 做 |
| 日志/审计打开 | `open_audit_log`, `open_daemon_log`, `open_data_dir`, `open_user_tools_dir`, `open_data_tools_dir`, `open_path` | **不需要 daemon IPC**：Swift `NSWorkspace.shared.open(URL(fileURLWithPath:))`；路径从 `tools_dirs`/`doctor`/`metrics` 取；可加可选 `logs_tail {file,limit}` 给设置页预览 |
| 文件夹选择 | `pick_splash_models_dir`, `pick_splash_draft_dir`, `clear_splash_*` | **Swift `NSOpenPanel` 选路径**，然后调用 `config_set/config_unset` 或 `splash_config_set`；`clear_*` 调 `config_unset`；daemon 负责 emit `tools-changed` |
| 窗口/面板/托盘 | `hide_panel`, `reveal_spotlight`, `resize_panel`, `open_spotlight_tab`, `open_settings_window`, `open_wizard_window`, `close_wizard_window`, `open_creator_window`, `close_creator_window`, `resize_creator`, `set_window_background` | **纯 Swift 本地实现**，不经过 daemon |
| 更新 | `check_update`, `install_update` | **纯 Swift Updater**；不从 daemon 暴露 |
| 主题/系统外观 | `get_theme`, `set_theme` 已有 IPC；`set_window_background` 纯 UI | Swift 调 `theme_get/theme_set`，本地控制 `NSAppearance`/`NSVisualEffectView` |
| 自动启动 | `get_autostart`, `set_autostart` 已有 IPC | 保留 IPC，但 `core/autostart.rs` 目标改为 Swift `Quickbar.app`（详见 2.8） |
| 历史/语义/建议 | `search_history`, semantic/suggest 已有 IPC | Swift 直接使用；`suggest_cancel` 走独立连接或异步取消 |
| 兼容别名 | 旧 web 大量用 Tauri 名：`list_tools`, `get_deps_status`, `get_doctor_report`, `get_metrics`, `get_permissions_report`, `get_audit_tail`, `get_tools_dirs`, `get_pi_status`, `configure_pi`, `get_wizard_status`, `set_wizard_completed`, `get_autostart`, `set_autostart`, `get_theme`, `set_theme`, `get_spotlight_opacity`, `set_spotlight_opacity`, `usage_stats`, `clear_usage_stats`, `reload_tools`, `pin_tool`, `unpin_tool`, `move_pinned_tool`, `list_splash_models`, `get_splash_config`, `list_suggestion_models`, `get_ai_suggestions`, `set_ai_suggestions`, `suggest_tools`, `suggest_cancel`, `get_semantic_settings`, `refresh_semantic_settings`, `set_semantic_settings`, `pull_embedding_model` | **建议在 Phase 1 于 `ipc.rs::dispatch` 增加别名**，映射到现有 daemon 方法，Swift 可 1:1 平滑迁移并减少参数名错误 |

#### C. 需要新增的推送/事件机制与 Unix socket 协议扩展

当前协议：单连接请求 `{"method":"...","params":{...}}\n`，响应 `{"ok":true,"result":...}\n` 或 `{"ok":false,"error":"..."}\n`；无 request id、无订阅、无行大小限制。建议协议 v2（向后兼容 v1）：

**1) Request/Response v2**
```json
{"id":"req-42","method":"list_tools","params":{}}
{"id":"req-42","ok":true,"result":[...]}
{"id":"req-42","ok":false,"error":"...","code":"invalid_params"}
```
- `id` 可选（string/number）；无 `id` 时响应保持旧格式 `{ok,result/error}`，CLI/旧脚本无需改。
- 错误新增可选 `code`：`invalid_json`、`unknown_method`、`invalid_params`、`too_large`、`timeout`、`cancelled`、`internal`；旧客户端忽略未知字段。
- Server 端处理：新增 `protocol: 2` 于 `ping` 结果；`ping` 仍保持 `service:"quickbar"` 供旧 CLI 判断成功。

**2) 订阅/事件帧**
```json
// 订阅请求（专用 event 连接）
{"id":"sub-1","method":"subscribe","params":{"events":["tools-changed","creator-event","prefs-changed","status-changed","ollama-pull-progress"]}}
{"id":"sub-1","ok":true,"result":{"subscribed":["tools-changed","creator-event","prefs-changed","status-changed","ollama-pull-progress"]}}
// 之后服务端单向推送（newline-delimited）
{"event":"tools-changed","payload":{"reason":"reload"},"seq":12}
{"event":"creator-event","payload":{"kind":"log","stream":"stdout","line":"..."},"seq":13}
{"event":"prefs-changed","payload":{"keys":["theme","spotlightOpacity"]},"seq":14}
{"event":"status-changed","payload":{"toolId":"splash"},"seq":15}
```
- `subscribe` 连接订阅成功后变为**单向事件流**；不再处理普通请求，客户端关闭 socket 即退订；`unsubscribe` 可选实现。
- 事件帧顶层用 `"event"` 区分响应（响应无 `event` 字段）；`seq` 单调递增用于断线判断/去重。
- 普通请求仍走“一请求/短连接”或“每请求一连接”；**不要让 `suggest_tools` 阻塞同一条连接上的 cancel**。Swift 用 `suggest` 请求连接 + 独立 `suggest_cancel` 连接（daemon 每个连接独立线程，共享 `SuggestGate` 可取消当前请求）；可选给 `suggest_tools` 加 `requestId`，`suggest_cancel {requestId?}` 精确取消（`SuggestGate` 增加活动 id map）。
- 可加每 30s `{"event":"heartbeat","payload":{"ts":...}}` 检测半开连接；Swift 忽略或用于重连。

**3) 事件目录与触发点**

| 事件 | payload 建议 | daemon 触发点（改造位置） |
|---|---|---|
| `tools-changed` | `{reason}` | `Daemon::bump()`、`reload_registry()` / `tooldev_install/uninstall/update_tool_metadata`、Splash config 变更、creator_install、`core/watcher.rs` 文件监听（300ms debounce） |
| `status-changed` | `{toolId?}` | `Daemon::run_with_options` 成功/失败后、`reload_registry()`；Swift 仍保留可见时 5–10s fallback 刷新（旧面板 `FALLBACK_REFRESH_MS`） |
| `creator-event` | `CreatorEvent`（保持现有 `{kind:status/log/tool_call/file_written/validation/done/error,...}`） | `CreatorService::set_event_hook` → `EventBus`（流式日志/工具调用） |
| `creator-changed` | `{draft: CreatorDraftView|null}` 或 `{phase,draftId}` | `CreatorService::push_event` 后、`creator_start/cancel/discard/retry/test/install`；Swift 可直接刷新草稿，或仍调用 `get_creator_draft`（推荐两种都支持） |
| `prefs-changed` | `{keys:[...], source?}` | `set_theme`、`set_spotlight_opacity`、`set_ai_suggestions`、`set_semantic_settings`、`reset_prefs`、`shortcut_set`、`set_autostart` |
| 兼容旧事件 | `theme-changed {preference,preferenceId}`、`spotlight-opacity-changed {percent,opacity}`、`ai-suggestions-changed {provider}` | 在 daemon 对应方法中同时广播（旧 Tauri command 目前在前端命令层 emit，迁入 daemon 后所有前端一致） |
| `ollama-pull-progress` | `{phase:"start"|"progress"|"done"|"error",model,ok?,line?}` | `Daemon::pull_embedding_model` 把回调传给 `core::embed::ollama::pull_model`；改造 `drain_pull_stream` 逐行回调并广播 |
| 纯 Swift 本地事件 | `update-available`、`update-check-result`、`settings-check-update`、`spotlight-open-tab`、`spotlight-prepare-show`、`spotlight-shown`、`spotlight-hidden`、`shortcut-status`、`creator-opened` | 不进 daemon；Swift `NotificationCenter`/AppDelegate 内部处理 |

**4) 超时/大小/并发限制**
- 请求行上限：`MAX_REQUEST_LINE = 1 MiB`（`read_until` 受限读取，超限返回 `{"ok":false,"code":"too_large"}` 并关闭连接）；响应/客户端读取上限：`MAX_RESPONSE_LINE = 16 MiB`（`list_tools` 含 `icon_url` base64 可能较大；后续可加 `list_tools {includeIcons:false}` + 单独取图标）。
- 空闲连接超时：普通连接 60s 读超时（长操作执行期间不读，不设总执行超时）；写入超时 5s；事件订阅连接允许长连接。
- 最大并发连接数：例如 128，`accept_loop` 用 `AtomicUsize` 计数，超限拒绝；每连接独立线程。
- 权限：保留 socket `0600`；增加 `getpeereid(fd, &uid, &gid)` 校验对端 uid == 当前 uid，拒绝其他用户。
- Daemon 关闭：新增 IPC `shutdown`（`{}`，返回 `ok` 后置停止标志，main 退出时 `clear_runtime_if_ours()` + `IpcServer::Drop` 清 socket）或 Swift 发 `SIGTERM`；两者都实现更稳。

**5) Rust 侧协议基础设施（Phase 1 新增）**
- `core/events.rs`：`EventBus`（`subscribe() -> mpsc::Receiver<EventFrame>`、`broadcast(event, payload)`、`subscriber_count()`，广播时清理断开订阅者；`EventFrame {event, payload, seq}`）。
- `Daemon` 增加 `events: Arc<EventBus>`、`events()` accessor；`Daemon::new` 内创建 `CreatorService` 后设置 `set_event_hook` 转发到 bus；保留 `set_notify` 作为 Phase 1 Tauri 过渡，Phase 5 删除。
- `core/watcher.rs`：把 `lib.rs::start_tools_watcher` 移入 core，改为调用 `daemon.reload_registry()` + bus 广播；依赖 `notify = "6"` 移入 core crate（或 daemon crate，若保留在 daemon bin 内）。

### 1.4 数据/状态位置兼容表

| 数据 | 路径/键 | 新架构归属 |
|---|---|---|
| prefs | `~/Library/Application Support/com.quickbar.app/preferences.json` | daemon 所有；Swift 仅通过 IPC 读写 |
| runtime/socket | 同目录 `runtime.json`、`quickbar.sock` | daemon 所有 |
| tools | builtin `Resources/tools` < data `.../com.quickbar.app/tools` < `~/.quickbar/tools` | daemon 加载；Swift 只展示/打开目录 |
| audit/logs | `.../com.quickbar.app/audit.jsonl`、`logs/daemon.log`、`logs/crash.log` | daemon 写；Swift 读取路径并 `NSWorkspace.open` |
| drafts | `.../com.quickbar.app/drafts/<id>/` | daemon CreatorService |
| prompts/skills | bundle `Contents/Resources/prompts`、`Contents/Resources/skills/quickbar-tool-maker/SKILL.md` | daemon 读取；`resolve_prompts_dir`/`resolve_skill_path` 已支持 `../Resources/...` 相对 exe |
| settings 窗口几何 | `.../com.quickbar.app/window_state.json`（`{settings:{x,y,width,height}}`） | 由 Swift 直接读写保持兼容（或经 IPC 新方法；推荐 Swift 读写同名 JSON） |
| UI 草稿/偏好 | 旧 localStorage 键（`quickbar.creatorPromptDraft`, `quickbar.searchHistory`, `quickbar.toolExpanded`, `quickbar.groupCollapsed`, `quickbar.themePreference`, `quickbar.spotlightOpacity`） | Swift `UserDefaults.standard`（UI-only）；creator 未提交 prompt draft 可写 `.../com.quickbar.app/ui_state.json` 以便诊断/迁移；theme/opacity 以 prefs 为准 |
| autostart | LaunchAgent plist（`auto-launch` 写） | daemon `core/autostart.rs` 改为指向 Swift `Quickbar.app` |

---

## 2. 目标架构

### 2.1 Rust 独立 daemon 与 workspace 拆分

#### 最终目录结构（Phase 1 过渡路径见 §4）

```text
Cargo.toml                         # 可选最终 workspace root
crates/
  quickbar-core/                   # 无任何 tauri 依赖的库
    Cargo.toml
    src/lib.rs                     # pub mod core; pub mod plugins;
    src/core/**                    # 原 src-tauri/src/core 整体迁入
    src/plugins/**                 # 原 src-tauri/src/plugins 整体迁入
  quickbar-daemon/
    Cargo.toml
    src/main.rs                    # 新二进制 quickbar-daemon
  quickbar-cli/
    Cargo.toml
    src/**                         # 原 src-tauri/cli（薄壳）
macos/
  Package.swift
  Sources/Quickbar/
  Sources/QuickbarKit/
  Tests/QuickbarKitTests/
  Resources/Info.plist
```

**Phase 1 取最小风险路径**：保留 `src-tauri/` 作为 Cargo workspace 根（继续支持旧 Tauri build），新增成员：
- `src-tauri/crates/quickbar-core`（`git mv src-tauri/src/core src-tauri/crates/quickbar-core/src/core`；`git mv src-tauri/src/plugins .../src/plugins`；新建 `src/lib.rs` `pub mod core; pub mod plugins;`）
- `src-tauri/crates/quickbar-daemon`
- 现有 `src-tauri/cli` 暂不动；`src-tauri/Cargo.toml` 的 Tauri package 增加 `quickbar-core = { path = "crates/quickbar-core" }`，`src-tauri/src/lib.rs` 把 `pub mod core; pub mod plugins;` 改为 `pub use quickbar_core::core; pub use quickbar_core::plugins;`（commands 中 `crate::core::...` 继续编译）。Phase 6 可把 `src-tauri/crates` 改名/移到仓库根 `crates/`，并移除 `src-tauri` 旧包。

`quickbar-core/Cargo.toml` 依赖：
```toml
serde, serde_json, serde_yaml, sha2, thiserror, open, parking_lot, ureq,
auto-launch, libc, pinyin, notify = "6"
```
（`notify` 仅 `core/watcher.rs` 用；Tauri crate 随之可移除自身 `notify` 依赖。）

需要同时修正的路径/环境点：
- `core/paths.rs`：`resolve_builtin_tools_dir()` 中 `env!("CARGO_MANIFEST_DIR")` 的 fallback 从 `../tools` 改为兼容新 crate 位置（`../../tools` / `../../../tools`），并优先 bundle `../Resources/tools` 在 `.app` 场景；开发时 cwd/tools 保留。
- `core/creator/prompt.rs`：`resolve_prompts_dir()`、`resolve_skill_path()` 的 manifest fallback 增加 `../../../prompts`、`../../../skills/quickbar-tool-maker/SKILL.md`；`QUICKBAR_PROMPTS` 保持测试/开发覆盖。
- `core/tooldev/validate.rs`、`core/script.rs` 单测中的 `CARGO_MANIFEST_DIR/../tools/examples/...` 更新为新层级（或用 helper 查 repo 根）。
- `core/seed.rs` 中 `env!("CARGO_PKG_VERSION")` 随 crate 版本；workspace 统一版本 `0.5.0`，后续 version bump 脚本同时改 core/daemon/cli/Swift。
- `core/autostart.rs`：`resolve_app_path()` 增加：`QUICKBAR_APP` → 若 exe 在 `Quickbar.app/Contents/MacOS/` 返回 `.app` bundle → sibling `Quickbar` / `Quickbar.app` → `/Applications/Quickbar.app` → `quickbar-daemon`/旧 `quickbar-app` fallback；登录项最终启动 Swift app（app 内部再拉起 daemon），不是只启动 daemon。

`quickbar-daemon/src/main.rs` 启动流程（对照现 `lib.rs` 中非 UI 部分）：
1. `plugins::install_default_runtime();`
2. `core::logging::install_panic_hook();` 记录 boot pid/ppid。
3. 单例：`core::daemon_reachable(400)` 成功则打印已运行并 `exit(0)`；读取 `runtime.json`，若 pid 不存活则清 stale socket/runtime（与旧 `lib.rs` 相同）。
4. `ToolsPaths::resolve()`；`ensure_extension_tools_dirs()`；`seed_from_paths(&builtin_dir, &data_dir)`。
5. 构造 `Arc<Daemon::new(paths)>`；`daemon.schedule_semantic_warmup()`。
6. 启动 `core::watcher::spawn_tools_watcher(daemon.clone(), paths.watch_dirs())`。
7. `ipc::start(daemon.clone())`，打印 `Unix socket IPC ...`。
8. 安装 `SIGTERM/SIGINT` 信号处理（`libc::sigaction`/`atomic` 标志）；主线程等待信号或 `shutdown` IPC 停止；退出时 `clear_runtime_if_ours()`；`IpcServer::Drop` 清 socket。
9. 不启动 tray/hotkey/window/updater/dialog；不引入 `tauri`。
10. 支持 `--version` 打印 `quickbar-core`/daemon 版本；支持 `QUICKBAR_DATA`、`QUICKBAR_TOOLS`、`QUICKBAR_USER_TOOLS` 等旧 env。

CLI 变更（保持薄壳）：
- `src-tauri/cli/src/client.rs`：`resolve_app_binary()` 改为优先定位 `Quickbar.app`（取 `Contents/MacOS/Quickbar`）或 sibling `quickbar-daemon`，保留旧 `quickbar-app` fallback；`ensure_daemon()` 在 daemon 未运行时优先拉起 app（保留托盘/热键体验），无 app 时拉起 `quickbar-daemon`（headless，`setsid` detach）；保留 `QUICKBAR_APP`、`QUICKBAR_DATA` 环境变量和 8s ping 等待。
- 旧 CLI 所有 `.call("...")` 方法名/响应结构保持；新增 id 可选不强制；CLI 超时保持 300s（长任务），后续可按方法细化。
- CLI 自身仍是 `quickbar` 二进制，放 `Quickbar.app/Contents/MacOS/quickbar-cli`；安装符号链接 `/usr/local/bin/quickbar -> /Applications/Quickbar.app/Contents/MacOS/quickbar-cli`。

停用 Tauri 后 `commands/*` 的去留：
- **迁入 daemon IPC/核心**：creator 全套、快捷键 prefs 读写、reset_prefs、diagnostics_text、splash_config_set、tools metadata/uninstall、所有 data 查询（deps/pi/audit/metrics/permissions/history/wizard/autostart/theme/opacity/ai/semantic）。
- **迁入 Swift 本地**：窗口/面板/tray/热键注册、`NSOpenPanel`/`NSSavePanel`、`NSWorkspace.open`、主题外观/背景、updater、设置/wizard 窗口生命周期。
- **Phase 6 删除**：`src-tauri/src/commands/*`、`src-tauri/src/lib.rs`、`main.rs`、`build.rs`、`tauri.conf.json`、`capabilities/`、`permissions/`、`gen/`、Tauri 依赖；`core` 中对应方法已由 IPC 暴露。

### 2.2 Swift app 工程结构

**选择：SwiftPM executable + 独立 library target，不依赖 Xcode 工程文件；纯 Swift 无第三方依赖。**

- `macos/Package.swift`：`swift-tools-version: 5.9`（或 6.0），platforms `.macOS(.v13)`。理由：macOS 13 Ventura 覆盖 Intel+Apple Silicon，支持现代 AppKit `NSVisualEffectView`/SwiftUI；旧 Tauri 最低 11.0，若需照顾 11/12 可降到 `.v12`（但不应使用 Observation 宏；macOS 13 也建议用 `ObservableObject`/`@Published`，`@Observable` 需要 macOS 14）。推荐 **macOS 13+**，`Info.plist` `LSMinimumSystemVersion=13.0`。
- Targets：
  - `QuickbarKit`（library）：`IPCClient`, `EventStream`, `DaemonController`, `Models`（Codable DTO）、`PreferencesStore`、`Updater`、`HotKeyParser`、`Geometry`。
  - `Quickbar`（executable）：`main.swift`、`AppDelegate`、`Spotlight/`、`Settings/`、`Wizard/`、`MenuBar/`、`HotKey/`。
  - `QuickbarKitTests`：IPC 协议/模型解析/热键解析/几何计算测试。
- 构建方式：开发 `swift run --package-path macos Quickbar`；发布 `swift build -c release --package-path macos --arch arm64 --arch x86_64`（若当前 SwiftPM 版本对双 `--arch` 输出不满足，则分别 `--triple arm64-apple-macosx13.0`/`x86_64-apple-macosx13.0` 后 `lipo -create`，脚本统一验证 `lipo -archs`）。
- 框架：AppKit（主窗口/面板/事件/窗口管理）、SwiftUI（Settings/Wizard/表单/工具管理）、Foundation、CryptoKit（更新校验）、Carbon（全局热键）、CoreGraphics/QuartzCore（圆角/动画/玻璃）、UniformTypeIdentifiers/AppKit 面板。**不引入 Sparkle / KeyboardShortcuts 初始依赖**；热键录制和全局注册自研（见 2.3），更新器先自研（见 2.7）。

建议文件布局：

```text
macos/Sources/Quickbar/
  main.swift
  AppDelegate.swift                 # NSApplication 生命周期、accessory/regular 切换、菜单栏、热键
  StatusItemController.swift
  HotKey/
    HotKeyManager.swift             # Carbon RegisterEventHotKey
    Accelerator.swift               # 解析 "CommandOrControl+Shift+Space"
    ShortcutRecorderView.swift      # 设置页录制（本地 NSEvent monitor）
  Spotlight/
    SpotlightPanel.swift            # NSPanel 子类
    SpotlightPanelController.swift  # show/hide/多屏/顶部锚定/动画/首帧 gate
    SpotlightViewModel.swift        # 搜索/结果/tab/键盘状态
    SearchField.swift               # NSTextField + IME/ghost
    ResultsTableView.swift          # NSTableView/NSOutlineView
    CreateTabView.swift
    HistoryTabView.swift
    Theme.swift
  Settings/
    SettingsWindowController.swift
    SettingsView.swift              # SwiftUI 6 tab
    ToolManagementView.swift
    SemanticSettingsView.swift
    ShortcutSettingsView.swift
  Wizard/
    WizardWindowController.swift
    WizardView.swift
  Daemon/
    DaemonController.swift
  Updater/
    QuickbarUpdater.swift
macos/Sources/QuickbarKit/
  IPCClient.swift
  UnixSocket.swift
  EventStream.swift
  Models.swift                      # Codable DTO + CodingKeys
  PreferencesSnapshot.swift
macos/Resources/
  Info.plist
```

### 2.3 NSPanel Spotlight 关键实现要点

**窗口类**
- `final class SpotlightPanel: NSPanel`，初始化：
  - `styleMask: [.borderless, .nonactivatingPanel]`（无标题栏、不抢激活策略；如遇输入焦点问题再评估 `.fullSizeContentView`）
  - `isFloatingPanel = true`；`level = .popUpMenu` 或 `.statusBar`（保证覆盖普通窗口/全屏辅助）
  - `collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]`
  - `isOpaque = false`；`backgroundColor = .clear`；`hasShadow = false`；`hidesOnDeactivate = false`；`isMovableByWindowBackground = false`
  - `override var canBecomeKey: Bool { true }`，`canBecomeMain = false`，`becomesKeyOnlyIfNeeded = false`
- 内容根视图使用 `NSVisualEffectView`：
  - `material = .hudWindow`（或 `.popover` 依据明/暗主题调优），`blendingMode = .behindWindow` 获取真实桌面毛玻璃；`state = .active`；`appearance` 跟随主题。
  - 外层 `wantsLayer = true`，用 `CAShapeLayer`/`NSImage` mask 生成圆角：折叠胶囊高度 72、圆角约 20–36；展开 body 圆角约 16–20；尺寸变化时同步重建 mask。
  - `spotlight_opacity` 偏好（55–100，默认 93）映射为表面 tint/effect 视图透明度叠加层；`NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency` 为真或用户关闭透明时降级为不透明纯色表面。
- 位置/尺寸（忠实旧逻辑）：
  - 屏幕选择：`NSEvent.mouseLocation`（屏幕坐标 bottom-left）落入 `NSScreen.screens.first { $0.frame.contains(point) }`，否则 main/primary。
  - `visibleFrame`：宽度 680，折叠高度 72；顶部固定于可见区域上方 `22%`（`topY = visibleFrame.maxY - visibleFrame.height * 0.22`），水平居中 `x = visibleFrame.midX - 340`；展开最大高度 `min(visibleFrame.height * 0.70, 900)`，最小 64。
  - 顶部锚定 resize：`newFrame.origin.y = topY - newHeight`；resize 不重新调用居中初始定位；所有值 clamp 在 `visibleFrame` 内。
- 高度动画：内容测量后计算目标高度；`NSAnimationContext.runAnimationGroup` + `panel.animator().setFrame(newFrame, display: true)`（约 120–200ms cubic/ease-out）或自建 display-link tween（可打断/重定向，用户设置减少动态效果时直接跳帧）；内容层可加轻微淡入/位移。
- 呼出/收起与首帧防闪：
  - 隐藏时（所有路径）先停止旧动画/递增 `generation`，`orderOut`，把窗口 frame 缩回 72 并清理/重置内容，`alphaValue=0`。
  - 打开时：先在隐藏状态完成 layout/内容重置/`displayIfNeeded()`，再 `orderFrontRegardless`/`makeKeyAndOrderFront`，最后动画 opacity 0→1 + scale 0.96→1（带轻微 overshoot ~260ms）；Swift 内用 `SpotlightGate` 同等 generation 机制防止旧的 prepare 回调覆盖新显示。
  - 收起：短淡出后可立即 `orderOut`；避免 `NSWindow` 默认隐式动画导致白闪。
- 焦点/IME/键盘：
  - 面板显示：`makeKeyAndOrderFront(nil)` + 需要时 `NSApp.activate(ignoringOtherApps: true)`；`makeFirstResponder(searchField)`；记录 `NSWorkspace.shared.frontmostApplication`，隐藏时恢复前一个 app 激活（或 `NSApp.hide(nil)`，注意不要误隐藏 settings/wizard）。
  - 搜索框用 `NSTextField`（自定义子类）及 field editor `NSTextView`；`controlTextDidChange` 更新查询；中文 IME 组合期检查 `field.currentEditor()?.hasMarkedText() == true`，期间不拦截 Enter/方向键/Esc，不把 marked text 当最终查询提交。
  - `keyDown`/`performKeyEquivalent` 处理：`Esc` 按分层（清空结果→折叠→隐藏）、`↑/↓`、`Enter` 执行选中、`Tab` 接受 ghost/进全量、`⌘1/⌘2/⌘3` 切 tab；拦截前先判断 IME marked text。
  - 失焦隐藏：监听 `NSWindow.didResignKeyNotification`，但需验证中文输入法候选窗口/系统弹窗不会误触发；可加短延迟/判断 `NSApp.keyWindow` 后隐藏。点击外部关闭可用 `NSEvent.addGlobalMonitorForEvents(matching: [.leftMouseDown,...])` + 面板 frame 判断（注意权限/不与 IME 冲突）。
- 列表/滚动：
  - 结果/工具/历史用 `NSTableView`（分组工具可用 `NSOutlineView`），`NSScrollView` + overlay 细滚动条：`scrollView.scrollerStyle = .overlay`、`hasVerticalScroller = true`、`hasHorizontalScroller = false`、`drawsBackground = false`；自定义 `NSTableRowView` 选中高亮（accent focus ring/半透明底），避免系统选中蓝条。
  - 选中键盘导航后 `scrollRowToVisible(index)`；固定行高（历史 56–64，结果 44–56）或 `usesAutomaticRowHeights`；行宽稳定，不因滚动条出现抖动；空态/加载态保留高度。
  - 结果行展示图标/名称/动作/模型/状态点/来源 badge（local/semantic/ai/create），与现有 `ActionResults`/`ToolCard` 语义对齐。
- 全局热键：
  - 用 Carbon `InstallEventHandler` + `RegisterEventHotKey`/`UnregisterEventHotKey`，不依赖第三方、不需要辅助功能权限；默认 `CommandOrControl+Shift+Space`（面板）、`CommandOrControl+Shift+K`（创建）；`CommandOrControl` 在 macOS 映射为 Command，支持 `Shift|Alt|Control` 及字母/数字/空格/常用符号；注册失败（`eventHotKeyExistsErr`）返回错误在设置页显示。
  - `⌘,` 打开设置通过主菜单/面板 keyEquivalent 或热键处理；`⌘1/2/3` 面板内切换。
  - 注册逻辑封装 `HotKeyManager.apply(preferences:)`，prefs 变化（IPC `prefs-changed` / 设置页保存）后重注册。
- 菜单栏：
  - `NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)`，`button.image = NSImage(named:"tray-template")` 且 `isTemplate=true`（复用 `src-tauri/icons/tray-template.png` / `@2x`）；左键 `toggleSpotlight()`，右键弹出菜单。
  - 菜单项与旧 tray 对齐：打开 Quickbar、创建工具…、设置…、安装向导…、重新加载工具、检查更新、退出 Quickbar；Quit 时停止 daemon/清 runtime（按 2.6）。
  - App 使用 `LSUIElement=1` + `NSApp.setActivationPolicy(.accessory)`；打开设置/向导时 `.regular` 让其出现在 Dock/可激活，关闭后若无设置/向导窗口恢复 `.accessory`（对应旧 lib.rs 事件逻辑）。

### 2.4 SwiftUI 页面

**设置窗口**（`SettingsWindowController` 用 `NSWindow` + `NSHostingController`，隐藏不销毁；默认 920×720、最小 640×520；几何读写 `window_state.json`，clamp 到屏幕）：
- 6 个 tab 对齐 Svelte `settings/store.svelte.ts`：
  1. **通用**：外观主题 `follow_system/light/dark`（`theme_get/set` + `prefs-changed`/`theme-changed`，Swift `NSAppearance` 同步）；Spotlight 不透明度滑块 55–100（实时 `set_spotlight_opacity`）；本地语义重排开关 + embedding 模型选择 + Ollama 状态/重新检测/下载模型（进度事件 `ollama-pull-progress`）；AI 联想模型 `ai_suggestions` 列表/状态；全局快捷键录制/清除/恢复默认；自启动开关；检查更新/当前版本。
  2. **Splash**：models_root/draft_root 路径与来源（`config_get`），选择目录（`NSOpenPanel` + `config_set` / `splash_config_set` + 刷新 `models`）、清除路径、Splash 日志路径与打开。
  3. **工具**：home/data 工具目录（`tools_dirs` + `NSWorkspace.open`）、全部工具列表（`list_tools`，图标 `icon_url`/`icon_glyph`），用户工具编辑元数据 modal → `update_tool_metadata`，删除确认 modal → `uninstall_user_tool`；打开期间冻结排序（本页快照排序，关闭重开刷新）。
  4. **依赖**：`deps_status`（Splash/Homebrew/node/deno 探测、版本、路径）、`install_dep`（长任务进度/禁用态/输出 tail）、打开安装向导。
  5. **Pi**：`pi_status`、`configure_pi`、路径/模型状态。
  6. **维护**：重新运行向导、重置偏好 `reset_prefs`（确认弹窗）、导出诊断（`diagnostics_text` + `NSSavePanel`）、打开数据目录/审计日志/daemon 日志、权限报告 `permissions`、审计 tail `audit`、metrics。
- 原生对话框全部用 `NSOpenPanel`/`NSSavePanel`；错误/状态 toast/行内提示；主题使用 SwiftUI environment / `NSAppearance`，窗口色随 `theme` + 系统外观。

**Spotlight 内三 tab**：
- **工具 tab**：默认折叠搜索胶囊 → 输入后 `search_tools` 得到动作级扁平结果（或本地回退评分，对齐 `web/src/panel/lib/actionSearch.ts` 规则）→ `↓/Tab` 进完整工具列表；分组展开/折叠、pin/unpin/move、运行确认弹窗（`requires_confirm`/`confirm` → `NSAlert` 确认后 `run {confirmed:true}`）、结果 toast/错误、状态刷新。`⌘2/⌘3` 进创建/历史；Esc 分层。
- **创建工具 tab**：复用 daemon CreatorService 全套 IPC；provider 状态/bootstrap；prompt `NSTextView`（中文 IME/多行/自动保存草稿）；runtime/toolId/name 输入；`creator_start`，监听 `creator-event`/`creator-changed` 更新流式日志/chat、校验、文件预览；`creator_cancel/retry/test/discard/install`；安装前确认；高度随内容测量（320 起，最大 900，顶部锚定）；取消/关闭后后台 job 继续（daemon 内存草稿保留，重开恢复）。
- **历史 tab**：`search_history` 防抖（空查询返回最近记录），语义搜索走 daemon；行高紧凑，选中行显示 ↵ 重跑（`run {source:"panel"}`）；鼠标单击/双击/Enter；↑↓滚入视口。
- **窗口高度**：每个 tab 内容变化后测量 `fittingSize`/实际内容高度，调用统一 `SpotlightPanelController.setContentHeight`，顶部锚定 tween；加载/空态不缩小；`prefers-reduced-motion`/系统 reduce motion 直接跳。

**安装向导**（`WizardWindowController` + SwiftUI，560×620、最小 480×520）：
- 7 步：环境检测、Homebrew、Splash、运行时（可选）、模型目录、Pi（可选）、完成。数据 `wizard_status`；`install_dep` 安装带输出/进度；目录选择 `NSOpenPanel` + `config_set`；`configure_pi`；完成 `wizard_complete {completed:true}` + 关闭窗口；首次启动若 `shouldAutoOpen` 自动打开。

### 2.5 Swift IPC client

- `QuickbarKit/IPCClient.swift` + `UnixSocket.swift`：
  - 推荐 POSIX Unix domain socket（`socket(AF_UNIX, SOCK_STREAM, 0)` / `connect` / `read` / `write` + `poll`/`DispatchSourceRead`）而非 `NWConnection`：超时、非阻塞、错误码、`SO_NOSIGPIPE`/`signal(SIGPIPE,SIG_IGN)`、半关闭控制最直接；`NWConnection` 封装也可用，但新协议/测试 mock 更复杂。
  - 每个普通请求：独立连接（或连接池）→ 写 NDJSON → 按行读到对应 `id` 响应 → 关闭/复用；解析 JSON 顶层 `ok/result/error/code/id`。所有调用 `async throws`，支持 per-method timeout（`ping` 0.5s、`list_tools/search_tools/status` 5s、`suggest_tools` 60–300s、`run/deps_install/tooldev_test/creator_test/pull_embedding_model` 300s+，可在 `IPCClient.Configuration` 表配置）。
  - 事件流：专用 `EventStream` 连接发送 `subscribe`，启动后台读循环解析 `{event,payload,seq}` 并分发到 Combine/AsyncStream/闭包；断线 EOF/心跳超时后指数退避重连（0.2/0.5/1/2/5s），重连后触发 UI 全量刷新（`list_tools`/`get_semantic_settings`/`get_creator_draft` 等）。
  - 行大小限制：客户端读缓冲上限 16 MiB，超限断开并报告协议错误；请求 JSON 编码用 `JSONSerialization` 或 `Codable`；**注意 daemon 响应混用 snake_case 与 camelCase**：`ToolView`/`ActionView`/`ModelListing`/`SearchHit`/`ToolRuntimeStatus`/`SplashConfigView`/`DepsStatus`/`WizardStatus` 等无 `rename_all`，字段是 snake_case；`SuggestionCandidate`/`SemanticSettingsView`/`DoctorReport`/`ToolScore`/`Creator*` 等是 camelCase。Swift DTO 必须逐类型写 `CodingKeys`（并写 fixture 单测）；不要擅自全局重命名 daemon serde 字段以免破坏 CLI/web 兼容（Phase 1 可选加协议 fixture 测试）。
  - 取消：`suggest_tools` 在后台 Task 连接调用；查询变化时另开短连接发 `suggest_cancel`；若引入 requestId，可发送 `{requestId}`。

### 2.6 Daemon 拉起、崩溃重连、preferences、草稿/窗口状态

- `DaemonController`（Swift）：
  - 定位 daemon：`Bundle.main.bundleURL/Contents/MacOS/quickbar-daemon`；开发/测试 env `QUICKBAR_DAEMON_PATH`，或 sibling `quickbar-daemon`（`QUICKBAR_APP` 兼容）。验证可执行存在。
  - 拉起前先 `ping`（读 `runtime.json` 与 socket，超时 400ms）：若已有健康 daemon 则 attach；否则 `Process` 启动并 `setsid`/脱离控制终端（Swift `Process` 继承 app，可用 `posix_spawn` + `POSIX_SPAWN_SETSID` 或 shell wrapper；至少保证 app 退出/终端关闭不误杀），继承 `QUICKBAR_*` 环境变量，stdout/stderr 重定向到 `.../com.quickbar.app/logs/daemon.stderr.log`（或 `/dev/null`，主日志已由 `logging::log_event` 写 `daemon.log`）。轮询 `ping` 超过 8s 报错并在设置页显示。
  - 监控：`terminationHandler` + 周期性 ping（5s）；daemon 崩溃时 UI 显示重连状态，后台按 0.5→1→2→5s 退避重启（限制连续次数，避免死循环）；重连成功后触发事件订阅重建和全量刷新；检测 `ping.version` 与 app 版本不一致（更新后旧 daemon 残留）→ 发 `SIGTERM` 后重启 daemon。
  - 退出语义：正常“退出 Quickbar”由 Swift 调 IPC `shutdown` 或 `process.terminate()`（SIGTERM），等待 runtime 清理；若 daemon 非本 app 拉起（CLI 先前启动），也建议停止/或明确记录 `launchedByApp` 并只在宿主退出时停（推荐统一：app 退出时停止 daemon，CLI 可在需要时自己拉起）。被 `setsid` 的 Splash/Ollama 子进程不受影响（`core/detach.rs` 已处理）。
  - 单实例：daemon 自己通过 `daemon_reachable` 防重；Swift 只启动一个 `DaemonController`，测试/开发支持 env 指定独立 `QUICKBAR_DATA` 隔离。
- Preferences：`preferences.json` 只由 daemon 读写（有 `IO_LOCK` 原子 tmp+rename）；Swift 启动后拉取 `theme_get/spotlight_opacity_get/get_ai_suggestions/get_semantic_settings/shortcut_get` 等构建快照；所有修改走 IPC；监听 `prefs-changed` 同步窗口主题、快捷键重注册、语义/AI 状态。主题首帧：Swift 在显示任何窗口前从本地缓存/系统外观预估，随后 IPC 校准，避免闪白。
- 草稿/窗口状态：
  - settings 几何继续读写 `.../com.quickbar.app/window_state.json` 同 schema（保留 `settings` 字段），升级不丢旧位置；如不想直接碰文件，可在 Phase 1 增加 `window_state_get/set` IPC（但窗口状态本质是 UI 状态，推荐 Swift 直接读写文件并加锁/原子写）。
  - creator 未提交 prompt draft、search history、expand/collapse 状态、UI 偏好放 `UserDefaults.standard`（domain `com.quickbar.desktop`）；prompt draft 可选同步写 `ui_state.json` 便于诊断。已提交的 creator draft 仍由 daemon `.../drafts/` 持久化。
- 日志：daemon `logs/daemon.log` + `crash.log` 现有逻辑保留；Swift UI 日志可写 `logs/ui.log` 或 os_log；设置页显示路径并可打开。

### 2.7 更新器：Tauri updater/latest.json 的替代

现状：`tauri-plugin-updater` 读取 `latest.json`：
```json
{"version":"0.5.0","notes":"...","pub_date":"...","platforms":{"darwin-aarch64":{"signature":"<minisign>","url":"https://.../Quickbar.app.tar.gz"},"darwin-x86_64":{"signature":"...","url":"..."}}}
```
签名由 `TAURI_SIGNING_PRIVATE_KEY` + `tauri signer sign` 生成；`tauri.conf.json` 内置 minisign 公钥。CI 产出 `Quickbar.app.tar.gz` + `.sig` + `latest.json`，同时产出 DMG/app.zip/CLI。

**推荐路径：自研 `QuickbarUpdater`（Swift，零第三方）+ 保留旧 Tauri latest.json 兼容至少一个过渡版本；Sparkle 作为备选不首选。**

原因与方案比较：
- **Sparkle 2**：成熟（appcast、EdDSA、增量更新、UI/回滚），但需引入第三方 xcframework/SPM 依赖、生成 `appcast.xml`、维护独立 EdDSA 密钥；与现有 `latest.json`/Tauri minisign 不直接兼容；ad-hoc 签名（无 Developer ID）下 Sparkle 的 code signature/更新校验体验需额外验证。适合未来有 Developer ID、要求增量更新时再切。
- **自研 Updater**：复用现有 `latest.json`/GitHub Releases/DMG/tar.gz 资产布局；约 300–600 行 Swift，无新依赖，可控。需明确处理签名/替换/重启/失败回滚。

自研设计（Phase 5 落地）：
1. `QuickbarUpdater.check()`：`URLSession` 拉 `https://github.com/amorwilliams/quickbar/releases/latest/download/latest.json`；解析 `version/notes/platforms`（按当前 arch 选 `darwin-aarch64`/`darwin-x86_64`；universal 包两者同 URL/sig）；semver 与 `Bundle.main.object(forInfoDictionaryKey: CFBundleShortVersionString)` 比较。
2. 下载 `url` 到临时目录；校验：
   - **过渡兼容层**：`latest.json` 保留 Tauri minisign `signature` 字段（旧 0.5.0 Tauri 客户端需要）；新 Swift 客户端**不要手写 minisign 验证**。新增字段 `sha256` + `signatureEd25519`（对 tar.gz 文件内容用 Ed25519 签名，base64；新发布脚本生成，Swift CryptoKit `Curve25519.Signing.PublicKey` 验证）或改由 Swift 校验 SHA-256 + Ed25519。公钥硬编码在 Swift `UpdaterPublicKey.swift`（不放在 Info.plist 也可）。
   - 旧客户端只读 `signature/url` 忽略新字段；新客户端不依赖 minisign 解析。
3. 解包到临时目录：`/usr/bin/tar -xzf`（或对 zip 用 `ditto -x -k`），确认顶层 `Quickbar.app`、`Info.plist` bundle id 为 `com.quickbar.desktop`、版本匹配。
4. 安装：启动 detached 更新 helper 脚本（放在临时目录，避免当前 app 被替换时脚本在 bundle 内失效）：让 Swift 先退出 daemon（SIGTERM）并退出 app；等待旧 pid 退出；将旧 `/Applications/Quickbar.app` 移到备份（如 `Quickbar.app.backup`）；`ditto`/`mv` 新 app 到 `/Applications/Quickbar.app`；`open -a /Applications/Quickbar.app`；失败则还原备份。需考虑 `/Applications` 写权限（首次运行可能在 ~/Applications 或用户拖入位置：替换当前 `Bundle.main.bundleURL`，若无写权限提示用户拖入 Applications）。
5. 签名/公证：当前 ad-hoc `codesign --force --sign -`，更新后新 app 仍 ad-hoc，Swift 可执行 `SecStaticCodeCheckValidity` 做完整性检查（不是身份认证）；真正身份认证靠 Ed25519 archive 签名。未来切 Developer ID + notarization 时再使用 Sparkle 或保留自研。
6. 旧版升级路径：旧 0.5.0 Tauri 客户端通过 `latest.json` + `Quickbar.app.tar.gz` + 旧 `.sig` 升级到新 Swift app；CI 必须继续生成旧 minisign `.sig`（可在 CI 保留 `tauri signer sign` 单独步骤或改用独立 Rust/Node signer，不引入 Tauri runtime）。新 bundle 内含 `Contents/MacOS/quickbar-app` 兼容 shim（shell wrapper `exec "$(dirname "$0")/Quickbar"` 或硬链/symlink，需签名），防止旧 Tauri updater 的 restart 尝试老的 `quickbar-app` 路径失败；连续 1–2 个版本后再移除。保持 bundle id `com.quickbar.desktop` 和数据目录不变。

### 2.8 安装 / CLI 符号链接 / autostart

- 安装形态：`/Applications/Quickbar.app`，`LSMinimumSystemVersion=13.0`，`LSUIElement=1`，图标复用 `icon.icns`；DMG 内含 `Quickbar.app` + `/Applications` symlink（沿用 `hdiutil` 逻辑）。
- CLI：`Quickbar.app/Contents/MacOS/quickbar-cli` 保留通用二进制；首次启动设置页/安装脚本可创建 `/usr/local/bin/quickbar` symlink（避免覆盖已有文件，提示 `sudo` 或建议 `~/bin/quickbar`）。`quickbar-cli` 自身仍不强依赖 app（`quickbar-daemon` 可 headless 运行），但优先拉起/连接 Swift app。
- autostart：`core/autostart.rs` 继续用 `auto-launch`（LaunchAgent plist，`APP_NAME=Quickbar`），但 `resolve_app_path` 返回 `/Applications/Quickbar.app` / bundle 路径，使登录启动 Swift app（app 启动 `DaemonController`）；不再指向 `quickbar-app`。若后续改用 `SMAppService`，也必须保证 ad-hoc 签名下可用，Phase 5 可先保留 `auto-launch` 兼容现有 LaunchAgent。
- 旧 LaunchAgent 若已指向 `Quickbar.app` 路径无需迁移；若旧 plist 指向 `quickbar-app`，daemon 启动时可重写/设置 `set_autostart` 目标；Settings 开关调用 `get_autostart/set_autostart`。

---

## 3. 打包与发布

### 3.1 通用二进制

- Rust：
  - 新增 `scripts/build-rust-universal.sh`：对 `quickbar-daemon` 与 `quickbar-cli` 分别 `cargo build --release --target aarch64-apple-darwin`、`--target x86_64-apple-darwin`，再 `lipo -create` 为 `target/macos-universal/quickbar-daemon`、`quickbar-cli`；`lipo -archs` 验证同时含 `arm64` 与 `x86_64`。
  - 过渡期保留 `scripts/build-cli.mjs`/`prepare-cli-bin.mjs` 用于旧 Tauri CI；Phase 6 删除。
- Swift：
  - `swift build -c release --package-path macos --arch arm64 --arch x86_64`，或分 arch build + `lipo -create`；验证 `lipo -archs` 含 `arm64 x86_64`。
  - 产物 `macos/.build/release/Quickbar`（或通用合并输出）与 Rust 三个二进制全部为 universal。

### 3.2 `.app` 布局与 Info.plist/entitlements/签名

```text
Quickbar.app/
  Contents/
    Info.plist
    PkgInfo
    MacOS/
      Quickbar                 # Swift universal 主程序
      quickbar-daemon          # Rust universal daemon
      quickbar-cli             # Rust universal CLI
      quickbar-app             # 过渡兼容旧 Tauri updater/CLI 的 shim（可删除）
    Resources/
      icon.icns                # 复用/生成自 src-tauri/icons
      tray-template.png
      tray-template@2x.png
      tools/                   # 来自仓库 tools/（含 splash.yaml、examples）
      prompts/                 # 来自仓库 prompts/
      skills/quickbar-tool-maker/SKILL.md
```

`Info.plist` 关键键：
- `CFBundleIdentifier = com.quickbar.desktop`（与旧 Tauri 一致；**不是**数据目录的 `com.quickbar.app`）
- `CFBundleName = Quickbar`、`CFBundleDisplayName = Quickbar`、`CFBundleExecutable = Quickbar`
- `CFBundleShortVersionString` / `CFBundleVersion` 来自 `package.json` 或统一版本源（建议改为根 `VERSION` 文件，脚本同步写 Rust crate/Info.plist）
- `LSMinimumSystemVersion = 13.0`（若决定支持 11/12 则调整）
- `LSUIElement = true`（accessory/menu bar；设置打开时 Swift 切 `.regular`）
- `NSHighResolutionCapable = true`、`NSPrincipalClass = NSApplication`、`CFBundlePackageType = APPL`
- `NSHumanReadableCopyright`、`LSApplicationCategoryType` 可选；无 sandbox。
- 不添加 `NSInputMonitoringUsageDescription`（Carbon 热键不需要）；若未来改用 `NSEvent` 全局监听才需要。

Entitlements/签名：
- 当前分发是 **ad-hoc 签名**（无 Developer ID）：`scripts/package-macos.sh` 按顺序：
  1. `codesign --force --sign - --identifier com.quickbar.desktop Contents/MacOS/quickbar-daemon`
  2. `codesign --force --sign - --identifier com.quickbar.desktop Contents/MacOS/quickbar-cli`
  3. `codesign --force --sign - --identifier com.quickbar.desktop Contents/MacOS/Quickbar`（及 `quickbar-app` shim）
  4. `codesign --force --deep --sign - --timestamp=none --identifier com.quickbar.desktop Quickbar.app`
  5. `codesign --verify --deep --strict --verbose=2 Quickbar.app` 并检查 `Identifier=com.quickbar.desktop`
- 不启用 sandbox（工具 runner 需任意 shell、`~/.quickbar`、Homebrew、网络到本机 Ollama、写 `/Applications` 更新）；若未来 Developer ID + hardened runtime + 公证，需单独评估 `com.apple.security.cs.allow-jit`/`disable-library-validation` 等（node/deno/shell 子进程）以及更新器。
- 复用现有 `scripts/ensure-macos-artifacts.sh` 的 DMG/签名校验逻辑，Phase 5 重写为 `scripts/package-macos.sh`（不再依赖 Tauri 的 `.app` 产物）。

### 3.3 产物与 latest.json 兼容

保持现有发布资产名和平台键：
- `dist/Quickbar-macos-universal.dmg`
- `dist/Quickbar-macos-universal.app.zip`
- `dist/Quickbar.app.tar.gz`、`dist/Quickbar.app.tar.gz.sig`（旧 Tauri 客户端用）
- `dist/quickbar-cli-macos-universal`、`dist/quickbar-cli-macos-universal.zip`
- `dist/latest.json`：`version`, `notes`, `pub_date`, `platforms.darwin-aarch64/darwin-x86_64` 各含 `{signature, url}`；可增加 `sha256`、`signatureEd25519`（旧客户端忽略）。
- 过渡期 `Quickbar.app.tar.gz` 内容顶层必须是 `Quickbar.app`（旧 Tauri updater 解包结构）。
- 新增 `scripts/package-macos.sh`：
  - `swift build` + Rust universal build → 组装 `.app` → 写 Info.plist（注入版本）→ ad-hoc 签名 → 验证 → `ditto -c -k --keepParent` app.zip → `tar -C <dir> -czf Quickbar.app.tar.gz Quickbar.app` → `hdiutil` DMG → 签名（旧 minisign + 新 Ed25519/SHA256）→ `generate-latest-json`。
- `scripts/generate-latest-json.mjs` 保留并扩展 `--sha256`、`--ed25519-signature-file`；Phase 6 可移植到 `scripts/generate-latest-json.py` 或保留最小 Node 脚本（去掉 npm/Tauri 依赖）。

### 3.4 GitHub Actions 调整

`.github/workflows/build.yml`：
- `ui-checks` job：
  - Phase 1–5 过渡期保留 Rust 检查、移除 Tauri Linux apt 依赖（不再编译 `src-tauri` Tauri package；改 `cargo test --manifest-path src-tauri/crates/quickbar-core/Cargo.toml`、`quickbar-daemon`、`src-tauri/cli/Cargo.toml`）；移除 Playwright/`npm run build:web`/`check:ui`（或 Phase 6 删除 web）；新增 Swift job 或合并到 macOS。
  - Swift 检查：macOS runner 预装 Xcode/Swift；`swift --version`；`swift build --package-path macos`；`swift test --package-path macos`。
- `macos` job（`macos-15-intel` 保持 universal 交叉构建，沿用注释说明）：
  1. 移除 `npm ci`、`tauri build`、Tauri Linux 无关步骤；保留 Rust setup targets `aarch64-apple-darwin,x86_64-apple-darwin`、`rust-cache`（workspaces 更新为 `src-tauri/crates/quickbar-core -> target`、daemon、cli；注意 `save-if:false` 保留）。
  2. `cargo test` core/daemon/cli；`swift test`。
  3. `scripts/build-rust-universal.sh` 生成 daemon/cli；`swift build` 生成 universal Quickbar。
  4. `scripts/package-macos.sh` 组装/签名/DMG/tar.gz/app.zip/CLI 资产；验证 `codesign --verify --deep --strict`、`lipo -archs`、bundle 内二进制/resources 存在。
  5. 旧 minisign 签名：tag 时用 `TAURI_SIGNING_PRIVATE_KEY` 生成 `.sig`（可继续调用 `npx tauri signer sign` 作为独立工具步骤，或新 signer）；无 key 时按旧逻辑跳过 updater artifacts/不生成 sig。新 Ed25519 key secret `QUICKBAR_UPDATE_SIGNING_KEY`。
  6. `generate-latest-json` → `dist/latest.json`；`upload-artifact` / `softprops/action-gh-release@v3` 保持文件列表（可加新字段但不删旧文件）。
- 移除步骤：Ubuntu Tauri GTK/WebKit 依赖、Playwright 安装、`npm run check:ui`（Phase 6 最终删除）；`node-version` 仅在生成 latest.json/版本脚本需要时保留。
- Phase 6 最终 CI 可只保留：Rust core/daemon/cli test + Swift build/test + macOS 打包发布（可保留 ubuntu 仅跑 `cargo test` 的快速 Rust gate，不需要 Tauri 依赖）。

### 3.5 旧版本升级路径

1. **0.5.0 Tauri 用户 → 新 Swift 版**：
   - 同一 `CFBundleIdentifier com.quickbar.desktop`，同数据目录 `.../com.quickbar.app`；prefs/tools/audit/drafts/window_state 原样保留。
   - 通过现有 Tauri updater 拉取新 `latest.json` → 下载新 `Quickbar.app.tar.gz` → 用旧 minisign 公钥验证 `.sig` → 替换 `.app`；新包保留 `Contents/MacOS/quickbar-app` shim，避免旧 `app.restart()` 或旧 CLI/LaunchAgent 找不到 `quickbar-app`；新 CLI 二进制替换后 `quickbar` 命令行为不变。
   - 旧设置窗口几何 `window_state.json` 由 Swift 复用；旧 localStorage 无法直接读取，但 prefs 中主题/opacity/快捷键已存在，prompt draft/search history 丢失可接受（可在发布说明注明）；creator 已提交草稿在 `drafts/` 保留。
2. **新 Swift 版 → 新 Swift 版**：自研更新器使用新 `sha256/signatureEd25519` + `latest.json` 更新；旧 `latest.json` 字段继续发布以支持尚未升级的 Tauri 0.5.x。
3. **回滚**：更新 helper 保留备份 `.app`；数据格式不变，回滚旧 Tauri 版本也可读（但新 prefs 字段 `serde` 默认忽略，向后兼容）。旧 Tauri 0.5.0 无法读新 Swift 写入的新字段时按旧默认处理；不要删除旧字段。

---

## 4. 分阶段里程碑（6 个可独立验证阶段）

### Phase 1：Rust 内核独立 + daemon 独立 + IPC 协议补全

**目标**：`quickbar-core` 无 Tauri；`quickbar-daemon` 可独立启动并通过旧/新协议服务；旧 Tauri UI 仍能编译运行（过渡）；所有 Swift 需要的方法/事件在 Rust 侧有测试。

**涉及文件/命令**
- 新增/移动：
  - `src-tauri/crates/quickbar-core/Cargo.toml`、`src/lib.rs`；
  - `git mv src-tauri/src/core src-tauri/crates/quickbar-core/src/core`；
  - `git mv src-tauri/src/plugins src-tauri/crates/quickbar-core/src/plugins`；
  - 新增 `core/events.rs`、`core/watcher.rs`；
  - 新增 `src-tauri/crates/quickbar-daemon/Cargo.toml`、`src/main.rs`。
- 修改：
  - `src-tauri/Cargo.toml`（workspace members、path dep、移除已迁移的 core/plugins 重复编译；Tauri package 保留 `src/lib.rs` 通过 `pub use quickbar_core::{core,plugins};`）。
  - `src-tauri/src/lib.rs`（删除 `pub mod core/plugins` 改为 re-export；`start_tools_watcher` 改调 `core::watcher` 或暂保留；`set_notify` 保留；旧命令继续工作）。
  - `core/paths.rs`、`core/creator/prompt.rs`、`core/tooldev/validate.rs`、`core/script.rs` 的 `CARGO_MANIFEST_DIR` 层级；`core/autostart.rs` 新 app 路径 fallback。
  - `core/daemon.rs`：`events: Arc<EventBus>`；constructor 接 creator hook；`bump` 同时广播 `tools-changed`；`set_theme/set_spotlight_opacity/set_ai_suggestions/set_semantic_settings/reset_prefs/autostart_set` 广播 `prefs-changed` + 兼容旧事件；`pull_embedding_model` 回调广播 `ollama-pull-progress`；`creator_*` 广播 `creator-changed`；`run_with_options` 广播 `status-changed`。
  - `core/embed/ollama.rs::pull_model`/`drain_pull_stream`：支持逐行回调（stdout/stderr 线程回传）。
  - `core/ipc.rs`：协议 v2（`id`、`subscribe`、limits、`getpeereid`、错误 `code`、`shutdown`、超时/最大连接数）；`dispatch` 增加下表方法/别名。
  - `src-tauri/cli/src/client.rs`：`resolve_app_binary` 增加 `Quickbar.app`/`quickbar-daemon` 探测（保留旧 `quickbar-app`）；`ensure_daemon` 逻辑兼容；CLI 仍用旧协议。
- 新增 IPC 方法（dispatch 必做）：
  - Creator：`get_creator_bootstrap`、`get_creator_providers`、`get_creator_draft`、`creator_start`、`creator_cancel`、`creator_discard`、`creator_retry`、`creator_test`、`creator_install`；
  - 快捷键：`shortcut_get`/`shortcut_set`（支持 `kind: global|creator`），并别名 `get_global_shortcut`/`set_global_shortcut`/`get_creator_shortcut`/`set_creator_shortcut`（参数兼容 accelerator/clear/restoreDefault）；
  - `reset_prefs`/`prefs_reset`；`splash_config_set`；`diagnostics_text`；
  - 别名：`get_tool_status`→`status`、`run_tool_action`→`run`、`reload_tools`→`reload`、`list_splash_models`→`models`、`get_splash_config`→`config_get`、`get_deps_status`→`deps_status`、`get_doctor_report`→`doctor`、`get_metrics`→`metrics`、`get_permissions_report`→`permissions`、`get_audit_tail`→`audit`、`get_tools_dirs`→`tools_dirs`、`get_pi_status`→`pi_status`、`configure_pi`→`pi_configure`、`get_wizard_status`→`wizard_status`、`set_wizard_completed`→`wizard_complete`、`get_autostart/set_autostart`、`get_theme/set_theme`、`usage_stats`→`stats`、`clear_usage_stats`→`stats_clear`、`pin_tool`/`unpin_tool`/`move_pinned_tool`（兼容 `toolId`/`tool_id`）、`get_ai_suggestions/set_ai_suggestions`、`list_suggestion_models`、`get_semantic_settings/refresh_semantic_settings/set_semantic_settings/pull_embedding_model`、`suggest_tools/suggest_cancel` 等；
  - 选做：`logs_tail {file:"daemon"|"crash",limit}`、`ping` 版本/协议字段、`suggest_tools {requestId}` + `suggest_cancel {requestId}`。
- 测试新文件：
  - `src-tauri/crates/quickbar-core/tests/ipc_protocol.rs`（临时 `QUICKBAR_DATA`，启动 `ipc::start` 或直接 socket，覆盖：v1 请求兼容、带 id 响应、subscribe 后收到 `tools-changed`/`creator-event`、未知方法错误、超大行拒绝、peer uid/权限、creator 方法、shortcut 方法、`shutdown`）。
  - Rust 单测：`core/events.rs` 订阅广播、`Daemon` 事件、`pull_model` 回调（可用 fake callback/不依赖真实 ollama 的解析测试）。

**验收命令**
```bash
cargo test --manifest-path src-tauri/crates/quickbar-core/Cargo.toml
cargo test --manifest-path src-tauri/crates/quickbar-daemon/Cargo.toml
cargo test --manifest-path src-tauri/cli/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml        # 过渡期旧 Tauri 测试仍过
cargo build --manifest-path src-tauri/crates/quickbar-daemon/Cargo.toml
# 手动/IPC 冒烟（临时数据目录）：
export QUICKBAR_DATA=$(mktemp -d)
cargo run --manifest-path src-tauri/crates/quickbar-daemon/Cargo.toml &
cargo run --manifest-path src-tauri/cli/Cargo.toml --bin quickbar -- list --json
cargo run --manifest-path src-tauri/cli/Cargo.toml --bin quickbar -- doctor --json
```
- 验收点：daemon 退出/被杀后 stale socket 可恢复；runtime.json 0600；旧 CLI `list/run/search/doctor/theme/autostart` 输出与 0.5.0 兼容；事件订阅测试稳定。

### Phase 2：Swift NSPanel Spotlight 原型（可搜、可执行、可呼出）

**目标**：`swift build` 产出可运行的 AppKit menu-bar/Swift app（开发态 `swift run`）；启动/连接 daemon；全局热键呼出 Spotlight；输入搜索工具动作并执行；中文 IME/焦点/高度动画/多屏/首帧不闪通过手工验收。

**涉及文件**
- 新增 `macos/Package.swift`、`macos/Resources/Info.plist`（开发/打包模板）；
- `QuickbarKit`：`UnixSocket.swift`、`IPCClient.swift`、`EventStream.swift`、`Models.swift`（ToolView/ActionView/ModelListing/SearchHit/SuggestionCandidate/Status/SplashConfig/Deps/Doctor/Wizard/Creator/Prefs 等 Codable，混合 snake/camel CodingKeys）、`PreferencesSnapshot.swift`；
- `Quickbar`：`main.swift`、`AppDelegate.swift`、`StatusItemController.swift`、`HotKey/{HotKeyManager,Accelerator}.swift`、`Spotlight/{SpotlightPanel,SpotlightPanelController,SpotlightViewModel,SearchField,ResultsTableView,Theme}.swift`、`Daemon/DaemonController.swift`；
- `Tests/QuickbarKitTests/`：IPC 帧/超时/事件重连/DTO fixture/Accelerator 解析/几何顶部锚定测试；
- `scripts/dev-run-macos.sh`（可选）：构建 debug daemon + `swift run`，设置 `QUICKBAR_DAEMON_PATH`；不改旧 CI。
- Phase 2 初期 Swift 设置仅占位（`⌘,` 可打开空设置窗口或先不实现），不阻塞核心原型。

**验收命令/测试**
```bash
swift build --package-path macos
swift test --package-path macos
# 集成冒烟：启动 daemon 到临时数据目录，QUICKBAR_DATA=... QUICKBAR_DAEMON_PATH=... swift run --package-path macos Quickbar
```
- 手工/可脚本化验收清单：
  - `CmdOrCtrl+Shift+Space` 全局呼出/隐藏；再按隐藏；失焦隐藏；多屏下在鼠标所在屏顶部 22% 定位；
  - 输入中文（拼音候选上屏/删除/箭头不误触发）正常；Esc 分层；↑↓/Enter/Tab/⌘1/2/3 正常；
  - 首帧只显示 72 高胶囊、无展开残留闪烁；列表滚动、选中滚入视口、细 overlay 滚动条；
  - 真实桌面毛玻璃 `NSVisualEffectView` 生效，圆角 mask 正确，减少透明/减少动态降级；
  - 菜单栏图标/菜单、打开 Quickbar/重载/退出可用；daemon 被杀后重启/重连提示；
  - 发 `search_tools` → 结果运行 `run`（含 `requires_confirm` 弹窗与 `confirmed:true`），结果/错误 toast；`tools-changed` 后自动刷新。

### Phase 3：工具 / 创建 / 历史三 tab 完整

**目标**：Spotlight 完整三 tab 达到旧 Svelte 功能（不含设置/Wizard）。
**涉及文件**：
- Swift：`CreateTabView`、`HistoryTabView`、`ResultsTableView` 分组/展开、`ToolCard/GroupSection` 等价 SwiftUI/AppKit 组件、`SpotlightViewModel` 本地 actionSearch/ghost/键盘状态、`ActionConfirmView`、`Toast`、`CreatorEvent` 流式 chat/文件预览/校验/测试/安装、prompt draft 持久化、`History` 搜索防抖与重跑；
- 可能修改 Rust：如需提升列表刷新/状态事件精度，补 `status-changed` 细粒度/`creator-changed` 草稿 payload；补 Swift 需要的 `search_history`/`suggest_tools` 参数测试；
- 单测：Swift ViewModel 键盘/本地过滤/高度计算/XCTest；`swift test`；手动回归（pin/move/unpin、reload、tool metadata 仅设置阶段）。
**验收**：工具列表 pin/移动/展开/折叠/运行/确认/错误提示；Suggest 输入防抖、独立连接取消、AI 候选点击；创建 tab 全生命周期（start/cancel/retry/test/discard/install/重启恢复草稿）；历史 tab 空查询/关键字/语义/Enter 重跑；高度动画不闪。

### Phase 4：设置 / 工具管理 / 向导 / 语义 / 依赖 / Pi

**目标**：SwiftUI 设置 6 tab、安装向导、工具元数据 modal、语义/模型下载、deps/pi、autostart、日志/审计/metrics、诊断全功能；窗口几何与事件同步完成。
**涉及文件**：
- Swift：`Settings/{SettingsWindowController,SettingsView,ToolManagementView,SemanticSettingsView,ShortcutSettingsView}.swift`、`Wizard/{WizardWindowController,WizardView}.swift`、`ShortcutRecorderView`、`AppDelegate` activation policy/⌘,/菜单打开设置与向导、`window_state.json` 读写；`NSOpenPanel/NSSavePanel/NSWorkspace` 封装；设置状态 `ObservableObject`。
- Rust（按需补 IPC/事件）：`shortcut_get/set` 与 `prefs-changed` 全链路；`ollama-pull-progress` 流式行（`pull_model` 逐行回调）；`splash_config_set`；`diagnostics_text`；`logs_tail`（若做预览）；`core/autostart.rs` 目标验证；可能补 `reset_prefs` 返回值/事件。
- 测试：Swift `SettingsViewModel`/依赖状态映射/快捷键解析/几何 clamp；Rust IPC 事件测试补充；手动验收全 tab。
**验收**：6 tab 所有按钮/字段与旧 Svelte 对齐；中文 IME 设置输入正常；主题/opacity 修改立即跨设置/Spotlight 同步；语义下载进度流式显示；deps `brew install` 长任务不阻塞 UI 且可取消/显示 tail；工具编辑/删除模态确认并触发 `tools-changed`；Wizard 全 7 步 + 自动打开条件；窗口几何关闭重开恢复；打开审计/日志/数据目录正确。

### Phase 5：更新器 + 打包发布 + 安装/CI 适配（保留旧版兼容）

**目标**：产出可安装 universal `Quickbar.app`，同时保留旧 Tauri `latest.json` 兼容；自研 Swift Updater 工作；CI 发布新包。
**涉及文件**：
- 新增 `macos/Sources/Quickbar/Updater/QuickbarUpdater.swift`、`UpdaterPublicKey.swift`；设置页通用 tab 与菜单检查更新/安装流程；`scripts/package-macos.sh`、`scripts/build-rust-universal.sh`、`scripts/sign-release.sh`（旧 minisign + 新 Ed25519/SHA256）；更新 `scripts/generate-latest-json.mjs`（新增字段）或 `generate-latest-json.py`；
- 更新 `.github/workflows/build.yml` 的 macos job（构建/签名/资产/上传），保留旧资产名；更新运行说明/安装文档；
- 过渡兼容：`Quickbar.app/Contents/MacOS/quickbar-app` shim；bundle id/数据目录不变；必要时保留 `TAURI_SIGNING_PRIVATE_KEY` 旧签名步骤。
**验收**：
- 本地 `scripts/package-macos.sh` 生成 `dist/Quickbar.app`，`lipo -archs` 三二进制均 universal，`codesign --verify --deep --strict` 通过，DMG 可挂载/拖入 Applications，`Info.plist` 版本正确；资源 `tools/prompts/skills` 存在；
- 旧 0.5.0 Tauri app 指向本地/测试 latest.json 能验证旧 minisign 并替换成 Swift app（至少手工/预发验证）；
- 新 Swift Updater 能检查更新、校验新签名、替换/重启/失败回滚；无更新/网络失败/无权限错误提示；
- CI tag 生成全部资产并发布。

### Phase 6：移除 Tauri UI / 依赖 / 旧脚本 / CI 收尾

**目标**：仓库只剩 Rust core/daemon/cli + Swift app + 新打包/CI；旧 Tauri/web 资产清理；文档同步。
**涉及删除/修改**：
- 删除 `src-tauri/src/lib.rs`、`src-tauri/src/main.rs`、`src-tauri/src/commands/**`、`src-tauri/build.rs`、`src-tauri/tauri.conf.json`、`src-tauri/capabilities/**`、`src-tauri/permissions/**`、`src-tauri/gen/**`、`src-tauri/icons/**`（确认图标迁至 `macos/Resources` 后；保留源 `icon-source` 如需）、`web/**`（含 `web/dist`）、旧 `scripts/check-*.mjs`/`run-checks.mjs`/`build-macos.sh`/`ensure-macos-artifacts.sh`/`build-cli.mjs`/`prepare-cli-bin.mjs`；
- `src-tauri/Cargo.toml` 移除 tauri/plugins/tauri-build/tauri 相关依赖及 `[lib]`/`quickbar-app` bin；workspace 迁移到根 `Cargo.toml`/`crates/`（或保留 `rust/` 命名）；`package.json`/`package-lock.json` 移除或最小化（若 latest.json 改 Python/脚本则删 Node）；
- `.github/workflows/build.yml` 删除 Tauri/Web/Playwright/Ubuntu web 步骤；保留 Rust tests + Swift build/test + macOS 发布；更新缓存路径；
- 删除旧 `quickbar-app` shim（确认旧 Tauri 升级窗口期结束）；更新 `README.md`、`docs/ARCHITECTURE.md`、`docs/DECISIONS.md`、`docs/PLAN.md`、`CHANGELOG.md` 中 Tauri/Web 描述。
**验收**：`git grep -i tauri` 仅保留历史文档/迁移说明；`cargo test` 全部 Rust crate；`swift build/test`；CI 绿灯；Release 资产齐全；旧数据目录/prefs/tools/audit 可直接被新 app 读取。

---

## 5. Phase 1 / Phase 2 第一批明确改动清单（给 Cursor worker 执行）

### Phase 1 第一批（顺序执行）

1. **拆 core crate**
   - 新建 `src-tauri/crates/quickbar-core/Cargo.toml`：
     ```toml
     [package]
     name = "quickbar-core"
     version = "0.5.0"
     edition = "2021"
     [lib]
     name = "quickbar_core"
     path = "src/lib.rs"
     [dependencies]
     serde = { version = "1", features = ["derive"] }
     serde_json = "1"
     serde_yaml = "0.9"
     sha2 = "0.10"
     thiserror = "2"
     open = "5"
     parking_lot = "0.12"
     ureq = { version = "2", default-features = false, features = ["tls"] }
     auto-launch = "0.5"
     libc = "0.2"
     pinyin = { version = "0.11", default-features = false, features = ["plain"] }
     notify = "6"
     ```
   - `git mv src-tauri/src/core src-tauri/crates/quickbar-core/src/core`
   - `git mv src-tauri/src/plugins src-tauri/crates/quickbar-core/src/plugins`
   - 新建 `src-tauri/crates/quickbar-core/src/lib.rs`：
     ```rust
     pub mod core;
     pub mod plugins;
     ```
   - 更新 `src-tauri/Cargo.toml`：workspace members 加 `"crates/quickbar-core"`, `"crates/quickbar-daemon"`；`[dependencies]` 加 `quickbar-core = { path = "crates/quickbar-core" }`；Tauri crate 可移除已随 core 迁移且不再直接用的重复依赖（保留 Tauri 所需）。
   - 修改 `src-tauri/src/lib.rs` 开头：`pub use quickbar_core::core; pub use quickbar_core::plugins;`，删掉原 `pub mod core; pub mod plugins;`；运行 `cargo check --manifest-path src-tauri/Cargo.toml` 修复 import/visibility（`commands` 仍用 `crate::core::*`）。
   - 修正路径常量：`core/paths.rs`、`core/creator/prompt.rs`、`core/tooldev/validate.rs`、`core/script.rs` 的 `CARGO_MANIFEST_DIR` 相对层级（core crate 位于 `src-tauri/crates/quickbar-core`，repo 根是 `../../..`，repo `tools` 是 `../../../tools`，`prompts` 是 `../../../prompts`，`skills` 是 `../../../skills`；按实际目录验证）；确保 `cargo test --manifest-path src-tauri/crates/quickbar-core/Cargo.toml` 中现有单测通过。
   - `core/autostart.rs` 增加 Swift app 路径解析并保留旧 fallback。

2. **新增事件总线与 watcher**
   - 新建 `core/events.rs`：`EventFrame`, `EventBus::{new,subscribe,broadcast,subscriber_count}`（`std::sync::mpsc`，JSON payload，`seq: AtomicU64`）。
   - 新建 `core/watcher.rs`：移植 `lib.rs::start_tools_watcher`（`notify` debounce 300ms，`daemon.reload_registry()` + `daemon.emit_tools_changed()`），函数 `pub fn spawn_tools_watcher(daemon: Arc<Daemon>, dirs: Vec<PathBuf>) -> JoinHandle<()>`。
   - 修改 `core/daemon.rs`：
     - `pub struct Daemon { ..., events: Arc<EventBus> }`
     - `Daemon::new` 创建 `event_bus`，创建 `CreatorService` 后设置：
       ```rust
       let bus = events.clone();
       creator.set_event_hook(Some(Arc::new(move |ev| {
           bus.broadcast("creator-event", serde_json::to_value(&ev).unwrap_or(Value::Null));
       })));
       ```
     - `pub fn events(&self) -> Arc<EventBus>`；`bump()` 保留 `notify`（Phase 1 过渡）并 `events.broadcast("tools-changed", json!({"reason":"bump"}))`。
     - 在 `set_theme`/`set_spotlight_opacity`/`set_ai_suggestions`/`set_semantic_settings`/`reset_prefs`/`autostart_set` 结尾广播 `prefs-changed` 及旧兼容事件（`theme-changed`/`spotlight-opacity-changed`/`ai-suggestions-changed` 等）；`run_with_options` 成功/失败后 `events.broadcast("status-changed", json!({"toolId": tool_id}))`；`creator_*`/creator hook 广播 `creator-changed`（可先在同文件 `push_event` 后调用）；`pull_embedding_model` 改调 `pull_model(model, Some(&mut |line| events.broadcast("ollama-pull-progress", json!({"phase":"progress","model":model,"line":line}))))` 并前后广播 start/done/error。
   - `core/embed/ollama.rs`：让 `pull_model` 的 `on_line` 真正逐行回调（改造 `drain_pull_stream` 接收回调/通道；保持返回 `log` 拼接行为不变）。

3. **新增独立 daemon**
   - 新建 `src-tauri/crates/quickbar-daemon/Cargo.toml`：
     ```toml
     [package]
     name = "quickbar-daemon"
     version = "0.5.0"
     edition = "2021"
     [[bin]]
     name = "quickbar-daemon"
     path = "src/main.rs"
     [dependencies]
     quickbar-core = { path = "../quickbar-core" }
     serde_json = "1"
     libc = "0.2"
     ```
   - 新建 `src-tauri/crates/quickbar-daemon/src/main.rs`：按 §2.1 步骤实现启动/单例/stale 清理/ToolsPaths/seed/`Daemon::new`/`schedule_semantic_warmup`/`spawn_tools_watcher`/`ipc::start`/信号处理；引用 `quickbar_core::{core, plugins}`；`--version`；不要引入 tauri。
   - 验证独立启动：
     ```bash
     cargo run --manifest-path src-tauri/crates/quickbar-daemon/Cargo.toml -- --version
     QUICKBAR_DATA=$(mktemp -d) cargo run --manifest-path src-tauri/crates/quickbar-daemon/Cargo.toml &
     QUICKBAR_DATA=<同一个临时目录> cargo run --manifest-path src-tauri/cli/Cargo.toml --bin quickbar -- list --json
     ```
     （测试完 kill daemon/清理 socket）。

4. **IPC 协议 v2 + 缺失方法**
   - 修改 `core/ipc.rs`：
     - `Request { id: Option<Value>, method: String, params: Value }`；响应带 `id`（仅当请求有 id）；`dispatch_line`/`dispatch` 保留 v1 输出。
     - 新增 `subscribe` 请求处理：专用事件连接注册 `daemon.events().subscribe()`，先写 `{id?,ok:true,result:{subscribed:[...]}}`，再 `while let Ok(frame) = rx.recv()` 写 `frame` 并 flush；写失败退出并移除订阅；订阅连接不接收后续请求。
     - `handle_connection`：受限行读取（`MAX_REQUEST_LINE=1MiB`、超限返回 `code=too_large` 关闭）、读/写超时、空闲超时；`accept_loop` 连接计数上限；用 `libc::getpeereid` 校验 peer uid。
     - `dispatch` 添加 §1.3B 全部方法及别名（creator、shortcut、reset_prefs、splash_config_set、diagnostics_text、各旧 Tauri 名别名）；`ping` 返回 `{"service":"quickbar","version": env!("CARGO_PKG_VERSION"), "protocol":2}`；实现 `shutdown`（设 daemon/ipc stop 标志；可由 `Daemon` 持有 `shutdown: Arc<AtomicBool>` 或 ipc 模块全局/回调）。
     - 参数读取兼容：对 `toolId`/`tool_id`、`embeddingModel`/`embedding_model`、`timeoutSecs`/`timeout_secs`、`retryErrors`/`retry_errors` 等做 fallback；返回结果字段保持现有 serde 结构。
   - 修改 `src-tauri/cli/src/client.rs`：`resolve_app_binary` 增加 `Quickbar`/`quickbar-daemon`/`Quickbar.app`（保留旧名）；无需改协议方法。
   - 新增 `src-tauri/crates/quickbar-core/tests/ipc_protocol.rs`（或 `core/ipc.rs` 内 `#[cfg(test)]`；注意 `TEST_ENV_LOCK` 串行化 `QUICKBAR_DATA`）覆盖：
     - 旧请求 `{"method":"ping","params":{}}` 成功；
     - 带 `id` 请求返回 id；错误含 `ok:false`；
     - `subscribe` 后触发 `tools-changed`/`creator-changed`（可用 `daemon.reload()` / `daemon.set_theme`）收到事件帧；
     - 缺失方法清单逐一 dispatch 不返回 `unknown method`；
     - 超大请求行/未知方法/非法 JSON；
     - creator 方法参数校验路径（不实际启动 pi 时可校验 unknown provider/无 prompt 等错误或 mock；至少覆盖 bootstrap/draft/cancel）。
   - 更新 `scripts/build-cli.mjs` 或新增 `scripts/build-daemon.mjs` 以便 CI 构建 daemon（Phase 5 统一到 build-rust-universal.sh）；Phase 1 CI 至少增加 core/daemon `cargo test`。

**Phase 1 验收**：上述 `cargo test` 全绿；独立 daemon + CLI 列表/搜索/运行/配置/事件订阅冒烟通过；旧 `cargo test --manifest-path src-tauri/Cargo.toml`（Tauri 过渡包）仍绿；`git grep -n 'tauri' src-tauri/crates` 应为空（除注释/测试路径）。

### Phase 2 第一批（顺序执行）

1. **SwiftPM 骨架**
   - 新建 `macos/Package.swift`：tools 5.9、platforms `.macOS(.v13)`；targets `QuickbarKit`（library）、`Quickbar`（executableTarget 依赖 QuickbarKit）、`QuickbarKitTests`（testTarget 依赖 QuickbarKit）；linker 使用系统框架（`AppKit`, `SwiftUI`, `Carbon`, `CryptoKit` 自动/显式）。
   - 目录：`macos/Sources/QuickbarKit/`、`macos/Sources/Quickbar/`、`macos/Tests/QuickbarKitTests/`。
2. **QuickbarKit IPC/模型**
   - 实现 `UnixSocket.swift`（POSIX `AF_UNIX`，`SOCK_STREAM`，`connect`，`SO_NOSIGPIPE`，`poll` 实现 connect/read/write timeout，按行读取上限 16MiB）；
   - `IPCClient.swift`：`call<T: Decodable>(_ method:String, params:[String:Any]=[:], timeout: TimeInterval) async throws -> T`；请求 JSON 写入 `{"method":...,"params":...,"id":UUID().uuidString}`，解析 `{ok,result,error,code,id}`（无 id 也兼容）；每请求短连接；错误类型 `IPCError.{notRunning,timeout,transport,remote(String),decoding}`；方法包装至少：`ping`, `listTools`, `searchTools`, `suggestTools`, `suggestCancel`, `run`, `status`, `reload`, `themeGet/Set`, `spotlightOpacityGet/Set`, `getGlobalShortcut/setGlobalShortcut`, `getToolsDirs`, `getDepsStatus`, `splashConfigGet`, `models`, `getCreator...` 基础占位；
   - `EventStream.swift`：专用连接 `subscribe`、读循环、`AsyncStream<EventFrame>`/闭包回调、断线指数退避重连、提供 `events: AsyncStream<EventFrame>`；解析 `{"event","payload","seq"}`；
   - `Models.swift`：严格按 daemon JSON 字段写 `CodingKeys`（先用 Phase 1 daemon 实际输出 fixture 验证；ToolView/ActionView/ModelListing/SearchHit/ToolRuntimeStatus 用 snake_case，SuggestionCandidate/SemanticSettingsView/DoctorReport 等用 camelCase；未知字段忽略）；包含 fixture JSON 测试。
   - `DaemonController.swift`：`startIfNeeded()`（查 `QUICKBAR_DAEMON_PATH`/bundle 内 `Contents/MacOS/quickbar-daemon`/dev fallback；`ping` 已活则 attach；否则 `Process` 启动并 poll ping 8s）；`stop()`（发 SIGTERM/`shutdown`）；`terminationHandler` 自动重连；`status` 发布给 UI。
3. **AppKit Spotlight 原型**
   - `main.swift`：`NSApplication.shared` + `AppDelegate`；`NSApp.setActivationPolicy(.accessory)`；菜单栏 `StatusItemController`（使用 `tray-template.png` 资源或 SF Symbol 占位，优先从 bundle `Resources` 加载）。
   - `HotKeyManager/Accelerator.swift`：解析 `CommandOrControl+Shift+Space` / `Shift+Alt+K` 等，映射 Carbon keyCode/modifiers；`HotKeyManager` 注册两个热键（面板/创建），冲突回调 error；
   - `SpotlightPanel.swift` + `SpotlightPanelController.swift`：按 §2.3 实现 NSPanel、NSVisualEffectView + mask（圆角/胶囊）、顶部 22% 多屏定位、top-anchored resize、120–200ms 高度 tween、呼出 opacity/scale pop、隐藏/失焦隐藏、首帧 gate、reduce motion/transparency 降级；
   - `SearchField.swift`：NSTextField 子类，IME `hasMarkedText` 保护、焦点、Esc/箭头/Enter/Tab/⌘1-3 事件转发给 `SpotlightViewModel`；
   - `SpotlightViewModel.swift` + `ResultsTableView.swift`：启动 `listTools`/`searchTools`；折叠仅搜索胶囊，输入显示动作级结果（搜索返回 `SearchHit` 映射到 tool/action），无结果展示占位；`↓/Tab` 切全量列表；`Enter` 执行 `run {tool,action,confirmed}`；若 `requires_confirm/confirm` 用 `NSAlert` 确认后重发 `confirmed:true`；`tools-changed`/`status-changed` 订阅后刷新；`hide`/`show` 生命周期；`FitHeight` 测量结果列表内容高度。
   - 基础配置读取：`theme_get`/`spotlight_opacity_get` 驱动外观与表面 opacity；`get_global_shortcut`/`get_creator_shortcut` 驱动 `HotKeyManager`；`suggest_cancel` 可先只接 UI 清理。
4. **测试**
   - `QuickbarKitTests`：`IPCClientTests`（用 Swift POSIX `socket`/`bind` 临时 Unix socket 启动 mock server，返回固定 JSON，测试 ping/list/run/错误/超时/超大行/id）；`EventStreamTests`（订阅→推送→断线重连）；`ModelDecodingTests`（Phase 1 fixture）；`AcceleratorTests`；`SpotlightGeometryTests`（多屏顶部锚定 resize 保持 top 不变）；`DaemonControllerTests`（可注入 binary path/临时 `QUICKBAR_DATA` 做 ping 集成，CI 可选）。
   - 验收：`swift build --package-path macos`、`swift test --package-path macos`；手工按 §4 Phase 2 验收清单测试 IME/焦点/玻璃/动画/多屏/热键/菜单栏/运行动作/确认弹窗/daemon 崩溃重连；同时 `cargo test` Phase 1 测试保持全绿。

**Phase 1/2 边界（Cursor worker 注意）**：Phase 1 不修改 `web/`、不删除旧 Tauri 代码、不改旧 `generate-latest-json.mjs` 签名格式；Phase 2 不改 Rust 既有 serde 字段名、不引入第三方 Swift 包、不删除 `src-tauri`。

---

## 6. 风险与取舍

1. **原生 IME / focus / 窗口层级**
   - 最大风险：`NSPanel` `.nonactivatingPanel` 能否稳定成为 key window 接收中文输入法事件、弹出候选窗不触发 blur 隐藏、隐藏后正确把焦点还给前一个 app；不同 macOS 版本/输入法（搜狗/系统拼音）差异。措施：IME marked text 保护、blur 延迟判断 `NSApp.keyWindow`/candidate window、Phase 2 先做专项测试矩阵；保留旧 Tauri 一版用于对照。
   - `level = .popUpMenu/.statusBar`、`collectionBehavior` 在 Stage Manager/全屏/多桌面下的表现需实测；`NSVisualEffectView` `.behindWindow` 需窗口非不透明且层级合适，减少透明/低电量模式降级。

2. **真实桌面毛玻璃 vs 旧 CSS 近实色**
   - 旧 DECISIONS 曾因 WebKit/CSS 限制弃用原生毛玻璃；Swift 使用 `NSVisualEffectView` 是目标升级点，但会有文字可读性、主题明暗、背景颜色差异；`spotlight_opacity` 语义需重新映射（表面 tint alpha vs 整体 alpha），建议保留 55–100 设置并允许“关闭毛玻璃/纯色”降级，做浅色/深色/高对比度截图对照。

3. **Daemon 生命周期与升级**
   - App 退出/崩溃、CLI 拉起、LaunchAgent 登录启动、更新替换二进制时的 daemon 残留/版本不一致；用单例 `runtime.json` + ping、`SIGTERM/shutdown`、Swift 版本比对重启、stale socket 清理；确保 Splash/Ollama 子进程 `setsid` 行为不变（`core/detach.rs`）。
   - 更新时正在运行的 daemon/旧 app 需先停止再替换 `.app`，否则文本忙/覆盖失败；helper 脚本等待退出 + 备份回滚。

4. **更新签名兼容**
   - 旧 Tauri updater 依赖 minisign `.sig` + `latest.json` 旧字段；新 Swift 若自研 Ed25519 需并行发布两套字段并保留旧 key secret；不要手写 minisign 解析；Sparkle 与 ad-hoc 签名/现有 latest.json 不兼容且引入第三方。建议按 §2.7 双轨过渡，待旧版淘汰后再简化。
   - 无 Developer ID 时 Gatekeeper/quarantine：ad-hoc 签名 DMG/zip 首次打开可能需用户确认；更新后新 app 权限/位置（`/Applications` 写权限）需处理。

5. **数据格式与协议兼容**
   - serde 混用 snake_case/camelCase 是 Swift 解码最大坑；必须 fixture 测试，且不要为 Swift 改 daemon 既有字段名以免破坏 CLI/旧 web。
   - 数据目录 `com.quickbar.app` 与 bundle id `com.quickbar.desktop` 不一致要保留；旧 `preferences.json`/`window_state.json`/`drafts/`/`audit.jsonl` 不迁移直接复用；localStorage 中 prompt draft/search history 无法自动迁移，可接受但要在发布说明说明。
   - Finder/LaunchAgent 启动 PATH 最小：确保 daemon `core/platform.rs` 的 `enriched_path()`、`resolve_binary` 仍能找 node/deno/brew/ollama；app bundle 资源路径 `Contents/Resources/{tools,prompts,skills}` 与 `resolve_*` 相对路径匹配。
   - IPC 响应体积（图标 base64）与超大行：客户端 16MiB 限制、daemon 请求 1MiB 限制，后续可拆图标接口；并发连接上限/长任务可能占线程，注意 `run`/deps 安装/creator 测试不阻塞其他短请求（每连接线程已天然隔离）。

6. **代码量与工期 / 双维护**
   - Rust core ~24k 行可复用；Web/Svelte UI ~10.7k 行需在 Swift 重写等价交互（Spotlight 列表、IME、高度动画、设置 6 tab、Wizard、Creator 流式）；建议 Phase 1/2 保持旧 Tauri 可编译便于对照，Phase 3–5 双份 UI 并行、Phase 6 一次删除，避免长期双维护。
   - 没有 Swift GUI CI：CI 只能跑 `swift test`/IPC 集成测试 + Rust 协议测试，IME/毛玻璃/动画/多屏必须补人工验收清单或本机脚本；不要为了可测性把核心逻辑放进 View，放 `QuickbarKit`/ViewModel 纯逻辑单测。

7. **Tauri 遗留清理**
   - 图标（`icon.icns`、`tray-template*.png`）需先复制到 `macos/Resources` 再删除 `src-tauri/icons`；`scripts/check-*.mjs` 与 `web/dist`/`node_modules`/`package-lock.json` 清理；`docs/README` 中 Tauri/Web 描述更新；旧 `QUICKBAR_APP`/CLI spawn 兼容至少持续一个版本；`src-tauri/binaries/quickbar-cli-*` 被 gitignore，新打包不要再依赖 Tauri externalBin。
   - 版本 bump 目前分散在 `package.json`、`src-tauri/Cargo.toml`、`Cargo.lock`；拆分后需统一版本源（建议根 `VERSION` 或 workspace 继承）并让 CI/Info.plist/Cargo 同步，否则 updater 版本比较和 `seed`/diagnostics 会不一致。
