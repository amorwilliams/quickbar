# Changelog

## 0.12.0

2026-12-20

- **面板打开更快**：一次打开只画一帧、搜索框样式不重复写、先显示再抢键盘/输入法焦点；实测打开耗时 **p50 52→26ms、p95 63→32ms**（首字符输入不丢，show 内同步成为 key window）；维护页新增「面板打开延迟 p50/p95」（`perf_samples`，schema 5）。
- **聊天**：代码块渲染（语言标签 / 一键复制 / 超 12 行折叠 / 流式未闭合也正常）、`http(s)` 链接可点击、「重新生成」旧回复会被 `superseded_by_ordinal` 取代（重载不再出现两条）、`↑ / ↓` 翻已发送的 prompt（有列表选中时仍是列表导航）、自动化与聊天空态带可点击示例。
- **自动化**：跑飞了能停 —— 新增「停止」（`automation_cancel_run`，`cancelled` 终态、待确认会作废 token）；单次运行硬超时（设置里可改，默认 600s，超时不重试）；瞬时失败（模型不可用/超时/网络）自动重试一次，**有可用 fallback agent 时优先 fallback**；daemon 重启后残留 `running` 收敛为失败；运行历史支持状态/时间/工具筛选；「复制一份」生成暂停副本。
- **通知**：改用 `UNUserNotificationCenter` 发本地通知（正文=真实输出、失败=原因），点击定位到该次运行；Rust 不再用 `osascript`（消除双弹）；通知权限被拒时维护页给出提示与「打开系统设置」。
- **执行拦截**：AI 发起的执行走一次性 `confirmationToken`（5 分钟、绑定能力+参数+上下文），裸 `confirmed=true` 不再算批准；能力桥拒绝 shell 类能力；危险动作确认文案统一（允许写入/执行/发送/访问/读取）。
- **历史与检索**：历史 Tab 分段「操作历史 / 聊天记录」，聊天全文搜索（FTS5，中文回退 LIKE）；状态/时间/前 5 个工具 chips 叠加过滤；聊天采用事件日志（`message / tool_call / tool_result / error / meta`）。
- **存储**：`automations / runs / chat_sessions / chat_messages / audit_log / confirmation_tokens / perf_samples` 全部进 `<data>/state.db`（schema 5，加法迁移幂等），旧 JSON 导入后改名归档；每个 automation 保留 500 条 run、每个 perf kind 保留 500 条样本。
- **设置**：搜索能直接定位到具体设置项（中英文/前缀/多词 AND，侧边栏显示命中数量并自动跳转滚动高亮）；修复设置窗口**滚轮无法翻页**（overlay 宿主吞事件）；新增「单次运行超时」；维护页接入 `health_summary`（daemon/数据库/自动化/引擎/problems）；工具管理显示「上次使用 · 次数」。
- **创建工具**：创建后自动试跑（`creator_test` 预览，不写历史/用量/缓存），失败可带错误让 AI 重生成**一次**；有参数或危险能力不自动试跑；生成中可取消，超 60s 有提示。
- **稳定性与质量**：事件流断线自动重连（0.5s→15s 封顶退避，面板轻提示，恢复后刷新状态且不打断聊天流）；快捷键冲突检测（重复/系统保留/修饰键归一化）；单实例整机唯一；Rust 测试与环境无关（不再依赖本机 `pi`/模型/端口/`osascript`，测试内一旦真调 `pi` 直接失败）。
- **IPC 契约**：新增 `docs/IPC_CONTRACT.md`，作为跨端字段与层级的唯一来源（聊天事件、确认 token、自动化 pending/取消、health、perf）。

## 0.11.0

2026-12-19

- **CLI 不再自行拉起 daemon**：`setsid` 拉起与 `QUICKBAR_APP` 查找全部移除，`--no-spawn` 变成兼容用的空操作；探测失败时区分「daemon 未运行」与「socket 被沙箱拦截」并直接报错（沙箱拉起的 daemon 继承受限权限，反而不如没有）。
- **统一默认本地模型**：聊天 / 自动化 / AI 草稿与意图 / AI 建议 / 工具创建共用同一套优先级（显式覆盖 → 设置 `default_llm_model` → Splash/Ollama 发现）；`local/default` 仅作别名。设置里「AI 建议」改为开关（开启即跟随默认模型）；旧 `splash`/`splash:<model>` prefs 幂等迁移为 `on`（并在需要时写入默认模型）；`pi:…` 仍可作为高级可选覆盖保留。
- **自动化存储迁到 SQLite**：automations / runs 只写入 `<data>/state.db`；首次启动导入旧 JSON 并把 `automations/`、`automation-runs/` 改名为 `*.migrated-<ts>`；一次运行的 run 写入与 `next_run_at`/`enabled` 更新走同一事务；每个 automation 最多保留 500 条 run。
- **智能体权限（v0.10）**：设置 →「智能体」可选 请求批准 / 替我批准 / 完全访问 / 各智能体自带；daemon 能力调用按权限决定自动执行或 `needs_confirmation`，只约束 AI 发起的执行。
- **Tab 模式 AI**：自动化 Tab 直接生成草稿（不再关键词路由 / 固定模板）；工具 Tab 结果默认无选中（↓/点击才选，无选中 Enter 进聊天），AI 可追加「创建自动化」建议行；聊天注入能力目录并输出 `quickbar-actions` 建议卡片。
- **模型引擎设置页（v0.9）**：Splash / Ollama 统一为「模型引擎」；daemon 启动即后台探测并落盘 `engine-cache.json`，页面进入即渲染、后台静默刷新。
- **智能体 Provider（v0.8）**：App AI 走 AgentProvider（当前 Pi 全部模型），聊天/建议/自动化/创建共用；退出独立 SuggestionProvider。
- **界面**：亮/暗主题完整适配（含对比度校验）、设置页统一对齐栅格与缩放自适应（最小 820×560）、聊天去气泡（用户右对齐、即时乐观发送）、运行详情面板改模态（关闭/滚动/圆角）、`⌘W` 关闭设置窗、`⌘1…⌘5` 任意焦点切 Tab、首次唤起不再闪一下、单实例保护改为整机唯一。
- **工具列表键盘**：分组内按 ← 逐级收起（动作 → 工具 → 分组）。
- **本地快打包**：`./scripts/package-macos.sh --local` 只编本机架构、跳过 universal 与 dist（约 28 秒）。

## 0.7.0

2026-12-18

- **AI-native Automation**：automation 存 trigger + prompt + agent/model + allowedCapabilities + resultsTo + 运行策略（无写死 steps）；CLI/IPC CRUD/run/runs；daemon 调度 + 权限门（needs_confirmation）；能力目录 `capabilities list/show` / `ai-guide` / `capability invoke`。
- **快速聊天**：Spotlight「聊天」Tab；session 存 `<data>/chats/<id>.jsonl`；流式输出/停止/重试/多 session/模型选择（Splash/Ollama）。
- **AI 命令入口**：自然语言意图路由（工具/聊天/提醒/创建 automation/创建工具）；automation 草稿可确认启用。
- **AI 自动化草稿**：`route_intent` / `automation_draft` 优先走本地 Splash/Ollama 判断并生成结构化草稿（短名称、cron、改写 prompt、能力）；模型关闭/不可用/解析失败回退规则草稿并提示；命中后切到自动化 Tab，在列表顶部内联编辑名称/prompt 并「确认添加」，无独立确认卡弹层。
- **本地模型发现**：草稿/聊天不再写死 `local/default` 或 `llama3.2`；从 Splash/Ollama `/v1/models`（及 Splash 发现列表）选取实际可用模型，占位 id 拒绝发请求。
- **默认本地模型设置**：设置 →「默认本地模型」可从动态发现列表选择并持久化；优先级为设置项 > 发现可用模型 > AI 草稿规则 fallback；聊天选择器与 automation `agent.model`（未指定时）共用。
- **Tab 顺序**：工具 / 聊天 / 自动化 / 创建 / 历史（⌘1–⌘5）。


## 0.6.2

2026-12-18

- **执行动作后焦点**：从 Spotlight 回车执行动作（如打开活动监视器）时面板直接收起且不恢复之前的 app，目标 app 保持前台焦点。
- **daemon 单实例**：daemon 启动加 `daemon.lock` 排他锁，Swift `DaemonController` 启动前重试 ping、清理无响应旧 daemon 进程并避免并发重复拉起，杜绝多 daemon/孤儿进程堆积。
- **命令行工具安装**：设置 → 通用新增「命令行工具」安装/重新安装按钮（符号链接 `~/.local/bin/quickbar` → app 内置 `quickbar-cli`）；安装向导环境检测与完成概览显示 CLI 检测状态并可一键安装。
- **安装向导**：完成页去掉重复的「完成」按钮（只保留底栏完成），完成页隐藏「跳过并完成」。
- **设置界面**：快捷键设置拆为侧栏独立「快捷键」页，支持搜索、点击键帽内联录制/×清除/右键重置，并列出面板内固定快捷键；标题与红绿灯同一行，去掉顶部双重空白。

## 0.6.1

2026-12-18

- **Spotlight 视觉与动效**：统一玻璃面板；呼出改为居中弹性缩放的 Spotlight 弹跳动画；细悬浮滚动条不占宽；历史刷新图标并入搜索框；结果/历史/创建三 tab 视觉与间距打磨。
- **托盘与图标**：托盘左键/右键都弹出状态菜单（不再左键直接开 Spotlight）；无自定义图标的工具/动作改用首字 + 稳定 hash 底色，非法 SF Symbol 文本不再显示成截断文字。
- **创建工具**：搜索「用 AI 创建」自动把搜索词带入提示词框并聚焦；`Cmd+Return` 生成、`Return` 换行；输入法组合态隐藏 placeholder；头部「⌘↩ 生成 / 取消」按钮；生成过程默认折叠、文字更淡；校验/测试/安装行支持多行测试输出不重叠；安装完成显示「完成」并回到空白创建页。
- **历史**：默认列表倒序（最新在前）、显示友好「工具名 · 动作名」，搜索结果同样显示友好名称与耗时/次数。
- **稳定性**：单实例守卫（重复启动只保留一个 app）；daemon 校验完成广播 `creator-changed`，结果自动出现无需重开；左键点击工具行可展开、Esc 分层返回、窗口层级不盖系统弹窗；工具列表 ↑↓ 可选择分组/工具/动作并回车展开折叠，←/→ 折叠/展开当前分组或工具，跨分组连续选中。

## 0.6.0

2026-12-18

- **Swift 原生 UI**：Spotlight 三 tab（工具 / 创建 / 历史）、设置窗口、安装向导；布局与视觉重做；创建 / 历史输入框修复。
- **自研更新器**：菜单与设置通用 tab「检查更新…」；下载 → SHA256 + Ed25519 校验 → 确认安装 → 退出替换并重启；备份与失败回滚；无权限 / App Translocation 中文提示并引导手动下载 DMG。
- **双签名发布**：`latest.json` 保留旧 Tauri minisign `signature`，新增 `sha256` + `signatureEd25519`；tag 发布缺任一签名 fail fast。
- **universal 打包**：`scripts/build-rust-universal.sh` / `build-swift-universal.sh` / `package-macos.sh`；产物含 DMG、app.zip、`Quickbar.app.tar.gz`、CLI、兼容 `quickbar-app` shim。
- **CI Release**：`macos-15` 上 PR/main 跑测试；`v*` tag 构建并上传 7 个资产（`softprops/action-gh-release`）。
- **版本统一**：根 `VERSION` + Cargo workspace `version.workspace` + `scripts/bump-version.sh`；Info.plist / AppVersion 读 bundle 版本。
- **旧 0.5.0 兼容**：bundle id / 数据目录不变；继续生成旧 `.sig`；保留 `Contents/MacOS/quickbar-app` shim。

## 0.5.0

2026-12-17

- **历史语义搜索**：History tab 支持按意思检索最近 audit（内存 embedding 索引，最多 400 条；关键字兜底；按动作聚合）；IPC/Tauri `search_history` + CLI `audit --query`；Ollama 不可用时 lexical 降级。
- **Tool RAG**：联想阶段 3 / AI 创建 prompt 注入相关已有工具上下文（安全元数据 only），优先复用、减少重复创建。
- **core/embed**：Ollama/embedding/打分抽为公共模块，suggest / history / related 共用。

## 0.4.0

Spotlight 成为 Quickbar 第一公民，取代旧托盘贴边面板：

- **两段式联想**：SearchIndex 强命中直接用本地结果；否则先本地语义重排（Ollama embedding 可选，默认零下载 lexical/拼音向量 fallback，topK≤5）；仅低置信或自然语言新建意图才调用 Splash/pi LLM。`source: semantic` 标「本地语义」（青/蓝 token），不冒充 AI；高置信时可附带「用 AI 创建」兜底行且不自动执行。设置可开关语义重排 / 选 embedding 模型；`quickbar suggest` 走同一管线。
- **拼音检索**：SearchIndex / 语义 lexical 改用 `pinyin` crate 全汉字表（仅 `plain` feature）；索引预计算首字母与无调全拼，覆盖自定义中文工具名/标签（不再硬编码几十个字）。
- **Ollama 语义保活**：需要 embedding 时自动 detached `ollama serve`（日志 `logs/ollama.log`，不杀已有进程）；`/api/embed` 带 `keep_alive: 30m`；启动/重新检测后台预热；设置可检测状态、一键下载 `qwen3-embedding:0.6b`（约 639MB）/ `bge-m3`（仅用户点击，模型名校验）。

- **主窗口**：居中悬浮 Spotlight（约 680 宽，高度随内容、上限约屏幕 70%）；托盘左键 / `CmdOrCtrl+Shift+Space` 切换；失焦隐藏；多显示器跟随鼠标所在屏居中。
- **纯 Spotlight 铬**：无窗口标题栏/logo/拖动条；窗口透明无外框，仅胶囊/展开 body 有背景；高度顶部锚定向下延展；设置/向导等在 footer。
- **呼出动画**：每次显示 Spotlight（热键/托盘，非 mode 切换）对胶囊+内容做 ~260ms opacity/scale Q 弹（`spotlight-pop`）；隐藏可快速淡出；尊重 `prefers-reduced-motion`。
- **半透明表面**：已移除原生 vibrancy / `NSVisualEffectView`；胶囊/body 由 `--spotlight-opacity` 驱动（默认约 93%）；设置 → 外观可调 55–100% 并持久化；外圈窗口全透明、无外阴影/整窗直角框。
- **AI 模型（联想与创建）**：设置可选关闭 / 本地 Splash / `pi --list-models`（含 DeepSeek 等；`ai_suggestions`：`off` / `splash` / `pi:<provider>/<model>`）；Spotlight 联想与「用 AI 创建工具」共用；pi 目标不强制 Splash 运行；列表不泄露密钥；联想超时静默降级。
- **设置控件**：AI 模型为紧凑自定义 select（约 260×32、appearance:none + chevron、柔和 accent focus），不再全宽原生蓝框。
- **设置窗口**：默认约 920×720（最小 640×520），记住上次尺寸与位置（`window_state.json`，离屏 clamp）。
- **轻量搜索**：初始仅搜索胶囊（无 ⌘ 提示条）；输入后动作级扁平结果（半透明 body、四角圆角）+ AI 创建兜底；异步 AI 行到达后窗口高度重算延展（达屏高 70% 前不无故滚动）；`⌘1/2/3` 进完整工具/创建/历史。
- **SearchIndex**：core 内存索引（description/keywords/aliases、拼音首字母）；`search_tools` / CLI `quickbar search`；Spotlight 走后端检索。
- **检索建议**：搜索框 ghost 补全 + 本地历史；可选 AI 建议（设置默认关闭；Splash SuggestionProvider；`quickbar suggest`）。
- **三 Tab**：工具（迁移原面板：搜索/收藏/分组/动作键盘/折叠）· 创建（合并原独立 creator 窗口，`CmdOrCtrl+Shift+K` 直达）· 历史（选中行才显示 ↵ 重跑；↑/↓ 自动滚入视口）。
- **键盘滚动**：动作结果 / 工具列表 / 历史在 ↑/↓ 选中时把当前行滚入列表可视区（`scrollIntoView({block:"nearest"})`）。
- **创建 CTA**：工具搜索无匹配时「✦ 用 AI 创建「query」」跳转创建 tab 并预填。
- **创建草稿**：创建 prompt 本地 debounce 持久化（`quickbar.creatorPromptDraft`），隐藏/重启/切 tab 可恢复；显式 AI 创建预填可覆盖；选 `pi:*` 模型时创建状态不再因 Splash 停止显示「Splash 未运行」。
- **高度跟随内容**：创建/历史/结果用真实内容高度测窗（去掉过小 640 上限）；`ResizeObserver` 在异步历史/AI 行到达后自动 `resize_panel`；未到屏高 70% 前尽量不出现提前滚动条。
- **呼出不闪**：隐藏时 `spotlight-hidden` 重置为 collapsed 并缩到胶囊高度；显示前 `spotlight-prepare-show` → 前端 opacity 0 后再 `reveal_spotlight`（80ms 兜底）；初始窗口高度 72 而非 420。
- **Placeholder 更淡**：`--placeholder` ≈ muted 55% 透明；Spotlight 搜索与全局 input/textarea 共用，输入文字颜色不变。
- **设置 → 工具管理**：列出 builtin/data/home 来源与元数据；用户工具可编辑 name/group/icon/description/keywords/aliases（写回 tool.yaml）或删除（`.quickbar-backup`）；内置只读；`uninstall_user_tool` / `update_tool_metadata` + ACL。
- **创建 tab**：去掉示例 prompt chips；「生成」右对齐到操作栏；草稿 / Enter / 高度测量不变。
- **结果分类色**：Spotlight 动作结果按本地 / AI 建议 / AI 新建 / AI 创建 / 模型用不同色与文字 badge 区分（`--cat-*` token）。
- **创建输入与 running 高度**：未聚焦 textarea 保留淡边框；生成中 chat 区贴合内容，不再拉出大片空白。
- **滚动不抖 / 展开动画**：细 6px 常驻滚动条稳住行宽；Spotlight 高度 tween + body 轻动效；历史行更紧凑、↵ 更低调。
- **单一下拉壳 + 内边距**：Spotlight 展开面板共用一个 `.spotlight-body`；结果/工具/历史补 padding。
- **设置工具编辑弹窗**：元数据编辑与删除确认改为居中 modal，不再列表内联展开。
- **内置工具瘦身**：`system` / `links` / `test` 移出内置包；示例在 `tools/examples/`，本地用户工具放 `~/.quickbar/tools`；空 builtin 时 seed 正常返回。
- **滚动条**：去掉 WebKit 上会强制原生亮白轨的 `scrollbar-width`/`scrollbar-color`；统一 `::-webkit-scrollbar` 6px + 透明轨道与暗色 thumb。
- **切 tab 高度**：合并 resize、tab 切换保持高度至内容就绪、校准只向上增长，避免下拉框上下抖。
- **设置工具图标**：已安装列表用 `icon_url`/`img` 显示 SVG，不再把 `icon.svg` 当文字叠到名称上。
- **历史刷新**：过滤框旁改为 32px 图标按钮（`refresh-cw`），loading 旋转，无大块文字按钮。
- **工具空匹配高度**：无匹配空态 + AI 创建 CTA 按固有内容测高，不被 footer 裁切，也不提前出内部滚动条。
- **清理**：移除旧 panel 贴边定位与独立 creator 窗口；settings / wizard 仍独立。
- **CLI 薄壳**不变；版本号与文档同步至 0.4.0。

## 0.3.2

0.3.1 之后的展开动画与 debug 体验修补：

- **高度动画**：工具卡片 / 分组展开收起用 `svelte/motion` tweened 驱动高度，并与 `resize_panel` 逐帧同步，避免裁切与二次跳动。
- **无闪白**：面板窗口与 webview 原生 `backgroundColor` / `set_background_color` 设为 `#15171c`（与 `--bg` 一致）；HTML/`#app` 提前深色底，resize 增长不再露白。
- **Debug / Vite**：`vite` `server.host` 绑定 `127.0.0.1`，与 `tauri.devUrl` 对齐；README 补充 debug 运行（`npm run dev:web` + `cargo build --bin quickbar-app`，不打包）。

## 0.3.1

0.3.0 之后的体验与发布修补：

- **安装向导**：首次依赖 onboarding wizard（探测 / 安装 brew·splash·node·deno，完成引导）。
- **扁平圆角 UI**：面板与设置改为克制的 flat indigo 视觉，配合轻量 transition。
- **面板布局**：`#app` 真实高度与列表滚动；footer 贴底，收起时窗口高度跟着收缩、无底部空白。
- **全部展开/收起**：titlebar 开关同时作用于工具卡片与分组折叠状态。
- **展开动画**：去掉 `grid-template-rows` 高度过渡，布局高度瞬时落地并由下一帧 resize；仅保留 ≤120ms opacity/translateY，避免裁切与二次跳动。
- **CI / 测试**：`cargo test` + Playwright `check:ui` 覆盖向导、面板 UX、footer/展开等回归。

## 0.3.0

本批面向面板体验与可维护性的大版本：

- **Svelte UI**：面板与设置改为 Svelte 5 + Vite 多页前端，design tokens + 组件化，替代静态 HTML/CSS/JS 补丁叠层。
- **图标系统**：统一 lucide 风格线性 SVG；内置工具（splash / system / links / test）SVG 图标；品牌 2×2 logo。
- **脚本插件**：`type: script` 支持 bash / node / deno；`quickbar new` 脚手架。
- **默认工具 seed**：test / system / links 脚本化；`.quickbar-seed.json` 按 hash 升级未改动副本，遗留 emoji seed 备份后迁移。
- **设置**：分类 tabs（通用 / Splash / 工具与目录 / 依赖 / Pi / 维护）。
- **面板 UX**：折叠卡片与分组、细滚动条、自适应高度、动作级键盘导航、全局热键、会话内冻结排序。
- **Splash**：模型目录可配置、休眠状态、served 别名、Pi 自动配置、依赖检测/安装。
- **可观测性**：审计 / 权限 / 日志 / 指标。
- **CI**：universal macOS 构建、Node 24 Actions、`cargo test` + Playwright `check:ui`。

## 0.2.5

此前稳定基线（daemon + CLI socket、内置 Splash、托盘面板）。
