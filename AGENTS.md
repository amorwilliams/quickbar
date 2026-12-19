动手前先读 `docs/DEV_WORKFLOW.md`；本地构建只用 `--local` 或 `dev-build.sh`

# Quickbar agents

- 本地打包：`./scripts/package-macos.sh --local`，然后 `open -g build/macos/Quickbar.app`。不要跑无参数的 universal/`dist` 打包。
- 共享编译缓存：`./scripts/dev-build.sh --rust-only|--swift-only|--all`。
- 真机验证：`./scripts/dev-run.sh`。禁止 `pkill -x Quickbar`。
- 截图和日志写到 `/tmp/**`，不要提交。
- CI 是事后校验，不要等 CI 再继续改代码。
