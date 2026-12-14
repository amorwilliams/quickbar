# Quickbar

个人工具托盘（Tauri 2 + 纯 HTML/CSS/JS）。第一版：macOS 菜单栏面板、YAML 工具注册、内置 Splash 服务管理、CLI。

## 开发运行

```bash
# 托盘应用
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar-app

# CLI
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- list
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- status splash
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- run splash start
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- run splash start-qwen38
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- run splash stop
# JSON
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- --json status splash
```

工具清单目录：`tools/`（可用环境变量 `QUICKBAR_TOOLS` 覆盖）。改 YAML 后面板会热重载。

## Splash

`tools/splash.yaml` 为 builtin 工具（`plugin: splash`）。启停与状态探测全部在 Rust 内实现：

- 直接 spawn `splash serve …`（参数与模型路径写在 YAML）
- 状态：`GET http://127.0.0.1:11435/v1/models`（绕过代理）
- 停止：结束 splash 进程并等待端口关闭
- **不会**调用 `pi-splash` / `scripts/*`，也**不会**启动 `pi`

日志：`/tmp/splash-qwen4.log`、`/tmp/splash-qwen38.log`。
