# Quickbar

个人工具托盘（Tauri 2 + 纯 HTML/CSS/JS）。第一版：macOS 菜单栏面板、YAML 工具注册、内置 Splash 服务管理（动态扫模型）、CLI。

## 开发运行

```bash
# 托盘应用
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar-app

# CLI
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- list
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- models
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- status splash
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- run splash start qwen4-35b-a3b
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- run splash start qwen3.8-27b-q8
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- run splash stop
# JSON
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- --json models
```

工具清单目录：`tools/`（可用 `QUICKBAR_TOOLS` 覆盖）。改 YAML 后面板会热重载。

## Splash

`tools/splash.yaml` 只保留配置（`port` / `binary` / `models_root` / `draft_root`），**不写死模型列表**。

运行时扫描 `models_root` 下每个含权重 `.gguf` 的子目录：

| 字段 | 来源 |
|---|---|
| label | 目录名 |
| model | `local/<slug>`（由目录名生成） |
| model_dir | 子目录绝对路径 |
| mmproj | 目录内 `mmproj*.gguf`（没有则 `--language-only`） |
| draft_model | 在 `draft_root` 中匹配 `<base>-DFlash2` 的 snapshots（去掉量化后缀后匹配） |

### CLI 行为

- `quickbar models`：列出扫描到的模型，标记当前运行中的那个
- `quickbar run splash start <model>`：启动/切换到指定模型（id / label / `local/...` 均可）
- `quickbar run splash start`（无参数）：已在运行则报告当前模型；已停止则启动列表中第一个
- `quickbar run splash stop`：停止服务

面板：展示发现的模型按钮，点选即启动/切换；保留停止与状态（模型、上下文、内存）。

全程 **不** 调用 `pi-splash` / shell 脚本，**不** 启动 `pi`。日志：`/tmp/splash-<slug>.log`。

### UI 备注

- 菜单栏托盘图标为 18×18 / 36×36 template（`scripts/gen_icons.py`），`icon_templated` 加载，避免大画布导致图标偏高。
- 面板默认 300×360，工具行紧凑：标题+状态单行省略，模型/停止按钮约 24px 高。
- 托盘面板的 Tauri 命令（含 Splash 启停）在后台线程执行，切换模型时 UI 不冻结。
