# Quickbar

个人工具托盘（Tauri 2 + **Svelte 5 / Vite** 多页前端）。**托盘应用是 daemon**，通过 Unix domain socket IPC 持有全部状态；`quickbar` CLI 是薄壳客户端（类比 Orca：桌面 app 用本地 socket，CLI 是壳）。

> 第一优先：**macOS**。Windows/Linux 封装已集中，实测待办。Windows 未来可用 named pipe，当前未实现。

## 架构

> 目标架构、**插件 vs 运行时/适配器**术语与扩展路线见 **[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)**（App = 可扩展底座）。  
> 已定长期决策（CLI 薄壳、创建窗口、CI 等）见 **[`docs/DECISIONS.md`](docs/DECISIONS.md)**。

```
quickbar (CLI)  --Unix socket-->  quickbar.sock  <-- 面板 Tauri invoke / Swift (迁移中)
                                      │
                    quickbar-app (Tauri 过渡) 或 quickbar-daemon（无头）
                    ← quickbar-core（Daemon + PluginRuntime + IPC v2）
```

Phase 1 起 Rust 内核在 `src-tauri/crates/quickbar-core`，无头守护进程为 `quickbar-daemon`（`scripts/build-daemon.mjs`）。CLI 可拉起 `Quickbar.app` / `quickbar-daemon` / 旧 `quickbar-app`。详见 [`docs/NATIVE_MACOS_PLAN.md`](docs/NATIVE_MACOS_PLAN.md)。

- **插件**（工具能力）：内置 Rust（Splash）、脚本插件（`tool.yaml` + 外部脚本）、声明式 command/app/url；**bash/node/deno 是 ScriptRuntime 的脚本运行时，不是插件**。
- **适配器**（host 执行）：in-process / 声明式 / ScriptRuntime（探测、权限、spawn、超时与进程清理）；面板/CLI 经统一调度委托。
- **权限 / 审计 / 日志**：动作一律经 daemon；`confirm: true` 与危险 Deno 权限（allow_all/write/run）需确认；`audit.jsonl` + `logs/daemon.log`（5MB×3）；详见 ARCHITECTURE §9。
- 启动托盘时在数据目录绑定 `quickbar.sock`（权限 `0600`），并写入  
  `~/Library/Application Support/com.quickbar.app/runtime.json`  
  （`pid` / `socket` / `started_at`，文件模式 `0600`）。鉴权依赖 socket 文件权限，不再使用 token/TCP 端口。
- 退出时清理**本进程**写的 runtime 与 socket。
- 已有可达 daemon 时再开托盘会直接退出（单实例）。
- CLI 若发现 daemon 未运行：`setsid` 拉起 `.app` 内 `quickbar-app`（继承 `QUICKBAR_*` 与磁盘权限；失败再回退 `open -g --env`），避免随调用方 shell/会话一起被清掉；`--no-spawn` 可禁止拉起。
- Splash 由 daemon `setsid` 独立会话启动：daemon 退出/重启**不会**停 Splash；只有显式 `stop` / 切模型才会停。闲置释放权重只是休眠，进程应继续存活。
- 退出托盘（菜单退出）只清理本进程的 `runtime.json` / socket，**不会** stop Splash。

环境变量：`QUICKBAR_DATA`（数据目录 / socket）、`QUICKBAR_USER_TOOLS`（家目录扩展工具，默认 `~/.quickbar/tools`）、  
`QUICKBAR_TOOLS`（**整体覆盖**工具目录，仅从该目录加载，禁用合并；高级/测试用）、`QUICKBAR_APP`（自启/拉起目标）、  
`QUICKBAR_SPLASH_MODELS_ROOT` / `QUICKBAR_SPLASH_DRAFT_ROOT`（覆盖 Splash 模型路径，优先于用户设置与 YAML）。

### 扩展工具（用户 YAML）

优先级（低 → 高，同 `id` 高优先级覆盖）：

1. 内置（app bundle `Resources/tools` / 开发仓库 `tools/`）
2. 数据目录：`~/Library/Application Support/com.quickbar.app/tools/`（随 `QUICKBAR_DATA`）
3. 家目录：`~/.quickbar/tools/`（可用 `QUICKBAR_USER_TOOLS` 覆盖；**最高**）

- 两个扩展目录启动时自动创建；可各放多个 `*.yaml` / `*.yml`；修改后热重载。
- 无效 YAML 跳过并打日志，不拖垮加载；错误经 `list` / `doctor` / `ai-guide` 的 `loadErrors` 暴露，便于 AI 修正。
- 设置窗口可分别打开两处目录；`quickbar doctor` 显示路径、yaml 数量与加载错误。
- 首次创建家目录 tools 时会写入 `README.txt`（若已存在则不覆盖）。

内置包仅保留 Splash：`tools/splash.yaml` + `tools/splash.svg`（Rust builtin）。  
`system` / `links` / `test` **已移出内置包**；示例保留在 `tools/examples/`，本地用户工具放 `~/.quickbar/tools`。  
参照模板：`tools/examples/custom.example.yaml` —— 复制到 `~/.quickbar/tools/` 并去掉 `.example` 后缀即可。  
脚本示例（**不会**自动加载）：`tools/examples/hello-{bash,node,deno}/`（说明见 `docs/examples/README.md`）。

**Seed：** 若 app bundle 仍含可 seed 的脚本工具目录，启动时会同步到可写数据目录  
`~/Library/Application Support/com.quickbar.app/tools/`（`QUICKBAR_DATA` 可覆盖）。数据目录用 `.quickbar-seed.json` 记录各文件 sha256：缺失则复制；**未改动的 seed 文件**在内置升级时可自动更新；**你改过的文件不覆盖**。无清单的旧 emoji/无 group 遗留目录会先备份到 `.quickbar-backup/` 再替换。当前发行包不再内置 `system`/`links`/`test`，空 builtin 时 seed 正常返回、不报错。优先级不变：内置 bundle &lt; 数据目录 &lt; `~/.quickbar/tools`。

**icon** 支持：相对 **YAML 所在目录** 的 `png` / `svg` / `ico` / `webp`（及 jpg/gif）、`https://` 远程图（CSP 允许 `https:`，失败回退首字母/emoji）、或直接写 emoji。无 icon 时用名称首字母。

用户 / 数据 / 内置目录均支持嵌套（跳过 `examples/`）：

```
~/.quickbar/tools/hello-bash/tool.yaml
~/.quickbar/tools/hello-bash/run.sh
```

示例 `~/.quickbar/tools/hello.yaml`：

```yaml
id: hello
name: Hello
icon: ✨
type: command
actions:
  - id: run
    label: 打招呼
    command: say "hello from quickbar"
```

> 不要把锁屏 / 睡眠 / 关机等危险动作放进默认可执行清单；测试时也避免自动触发。

### Script tools（`type: script`）——脚本插件

YAML **只声明插件能力**，实现放在同目录独立文件；由 host **ScriptRuntime** 执行（bash / node / deno 为**脚本运行时**，不是插件种类）。详见 [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)。  
脚手架：`quickbar new <name> --runtime bash|node|deno`（默认写入 `~/.quickbar/tools/<name>/`）。

| 字段 | 说明 |
|---|---|
| `group` | 可选字符串；面板按组显示标题（无则归入「其他」）。内置 splash→AI；用户工具（如 system/links/test）自行分组 |
| `runtime` | 脚本运行时：`bash` \| `node` \| `deno` |
| `entry` | 相对 YAML 目录，如 `./run.sh`；若为目录则尝试 `run.sh` / `index.js` / `main.ts` 等 |
| `timeout` | 默认 30s（可被 action.timeout 覆盖） |
| `permissions` | 仅 Deno：`read`/`write`/`net`/`env`/`run` 列表 → `--allow-*=…`；空/未声明不授权；`allow_all: true` → `--allow-all`；始终 `--no-prompt` |
| `actions[].args` | 传给脚本的额外参数 |
| `actions[].confirm` | `true` 时面板弹确认；CLI 需交互或加 `--yes` |
| `status` | `{ type: script, entry: ./status.sh }`：退出码 0=运行中，非 0=停止；stdout 作 detail |

执行约定：cwd = YAML 目录；环境变量 `QUICKBAR_TOOL_ID` / `QUICKBAR_ACTION_ID` / `QUICKBAR_TOOL_DIR`（及 enriched `PATH`）；stdin 关闭。退出码 0 且 stdout 可为纯文本或 JSON `{ok,message,output}`；失败取 stderr 末行 + exit code；超时杀进程组。

Node **无强制沙箱**（与用户同权）；Deno 按 `permissions` 收紧。缺运行时错误会提示 `brew install node` / `brew install deno`（设置依赖区 / `quickbar doctor` / `deps status` 也会显示）。  
运行时探测会合并 login shell（`zsh -lc 'command -v node'`）与常见路径（`~/.nvm/versions/node/*/bin`、`~/.volta/bin`、`~/.fnm`、Homebrew），以便 Finder 启动的 app 也能找到 nvm 安装的 Node。

```bash
cp -R tools/examples/hello-bash ~/.quickbar/tools/
quickbar list
quickbar run hello-bash run --yes
```

### IPC 协议

换行分隔 JSON。请求：`{"method":"list_tools","params":{}}`；响应：`{"ok":true,"result":...}` 或 `{"ok":false,"error":"..."}`。

方法：`ping` / `list_tools` / `status` / `models` / `run` / `pin` / `unpin` / `move` / `stats` / `stats_clear` / `prefs` / `config_get` / `config_set` / `config_unset` / `deps_status` / `doctor` / `deps_install` / `wizard_status` / `wizard_complete` / `pi_status` / `pi_configure` / `tools_dirs` / `autostart_get` / `autostart_set` / `theme_get` / `theme_set` / `reload`。

### 面板交互

- **外观主题**：默认 **跟随系统**（`follow_system`），也可固定浅色 / 深色。写入 `preferences.json` 的 `theme`；面板 / 设置 / 向导共享，设置变更通过 `theme-changed` 事件即时同步。CLI：`quickbar theme` / `quickbar theme follow|light|dark`（`--json`）。原生窗口背景会随生效主题切换（`#f5f6f8` / `#15171c`），避免 resize 露底。设置窗口默认约 920×720（最小 640×520），会记住上次尺寸与位置。
- **AI 模型（联想与创建）**：设置 → 外观可选关闭 / 本地 Splash / `pi --list-models`（含 DeepSeek 等；偏好 `ai_suggestions`：`off` / `splash` / `pi:<provider>/<model>`）；Spotlight 联想与 AI 创建共用；选 pi 模型时创建不要求 Splash 运行；紧凑自定义下拉；列表不暴露密钥；联想不可用时静默降级。
- **本地语义重排**：SearchIndex 弱命中时先 Ollama embedding（可自动 `ollama serve`、`keep_alive=30m`、启动预热）或 lexical fallback；设置页可重新检测、一键下载 `qwen3-embedding:0.6b`（约 639MB）等（仅点击后 pull，不擅自下载）。
- **历史语义搜索**：History tab / `quickbar audit --query` / `search_history` 对最近约 400 条 audit 做本地 embedding + 关键字检索（聚合重复动作）；Ollama 不可用时 lexical 降级。
- **AI 相关工具上下文**：联想调 LLM 前与 AI 创建 prompt 注入 top-k 相关已有工具（仅安全元数据），减少重复创建建议。
- **全局快捷键**：默认 `Cmd/Ctrl+Shift+Space`（`CommandOrControl+Shift+Space`）切换显示/隐藏托盘面板；即使面板因失焦隐藏也能呼出。启动时注册；若被占用则记录错误并在设置窗口显示状态，**不会**导致应用崩溃。可在设置里修改/清空/恢复默认（写入 `preferences.json` 的 `global_shortcut`）。
- **Spotlight 主窗**：无系统标题栏 / logo / 外框；**初始仅搜索胶囊**悬浮（无底部快捷键提示）；呼出时胶囊+内容 ~260ms Q 弹渐入（`spotlight-shown` 重播；mode 切换不触发；尊重减少动态效果）；窗口外圈全透明，胶囊与展开 body 用纯 CSS 近实色半透明底（`--spotlight-opacity`，默认约 93%；设置 → 外观可调 55–100%；无原生 vibrancy/毛玻璃、无外阴影）；输入后走后端 SearchIndex 动作级推荐（ghost 补全 / 可选 AI 建议；展开 body 四角圆角 + 底 padding；↑/↓ 选中自动滚入视口）；`⌘1`/`↓` 进完整工具、`⌘2` 创建、`⌘3` 历史（选中行才显示 ↵ 重跑）。宽约 680；高度顶部锚定向下延展（约 64–900，≤ 屏高 70%），`resize_panel` 同步。
- **分组与折叠**：YAML `group` 控制分组标题（可折叠，记住状态）；工具卡片可 ▾/▸ 收起（默认展开，localStorage 持久化）；footer ⇅ 全部展开/收起；设置 / 向导 / 刷新也在 footer 或托盘菜单。
- **键盘导航**：打开面板自动聚焦搜索框；`↑/↓` 在工具间移动；`←/→` 在选中工具的动作间切换（搜索框输入时 `←/→` 留给文本光标，用 `Tab`/`Shift+Tab` 切动作）；`Enter` 执行当前高亮动作；`Space` 折叠/展开（搜索输入中不拦截空格）；搜索命中动作名时自动展开并高亮；`Esc` 先清空搜索再隐藏面板。
- **状态刷新**：工具列表/偏好/动作完成后通过 `tools-changed` 事件推送刷新；打开面板时刷新；另有约 45s 慢速兜底。Splash 模型目录扫描按目录 mtime 缓存，设置变更时清缓存。
- **Splash 日志**：面板 Splash 卡片在有日志时显示「日志」；设置窗口也可打开。路径形如 `/tmp/splash-<slug>.log`。CLI：`quickbar logs splash`（`--open` 打开最新一份）。

### 安装向导（推荐首次使用）

独立窗口「Quickbar 安装向导」（约 560×620）：托盘菜单「安装向导…」、Spotlight footer、设置 → **依赖 / 维护** 均可打开。首次启动若核心依赖缺失（Homebrew / Splash 未装，或没有可用模型）且 prefs 无 `wizard_completed`，会自动弹出；已装好的用户不会被打扰。完成或跳过会写入 `wizard_completed=true`；设置 → 维护可「重新运行向导」。

步骤：环境检测 → Homebrew → Splash → 可选 Node/Deno → 模型目录 → 可选 Pi → 完成。Homebrew 安装在应用内尝试非交互脚本；若需管理员密码会给出终端命令。Splash 走 `brew install incoai/tap/splash`。

### 首次使用 Splash

1. 安装 **Quickbar**（DMG / `npm run build` 产物），打开托盘应用。
2. 优先走 **安装向导**；或打开设置 → **依赖**：检测 Splash / Homebrew；未装 Splash 时点「安装 Splash」（需已装 Homebrew，否则按提示先装 [brew.sh](https://brew.sh)）。也可 CLI：`quickbar deps install splash`（实际执行 `brew install incoai/tap/splash`，第三方 tap，非 homebrew-core）。另支持 `quickbar deps install brew|node|deno`。
3. 在向导或设置窗口选择 **Splash 模型目录**（每个子目录放 `.gguf`；可选 Draft = HF hub 缓存）。
4. （可选）向导或设置窗口 **Pi 集成** →「配置 Pi」，把当前扫到的 Splash 模型写入 `~/.pi/agent/models.json` 的 `providers.splash`（其它 provider 不动；写入前备份为 `models.json.quickbar.bak`）。也可用 `PI_CODING_AGENT_DIR` 指向测试目录。CLI：`quickbar pi status` / `quickbar pi configure`。
5. 回到面板启动/切换模型。诊断：`quickbar doctor` / `quickbar doctor --json`。

**打包后的 `.app` 里 `tools/` 是只读资源**，YAML 里写死的外置盘路径对别人无效，请用设置或 CLI 覆盖：

```bash
quickbar doctor                 # Splash/brew、路径、daemon
quickbar deps status            # 仅依赖探测
quickbar deps install splash    # brew install incoai/tap/splash
quickbar deps install brew      # 官方非交互安装脚本（可能需终端手动）
quickbar deps install node      # brew install node
quickbar deps install deno      # brew install deno
quickbar pi status              # pi 二进制 + models.json / splash provider
quickbar pi configure           # 写入 providers.splash（先备份 .quickbar.bak）
quickbar config get
quickbar config set splash-models-root ~/Models/splash-local
quickbar config set splash-draft-root ~/Models/hf/hub   # 可选
quickbar config unset splash-models-root               # 恢复 env/YAML
quickbar models
```

优先级：**环境变量 > preferences.json 用户设置 > tools/splash.yaml 默认值**（支持 `~`）。设置写入数据目录的 `preferences.json`，运行中的 daemon 立即生效。

## 前端（`web/`）

面板、设置与安装向导是 **Svelte 5 + Vite** 多页面应用（无 CDN / 无重型 UI 库），构建产物写入 `web/dist/`，Tauri `frontendDist` 指向该目录；窗口 URL 为 `index.html` / `settings.html` / `wizard.html`。

```
web/
  index.html              # 面板入口
  settings.html           # 设置入口
  src/
    shared/               # tokens.css、tauri invoke 封装、类型
    panel/                # Spotlight store + SearchBar/tabs/GroupSection/ToolCard/Footer/Toast
    settings/             # 设置 store + 分页 tabs（通用/Splash/工具与目录/依赖/Pi/维护）
```

样式用 `web/src/shared/tokens.css` 统一 design tokens；组件用 scoped CSS。

```bash
npm run dev:web           # 仅 Vite（http://127.0.0.1:1420）
npm run build:web         # 产出 web/dist/
npm run check:web         # svelte-check
npm run check:ui          # 全部 scripts/check-*.mjs（需 playwright + web/dist）
```

`npm run dev` / `npm run build` 会经 Tauri `beforeDevCommand` / `beforeBuildCommand` 自动跑 Vite。

### 测试

```bash
# Rust 单元测试
cargo test --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/cli/Cargo.toml

# 前端静态 + Playwright headless（先装浏览器：npx playwright install chromium）
npm ci
npm run build:web
npm run check:ui
```

CI（`.github/workflows/build.yml`）在 `ubuntu-latest` 上跑上述检查，再在 `macos-15-intel` 上打 universal 包；GitHub Actions 使用 Node 24 runtime 的 checkout/setup-node/upload-artifact/gh-release。

## 开发运行

```bash
npm install

# 推荐：debug 运行（不打包）。Vite 监听 127.0.0.1:1420（与 tauri.devUrl 一致）
npm run dev:web
# 另开终端：
cargo build --manifest-path src-tauri/Cargo.toml --bin quickbar-app
./src-tauri/target/debug/quickbar-app

# 或一次性用已构建的 web/dist（改前端后需再 npm run build:web）：
npm run build:web
cargo build --manifest-path src-tauri/Cargo.toml --bin quickbar-app
./src-tauri/target/debug/quickbar-app

# 也可用 Tauri beforeDevCommand 一键（内部起 Vite + debug app，仍非打包）：
npm run dev
# 或
cargo run --manifest-path src-tauri/Cargo.toml --bin quickbar-app

# CLI（workspace 成员 src-tauri/cli）
npm run cli -- list
cargo run --manifest-path src-tauri/cli/Cargo.toml --bin quickbar -- list
```

### Swift 原生 UI（Phase 2 原型，`macos/`）

SwiftPM + AppKit Spotlight 原型（菜单栏 / 全局热键 / NSPanel），通过 Unix socket 连接 `quickbar-daemon`。不引入第三方 Swift 包；旧 Tauri/`web/` 仍保留。

```bash
# 构建 / 测试
swift build --package-path macos
swift test --package-path macos

# 先起 daemon（临时数据目录），再跑 Swift app
cargo build --manifest-path src-tauri/crates/quickbar-daemon/Cargo.toml
export QUICKBAR_DATA=$(mktemp -d)
export QUICKBAR_DAEMON_PATH="$PWD/src-tauri/target/debug/quickbar-daemon"
"$QUICKBAR_DAEMON_PATH" &
swift run --package-path macos Quickbar
# 用完后 kill daemon；不要长期占用全局热键
```

详见 [`docs/NATIVE_MACOS_PLAN.md`](docs/NATIVE_MACOS_PLAN.md) §2.2–§2.5 / §5 Phase 2。

## 打包

当前版本：**0.5.0**（Spotlight 主窗口：工具 / 创建 / 历史）。

```bash
# 本机架构（通常 arm64）：Vite 前端 → CLI → 嵌入 → 打 .app → ad-hoc 重签 → DMG / updater
npm run build
# → web/dist/（面板 + 设置）
# → src-tauri/target/release/bundle/macos/Quickbar.app
# → src-tauri/target/release/bundle/dmg/*.dmg

# Universal（arm64 + x86_64，需 rustup target add x86_64-apple-darwin）：
npm run build:universal
# → …/universal-apple-darwin/release/bundle/macos/Quickbar.app
# → DMG 名含 universal（如 Quickbar_0.3.2_universal.dmg）

# 仅重签/重打产物：npm run package:macos
```

CI（`macos-15-intel` x64 runner）默认打 **universal** 产物：`Quickbar-macos-universal.dmg` / `.app.zip` / `quickbar-cli-macos-universal`；`latest.json` 同时含 `darwin-aarch64` 与 `darwin-x86_64`（共用同一 updater tar.gz / 签名）。

### 首次打开（Gatekeeper）

从浏览器/网盘下载的 DMG 会带 quarantine。本发布为 **ad-hoc 签名**（非 Apple Developer ID），可能提示「无法验证开发者」，但不应再报「安装包已损坏」。

- 推荐：在 Finder 中 **右键 → 打开** `Quickbar.app`（或拖到「应用程序」后再右键打开），确认一次即可。
- 或清除隔离属性后双击打开：

```bash
xattr -dr com.apple.quarantine /Applications/Quickbar.app
```

安装 DMG 后，可把 CLI 链到 PATH：

```bash
ln -sf /Applications/Quickbar.app/Contents/MacOS/quickbar-cli ~/.local/bin/quickbar
```

Bundle id：`com.quickbar.desktop`。偏好目录名仍为 `com.quickbar.app`。

### 自动更新

应用内置 `tauri-plugin-updater`，启动后静默检查；托盘「检查更新」与面板页脚可手动检查/安装。  
更新清单：`https://github.com/amorwilliams/quickbar/releases/latest/download/latest.json`。

本地签名构建（**私钥勿提交**）：

```bash
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.config/quickbar/updater.key)"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""   # 若密钥无密码
npm run build
# → 已重签的 .app + DMG + Quickbar.app.tar.gz + .sig
```

生成 `latest.json`：

```bash
npm run generate-latest-json -- \
  --version 0.3.2 \
  --notes "..." \
  --platform darwin-aarch64 \
  --url https://github.com/amorwilliams/quickbar/releases/download/v0.3.2/Quickbar.app.tar.gz \
  --signature-file src-tauri/target/release/bundle/macos/Quickbar.app.tar.gz.sig \
  --out dist/latest.json
```

### CI（GitHub Actions）

`.github/workflows/build.yml`：先在 **`ubuntu-latest`** 跑 `cargo test` + `npm run check:ui`（Playwright），再在 GitHub-hosted **`macos-15-intel`（x64）** 构建 **universal**（同时安装 `aarch64-apple-darwin` 与 `x86_64-apple-darwin`，`tauri build --target universal-apple-darwin`；避开 arm64 runner 容量排队失败）：

- 触发：`push`/`PR` 到 `main`、`workflow_dispatch`；推送 `v*` tag 时附带创建 GitHub Release
- Secrets：`TAURI_SIGNING_PRIVATE_KEY`（必填打 tag 发版）、可选 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
- 产物：`Quickbar-macos-universal.dmg` / `.app.zip`、`quickbar-cli-macos-universal`、`Quickbar.app.tar.gz` + `.sig`、`latest.json`（tag，双平台条目）
- 非 tag 构建可在 Actions Artifacts 下载；Release 页可下发同样文件
- 锁文件：workspace 共用 `src-tauri/Cargo.lock`（已提交）

本地等价：

```bash
npm ci
rustup target add aarch64-apple-darwin x86_64-apple-darwin
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.config/quickbar/updater.key)"
npm run build:universal   # 或仅本机：npm run build
```

下载：优先 `Quickbar-macos-universal.dmg`（Apple silicon 与 Intel Mac 通用）。

## CLI

| 命令 | 作用 |
|---|---|
| `list` / `search` / `suggest` / `status` / `models` / `run` | 查询、SearchIndex 检索、AI 建议与执行 |
| `pin` / `unpin` / `move` | 收藏顺序 |
| `stats` / `stats --clear` | 常用度 |
| `prefs` | 数据目录（不需 daemon） |
| `config get\|set\|unset` | Splash 模型/draft 目录（立即生效） |
| `doctor` | 依赖 + 路径 + daemon 诊断（`--json`） |
| `deps status` / `deps install splash` | 探测 / 经 Homebrew 安装 Splash |
| `pi status` / `pi configure` | 检测 pi / 把 Splash 模型写入 models.json |
| `autostart status\|on\|off` | 开机自启（默认关） |
| `daemon` | 打印 socket 路径与 pid |
| `logs splash` / `logs splash --open` | 列出/打开 `/tmp/splash-*.log`（不需 daemon） |
| `new <name> --runtime bash\|node\|deno` | 脚手架：在 `~/.quickbar/tools/<name>/` 生成脚本插件（不需 daemon） |
| `new --list-templates` | 列出脚本模板 |
| `ai-guide` / `schema` | AI/agent 工具开发上下文与 JSON Schema（不需 daemon） |
| `validate <path>` | 校验 tool.yaml / 工具目录（有 error 时 exit ≠ 0） |
| `test <path> [action]` | 不安装、直接按目录跑脚本（`--all-actions` / `--yes`） |
| `install <path> [--dir home\|data\|<path>]` | 先 validate，再安装到扩展目录并 reload |
| `uninstall <id>` | 仅移除 home/data 扩展（保护 builtin）；先备份 |
| `audit [--limit N]` / `audit --query Q [--since UNIX]` / `audit clear` | 查/语义搜/清动作审计（`audit.jsonl`） |
| `metrics` | daemon 指标（uptime、动作计数、日志路径） |
| `permissions` | 各工具 runtime 与声明权限 |

```bash
quickbar new my-tool --runtime bash
quickbar new my-node --runtime node
quickbar new my-deno --runtime deno
quickbar new demo --runtime bash --dir "$QUICKBAR_DATA/tools"   # 写到数据目录 tools
quickbar new my-tool --runtime bash --force                     # 覆盖已存在目录
quickbar run my-tool run --yes
```

`new` 默认写到 `QUICKBAR_USER_TOOLS` 或 `~/.quickbar/tools`（家目录最高优先级）；`--dir` 可改父目录。非法 name / 已存在目录会报错（除非 `--force`）。若 daemon 在跑会调用 `reload`；支持 `--json`。

### Spotlight「创建工具」窗口

应用内 **不内置模型推理**；通过 **ToolGenerationProvider** 抽象调用外部 agent（首个 provider：`pi` + Splash）。

- 入口：托盘菜单「创建工具…」、面板标题栏 ⊕、全局快捷键默认 `Cmd/Ctrl+Shift+K`（设置里可改；冲突软失败）
- 窗口 label `creator`：居中悬浮、无传统标题栏、Esc 关闭；草稿保存在数据目录 `drafts/`，关闭窗口不中断生成
- 流程：描述需求 → pi 在草稿目录写 `tool.yaml` + 脚本（`--tools read,write,edit`，加载 skill / 内嵌规范）→ 自动 validate → 预览 / 测试 / 安装到 `~/.quickbar/tools`
- Provider 可扩展（splash-http / codex / …）；第一版仅启用 `pi`
- 生成提示词模板在仓库 [`prompts/`](prompts/)（随 app 打进 `Resources/prompts/`）；运行时拼装后写入草稿 `drafts/<id>/prompt.md`（0600），再以 `--append-system-prompt <file>` 传给 pi。**不**支持用户目录覆盖提示词（升级随版本更新）

本地 debug：`npm run dev:web` + `cargo run --manifest-path src-tauri/Cargo.toml`（或 `target/debug/quickbar-app`）。

### AI / agent 生成工具工作流

Quickbar **不内置 AI**；给 pi 等外部 agent 用 CLI 接口写工具，或用上方 Spotlight 窗口。完整约定见 [`skills/quickbar-tool-maker/SKILL.md`](skills/quickbar-tool-maker/SKILL.md) 与 [`docs/AI_TOOL_AUTHORING.md`](docs/AI_TOOL_AUTHORING.md)。

```bash
quickbar ai-guide --json          # schema / 协议 / runtime / 目录优先级 / 当前工具与加载错误
quickbar schema --json
# 在 mktemp 目录写 tool.yaml + 脚本（不要把脚本内嵌进 YAML）
quickbar validate /tmp/my-tool --json
quickbar test /tmp/my-tool --json                 # 默认第一个非 confirm 动作
quickbar install /tmp/my-tool --dir home --json   # 校验失败拒绝；同名 --force 会备份到 .quickbar-backup/
quickbar run my-tool run --json
quickbar uninstall my-tool --json                 # 不能删 builtin
```

`list --json` / `doctor` 会带上每个工具的 `source`（builtin/data/home/override）以及 `loadErrors`（无效 YAML 不再静默丢失）。危险 Deno 权限或 `confirm: true` 动作需用户确认后再 `--yes` 执行。

`doctor` 额外打印 `data_dir`、prefs、`splash_log[*]`。设置窗口 **诊断/维护** 可打开目录、导出诊断 txt、重置偏好。

全局：`--json`、`--data-dir`、`--no-spawn`。

## 自组织 / Splash / 测试工具

见既有 M3 规则（收藏 → 常用度半衰期 → 状态提醒）。面板按 `group` 分组（组序随工具排序首次出现上浮，「其他」置底）；打开期间**冻结卡片顺序**（点动作不跳位），关闭再开或 pin/move/工具集合变化后按 daemon 排序重排。设置窗口按「通用 / Splash / 工具与目录 / 依赖 / Pi / 维护」分页。  
Splash：内置 `tools/splash.yaml` + 动态扫模型（mtime 缓存）；用户可在家目录/数据目录 tools 覆盖。`system` / `links` / `test` 已移出内置包，放 `~/.quickbar/tools`（或从 `tools/examples` 复制）。

### Splash 新旧模型名

主名：`local/<slug>`（如 `local/qwen4-35b-a3b`）。  
`tools/splash.yaml` 的 `served_aliases` 会在 `splash serve` 时附加 `--served-model-name`（不加 `--announce-served-name`），使 `/v1/models` 同时提供旧别名（`local/qwen4`、`local/qwen38`）。面板/状态仍以主名为准。

### Splash 闲置释放权重（休眠）

Splash 默认 `--idle-release 10m`：闲置约 10 分钟后解除权重驻留、释放内存，但进程与 `/v1/models` 仍在；也可用 `POST /v1/memory/release` 立刻释放。Quickbar 读 `/status.weights`（`released` 且非 `restoring`）后仍判为 **running**，展示为「已休眠」/空心黄点，并带 `weights_released: true`；下次请求会自动恢复权重。
