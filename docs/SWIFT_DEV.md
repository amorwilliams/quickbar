# Swift 原生 UI 开发

版本 **0.7.0**。SwiftPM 工程在 `macos/`（tools 5.9，macOS 13+）。Rust 工作区在 `rust/`。

## 命令

```bash
swift build --package-path macos
swift test --package-path macos
swift run --package-path macos Quickbar
./scripts/build-swift-universal.sh
./scripts/package-macos.sh
./scripts/package-macos.sh --local   # host-arch only; skips dist/
```


## 更新器（QuickbarKit/Updater）

- `SemVer` / `UpdateManifest` / `UpdateVerifier` / `QuickbarUpdater` / `UpdateInstaller` / `UpdaterPublicKey`
- 生产 latest：`https://github.com/amorwilliams/quickbar/releases/latest/download/latest.json`
- 本地测试：`QUICKBAR_UPDATE_URL=http://127.0.0.1:8787/latest.json`（仍强制验签）；仅当 `QUICKBAR_UPDATE_DEV=1` 时可用 `QUICKBAR_UPDATE_PUBLIC_KEY` 覆盖公钥
- UI：`Quickbar/Updater/QuickbarUpdateController.swift`；菜单与设置通用 tab「检查更新…」

## 资源加载

打包后托盘图等优先从 `Contents/Resources/` 顶层读取，再试 `Quickbar_Quickbar.bundle/Resources/`，开发时回退 `Bundle.module`（见 `AppResources`）。`Quickbar_Quickbar.bundle` 必须在 `Contents/Resources/`（不可放 `.app` 根，否则 codesign 失败）。

## 与 daemon 联调

```bash
cargo build --manifest-path rust/Cargo.toml --bins
export QUICKBAR_DATA=$(mktemp -d)
export QUICKBAR_DAEMON_PATH="$PWD/rust/target/debug/quickbar-daemon"
"$QUICKBAR_DAEMON_PATH" &
swift run --package-path macos Quickbar
```

联调时可设 `QUICKBAR_AUTO_SHOW=1`，启动后自动弹出 Spotlight 收起态（便于截图，不必等热键）。

- `DaemonController` 会读 `QUICKBAR_DAEMON_PATH`，否则尝试 bundle / `rust/target/debug/quickbar-daemon` / `rust/target/release/quickbar-daemon`。
- 默认热键：`CommandOrControl+Shift+Space`（面板）、`CommandOrControl+Shift+K`（创建占位）；若 prefs 有 shortcut 则用 daemon 值。
- 退出菜单会尝试 `shutdown` 本进程拉起的 daemon。

## 布局

- `QuickbarKit`：UnixSocket / IPCClient / EventStream / Models / DaemonController / Accelerator / SpotlightGeometry / WindowGeometry；Phase 3：`ActionSearch` / `GhostCompletion` / `LocalStores` / `DebouncedSearch` / `CreatorChat` / `IconDisplay` / `SpotlightLogic`；Phase 4：`SettingsLogic`
- `Quickbar`：AppDelegate、菜单栏、HotKey、Spotlight NSPanel（工具 / 聊天 / 自动化 / 创建 / 历史）、Settings（SwiftUI 六分类）、Wizard（7 步）
- `QuickbarKitTests`：IPC mock、EventStream、DTO、Accelerator、几何、Phase 3/4 逻辑（opacity/快捷键参数/语义拉取进度/wizard 映射/window_state）

### Phase 3 面板要点

- 工具：分组折叠、工具卡片展开、本地+索引合并搜索、ghost（Tab）、AI suggest（≥350ms debounce）、确认弹窗与 toast
- 创建：`quickbar.creatorPromptDraft` 持久化、IME 友好 Enter/Shift+Enter、creator 全生命周期与流式 chat
- 历史：audit tail + 250ms 防抖 `search_history`、选中行 ↵、⌘R 刷新、高度贴合（≤屏高 70%）

### Spotlight 视觉壳

- 窗口本身透明无外框；圆角毛玻璃只画在**搜索胶囊**与**内容 body 卡片**上（`SpotlightSurfaceView`），外圈留约 8px 透明边距
- 收起态（高约 72）：仅居中搜索胶囊（左侧 magnifyingglass、17pt 输入、muted placeholder）；**不显示**工具/创建/历史 tabs
- 搜索结果态：顶部胶囊 + 下方 body 卡片（圆角 ~16、间距 8）；仍无 tabs
- 完整态（↓ / ⌘1–5）：缩小胶囊 + 自定义 tab 胶囊（非 `NSSegmentedControl`）+ body；布局常量在 `QuickbarKit/SpotlightLayout`
- `SpotlightPanel`：`rootView` + 透明 `overlayView` 放控件；动画只做 panel alpha + `rootView.layer` scale（不要把 layer.position 写成屏幕坐标）
- 高度仍由 `SpotlightViewModel` / `SpotlightHeight` 决定；`results` / `create` / `history` 用手动 `layoutPanes`，勿用会撑高窗口的隐藏 Auto Layout

### Phase 4 设置 / 向导

- 菜单栏：设置（⌘,）、安装向导、刷新工具、退出；设置窗口打开时 `activationPolicy = .regular`，关闭后回到 `.accessory`；Spotlight NSPanel 仍失焦隐藏
- 设置六 tab：通用（主题 / 透明度 55–100 / 快捷键记录 / AI 建议 / 语义 rerank+embedding 下载 / 自启动）、Splash、工具与目录、依赖、Pi、维护
- `window_state.json`（`settings` 几何）读写与屏幕 clamp；主题/opacity/`tools-changed`/`ollama-pull-progress` 经 EventStream 同步
- 向导 7 步与 `wizard_status` / `wizard_complete` 对齐；`shouldAutoOpen` 时自动打开

App bundle 图标源在 `macos/Resources/`（`icon.icns` / `icon.png` / `icon-source.png`）；tray 模板在 `macos/Sources/Quickbar/Resources/`。
