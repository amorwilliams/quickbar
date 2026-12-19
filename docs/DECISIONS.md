# Quickbar — 长期设计决策

> 状态：主人确认（2026-12-16 起陆续定稿）  
> 与 [`ARCHITECTURE.md`](./ARCHITECTURE.md)、[`PLAN.md`](./PLAN.md)、[`AI_TOOL_AUTHORING.md`](./AI_TOOL_AUTHORING.md) 保持一致。  
> 本文件只记**已定约束**；进行中的任务清单见 PLAN / 重构路线图。

## 1. 架构

- **托盘 App = daemon + 可扩展底座**：面板 / 设置 / 创建窗口 / Unix socket IPC 共用同一 `Daemon` 与 `core`。
- **CLI 必须是纯薄壳**：只做参数解析、读 `QUICKBAR_DATA` / `runtime.json`、连 Unix socket、发 IPC、打印人类/JSON 结果。  
  **禁止**在 `rust/quickbar-cli` 内做业务逻辑：校验、脚本执行、安装复制、脚手架写盘、YAML 解析等一律在 `core` + daemon IPC。
- **当前 IPC 工具开发面**：`tooldev_validate` / `tooldev_test` / `tooldev_install` / `tooldev_uninstall` / `tooldev_scaffold` / `tooldev_templates`；设置侧另有 `uninstall_user_tool` / `update_tool_metadata`（ACL `allow-manage-user-tools`）。  
  `schema` / `ai-guide` 可保留离线静态输出（无 daemon 也能看协议）。
- **设置 → 工具管理**：列出 builtin / data / home（同 id 生效层 home>data）；内置只读；用户工具可编辑元数据（name/group/icon/description/keywords/aliases，写回对应 `tool.yaml` 并保留 actions/entry 等）或删除（先备份到 `.quickbar-backup`）；改后 daemon reload + SearchIndex 重建 + `tools-changed`。
- **插件 vs 运行时**：能力实现是**插件**（如 Splash Rust 插件）；bash/node/deno 是 **ScriptRuntime / 适配器**，不是插件。详见 ARCHITECTURE。

## 2. AI 创建工具

- UI：Quickbar **独立 Spotlight 创建窗口**（全局快捷键默认 `CmdOrCtrl+Shift+K`），过程流 + 结果预览 / 确认安装。
- **不内置 LLM**；抽象 `ToolGenerationProvider`，**pi 是第一个 provider**（受限 read/write/edit + skill + 草稿目录）。
- 提示词**用户不可编辑**：模板在仓库 `prompts/`，打包进 `Resources/prompts`；运行时拼装快照 `prompt.md`，经 `--append-system-prompt` 传给 pi（仿 Orca）。

## 3. UI / UX

- **Spotlight 第一公民（0.4.0）**：单一居中悬浮主窗口，完全取代旧托盘贴边 panel；独立 creator 窗口并入「创建」tab。
- **Spotlight Tab（0.7.0）**：**五 Tab** = 工具 / 聊天 / 自动化 / 创建 / 历史（⌘1–⌘5）；自然语言意图可路由到聊天 / 自动化草稿 / 创建工具。
- **纯 Spotlight 铬**：无 app 标题栏 / logo / 拖动条；窗口全透明无外框；铬只在搜索胶囊与展开 body；高度变化顶部锚定向下延展。
- **呼出 Q 弹**：每次窗口显示（`spotlight-shown` / 首次加载）对壳做 opacity + scale overshoot（~260ms）；内部 collapsed/results/full 切换不重播；隐藏可短淡出；`prefers-reduced-motion` 关闭。
- **呼出防闪**：所有隐藏路径 `hide_spotlight` → `spotlight-hidden` + 隐藏态缩到胶囊高度；打开时先 `spotlight-prepare-show`（仍隐藏）让前端重置 collapsed/`is-preparing`（opacity 0），再 `reveal_spotlight` show+focus（80ms 超时兜底）；避免先 show 再清上次展开内容/420 高度的首帧闪烁。
- **纯 CSS 近实色半透明表面（已弃用原生毛玻璃）**：不做 `NSVisualEffectView` / Liquid Glass / `window-vibrancy`；窗口外圈全透明；胶囊/body 由 CSS `--spotlight-opacity` 驱动（偏好 `spotlight_opacity` 55–100%，默认 93；设置外观滑块即时保存并经 `spotlight-opacity-changed` 同步）；保留轻微通透、文字可读；**无外阴影**（避免窗口矩形裁切出直角暗框）。
- **AI 模型（联想与创建）**：`ai_suggestions` 存 `off` / `splash` / `pi:<provider>/<model>`；`SuggestionProvider::list_models` 聚合（Splash HTTP 默认项 + `pi --list-models`）；联想用 `pi --print`；创建工具的 `PiProvider` 读取同一偏好——`pi:*` 只要求 pi 可用并传 `--provider/--model`，`off`/`splash` 仍走本地 Splash；不读 models.json 解析 apiKey；联想失败不阻塞搜索；`set_ai_suggestions` 发 `ai-suggestions-changed`，创建 tab 重新拉 bootstrap，避免仍显示「Splash 未运行」。
- **创建 prompt 草稿**：未提交的输入 debounce 写入 `localStorage` 键 `quickbar.creatorPromptDraft`；Spotlight 隐藏 / 刷新 / 切 tab 后恢复；`spotlight-shown` 清空搜索不清草稿；从「用 AI 创建」显式带入可覆盖并立即保存；手动删空即存空。
- **创建 tab 布局**：无示例 prompt chips；操作栏左侧快捷键提示、右侧「生成」；高度测量 / 草稿缓存 / Enter 提交不变。
- **窗口高度跟随**：`measurePanelHeight` 对 create/history 走内容固有高度（递归受限 flex/overflow 子树），不设过小人工上限；对 `.spotlight-body` / tab 内容挂 `ResizeObserver`，异步数据到达后 `schedulePanelResize`；原生 `resize_panel` 仍按屏高约 70% clamp。
- **设置窗口几何**：默认约 920×720、最小 640×520；尺寸/位置写入数据目录 `window_state.json`，下次打开恢复并 clamp 到当前显示器。
- **历史重跑交互**：列表不常驻「重跑」按钮；仅选中行显示 ↵（Enter）图标；点击 / 双击 / Enter 重跑；↑/↓ 选中时滚入视口（动作结果与工具列表同理）。
- **轻量初始态**：呼出时**只显示搜索胶囊**（无 ⌘ 提示条）；输入后展开**动作级**扁平结果（半透明 body，四角圆角 + 底 padding）；无匹配或自然语言需求时给出「✦ 用 AI 创建」并切创建 tab 预填；`⌘1`/`↓`/`Tab` 进完整工具 tab，`⌘2`/`⌘3` 进创建/历史；Esc 分层回折叠再隐藏。
- **结果来源色**：ActionResults 用语义 token（`--cat-local` / `--cat-semantic` / `--cat-ai` / `--cat-create` / `--cat-cta` / `--cat-model`）区分本地命中、本地语义、AI 建议、AI 新建、AI 创建兜底、模型动作；保留文字 badge，不只靠颜色；选中态仍用 accent focus ring。
- **创建输入边框 / running 高度**：textarea/input 未聚焦也有淡边框（`--line`）；搜索胶囊自有铬不受影响；running 的 chat-pane 按内容增高（不上拉空 flex），窗口高度贴合内容并仍受屏高约 70% 上限。
- **细滚动条稳定宽**：结果 / 工具 / 历史 / 创建日志 / 设置用 `overflow-y: scroll` + `::-webkit-scrollbar` 6px（透明轨道、`--scrollbar-thumb`）；**禁止**在 WebKit/Chromium 上设 `scrollbar-width`/`scrollbar-color`（会强制原生亮白轨）；Firefox 仅用 `@-moz-document`；避免宽 `scrollbar-gutter`；行宽不因可否滚动而抖。
- **切 tab 高度**：`beginTabHeightHold` + coalesced `schedulePanelResize`；loading/空态不缩小；异步只向上校准；不观察 `.spotlight-body` 自身以免反馈环。
- **设置工具图标**：列表优先 `icon_url` → `<img>`；路径类 `icon` 不当文字；编辑弹窗仍显示原始 `icon` 字段。
- **单一 Spotlight 下拉壳**：expanded 时只保留一个 `.spotlight-body`；results/full 只切换内部内容；高度测量/圆角/动画挂在外层。
- **下拉高度动画**：collapsed↔results↔full / 切 tab 用 tweened ~120–200ms cubicOut 逐帧 `resize_panel`（可打断重定向）；body 轻淡入+translateY；`prefers-reduced-motion` 直接跳目标；不替代 prepare/reveal 弹出。
- **历史列表紧凑**：行高约 56–64px、小巧 ↵（约 24px 透明底），仅选中行显示；面板与行有内边距。
- **设置工具编辑弹窗**：元数据编辑用 modal（非列表内联）；删除确认同样 modal；Esc/遮罩关闭。
- UI：**Swift / AppKit**（`macos/`）；已弃用 Tauri / Svelte（结构清理提前执行，见 `NATIVE_MACOS_PLAN` Phase 6）。展示层与 `rust/quickbar-core` daemon 经 Unix socket IPC。
- 视觉：扁平圆角 + 轻量 transition；主题 **跟随系统 / 浅色 / 深色**（Swift 侧迁移中）。
- 设置：**分类 tab**；工具折叠/分组；「全部展开/收起」同时作用组与工具；**打开期间冻结排序**（关闭重开才按偏好重排）。
- 快捷键：`CmdOrCtrl+Shift+Space` 切换 Spotlight；`CmdOrCtrl+Shift+K` 打开并定位「创建」；⌘1–⌘5 切 tab；`Cmd+,` 开设置。

## 4. 工具目录与 seed

- 优先级（低 → 高）：**builtin &lt; `{data}/tools` &lt; `~/.quickbar/tools`（或 `QUICKBAR_USER_TOOLS`）**。
- **`system` / `links` / `test` 已移出内置包**：示例保留在 `tools/examples/`，本地用户工具放 `~/.quickbar/tools`；内置仅 Splash。
- Seed + hash 清单仍可用（若 bundle 含对应目录则同步到 data；空 builtin 正常返回）；**不覆盖用户修改**。

## 5. 明确不做

- ~~**不做**后台任务 / 定时器 / 文件系统触发器一类「常驻调度」。~~（2026-12-18 变更：v0.7 起做 Quickbar **AI-native Automation**：trigger + prompt + agent + allowedCapabilities，无写死 steps；daemon 调度执行 agent 经能力目录 CLI 自主调用；见 `V0.7_PLAN.md`）
  AI-native 用法仍保留：直接 CLI / socket 调用动作与能力。
- 仍不做 Finder/文件系统搜索一类与 Spotlight 重叠的系统搜索。
- 不做完整 IM 客户端；聊天为快速问答 / 本地 session（`<data>/state.db` 的 `chat_sessions` / `chat_messages`）。

## 6. CI / 发布

- GitHub-hosted runner（**不用** self-hosted）。
- Ubuntu：`cargo test --manifest-path rust/Cargo.toml --workspace`。
- macOS：同上 + `swift build/test --package-path macos` + release bins（完整打包 / Release 资产见 Phase 5）。
- 无 Node / Tauri / Playwright 依赖。

## 7. 重构路线图

### 第一批（已落地）

- 共享 tooldev（validate / test / install / uninstall / scaffold）收到 `core` + daemon IPC；CLI 薄壳。
- 拆旧 Tauri `lib.rs` → `commands/*`（已删除；逻辑在 `quickbar-core` + Swift）。
- 拆 CLI `main.rs` → `args` / `output` / `commands/*`（现 `rust/quickbar-cli`）。

### 0.4.0 Spotlight（已落地）

- 主窗口改为 Spotlight 三 tab；移除旧 panel 贴边与独立 creator 窗口。
- 版本 **0.4.0**；本仓库推送 / tag 仍由主人执行。
- **SearchIndex**：daemon 内存索引 + `search_tools` IPC/CLI；Spotlight 动作候选走后端；中文首字母/无调全拼用 `pinyin` crate（仅 `plain` feature），在 rebuild 时写入字段，不硬编码字表。
- **检索建议**：ghost text + 本地历史；可选 `SuggestionProvider`（默认 off，本地 Splash）；模型只建议不执行。
- **两段式建议管线（省钱又快）**：
  1. **SearchIndex** 完全/前缀/高分命中 → 直接本地结果，不调模型。
  2. **本地语义层**（`SemanticIndex` + `EmbeddingProvider`）：候选 = tool/action name·id·description·keywords·aliases（含拼音）；Ollama `/api/embed` 或 `/v1/embeddings`（可配 / 自动选 bge-m3、qwen3-embedding 等）；不可用时 **lexical char-bigram+拼音 TF–IDF 余弦**（零下载）；短 TTL 查询缓存，registry reload 失效。高置信（≈0.48，含子串重叠 boost）直接展示 `source: semantic`，不调 LLM。
  3. **仅**低置信或「创建/帮我做/写一个/…工具」类新建意图 → 现有 `SuggestionProvider`（Splash/pi）。
  - prefs：`semantic_rerank`（默认 true）、`embedding_model` / `embedding_keep_alive`（可选，默认 keep_alive=`30m`）；旧配置兼容。
  - **Ollama 自动拉起**：语义探测/重建/预热/设置「重新检测」时若 11434 不可达，detached `ollama serve`（enriched PATH；日志 `logs/ollama.log`；短超时；单飞）；不关闭已有进程；无二进制则 lexical。
  - **不擅自下载**：仅设置页用户点击「下载」才 `ollama pull`（校验模型名）；推荐 `qwen3-embedding:0.6b`（约 639MB）与 `bge-m3`。
- **历史语义搜索**：只索引 `state.db` `audit_log` 尾部最近 400 条（内存，按条目向量缓存，不落盘）；复用 EmbeddingProvider；空查询返回最近记录；关键字命中不受语义阈值丢弃；按 `(tool,action,model)` 聚合；不索引 `args_summary`/permissions；正文只走本地 Ollama，不进远程 LLM。
- **Tool RAG（联想 / 创建）**：`RelatedToolIndex` 仅用工具安全元数据；只在联想阶段 3（确认调 LLM）与创建 provider 可用时检索 top-k；写入 SuggestRequest / creator prompt；Ollama 不可用自动 lexical；不破坏阶段 1/2 短路。
- **公共 embed 模块**：Ollama/embedding/打分从 `suggest/semantic` 提到 `core/embed/`，供 SemanticIndex、HistoryIndex、RelatedToolIndex 共用；`semantic` 仅保留索引与管线，并兼容 re-export。

### 后续

- Swift UI Phase 3/4（设置 / 向导 / 创建等）按 `NATIVE_MACOS_PLAN.md`。
- daemon 子模块整理；版本 bump 脚本；清理临时/死代码。
- docs 目录图；评估 `cargo fmt` / `clippy` 门禁。

### 可选：GPUI 对比 spike（未排期）

主人决定：**现在不换渲染框架**；把 GPUI 实验写入计划，以后再 spike。

- **现状**：Swift / AppKit UI；Rust daemon / CLI / IPC 不变，UI 只是展示层。
- **Spike 范围（若做）**：仅用 GPUI 重写 **Spotlight 窗口**（搜索胶囊 + 结果列表 + 高度动画），与 Swift 实现对照，**不是**整仓重写。
- **对比指标**：启动耗时、常驻内存、动画帧率/流畅度、中文 IME / 选区 / 粘贴、无障碍、半透明表面观感、跨平台打包体积。
- **决策原则**：**先数据后决定**；即使 GPUI 胜出，也只考虑 Spotlight 展示层替换路径，**保留现有 Rust daemon / CLI**。

## 8. 存储边界

- **配置 → SQLite 已定**：自动化等权威配置与运行记录已经落在 `<data>/state.db`。聊天会话/消息、动作审计、一次性确认 token 同样进库，因为它们要按条查询、保留、并发消耗。
- **文件 vs SQLite**：人读、可手改、体积大或不需要查询的内容继续用文件（偏好、窗口几何、草稿、日志、工具 YAML）。SQLite 只承担需要事务/索引的权威行，以及可以从权威源重建的索引；不要把不可重建的大块二进制塞进库。
- **何时加 FTS / 保留策略**：聊天全文检索优先 SQLite FTS5；bundled 构建带 FTS5。中文子串若 FTS 分词未命中，再回退 `LIKE`。保留策略跟现有产品语义走：聊天只留最近 20 个会话（删会话时级联删消息）；自动化 run 仍按每条自动化上限裁剪。审计从 JSONL 轮转改为表存储，检索侧仍只取最近窗口。
- **迁移**：首次打开把旧 `chats/*.jsonl` 与 `audit.jsonl` 导入后改名归档（`chats.migrated-<ts>/`、`audit.jsonl.migrated-<ts>`）。坏行跳过并记日志。回滚：停 daemon，把归档目录/文件改回原名，必要时删掉对应表或整个 `state.db`（自动化表会按旧 JSON 再导入）。

## 9. 文档索引

| 文档 | 内容 |
|------|------|
| [ARCHITECTURE.md](./ARCHITECTURE.md) | 插件 / 运行时分层与扩展 |
| [PLAN.md](./PLAN.md) | 产品规划与阶段目标 |
| [AI_TOOL_AUTHORING.md](./AI_TOOL_AUTHORING.md) | 工具 YAML / CLI / AI 作者指南 |
| **本文件** | 已定长期决策、存储边界与重构批次 |
