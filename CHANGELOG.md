# Changelog

## 0.3.1

0.3.0 之后的体验与发布修补：

- **安装向导**：首次依赖 onboarding wizard（探测 / 安装 brew·splash·node·deno，完成引导）。
- **扁平圆角 UI**：面板与设置改为克制的 flat indigo 视觉，配合轻量 transition。
- **面板布局**：`#app` 真实高度与列表滚动；footer 贴底，收起时窗口高度跟着收缩、无底部空白。
- **全部展开/收起**：titlebar 开关同时作用于工具卡片与分组折叠状态。
- **展开动画**：去掉 `grid-template-rows` 高度过渡，布局高度瞬时落地并由下一帧 resize；仅保留 ≤120ms opacity/translateY，避免裁切与二次跳动。
- **CI / 测试**：`cargo test` + Playwright `check:ui` 覆盖向导、面板 UX、footer/展开等回归。

## 0.3.0

本批面向面板体验与可维护性的大版本：

- **Svelte UI**：面板与设置改为 Svelte 5 + Vite 多页前端，design tokens + 组件化，替代静态 HTML/CSS/JS 补丁叠层。
- **图标系统**：统一 lucide 风格线性 SVG；内置工具（splash / system / links / test）SVG 图标；品牌 2×2 logo。
- **脚本插件**：`type: script` 支持 bash / node / deno；`quickbar new` 脚手架。
- **默认工具 seed**：test / system / links 脚本化；`.quickbar-seed.json` 按 hash 升级未改动副本，遗留 emoji seed 备份后迁移。
- **设置**：分类 tabs（通用 / Splash / 工具与目录 / 依赖 / Pi / 维护）。
- **面板 UX**：折叠卡片与分组、细滚动条、自适应高度、动作级键盘导航、全局热键、会话内冻结排序。
- **Splash**：模型目录可配置、休眠状态、served 别名、Pi 自动配置、依赖检测/安装。
- **可观测性**：审计 / 权限 / 日志 / 指标。
- **CI**：universal macOS 构建、Node 24 Actions、`cargo test` + Playwright `check:ui`。

## 0.2.5

此前稳定基线（daemon + CLI socket、内置 Splash、托盘面板）。
