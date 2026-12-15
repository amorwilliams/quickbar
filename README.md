# Quickbar

个人工具托盘（Tauri 2 + 纯 HTML/CSS/JS）。**托盘应用是 daemon**，通过 Unix domain socket IPC 持有全部状态；`quickbar` CLI 是薄壳客户端（类比 Orca：桌面 app 用本地 socket，CLI 是壳）。

> 第一优先：**macOS**。Windows/Linux 封装已集中，实测待办。Windows 未来可用 named pipe，当前未实现。

## 架构

```
quickbar (CLI)  --Unix socket-->  quickbar.sock  <-- 面板 Tauri invoke
                                      │
                                 quickbar-app
                                 (Daemon + IPC)
```

- 启动托盘时在数据目录绑定 `quickbar.sock`（权限 `0600`），并写入  
  `~/Library/Application Support/com.quickbar.app/runtime.json`  
  （`pid` / `socket` / `started_at`，文件模式 `0600`）。鉴权依赖 socket 文件权限，不再使用 token/TCP 端口。
- 退出时清理**本进程**写的 runtime 与 socket。
- 已有可达 daemon 时再开托盘会直接退出（单实例）。
- CLI 若发现 daemon 未运行：`setsid` 拉起 `.app` 内 `quickbar-app`（继承 `QUICKBAR_*` 与磁盘权限；失败再回退 `open -g --env`），避免随调用方 shell/会话一起被清掉；`--no-spawn` 可禁止拉起。
- Splash 由 daemon `setsid` 独立会话启动：daemon 退出/重启**不会**停 Splash；只有显式 `stop` / 切模型才会停。闲置释放权重只是休眠，进程应继续存活。
- 退出托盘（菜单退出）只清理本进程的 `runtime.json` / socket，**不会** stop Splash。

环境变量：`QUICKBAR_DATA`（数据目录 / socket）、`QUICKBAR_TOOLS`（工具 YAML）、`QUICKBAR_APP`（自启/拉起目标）。

### IPC 协议

换行分隔 JSON。请求：`{"method":"list_tools","params":{}}`；响应：`{"ok":true,"result":...}` 或 `{"ok":false,"error":"..."}`。

方法：`ping` / `list_tools` / `status` / `models` / `run` / `pin` / `unpin` / `move` / `stats` / `stats_clear` / `prefs` / `autostart_get` / `autostart_set` / `reload`。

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

### CI（GitHub Actions）

`.github/workflows/build.yml` 在 GitHub-hosted `macos-13`（x86_64）上**交叉编译** `aarch64-apple-darwin`（私有仓不可用 macos-14 arm64 runner）：

- 触发：`push`/`PR` 到 `main`、`workflow_dispatch`；推送 `v*` tag 时附带创建 GitHub Release
- 产物：`Quickbar-macos-arm64.app.zip`、`quickbar-cli-macos-arm64`（及 zip）
- 非 tag 构建可在 Actions run 的 Artifacts 下载；Release 页可下发同样文件
- 锁文件：workspace 共用 `src-tauri/Cargo.lock`（已提交）

本地等价（本机已是 arm64 时可直接原生构建；交叉编译）：

```bash
npm ci
npx tauri build --target aarch64-apple-darwin
cargo build --manifest-path src-tauri/cli/Cargo.toml --release --target aarch64-apple-darwin
```

## CLI

| 命令 | 作用 |
|---|---|
| `list` / `status` / `models` / `run` | 查询与执行 |
| `pin` / `unpin` / `move` | 收藏顺序 |
| `stats` / `stats --clear` | 常用度 |
| `prefs` | 数据目录（不需 daemon） |
| `autostart status\|on\|off` | 开机自启（默认关） |
| `daemon` | 打印 socket 路径与 pid |

全局：`--json`、`--data-dir`、`--no-spawn`。

## 自组织 / Splash / 测试工具

见既有 M3 规则（收藏 → 常用度半衰期 → 状态提醒；搜索回车执行默认动作）。  
Splash：`tools/splash.yaml` + 动态扫模型。测试工具：`tools/test.yaml`。

### Splash 新旧模型名

主名：`local/<slug>`（如 `local/qwen4-35b-a3b`）。  
`tools/splash.yaml` 的 `served_aliases` 会在 `splash serve` 时附加 `--served-model-name`（不加 `--announce-served-name`），使 `/v1/models` 同时提供旧别名（`local/qwen4`、`local/qwen38`）。面板/状态仍以主名为准。

### Splash 闲置释放权重（休眠）

Splash 默认 `--idle-release 10m`：闲置约 10 分钟后解除权重驻留、释放内存，但进程与 `/v1/models` 仍在；也可用 `POST /v1/memory/release` 立刻释放。Quickbar 读 `/status.weights`（`released` 且非 `restoring`）后仍判为 **running**，展示为「已休眠」/空心黄点，并带 `weights_released: true`；下次请求会自动恢复权重。
