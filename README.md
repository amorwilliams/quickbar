# Quickbar

个人工具托盘（Tauri 2 + 纯 HTML/CSS/JS）。macOS 菜单栏面板、YAML 工具注册、内置 Splash、自组织（收藏 / 常用度 / 搜索）、开机自启开关、CLI。

> 第一优先平台：**macOS**。Windows/Linux 代码已尽量集中封装（shell / PATH / 打开应用 / 自启），**跨平台实测仍为待办**（见 `docs/PLAN.md` M4）。

## 开发运行

```bash
# 依赖（首次）
npm install

# 托盘应用（开发）
npm run dev
# 或
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar-app

# CLI
npm run cli -- list
# 或
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- list
```

环境变量：

| 变量 | 作用 |
|---|---|
| `QUICKBAR_TOOLS` | 工具 YAML 目录（也可用 `--tools-dir`） |
| `QUICKBAR_DATA` | 偏好 / 统计数据目录（也可用 `--data-dir`） |
| `QUICKBAR_APP` | 自启注册的 app/二进制路径（CLI `autostart` 用） |

默认偏好路径：`~/Library/Application Support/com.quickbar.app/preferences.json`。

## 打包（macOS .app）

图标已齐：`src-tauri/icons/`（含 `icon.icns` / `icon.ico` / 各尺寸 PNG / 托盘 template）。Bundle `identifier`：`com.quickbar.desktop`（偏好目录仍用 `com.quickbar.app`，可用 `QUICKBAR_DATA` 覆盖）。

```bash
# 推荐：产出 bundle（.app）
npm run build
# 等价
cargo tauri build --manifest-path src-tauri/Cargo.toml

# 仅 release 二进制（无 .app 包装）
cargo build --manifest-path src-tauri/Cargo.toml --release
```

产物位置（典型）：

- `.app`：`src-tauri/target/release/bundle/macos/Quickbar.app`
- 托盘进程：`…/Quickbar.app/Contents/MacOS/quickbar-app`（或同目录下的 `quickbar-app`）
- CLI：`src-tauri/target/release/quickbar`（可自行拷到 `PATH`，例如 `~/.local/bin`）

`bundle.resources` 会把仓库 `tools/` 打进包内，供发布后的工具清单使用。

## CLI（AI-native）

| 命令 | 作用 |
|---|---|
| `list` | 列出工具（收藏 / 常用度 / 状态排序） |
| `status [tool]` | 运行时状态 |
| `models [tool]` | Splash 模型列表 |
| `run <tool> <action> [model]` | 执行动作并记入常用度 |
| `pin` / `unpin` / `move <tool> up\|down` | 收藏与顺序 |
| `stats` / `stats --clear` | 使用统计 |
| `prefs` | 数据目录路径 |
| `autostart status\|on\|off` | 开机自启查询/开关（**默认关**；勿长期保持 on） |

全局：`--json`、`--tools-dir`、`--data-dir`。

## 自组织（M3）

1. **收藏**：置顶；面板星标 + ↑↓；CLI `pin` / `move`。
2. **常用度**：每次点击 / `run` 记 `{ts,tool,action}`；未收藏按 `0.5^(age_hours/72)` 排序。
3. **状态**：分数接近时，已停止/未知优先于运行中。
4. **搜索**：模糊过滤；回车执行默认动作；Esc 清空 / 再 Esc 收面板。

## 开机自启（M4）

- 实现：`auto-launch`（macOS LaunchAgent）。
- 面板标题栏 ⏻ 按钮，或 `quickbar autostart on|off|status`。
- **默认关闭**。测试开关后请 `autostart off` 恢复。

## 工具图标（M4）

YAML `icon: foo.svg`（相对 `tools/`）。面板以 `data:` URL 安全内嵌显示；缺失则显示名称首字母。示例：`tools/splash.yaml` → `splash.svg`。

## Splash

`tools/splash.yaml` 配置 `port` / `binary` / `models_root` / `draft_root`，运行时扫模型目录。不调用 `pi-splash`，不启动 `pi`。日志：`/tmp/splash-<slug>.log`。

## 测试工具

`tools/test.yaml`：`notify`、`calculator`，用于多工具与热重载验证。
