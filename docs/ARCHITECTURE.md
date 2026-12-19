# Quickbar 目标架构与扩展计划

> 版本锚定：**0.7.0**（Spotlight 第一公民；Swift 自研更新器 + universal 发布；本文描述当前落地与后续路线）  
> 相关：[`PLAN.md`](./PLAN.md)（产品规划）、[`README.md`](../README.md)（使用说明）

## 1. 一句话目标

**App = 可扩展底座**：托盘 / IPC / 面板 / 偏好 / 更新器只做宿主。  
**插件（Plugin）**描述「这个工具是什么、能做什么」；**运行时 / 适配器（Runtime / Adapter）**是 host 内置的执行机制，负责怎么跑、超时、权限与进程清理。  
Splash 是第一个**内置 Rust 插件**；`type: script` 工具是**脚本插件**（实现在外部脚本文件里），由 **ScriptRuntime** 执行——**bash / node / deno 是脚本运行时，不是插件**。

## 2. 术语表

| 术语 | 是什么 | 不是什么 | 例子 |
|---|---|---|---|
| **插件（Plugin）** | 工具能力的**声明 + 实现归属**（清单 YAML / 内置 Rust / 外置可执行文件） | 不是 bash/node/deno 本身 | Splash；`tools/examples/`；`~/.quickbar/tools`；未来独立 `.exe` 插件 |
| **清单（Manifest）** | 描述 id/名称/动作/入口的 YAML（或目录下 `tool.yaml`） | 不是执行器 | `tools/splash.yaml`、`tools/examples/*/tool.yaml` |
| **运行时 / 适配器（Runtime / Adapter）** | host **内置**的执行与探测机制 | 不是用户安装的「工具」 | ScriptRuntime、声明式适配器、进程插件适配器 |
| **脚本运行时** | ScriptRuntime 可调用的解释器/壳 | **不是插件** | `bash` / `node` / `deno`（YAML 字段 `runtime:`） |
| **PluginRuntime** | 按工具匹配到哪个插件后端、统一 `run`/`probe`/`models` 的调度表 | 不是具体业务插件 | `core::plugin::PluginRuntime` |
| **ScriptRuntime** | 解析 entry、探测 node/deno、映射 deno 权限、spawn、超时、进程组清理、读 stdio | 不是某个具体脚本工具 | `core::script`（经 `plugins/script` 适配入口） |

**换 / 加脚本运行时（例如将来支持 `python`）只改 ScriptRuntime / 适配器；插件清单（`tool.yaml`）的结构不变，只需允许新的 `runtime:` 取值。**  
**安全、超时、权限、进程清理集中在对应 runtime/adapter**，插件清单只声明需要什么（如 `permissions`、`timeout`），不自己管杀进程。

## 3. 分层示意图

```
┌──────────────────────────────────────────────────────────────────┐
│  Host (quickbar-daemon + Swift UI)                                │
│  registry · panel · IPC · prefs · tray · updater (Swift/CryptoKit)│
│                         │                                         │
│                         ▼                                         │
│              PluginRuntime（调度：匹配插件 → 委托）                 │
│         run_action / probe_status / list_models / enrich_view     │
└─────────────────────────┬────────────────────────────────────────┘
                          │
     ┌────────────────────┼────────────────────┐
     ▼                    ▼                    ▼
┌─────────────┐   ┌───────────────┐   ┌────────────────────┐
│ 插件：内置   │   │ 插件：脚本    │   │ 插件：声明式        │
│ Rust        │   │ (tool.yaml +  │   │ command/app/url    │
│ Splash      │   │  外部脚本文件) │   │ YAML 清单          │
└──────┬──────┘   └───────┬───────┘   └─────────┬──────────┘
       │                  │                     │
       ▼                  ▼                     ▼
┌─────────────┐   ┌───────────────┐   ┌────────────────────┐
│ 适配器：     │   │ 适配器：       │   │ 适配器：声明式      │
│ in-process  │   │ ScriptRuntime │   │ shell / open / URL │
│ Rust 调用   │   │ bash│node│deno│   │ （无独立解释器）    │
└─────────────┘   └───────────────┘   └────────────────────┘
                          │
                          ▼  （未来）
                 ┌────────────────────┐
                 │ 插件：外部进程      │
                 │ 独立可执行 + JSON  │
                 │ Lines 协议         │
                 └─────────┬──────────┘
                           ▼
                 ┌────────────────────┐
                 │ 适配器：Process    │
                 │ Plugin Adapter     │
                 │ spawn / 协议 / 超时│
                 └────────────────────┘
```

**工具清单加载优先级（与「用哪个适配器」无关）：**  
内置 bundle `tools/` ＜ 数据目录 `…/com.quickbar.app/tools/` ＜ 家目录 `~/.quickbar/tools`。

**PluginRuntime 匹配顺序（先匹配先得）：**  
内置 Splash → 脚本插件 → 声明式插件（代码里对应 `splash` / `script` / `declarative` 后端；后两者在实现上是「插件面 + 适配器」绑在同一模块，概念上仍按上表拆分）。

## 4. 插件（Plugin）= 工具能力

插件回答：**这个工具提供哪些动作、状态、模型列表？实现放在哪？**

| 种类 | 清单怎么写 | 实现放哪 | 状态 |
|---|---|---|---|
| **内置 Rust 插件** | `type: builtin` + `plugin: splash` | 主程序 `plugins/splash/` | ✅ Splash |
| **脚本插件** | `type: script` + `runtime` + `entry` | 与 YAML 同目录的 `.sh` / `.js` / `.mjs` / `.ts` | ✅ `tools/examples/`、用户 `~/.quickbar/tools` |
| **声明式工具** | `type: command` \| `app` \| `url` | 无独立实现文件；动作写在 YAML | ✅ |
| **外部进程插件** | 预留 `plugin: <可执行路径或 id>` | 独立二进制，JSON Lines 协议 | ⏳ |

脚本插件示例（**node 是运行时，hello-node 才是插件**）：

```yaml
# tools/examples/hello-node/tool.yaml  —— 插件清单
id: hello-node
group: 示例            # 可选；面板分组，缺省归入「其他」
type: script
runtime: node          # ← 脚本运行时，不是插件名
entry: ./run.mjs       # ← 插件实现（外部文件）
```

## 5. 运行时 / 适配器（Runtime / Adapter）= host 执行机制

适配器回答：**host 如何安全地执行该插件？**

| 适配器 | 负责 | 不负责 |
|---|---|---|
| **In-process（内置 Rust）** | 直接调 Splash 等 Rust 代码；进程生命周期（如 `setsid`）仍可由该适配器路径管理 | 用户脚本内容 |
| **Declarative adapter** | 跑 `command` shell、`open` app、打开 URL；PATH 增强 | 复杂状态机 / 模型目录 |
| **ScriptRuntime** | 解析 `entry`；探测 `bash`/`node`/`deno`（含 login shell、nvm 等）；deno `permissions` → CLI flags；spawn；超时；Unix 进程组清理；读 stdout/stderr（含 JSON 结果约定） | 脚本业务逻辑；不把 bash/node/deno「注册成插件」 |
| **Process plugin adapter（未来）** | 拉起外置可执行文件、JSON Lines、超时/杀进程、日志挂接 | 插件内部业务 |

代码映射（命名以概念为准；模块名可能仍带历史 `*Plugin` 后缀）：

| 概念 | 主要路径 |
|---|---|
| PluginRuntime（调度） | `rust/quickbar-core/src/core/plugin.rs` |
| Splash 插件 + in-process 适配 | `rust/quickbar-core/src/plugins/splash/` |
| 脚本插件入口 + ScriptRuntime | `plugins/script.rs` → `core::script`（+ `core::platform` 探测） |
| 声明式插件 + 适配器 | `rust/quickbar-core/src/plugins/declarative.rs` |
| 动作/状态经调度委托 | `core/{actions,status,daemon}.rs` |

## 6. 当前边界与已完成

| 层 | 状态 | 说明 |
|---|---|---|
| Host core | ✅ | registry、daemon/IPC、prefs、seed、icons、hotkey、updater |
| PluginRuntime 统一调度 | ✅ | `ToolPlugin` 面：匹配后委托 run/probe/models/enrich |
| Splash 内置插件 | ✅ | 模型发现、启停、别名、休眠、日志、配置覆盖 |
| 脚本插件 + ScriptRuntime | ✅ | bash/node/deno；可选 seed 到数据目录（system/links/test 已移出内置包） |
| 声明式插件 + 适配器 | ✅ | command/app/url |
| 外部进程插件 + Process adapter | ⏳ | 协议草案见 §8 |
| 插件安装/分发 | ⏳ | 路线图 §9 |
| MCP / AI 宿主接口 | ⏳ | 路线图 §9；AI 第一版仍以 CLI 为主（见 PLAN） |

## 7. 统一调度接口（当前 Rust API）

面板 / daemon / CLI **只依赖调度面**，不关心背后是 Splash 还是脚本：

```text
ToolPlugin（调度面；各后端实现）
  id() / matches(tool)
  run_action(tool, action_id, ActionParams { model })
  probe_status(tool) -> Option<...>   // None = 回退 YAML status:
  provides_status / supports_models / list_models / models_hint
  extra_actions / log_path / enrich_view
```

- **错误**：动作路径统一 `ActionError`；模型列表等可用 `Result<_, String>`（后续可收拢 `PluginError`）。
- **状态扩展**：`ToolRuntimeStatus.weights_released` / `extras`（如 Splash 休眠）。
- **面板**：`enrich_view` 注入模型列表、动态动作、日志路径；无散落 `if is_splash_tool`。

## 8. 外部进程插件协议草案（未实现）

| 通道 | 方向 | 载荷（JSON Lines） |
|---|---|---|
| stdin ← host | 请求 | `{ "op": "probe" \| "run" \| "list_models" \| "config", "tool_id", "action_id?", "params?" }` |
| stdout → host | 响应 | `{ "ok", "status?" \| "message?" \| "models?", "error?" }` |
| stderr | 日志 | 纯文本；host 可挂「打开日志」 |
| 可选 event | 推送 | `{ "event": "status" \| "progress", ... }` |

**配置 schema（草案）：** 清单 `config_schema` → 设置页动态表单；敏感项走钥匙串。  
**权限与确认：** YAML `confirm: true` 已有；外置插件声明 `permissions`；**强制执行与超时在 Process adapter**，不在插件进程自觉遵守。  
**长生命周期：** 清单可声明 `service: keep-alive`；adapter 管 pid/日志。

## 9. 权限、确认、审计与可观测性（已落地）

所有动作经 **daemon 统一入口**（Swift 面板 / CLI / IPC 一致）：`run_with_options(source, confirmed)`。

| 规则 | 行为 |
|---|---|
| YAML `confirm: true` | 必须 `confirmed=true`（面板弹窗、CLI `--yes` / 交互、IPC `confirmed`），否则 **denied** 并写审计 |
| 危险权限 | Deno `allow_all` / 非空 `write` / 非空 `run`：首次（未在 prefs `acked_dangerous`）同样要求确认；确认成功后记入 prefs |
| 其它权限 | 记录到审计 / `permissions` 视图；不强制每次确认 |

**文件（均在 `QUICKBAR_DATA` / 默认 Application Support）：**

| 路径 | 说明 |
|---|---|
| `state.db` | SQLite（WAL）：自动化与运行记录；聊天会话/消息；动作审计；一次性确认 token。旧 `automations/`、`automation-runs/`、`chats/`、`audit.jsonl` 首次启动导入后分别归档为 `*.migrated-<ts>` |
| `audit.jsonl` | 仅迁移前遗留；导入后改名为 `audit.jsonl.migrated-<ts>` |
| `logs/daemon.log` | daemon 结构化事件（启动、动作起止/失败、reload…；同时 stderr） |
| `logs/crash.log` | panic hook 追加 |

**CLI：** `quickbar audit [--limit N]` / `audit clear`、`metrics`、`permissions`；`doctor` 导出含 audit/log/metrics 摘要。审计读写 `state.db`。  
**AI 能力调用：** `unattended` / `ai: true` 走权限网关；`needs_confirmation` 返回短期一次性 `confirmationToken`（绑定 capability + 参数哈希 + automation/run 上下文，约 5 分钟）；重试须带 `confirmed` + token。AI 路径禁止参数里夹带 `sh -c` 等 shell，脚本工具须被 `allowedCapabilities` 明确允许。用户手动运行不变。  
**设置窗口：**「权限 / 审计 / 日志」区可刷新、打开文件。

## 10. ToolGenerationProvider（AI 创建工具）

宿主**不内置 LLM**。`core/creator` 定义统一 `ToolGenerationProvider`：

| 能力 | 说明 |
|---|---|
| `status` / `capabilities` | 是否可用、当前模型、缺失提示（装 pi / 配置 Pi / 启 Splash） |
| `start_generate` | 可 cancel 的 job；事件：`status` / `log` / `tool_call` / `file_written` / `validation` / `done` / `error` |
| 草稿 | `CreatorService` 在 daemon；目录 `<data>/drafts/<id>/`；validate → test → install（备份 + reload） |

首个实现：`PiProvider`（`pi --print --mode json --no-session --no-context-files --tools read,write,edit` + skill + Splash provider）。提示词模板在仓库 `prompts/`（打包为 `Resources/prompts/`）；Rust 只做加载/占位符拼装，写入草稿 `prompt.md`（0600）后 `--append-system-prompt <file>` 传给 pi，**无**用户可编辑覆盖。Swift 创建 UI 只消费统一事件。后续可挂 splash-http / codex / claude / custom。

## 11. 扩展路线图

1. **现在** — 插件/适配器概念分离 + 权限/审计/日志收口 daemon + creator/pi provider。  
2. **配置 schema / 状态事件 / 后台服务** — 通用 prefs、event 总线；超时/清理策略继续沉在 adapter。  
3. **插件安装与示例** — 安装到数据目录；hello 脚本插件 +（可选）外置进程示例；**不**把解释器发行版当「插件包」。  
4. **MCP / AI / 跨平台** — 工具目录暴露为 MCP tools；Windows named pipe；Linux 托盘。  
5. **更多脚本运行时（可选）** — 仅扩展 ScriptRuntime（如 python）；现有脚本插件清单字段不变。  
6. **更多 generation providers** — 在 creator 下拉中切换。  
7. **UI 渲染** — **Swift / AppKit**（`macos/`）；Rust daemon / CLI 在 `rust/`。已弃用 Tauri / Svelte。详见 [`NATIVE_MACOS_PLAN.md`](./NATIVE_MACOS_PLAN.md)、[`DECISIONS.md`](./DECISIONS.md)。

## 12. 为什么 Splash 先做内部插件

- 与面板耦合深：模型列表、动态 `start`、休眠态、日志、pi、brew。
- 需要可靠的进程/端口/HTTP 与 `setsid` 生命周期 → 走 **in-process 适配**，而不是第一版就外置协议。
- 清单仍可被用户/数据目录覆盖；协议稳定后可 **平滑外置**：同一 `plugin: splash` 改由 Process adapter 加载可执行文件，YAML/CLI 不变。

## 13. 源码与清单地图

| 路径 | 概念角色 |
|---|---|
| `core/plugin.rs` | PluginRuntime 调度 |
| `core/creator/` | ToolGenerationProvider、pi provider、草稿/validate/install |
| `core/audit.rs` / `logging.rs` / `rotate.rs` | 审计、daemon 日志、轮转 |
| `plugins/splash/` | Splash **插件** + in-process |
| `plugins/script.rs` + `core/script.rs` | 脚本插件入口 + **ScriptRuntime** |
| `plugins/declarative.rs` | 声明式插件 + 适配器 |
| `core/platform.rs` | 运行时二进制探测（node/deno 等） |
| `macos/Sources/Quickbar/` | Swift Spotlight / 菜单栏 / 热键（迁移中，Phase 3/4） |
| `macos/Sources/QuickbarKit/` | Unix socket IPC 客户端、DTO、DaemonController |
| `rust/quickbar-core/` | Daemon 内核（上表各 `core/` / `plugins/` 均在此 crate） |
| `rust/quickbar-daemon/` | 无头守护进程二进制 |
| `rust/quickbar-cli/` | 薄壳 CLI（bin: `quickbar`） |
| `core/search/` | 内存 SearchIndex（YAML description/keywords/aliases；`pinyin` crate 全表首字母+无调全拼，rebuild 时预计算；pin/usage/status 查询时叠加） |
| `core/embed/` | 公共 embedding：EmbeddingProvider（Ollama + lexical）、ollama ensure/list/pull/warmup、cosine/overlap_boost；供 suggest / history / related 共用 |
| `core/suggest/` | 两段式建议：SearchIndex → `semantic/` → SuggestionProvider（Splash/pi LLM；仅低置信/新建意图）；阶段 3 前 `related` 注入相关工具上下文 |
| `core/suggest/semantic/` | SemanticIndex + intent + 联想管线；embedding 实现改引用 `core/embed`（兼容 re-export）；prefs `semantic_rerank` / `embedding_model` / `embedding_keep_alive`；结果 `source: semantic` |
| `core/suggest/related.rs` | 工具级 RelatedToolIndex（安全元数据 only，无 command/entry/url/args）；联想阶段 3 / 创建 prompt 共用；lexical fallback |
| `core/history/` | 历史语义搜索：`state.db` 的 `audit_log` 最近 400 条内存索引；`search_history` IPC/CLI |
| `core/store/` | `<data>/state.db`：automations / runs / chat_sessions / chat_messages / audit_log / confirmation_tokens |
| `tools/splash.yaml` | Splash 插件清单（内置） |
| `~/.quickbar/tools/{system,links,test}/` | 用户脚本工具（已移出内置包） |
| `tools/examples/hello-{bash,node,deno}/` | 脚本插件示例（不自动加载） |
| `skills/quickbar-tool-maker/` | AI 工具作者 skill（bundle 资源） |
| `prompts/` | creator 提示词模板（bundle → `Resources/prompts/`） |
