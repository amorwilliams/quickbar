# Quickbar

个人工具托盘（Tauri 2 + 纯 HTML/CSS/JS）。macOS 菜单栏面板、YAML 工具注册、内置 Splash、自组织（收藏 / 常用度 / 搜索）、CLI。

## 开发运行

```bash
# 托盘应用
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar-app

# CLI
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- list
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- models
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- status splash
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- run splash start qwen4-35b-a3b
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- run splash stop
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar -- run test notify
```

工具清单目录：`tools/`（`QUICKBAR_TOOLS` 或 `--tools-dir` 覆盖）。改 YAML 后面板会热重载。

偏好数据：`~/Library/Application Support/com.quickbar.app/preferences.json`（`QUICKBAR_DATA` 或 `--data-dir` 覆盖）。

## CLI（AI-native）

| 命令 | 作用 |
|---|---|
| `list` | 列出工具（已按收藏 / 常用度 / 状态排序） |
| `status [tool]` | 运行时状态 |
| `models [tool]` | Splash 模型列表 |
| `run <tool> <action> [model]` | 执行动作并记入常用度 |
| `pin <tool>` / `unpin <tool>` | 收藏 / 取消 |
| `move <tool> up\|down` | 调整收藏内顺序 |
| `stats` / `stats --clear` | 查看或清空使用统计（清空不影响收藏） |
| `prefs` | 打印数据目录与 preferences 路径 |

全局：`--json`、`--tools-dir`、`--data-dir`。

## 自组织（M3）

排序优先级：

1. **收藏（pinned）**：永远在未收藏之前；收藏内用 `move up/down` 或面板 ↑↓ 手动排序。
2. **常用度**：每次面板点击或 `quickbar run` 记录 `{ts, tool, action}`。未收藏工具按近期加权分排序：每次点击贡献 `0.5^(age_hours / 72)`（72 小时半衰期）。超过 90 天的事件保存时丢弃（最多保留 5000 条）。
3. **状态联动**：分数接近时（差小于 0.05），带状态探测的工具里 **已停止 / 未知** 优先于 **运行中**（提醒留意异常），无状态工具最后。
4. **搜索**：面板顶部输入框按工具名 / 动作标签 / 模型名模糊过滤。**回车**执行当前第一个匹配工具的默认动作：有模型则启动第一个非当前（若全是当前则第一个）模型；否则执行第一个非 `stop` 动作。**Esc** 清空搜索；搜索已空时 Esc 收起面板。

面板：星标收藏、↑↓ 调序；收起再打开会刷新并聚焦搜索框。

## Splash

`tools/splash.yaml` 只保留配置（`port` / `binary` / `models_root` / `draft_root`），**不写死模型列表**。

运行时扫描 `models_root` 下每个含权重 `.gguf` 的子目录：

| 字段 | 来源 |
|---|---|
| label | 目录名 |
| model | `local/<slug>`（由目录名生成） |
| model_dir | 子目录绝对路径 |
| mmproj | 目录内 `mmproj*.gguf`（没有则 `--language-only`） |
| draft_model | 在 `draft_root` 中匹配 `<base>-DFlash2` 的 snapshots |

### Splash CLI

- `quickbar models`：列出扫描到的模型，标记当前运行中的那个
- `quickbar run splash start <model>`：启动/切换
- `quickbar run splash start`：已在运行则报告当前；已停止则启动列表第一个
- `quickbar run splash stop`：停止服务

全程 **不** 调用 `pi-splash` / shell 脚本，**不** 启动 `pi`。日志：`/tmp/splash-<slug>.log`。

### UI 备注

- 菜单栏托盘图标为 18×18 / 36×36 template（`scripts/gen_icons.py`）。
- 面板默认约 300×360，紧凑行高；搜索框与星标不破坏单列布局。
- Splash 启停在后台线程执行，切换模型时 UI 不冻结；进行中状态显示「切换中…/启动中…/停止中…」。

## 测试工具

`tools/test.yaml`：`notify`（macOS 通知）与 `calculator`（打开计算器），用于多工具列表与热重载验证。
