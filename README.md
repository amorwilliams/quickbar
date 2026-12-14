# Quickbar

个人工具托盘（Tauri 2 + 纯 HTML/CSS/JS）。第一版：macOS 菜单栏面板、YAML 工具注册、Splash 启停、CLI。

## 开发运行

```bash
# 依赖（一次性）
npm install
# 或只用 cargo

# 托盘应用
cd src-tauri && cargo run --bin quickbar-app
# 或
npm run dev

# CLI
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- list
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- status splash
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- run splash start
# JSON
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- --json list
```

工具清单目录：`tools/`（可用环境变量 `QUICKBAR_TOOLS` 覆盖）。改 YAML 后面板会热重载。

## Splash

`tools/splash.yaml`：

- `quickbar run splash start` → `scripts/splash-serve.sh qwen4`（只起服务；`pi-splash run` 会 `exec pi` 进 TUI，不适合作托盘动作）
- `quickbar run splash start-qwen38` → 同上 qwen38
- `quickbar run splash stop` → `pi-splash stop`
- 状态探测：`http://127.0.0.1:11435`
