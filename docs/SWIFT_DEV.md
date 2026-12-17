# Swift 原生 UI 开发

版本保持 **0.5.0**。SwiftPM 工程在 `macos/`（tools 5.9，macOS 13+）。Rust 工作区在 `rust/`。

## 命令

```bash
swift build --package-path macos
swift test --package-path macos
swift run --package-path macos Quickbar
```

## 与 daemon 联调

```bash
cargo build --manifest-path rust/Cargo.toml --bins
export QUICKBAR_DATA=$(mktemp -d)
export QUICKBAR_DAEMON_PATH="$PWD/rust/target/debug/quickbar-daemon"
"$QUICKBAR_DAEMON_PATH" &
swift run --package-path macos Quickbar
```

- `DaemonController` 会读 `QUICKBAR_DAEMON_PATH`，否则尝试 bundle / `rust/target/debug/quickbar-daemon` / `rust/target/release/quickbar-daemon`。
- 默认热键：`CommandOrControl+Shift+Space`（面板）、`CommandOrControl+Shift+K`（创建占位）；若 prefs 有 shortcut 则用 daemon 值。
- 退出菜单会尝试 `shutdown` 本进程拉起的 daemon。

## 布局

- `QuickbarKit`：UnixSocket / IPCClient / EventStream / Models / DaemonController / Accelerator / SpotlightGeometry
- `Quickbar`：AppDelegate、菜单栏、HotKey、Spotlight NSPanel 原型
- `QuickbarKitTests`：IPC mock socket、EventStream、DTO fixture、Accelerator、几何

App bundle 图标源在 `macos/Resources/`（`icon.icns` / `icon.png` / `icon-source.png`）；tray 模板在 `macos/Sources/Quickbar/Resources/`。
