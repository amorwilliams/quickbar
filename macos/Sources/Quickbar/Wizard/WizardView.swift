import QuickbarKit
import SwiftUI

struct WizardRootView: View {
    @ObservedObject var model: WizardViewModel

    var body: some View {
        VStack(spacing: 0) {
            header
            stepBar
            Divider().overlay(SettingsTheme.divider)
            ScrollView {
                panel
                    .padding(.horizontal, 26)
                    .padding(.vertical, 20)
                    .frame(maxWidth: SettingsTheme.contentMaxWidth)
                    .frame(maxWidth: .infinity)
            }
            Divider().overlay(SettingsTheme.divider)
            footer
        }
        .frame(minWidth: 660, minHeight: 540)
        .background(Color(nsColor: SettingsTheme.windowBackground))
        .animation(.easeInOut(duration: 0.16), value: model.stepIndex)
    }

    // MARK: - Header

    private var header: some View {
        HStack(spacing: 12) {
            SettingsIconTile(systemName: "bolt.fill", style: .blue, size: 38, symbolSize: 17)
            VStack(alignment: .leading, spacing: 2) {
                Text("安装向导")
                    .font(.system(size: 19, weight: .bold))
                Text("检测并安装运行依赖 · 可随时关闭稍后继续")
                    .font(.system(size: 12))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
            }
            Spacer(minLength: 12)
            Button("跳过并完成") {
                Task { await model.finish(markCompleted: true) }
            }
            .buttonStyle(SettingsSecondaryButtonStyle())
            .disabled(model.busy)
        }
        .padding(.horizontal, 26)
        .padding(.top, 14)
        .padding(.bottom, 14)
    }

    // MARK: - Step bar

    private var stepBar: some View {
        HStack(spacing: 0) {
            ForEach(Array(WizardStepId.ordered.enumerated()), id: \.element.id) { idx, step in
                let isCurrent = idx == model.stepIndex
                let isDone = idx < model.stepIndex
                Button {
                    model.goTo(step)
                } label: {
                    VStack(spacing: 5) {
                        ZStack {
                            Circle()
                                .fill(isCurrent ? Color.accentColor : (isDone ? Color.accentColor.opacity(0.18) : Color.primary.opacity(0.08)))
                                .frame(width: 24, height: 24)
                            if isDone {
                                Image(systemName: "checkmark")
                                    .font(.system(size: 10, weight: .bold))
                                    .foregroundStyle(Color.accentColor)
                            } else {
                                Text("\(idx + 1)")
                                    .font(.system(size: 11, weight: .semibold, design: .rounded))
                                    .foregroundStyle(isCurrent ? Color.white : SettingsTheme.secondaryLabel)
                            }
                        }
                        Text(step.label)
                            .font(.system(size: 11, weight: isCurrent ? .semibold : .regular))
                            .foregroundStyle(isCurrent ? Color.primary : SettingsTheme.secondaryLabel)
                            .lineLimit(1)
                        if step.optional {
                            Text("可选")
                                .font(.system(size: 9))
                                .foregroundStyle(SettingsTheme.secondaryLabel.opacity(0.75))
                        } else {
                            Text(" ")
                                .font(.system(size: 9))
                        }
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 6)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(model.busy)
            }
        }
        .padding(.horizontal, 22)
        .padding(.bottom, 12)
    }

    // MARK: - Panels

    @ViewBuilder
    private var panel: some View {
        switch model.step {
        case .detect: detectPanel
        case .brew: brewPanel
        case .splash: splashPanel
        case .runtimes: runtimesPanel
        case .models: modelsPanel
        case .pi: piPanel
        case .done: donePanel
        }
    }

    private var stepTitle: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(model.step.label)
                .font(.system(size: 17, weight: .semibold))
            Text(stepSubtitle)
                .font(.system(size: 12))
                .foregroundStyle(SettingsTheme.secondaryLabel)
        }
    }

    private var stepSubtitle: String {
        switch model.step {
        case .detect: return "自动检测本机平台与依赖状态，可随时重新检测。"
        case .brew: return "Homebrew 用于安装 Splash 和其他命令行依赖。"
        case .splash: return "Splash 提供本地模型推理与模型启停能力。"
        case .runtimes: return "Node 与 Deno 供脚本型工具使用；可以稍后再装。"
        case .models: return "选择本地模型与草稿目录，供 Splash 工具使用。"
        case .pi: return "pi 用于 AI 建议与创建工具；可选配置。"
        case .done: return "可以开始使用 Quickbar，设置可随时从菜单栏打开。"
        }
    }

    private var detectPanel: some View {
        VStack(alignment: .leading, spacing: 18) {
            stepTitle
            if let deps = model.status?.deps {
                SettingsSection(title: "环境") {
                    SettingsRow(icon: "desktopcomputer", style: .blueGray,
                                title: "平台",
                                subtitle: "\(deps.platform.os) / \(deps.platform.arch)\(deps.platform.osVersion.map { " · \($0)" } ?? "")",
                                showDivider: true) {
                        Image(systemName: "checkmark.circle.fill")
                            .foregroundStyle(Color.green)
                            .font(.system(size: 16))
                    }
                    probeRow("Homebrew", icon: "mug.fill", style: .orange, probe: deps.brew, divider: true)
                    probeRow("Splash", icon: "drop.fill", style: .purple, probe: deps.splash, divider: true)
                    probeRow("Node", icon: "chevron.left.forwardslash.chevron.right", style: .green, probe: deps.node, divider: true)
                    probeRow("Deno", icon: "hare.fill", style: .cyan, probe: deps.deno, divider: false)
                }
                SettingsSection(title: "命令行工具") {
                    SettingsRow(
                        icon: "terminal.fill",
                        style: .blueGray,
                        title: "快捷命令 quickbar",
                        subtitle: model.cliStatus.summary,
                        showDivider: false
                    ) {
                        if model.cliBusy {
                            ProgressView().controlSize(.small)
                        } else if model.cliStatus.installed {
                            Image(systemName: "checkmark.circle.fill")
                                .foregroundStyle(Color.green)
                                .font(.system(size: 16))
                        } else {
                            Button("安装") {
                                Task { await model.installCLI() }
                            }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                            .disabled(model.cliBusy)
                        }
                    }
                }
                HStack {
                    Button {
                        Task { await model.refresh() }
                    } label: {
                        Label("重新检测", systemImage: "arrow.clockwise")
                    }
                    .buttonStyle(SettingsSecondaryButtonStyle())
                    .disabled(model.busy)
                    Spacer()
                }
            } else {
                SettingsCard {
                    HStack(spacing: 10) {
                        ProgressView().controlSize(.small)
                        Text("正在检测本机环境…")
                            .font(.system(size: 13))
                            .foregroundStyle(SettingsTheme.secondaryLabel)
                        Spacer()
                    }
                    .padding(14)
                }
            }
        }
    }

    private var brewPanel: some View {
        VStack(alignment: .leading, spacing: 18) {
            stepTitle
            if let deps = model.status?.deps {
                SettingsSection(title: "Homebrew") {
                    probeRow("Homebrew", icon: "mug.fill", style: .orange, probe: deps.brew, divider: !deps.brew.found)
                    if !deps.brew.found {
                        VStack(alignment: .leading, spacing: 10) {
                            Text("请先在终端安装 Homebrew，再回来继续。")
                                .font(.system(size: 12))
                                .foregroundStyle(SettingsTheme.secondaryLabel)
                            SettingsMonoBlock(text: deps.brewInstallCmd, maxHeight: 70)
                            HStack(spacing: 6) {
                                Image(systemName: "link")
                                    .font(.system(size: 11))
                                    .foregroundStyle(SettingsTheme.secondaryLabel)
                                Text(deps.brewInstallUrl)
                                    .font(.system(size: 11, design: .monospaced))
                                    .foregroundStyle(SettingsTheme.secondaryLabel)
                                    .textSelection(.enabled)
                            }
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 12)
                    }
                }
            } else {
                loadingCard
            }
        }
    }

    private var splashPanel: some View {
        VStack(alignment: .leading, spacing: 18) {
            stepTitle
            if let deps = model.status?.deps {
                SettingsSection(title: "Splash") {
                    probeRow("Splash", icon: "drop.fill", style: .purple, probe: deps.splash, divider: false)
                }
                HStack {
                    if deps.splash.found {
                        Label("已安装 Splash", systemImage: "checkmark.circle.fill")
                            .font(.system(size: 12))
                            .foregroundStyle(SettingsTheme.secondaryLabel)
                    } else {
                        Button {
                            Task { await model.install("splash") }
                        } label: {
                            Label(model.busy ? "安装中…" : "安装 Splash", systemImage: "arrow.down.circle.fill")
                        }
                        .buttonStyle(SettingsPrimaryButtonStyle())
                        .disabled(model.busy || !deps.brew.found || !deps.platform.splashBrewSupported)
                    }
                    Spacer()
                }
                if !deps.platform.splashBrewSupported, let blocker = deps.platform.splashBrewBlocker {
                    Text(blocker)
                        .font(.system(size: 11))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                }
                if !model.installOutput.isEmpty {
                    SettingsSection(title: "安装输出") {
                        SettingsMonoBlock(text: model.installOutput, maxHeight: 150)
                            .padding(10)
                    }
                }
            } else {
                loadingCard
            }
        }
    }

    private var runtimesPanel: some View {
        VStack(alignment: .leading, spacing: 18) {
            stepTitle
            if let deps = model.status?.deps {
                SettingsSection(title: "运行时（可选）") {
                    runtimeRow("Node", icon: "chevron.left.forwardslash.chevron.right", style: .green, probe: deps.node, package: "node", divider: true)
                    runtimeRow("Deno", icon: "hare.fill", style: .cyan, probe: deps.deno, package: "deno", divider: false)
                }
                if !model.installOutput.isEmpty {
                    SettingsSection(title: "安装输出") {
                        SettingsMonoBlock(text: model.installOutput, maxHeight: 130)
                            .padding(10)
                    }
                }
            } else {
                loadingCard
            }
        }
    }

    private var modelsPanel: some View {
        VStack(alignment: .leading, spacing: 18) {
            stepTitle
            if let status = model.status {
                SettingsSection(title: "目录") {
                    SettingsRow(icon: "folder.fill", style: .blue,
                                title: "Splash 模型目录",
                                subtitle: status.modelsRoot ?? "（未设置）",
                                showDivider: true) {
                        Button("选择…") { Task { await model.pickModels() } }
                            .buttonStyle(SettingsSecondaryButtonStyle())
                            .disabled(model.busy)
                    }
                    SettingsRow(icon: "doc.text.fill", style: .teal,
                                title: "Draft 目录",
                                subtitle: status.draftRoot ?? "（未设置）",
                                showDivider: false) {
                        Button("选择…") { Task { await model.pickDraft() } }
                            .buttonStyle(SettingsSecondaryButtonStyle())
                            .disabled(model.busy)
                    }
                }
                SettingsSection(title: "扫描结果") {
                    SettingsRow(icon: "sparkles", style: .purple,
                                title: "已扫描 \(status.modelsCount) 个模型",
                                subtitle: status.modelsError ?? (status.modelNames.isEmpty ? "未发现模型文件" : status.modelNames.prefix(4).joined(separator: " · ")),
                                showDivider: false) {
                        Image(systemName: status.modelsError == nil ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                            .foregroundStyle(status.modelsError == nil ? Color.green : Color.orange)
                            .font(.system(size: 16))
                    }
                }
            } else {
                loadingCard
            }
        }
    }

    private var piPanel: some View {
        VStack(alignment: .leading, spacing: 18) {
            stepTitle
            if let pi = model.status?.pi {
                let fmt = SettingsLogic.formatProbe(pi.pi, missing: "未检测到 pi")
                SettingsSection(title: "Pi（可选）") {
                    SettingsRow(icon: "cpu", style: .indigo,
                                title: "pi",
                                subtitle: "\(fmt.text) · \(pi.modelsPath)",
                                showDivider: true) {
                        Image(systemName: fmt.ok ? "checkmark.circle.fill" : "xmark.circle.fill")
                            .foregroundStyle(fmt.ok ? Color.green : SettingsTheme.secondaryLabel)
                            .font(.system(size: 16))
                    }
                    SettingsRow(icon: "wand.and.stars", style: .purple,
                                title: "Splash provider",
                                subtitle: pi.splashConfigured ? "已配置 · \(pi.splashModelCount) 个模型" : "尚未配置",
                                showDivider: false) {
                        if pi.splashConfigured {
                            Image(systemName: "checkmark.circle.fill")
                                .foregroundStyle(Color.green)
                                .font(.system(size: 16))
                        } else {
                            Button {
                                Task { await model.configurePi() }
                            } label: {
                                Text(model.busy ? "配置中…" : "配置 Pi")
                            }
                            .buttonStyle(SettingsPrimaryButtonStyle())
                            .disabled(model.busy)
                        }
                    }
                }
                if !model.note.isEmpty, model.step == .pi {
                    Text(model.note)
                        .font(.system(size: 11))
                        .foregroundStyle(model.noteError ? Color.red : SettingsTheme.secondaryLabel)
                }
            } else {
                loadingCard
            }
        }
    }

    private var donePanel: some View {
        VStack(alignment: .leading, spacing: 18) {
            VStack(spacing: 10) {
                Image(systemName: "checkmark.circle.fill")
                    .font(.system(size: 42))
                    .foregroundStyle(Color.green)
                Text("Quickbar 已就绪")
                    .font(.system(size: 18, weight: .semibold))
                Text(stepSubtitle)
                    .font(.system(size: 12))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
                    .multilineTextAlignment(.center)
            }
            .frame(maxWidth: .infinity)
            .padding(.top, 10)

            if let status = model.status {
                SettingsSection(title: "概览") {
                    SettingsRow(icon: "desktopcomputer", style: .blueGray,
                                title: "平台",
                                subtitle: "\(status.deps.platform.os) / \(status.deps.platform.arch)",
                                showDivider: true) { EmptyView() }
                    SettingsRow(icon: "drop.fill", style: .purple,
                                title: "Splash",
                                subtitle: SettingsLogic.formatProbe(status.deps.splash, missing: "未安装").text,
                                showDivider: true) { EmptyView() }
                    SettingsRow(icon: "folder.fill", style: .blue,
                                title: "模型目录",
                                subtitle: status.modelsRoot ?? "（未设置） · \(status.modelsCount) 个模型",
                                showDivider: true) { EmptyView() }
                    SettingsRow(icon: "terminal.fill", style: .blueGray,
                                title: "命令行工具",
                                subtitle: model.cliStatus.summary,
                                showDivider: false) { EmptyView() }
                }
            }
            HStack {
                Spacer()
                Button {
                    Task { await model.finish(markCompleted: true) }
                } label: {
                    Text("完成")
                        .frame(minWidth: 52)
                }
                .buttonStyle(SettingsPrimaryButtonStyle())
                .disabled(model.busy)
            }
        }
    }

    private var loadingCard: some View {
        SettingsCard {
            HStack(spacing: 10) {
                ProgressView().controlSize(.small)
                Text("正在检测…")
                    .font(.system(size: 13))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
                Spacer()
            }
            .padding(14)
        }
    }

    // MARK: - Footer

    private var footer: some View {
        HStack(spacing: 10) {
            Text(model.note.isEmpty ? (model.busyLabel.isEmpty ? " " : model.busyLabel) : model.note)
                .font(.system(size: 11))
                .foregroundStyle(model.noteError ? Color.red : SettingsTheme.secondaryLabel)
                .lineLimit(2)
            Spacer()
            Button("上一步") { model.go(-1) }
                .buttonStyle(SettingsSecondaryButtonStyle())
                .disabled(model.busy || model.stepIndex == 0)
            if model.step == .done {
                Button {
                    Task { await model.finish(markCompleted: true) }
                } label: {
                    Text("完成")
                        .frame(minWidth: 52)
                }
                .buttonStyle(SettingsPrimaryButtonStyle())
                .disabled(model.busy)
                .keyboardShortcut(.defaultAction)
            } else {
                Button {
                    model.go(1)
                } label: {
                    Text(model.step.optional ? "跳过" : "下一步")
                        .frame(minWidth: 52)
                }
                .buttonStyle(SettingsPrimaryButtonStyle())
                .disabled(model.busy)
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(.horizontal, 26)
        .padding(.vertical, 14)
    }

    // MARK: - Row helpers

    private func probeRow(_ title: String, icon: String, style: SettingsIconStyle, probe: BinaryProbe, divider: Bool) -> some View {
        let fmt = SettingsLogic.formatProbe(probe, missing: "未安装")
        return SettingsRow(icon: icon, style: style, title: title, subtitle: fmt.text, showDivider: divider) {
            Image(systemName: fmt.ok ? "checkmark.circle.fill" : "xmark.circle.fill")
                .foregroundStyle(fmt.ok ? Color.green : SettingsTheme.secondaryLabel)
                .font(.system(size: 16))
        }
    }

    private func runtimeRow(_ title: String, icon: String, style: SettingsIconStyle, probe: BinaryProbe, package: String, divider: Bool) -> some View {
        let fmt = SettingsLogic.formatProbe(probe, missing: "未安装")
        return SettingsRow(icon: icon, style: style, title: title, subtitle: fmt.text, showDivider: divider) {
            if fmt.ok {
                Text("已安装")
                    .font(.system(size: 12))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
            } else {
                Button("安装 \(title)") {
                    Task { await model.install(package) }
                }
                .buttonStyle(SettingsSecondaryButtonStyle())
                .disabled(model.busy)
            }
        }
    }
}
