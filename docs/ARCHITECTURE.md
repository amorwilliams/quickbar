# Quickbar 目标架构与扩展计划

> 版本锚定：**0.2.5**（本文描述当前落地与后续路线，不随次要补丁改号）  
> 相关：[`PLAN.md`](./PLAN.md)（产品规划）、[`README.md`](../README.md)（使用说明）

## 1. 一句话目标

**App = 可扩展底座**：托盘 / IPC / 面板 / 偏好 / 更新器只做宿主；具体工具能力通过统一插件接口接入。Splash 是第一个**内置 Rust 插件**；脚本与声明式 YAML 走同一套接口。

## 2. 目标架构

```
┌─────────────────────────────────────────────────────────────┐
│  Host (quickbar-app daemon)                                  │
│  ┌─────────┐ ┌────────┐ ┌─────┐ ┌───────┐ ┌──────────────┐ │
│  │ registry│ │ panel  │ │ IPC │ │ prefs │ │ updater/tray │ │
│  └────┬────┘ └───┬────┘ └──┬──┘ └───┬───┘ └──────────────┘ │
│       └──────────┴────┬────┴────────┘                        │
│                       ▼                                      │
│              PluginRuntime (core::plugin)                    │
│         run_action / probe_status / list_models / enrich     │
└───────────────────────┬─────────────────────────────────────┘
                        │
        ┌───────────────┼───────────────────────┐
        ▼               ▼                       ▼
 ┌──────────────┐ ┌─────────────┐ ┌─────────────────────────┐
 │ Builtin Rust │ │ Script      │ │ Declarative YAML        │
 │ plugin       │ │ adapter     │ │ command / app / url     │
 │ (splash)     │ │ bash/node/  │ │ (DeclarativePlugin)     │
 │              │ │ deno        │ │                         │
 └──────────────┘ └─────────────┘ └─────────────────────────┘
```

**加载优先级（工具清单，与插件无关）：**  
内置 bundle `tools/` ＜ 数据目录 `…/com.quickbar.app/tools/` ＜ 家目录 `~/.quickbar/tools`。

**插件匹配顺序（动作/状态委托）：**  
`splash` → `script` → `declarative`（先匹配先得）。

## 3. 当前边界与已完成

| 层 | 状态 | 说明 |
|---|---|---|
| Host core | ✅ | registry、daemon/IPC、prefs、seed、icons、hotkey、updater |
| `ToolPlugin` 统一接口 | ✅ | `src-tauri/src/core/plugin.rs` |
| Splash 内置插件 | ✅ | `src-tauri/src/plugins/splash/`（模型发现、启停、别名、休眠、日志、配置覆盖） |
| Script 适配器 | ✅ | `plugins/script.rs` → `core::script` |
| Declarative 适配器 | ✅ | `plugins/declarative.rs`（command/app/url） |
| 默认脚本工具 seed | ✅ | test/system/links → 数据目录（不覆盖） |
| 外部进程插件协议 | ⏳ | 草案见 §5；尚未实现独立可执行插件 |
| 插件安装/分发 | ⏳ | 路线图 §6 |
| MCP / AI 宿主接口 | ⏳ | 路线图 §6；AI 第一版仍以 CLI 为主（见 PLAN） |

`tools/splash.yaml` 仍是**清单**（`type: builtin` + `plugin: splash`）；实现已不在 `core/` 特判，而在 Splash 插件内。

## 4. 插件接口（当前 Rust API）

```text
ToolPlugin
  id() -> &'static str
  matches(tool) -> bool
  run_action(tool, action_id, ActionParams { model }) -> ActionResult
  probe_status(tool) -> Option<ToolRuntimeStatus>   // None = 回退 YAML status
  provides_status(tool) -> bool
  supports_models / list_models / models_hint
  extra_actions / log_path / enrich_view
```

- **错误**：动作路径统一 `ActionError`；模型列表等用 `Result<_, String>`（后续可收拢为 `PluginError`）。
- **状态扩展**：`ToolRuntimeStatus.weights_released` / `extras` 供长生命周期服务（Splash 休眠黄点）。
- **面板**：`Daemon::tool_view` 只调用 `plugin::runtime().enrich_view`，不再 `if is_splash_tool`。

## 5. 外部插件协议草案（未实现）

面向「独立进程、任意语言」的后续形态；与内置插件对面板表现一致。

| 通道 | 方向 | 载荷（JSON Lines） |
|---|---|---|
| stdin ← host | 请求 | `{ "op": "probe" \| "run" \| "list_models" \| "config", "tool_id", "action_id?", "params?" }` |
| stdout → host | 响应 | `{ "ok", "status?" \| "message?" \| "models?", "error?" }` |
| stderr | 日志 | 纯文本；host 可挂到「打开日志」 |
| 可选 event | 推送 | `{ "event": "status" \| "progress", ... }`（长服务心跳） |

**配置 schema（草案）：** 清单字段 `config_schema`（JSON Schema 子集）→ 设置页动态表单；敏感项走系统钥匙串。  
**权限与确认：** YAML `confirm: true` 已有；外置插件声明 `permissions: [network, shell, fs:read]`，首次安装提示。  
**长生命周期：** 插件可声明 `service: keep-alive`；host 管 pid/日志，不嵌入业务。

## 6. 扩展路线图

1. **现在（本阶段）** — 统一接口 + Splash 内置插件 + script/declarative 适配器。  
2. **配置 schema / 状态事件 / 后台服务** — 通用 prefs 键、event 总线、非 Splash 长进程模板。  
3. **插件安装与示例** — 从目录/归档安装到数据目录；hello 内外置各一；签名/校验可选。  
4. **MCP / AI / 跨平台** — 把工具目录暴露为 MCP tools；Windows named pipe；Linux 托盘。

## 7. 为什么 Splash 先做内部插件

- 与面板耦合深：模型列表、动态 `start`、休眠态、日志路径、pi 配置、brew 依赖。  
- 需要可靠的进程/端口/HTTP 探测与 `setsid` 生命周期，不适合第一版就外置协议。  
- 清单仍可被用户/数据目录覆盖；实现可在协议稳定后**平滑外置**：同一 `plugin: splash` 改为指向可执行文件适配器，host 只换 `matches` 后端，YAML 与 CLI 不变。

## 8. 源码地图

| 路径 | 职责 |
|---|---|
| `src-tauri/src/core/plugin.rs` | `ToolPlugin` / `PluginRuntime` |
| `src-tauri/src/plugins/splash/` | Splash 内置插件 |
| `src-tauri/src/plugins/script.rs` | type:script 适配器 |
| `src-tauri/src/plugins/declarative.rs` | command/app/url |
| `src-tauri/src/core/{actions,status,daemon}.rs` | 经 runtime 委托 |
| `tools/splash.yaml` | Splash 清单 |
| `tools/{test,system,links}/` | 默认脚本工具（可 seed） |
