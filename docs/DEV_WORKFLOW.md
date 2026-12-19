# 本地开发 / 构建

命令优先。CI 只做事后校验，不要等 CI 再继续干活。

## 快路径（打包本机 .app）

```bash
./scripts/package-macos.sh --local          # ≈28s 热构建；只本机架构，跳过 dist/
open -g build/macos/Quickbar.app
```

不要用无参数的 `./scripts/package-macos.sh`（universal + dist，约 4 分钟）。

新 worktree 要复用本机缓存时，先编再打包（`package-macos.sh` 默认路径仍是仓库内 `rust/target` 与 `macos/.build`，与 CI 相同；只有调用方已设置下面两个变量时才沿用）：

```bash
./scripts/dev-build.sh --all
CARGO_TARGET_DIR="${QUICKBAR_BUILD_CACHE:-$HOME/.cache/quickbar}/cargo-target" \
SWIFT_SCRATCH="${QUICKBAR_BUILD_CACHE:-$HOME/.cache/quickbar}/swift-build" \
  ./scripts/package-macos.sh --local
```

## 单端编译（共享缓存）

```bash
./scripts/dev-build.sh --swift-only    # 只改了 Swift
./scripts/dev-build.sh --rust-only     # 只改了 Rust
./scripts/dev-build.sh --all
```

默认缓存：`$HOME/.cache/quickbar/{cargo-target,swift-build}`，可用 `QUICKBAR_BUILD_CACHE` 覆盖，首次自动创建。两个构建同时跑会因 cargo / SwiftPM 锁排队。

## 测试

```bash
cargo test -p quickbar-core <module>           # 例：cargo test -p quickbar-core paths
swift test --package-path macos --filter <Suite>
# 提交前全量：
cargo test --manifest-path rust/Cargo.toml --workspace
swift test --package-path macos
```

## 真机验证（不影响正在用的正式版）

```bash
./scripts/dev-run.sh                   # 临时 QUICKBAR_DATA + QUICKBAR_ALLOW_MULTI=1，退出自动清理
./scripts/dev-run.sh --keep            # 保留数据目录并打印清理命令
./scripts/dev-run.sh --app build/macos/Quickbar.app
```

禁止 `pkill -x Quickbar`（会杀掉主人正在用的正式版）。只停 `dev-run.sh` 打印的 PID。

## 截图 / 日志

放到 `/tmp/**`，不进仓库（`docs/screenshots/` 已 gitignore）。
