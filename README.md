# Quickbar

个人工具托盘（Tauri 2 + 纯 HTML/CSS/JS）。**托盘应用是 daemon**，本地 HTTP API 持有全部状态；`quickbar` CLI 是薄壳客户端（类比 Orca CLI → Orca app）。

> 第一优先：**macOS**。Windows/Linux 封装已集中，实测待办。

## 架构

```
quickbar (CLI)  --HTTP-->  127.0.0.1:<port>  <-- 面板 Tauri invoke
                              │
                         quickbar-app
                         (Daemon + API)
```

- 启动托盘时监听 `127.0.0.1:0`，写入  
  `~/Library/Application Support/com.quickbar.app/runtime.json`  
  （`pid` / `port` / `token`，文件模式 `0600`）。退出时仅清理**本进程**写的 runtime。
- 鉴权：请求头 `X-Quickbar-Token: <token>` 或 `Authorization: Bearer <token>`（`/health` 可不带）。
- 已有可达 daemon 时再开托盘会直接退出（单实例）。
- CLI 若发现 daemon 未运行：尝试启动同目录 `quickbar-app` 或 `Quickbar.app`（`open -g`），等待 runtime（约 8s）；`--no-spawn` 可禁止拉起。

环境变量：`QUICKBAR_DATA`（数据目录）、`QUICKBAR_TOOLS`（工具 YAML）、`QUICKBAR_APP`（自启/拉起目标）。

## 开发运行

```bash
npm install

# 托盘 daemon
npm run dev
# 或
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar-app

# CLI（workspace 成员 src-tauri/cli）
npm run cli -- list
cargo run --manifest-path src-tauri/cli/Cargo.toml --bin quickbar -- list
```

## 打包

```bash
npm run build
# → src-tauri/target/release/bundle/macos/Quickbar.app
# CLI：src-tauri/target/release/quickbar（可拷到 PATH）
```

Bundle id：`com.quickbar.desktop`。偏好目录名仍为 `com.quickbar.app`。

## HTTP API（摘要）

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/health` | 探活 |
| GET | `/v1/tools` | 排序后的工具列表（含状态/模型/busy/pin） |
| GET | `/v1/status` / `/v1/status/:id` | 运行时状态 |
| GET | `/v1/models` / `/v1/models/:id` | Splash 模型 |
| POST | `/v1/run` | `{"tool","action","model?"}` |
| POST | `/v1/pin/:id` / `/v1/unpin/:id` | 收藏 |
| POST | `/v1/move/:id` | `{"direction":"up\|down"}` |
| GET/POST | `/v1/stats` / `/v1/stats/clear` | 常用度 |
| GET | `/v1/prefs` | 数据路径 |
| GET/POST | `/v1/autostart` | 开机自启 |
| POST | `/v1/reload` | 重载 YAML |

示例：

```bash
TOKEN=$(jq -r .token "$HOME/Library/Application Support/com.quickbar.app/runtime.json")
PORT=$(jq -r .port "$HOME/Library/Application Support/com.quickbar.app/runtime.json")
curl -s -H "X-Quickbar-Token: $TOKEN" "http://127.0.0.1:$PORT/v1/tools" | jq .
```

## CLI

| 命令 | 作用 |
|---|---|
| `list` / `status` / `models` / `run` | 查询与执行 |
| `pin` / `unpin` / `move` | 收藏顺序 |
| `stats` / `stats --clear` | 常用度 |
| `prefs` | 数据目录（不需 daemon） |
| `autostart status\|on\|off` | 开机自启（默认关） |
| `daemon` | 打印当前连接的 host/port/pid |

全局：`--json`、`--data-dir`、`--no-spawn`。

## 自组织 / Splash / 测试工具

见既有 M3 规则（收藏 → 常用度半衰期 → 状态提醒；搜索回车执行默认动作）。  
Splash：`tools/splash.yaml` + 动态扫模型。测试工具：`tools/test.yaml`。

### Splash 新旧模型名

主名：`local/<slug>`（如 `local/qwen4-35b-a3b`）。  
`tools/splash.yaml` 的 `served_aliases` 会在 `splash serve` 时附加 `--served-model-name`（不加 `--announce-served-name`），使 `/v1/models` 同时提供旧别名（`local/qwen4`、`local/qwen38`）。面板/状态仍以主名为准。
