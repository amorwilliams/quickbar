# Quickbar — 个人跨平台工具托盘 · 规划文档

> 状态：**定稿 v1.0 · 产品形态见 0.4.0 Spotlight（DECISIONS）**（2026-12-16 主人确认：默认倾向四项 + AI 接口第一版只做 CLI）
> 日期：2026-12-16
>
> 实现侧目标架构 / **插件 vs 运行时·适配器** / 扩展路线：**[`ARCHITECTURE.md`](./ARCHITECTURE.md)**（Splash = 内置 Rust 插件；bash/node/deno = 脚本运行时，不是插件）。  
> **已定长期决策与重构批次**：**[`DECISIONS.md`](./DECISIONS.md)**（CLI 薄壳、Spotlight 五 tab、主题/CI、AI-native Automation 等）。  
> **0.4.0**：Spotlight 取代旧托盘贴边面板（工具 / 创建 / 历史）。  
> **v0.7**：**[`V0.7_PLAN.md`](./V0.7_PLAN.md)**（快速聊天 + AI-native Automation + 能力目录 + AI 命令入口；Tab：工具 / 聊天 / 自动化 / 创建 / 历史）。

## 1. 产品定位

一个常驻系统托盘/菜单栏的**个人工具聚合面板**：

- **形态**：形态 A —— 平时只占一个托盘图标，点击弹出小面板，用完即收。
- **跨平台**：macOS（菜单栏）、Windows（系统托盘）、Linux（托盘），一套代码。
- **核心理念**：工具会越来越多，面板要能**自我组织**——常用的自动靠前，
  收藏的永远置顶，不常用的不碍事。

## 2. 技术选型

| 项 | 选择 | 理由 |
|---|---|---|
| UI（macOS） | **Swift / AppKit**（`macos/`） | 原生菜单栏 / Spotlight；已弃用 Tauri / Svelte |
| 后端逻辑 | **Rust**（`rust/quickbar-core` + daemon） | 进程管理、端口探测、文件系统、IPC |
| CLI | **Rust** 薄壳（`rust/quickbar-cli`） | Unix socket 客户端 |
| 数据 | 本地 JSON（应用数据目录） | 个人工具量级，不需要数据库 |

> 历史选型曾为 Tauri 2 + Svelte；迁移规划见 [`NATIVE_MACOS_PLAN.md`](./NATIVE_MACOS_PLAN.md)。

## 3. 工具模型（Tool Registry）——自组织的基础

每个工具是一条**清单（manifest）**，工具越多越要靠统一描述来管理：

```yaml
# tools/splash.yaml （示例，格式待定：YAML / JSON / 目录+元信息）
id: splash
name: Splash 本地 AI
icon: splash.svg
type: command          # command | app | url | builtin
actions:
  - id: start
    label: 启动 (Qwen4)
    command: pi-splash run qwen4
  - id: stop
    label: 停止
    command: pi-splash stop
status:
  type: port           # 内置几种状态探测：端口 / 进程 / 命令退出码
  check: "http://127.0.0.1:11435"
```

工具类型（第一版）：

1. **command** —— 跑一条 shell 命令（Splash 启停就是这类）
2. **app** —— 打开本地应用
3. **url** —— 打开网页
4. **builtin** —— 内置 Rust 逻辑（以后做系统状态之类）

**关键设计：用户加新工具 = 往 `tools/` 目录放一个清单文件**，
不用改代码、不用重新编译。这是「工具越来越多」时的扩展底线。

### 分层接入：YAML 只管简单工具，复杂的走插件

YAML 清单适合**声明式**的简单工具（上面四类）。但工具会变复杂——
有自己的 UI、多步骤流程、后台逻辑——硬塞进 YAML 会把它撑成四不像。
所以清单只描述**元信息 + 接入方式**，复杂逻辑放清单外面：

| 层 | 接入方式 | 适用 | 例子 |
|---|---|---|---|
| ① 声明式插件 | YAML `command` / `app` / `url`；由**声明式适配器**执行 | 一键命令、开应用、开网页 | 常用链接 |
| ② 脚本插件 | `type: script` + 外部脚本；**ScriptRuntime** 跑 bash/node/deno（运行时 ≠ 插件） | 可编辑的本地脚本工具 | `tools/examples/`、`~/.quickbar/tools`（system/links/test 已移出内置） |
| ③ 内置 Rust 插件 | 清单 `plugin: <id>`，逻辑在主程序；**in-process 适配** | 和面板关系紧密 | Splash（已落地） |
| ④ 外部进程插件 | `plugin: <可执行文件>` + JSON 协议；**Process adapter**（未实现） | 复杂工具、独立迭代 | 以后带交互的工具 |

各层对面板表现一致（图标、名称、动作、状态点）；排序/收藏/搜索通用。
概念与示意图以 [`ARCHITECTURE.md`](./ARCHITECTURE.md) 为准（已从「只做 ①」演进到 ①②③ 落地、④ 留口）。

## 4. 自组织能力（本项目的差异化重点）

> **M3 已实现**（面板 + CLI 共用 `preferences.json`）。

面板排序按优先级叠加：

1. **收藏（pinned）**：用户标记的工具永远置顶，手动可排序（面板 ↑↓ / `quickbar move <tool> up|down`）。
2. **常用度**：每次点击（面板或 `quickbar run`）记录 `{ts, tool, action}`，
   未收藏按近期加权频次排序：每次 `0.5^(age_hours/72)`（72h 半衰期）；
   90 天外事件丢弃，最多保留 5000 条。`quickbar stats` / `stats --clear` 可查可清。
3. **状态联动**：带状态探测的工具显示运行中/停止点；分数接近时
   **已停止/未知优先于运行中**（异常提醒），无状态最后。
4. **搜索过滤**：面板顶部输入框，名字/动作/模型模糊匹配；回车执行第一个匹配的默认动作
   （有模型 → 启动首个非当前模型；否则首个非 stop 动作）；Esc 清空，再 Esc 收面板。
5. （以后可选）闲置自动降权：长期不点的工具沉底但不隐藏。

统计与收藏存本地 JSON：`~/Library/Application Support/com.quickbar.app/preferences.json`
（`QUICKBAR_DATA` 可覆盖）。

## 5. 第一个工具：Splash（切入点）

Splash 由 Quickbar **内置 Rust 模块**管理（`type: builtin` / `plugin: splash`），
不调用 `pi-splash` 或任何自写 shell 脚本，也绝不启动 `pi` TUI。

- **配置**：`tools/splash.yaml` 只声明 `port` / `binary` / `models_root` / `draft_root` 等；
  **不硬编码模型列表**。运行时扫描 `models_root` 子目录发现可用模型（权重 `.gguf`、
  `mmproj*.gguf`、draft 在 `draft_root` 中按 `<base>-DFlash2` 匹配）。
- **状态**：直连 `GET http://127.0.0.1:11435/v1/models`（绕过代理），显示运行中/已停止 + 当前模型；可附带 `/status` 的内存等信息。
- **动作**：
  - 列出模型 → `quickbar models` / 面板模型列表
  - 选择并启动/切换 → 直接 `splash serve --port … --model local/<slug> --model-dir …`（可选 `--mmproj` / `--draft-model`；无 mmproj 时 `--language-only`；`served_aliases` 映射则再加 `--served-model-name` 旧别名，不加 `--announce-served-name`）
  - 停止 → 结束 splash 相关进程并确认端口关闭
- **模型名**：主名 `local/<slug>`；旧别名（如 `local/qwen4`）经 `served_aliases` 同时暴露，状态以主名为准
- **注意**：Splash 单实例、启动要加载大模型到内存，
  启动按钮要有 loading 态，防重复点击。终端里若仍用 `pi-splash`，那是另一条独立路径，与 Quickbar 无关。

## 6. 里程碑

| 阶段 | 内容 | 产出 |
|---|---|---|
| M0 | 目录 + 规划文档（本次） | 本文档，讨论定稿 |
| M1 | Tauri 骨架：托盘图标 + 点击弹出空面板 | 能常驻、能弹出 |
| M2 | 工具注册机制（读清单文件）+ Splash 工具接入 | 第一个真功能跑通 |
| M3 | 收藏 + 常用度排序 + 搜索 | ✅ 自组织核心（面板星标/搜索 + CLI pin/move/stats） |
| M4 | 打磨：工具图标、开机自启、打包配置 | ✅ macOS 日常可用；Windows/Linux **实测仍待办**（shell/PATH/自启已集中封装） |
| M4.1 | 托盘 daemon + Unix socket IPC + 薄壳 CLI | ✅ 面板与 CLI 共用状态；单实例；CLI 可自动拉起托盘（原 HTTP 已改为 socket） |

## 7. AI-native = 方便 AI 操控（主人 2026-12-16 澄清，范围待确认）

方向修正：不是「面板里内置 AI 能力」，而是**面板本身对 AI 友好**——
任何 AI（Orca 里的我、本地脚本、以后的 MCP 客户端）都能不靠点鼠标就操控它：

1. **动作可调用**：每个工具的每个动作都能被外部触发。
   例：`quickbar run splash start` —— 我就能直接帮你启停 Splash。
2. **工具可增删**：工具本来就是文件（YAML 清单），AI 写文件即装工具；
   也可通过接口增删改。分层插件方案天然兼容这一点。
3. **状态可查询**：工具运行状态、面板配置都能被查询
   （`quickbar status` / `quickbar list`），AI 可据此回答「Splash 在跑吗」。
4. **接口形态**：
   - ① **CLI**：薄壳客户端（`rust/quickbar-cli`），只读 `runtime.json`，经 Unix socket 调托盘 daemon（零 HTTP 依赖）
   - ② **Unix socket IPC**：✅ 数据目录下 `quickbar.sock`（权限 0600）；换行 JSON `method`/`params`；`runtime.json` 含 pid/socket/started_at（0600）。Windows named pipe 以后再说
   - ③ **MCP server**：以后

设计原则：**没有「只有 GUI 能做」的功能**——Swift 面板与 socket IPC 共用 `Daemon` 状态机。
CLI 未发现 daemon 时会尝试拉起 `Quickbar.app` / `quickbar-daemon`，超时则报错。

## 8. 已定决策（2026-12-16）

- UI：Swift / AppKit（`macos/`）；Rust daemon/CLI（`rust/`）——已弃用 Tauri/Svelte
- 平台：第一优先 macOS，Windows/Linux 留到后续
- 开机自启：✅ LaunchAgent / `auto-launch`；默认关；`quickbar autostart`
- 项目名：quickbar
- 工具清单：YAML（`icon` 字段 → 面板 data URL / 首字母回退）
- 复杂工具：分层插件方案，第一版只做声明式，协议留口子
- AI 操控接口：✅ Unix socket IPC + 薄壳 CLI（不需要 curl/HTTP；MCP 以后）
- 构建：`cargo build --manifest-path rust/Cargo.toml` + `swift build --package-path macos`；App 打包见 Phase 5
- 架构：托盘常驻为 daemon；`runtime.json` 指向 Unix socket；重复启动若 socket 可达则退出

## 9. 待讨论的点（已全部定稿，保留存档）

① **前端技术**：面板 UI 极简单（一列按钮 + 搜索框）。
   a) 纯 HTML/CSS + 一点点 JS（最轻，零构建）
   b) Svelte/Vue（以后 UI 复杂了好扩展，多一套构建链）
   —— 我倾向 a，够用且最省维护；你觉得呢？

② **工具清单格式**：YAML（好写、要解析库）还是 JSON（免依赖、难手写注释）？
   我倾向 YAML，个人手写的东西可读性优先。

②' **复杂工具的插件协议**（第 3 节新增）：外部插件用
   stdin/stdout JSON 消息协议，还是本地 socket/HTTP？
   我倾向 stdin/stdout（无需占端口、随面板启停），到 M4 再定细协议。

③ **平台优先级**：先只做 macOS 跑通，Windows/Linux 留到 M4？
   （Tauri 托盘三平台代码基本一致，但实测要时间。）

④ **开机自启**：第一版要不要做「登录时自动启动 Quickbar」？

⑤ **项目名**：暂用 `quickbar`，不满意随时改。