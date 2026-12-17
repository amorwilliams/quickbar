# Swift 原生 UI 开发（Phase 2）

版本保持 **0.5.0**。SwiftPM 工程在 `macos/`（tools 5.9，macOS 13+）。

## 命令

```bash
swift build --package-path macos
swift test --package-path macos
swift run --package-path macos Quickbar
```

## 与 daemon 联调

```bash
cargo build --manifest-path src-tauri/crates/quickbar-daemon/Cargo.toml
export QUICKBAR_DATA=$(mktemp -d)
export QUICKBAR_DAEMON_PATH="$PWD/src-tauri/target/debug/quickbar-daemon"
"$QUICKBAR_DAEMON_PATH" &
swift run --package-path macos Quickbar
```

- `DaemonController` 会读 `QUICKBAR_DAEMON_PATH`，否则尝试 bundle / `src-tauri/target/debug/quickbar-daemon`。
- 默认热键：`CommandOrControl+Shift+Space`（面板）、`CommandOrControl+Shift+K`（创建占位）；若 prefs 有 shortcut 则用 daemon 值。
- 退出菜单会尝试 `shutdown` 本进程拉起的 daemon。

## 布局

- `QuickbarKit`：UnixSocket / IPCClient / EventStream / Models / DaemonController / Accelerator / SpotlightGeometry
- `Quickbar`：AppDelegate、菜单栏、HotKey、Spotlight NSPanel 原型
- `QuickbarKitTests`：IPC mock socket、EventStream、DTO fixture、Accelerator、几何

不要删除 `src-tauri/` 或改 `web/`；不要改 Rust serde 字段名；不要引入第三方 Swift 包。
