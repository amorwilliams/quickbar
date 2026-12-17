import QuickbarKit
import SwiftUI

struct WizardRootView: View {
    @ObservedObject var model: WizardViewModel

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            steps
            Divider()
            ScrollView {
                panel
                    .padding(16)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            Divider()
            footer
        }
        .frame(minWidth: 640, minHeight: 480)
        .background(Color(nsColor: .windowBackgroundColor))
    }

    private var header: some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text("Quickbar 安装向导")
                    .font(.system(size: 14, weight: .semibold))
                Text("检测并安装运行依赖 · 可随时关闭稍后继续")
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Button("跳过并完成") {
                Task { await model.finish(markCompleted: true) }
            }
            .disabled(model.busy)
        }
        .padding(12)
    }

    private var steps: some View {
        HStack(spacing: 4) {
            ForEach(Array(WizardStepId.ordered.enumerated()), id: \.element.id) { idx, step in
                Button {
                    model.goTo(step)
                } label: {
                    HStack(spacing: 4) {
                        Text("\(idx + 1)")
                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                            .frame(width: 16, height: 16)
                            .background(idx <= model.stepIndex ? Color.accentColor.opacity(0.25) : Color.secondary.opacity(0.12))
                            .clipShape(Circle())
                        Text(step.label)
                            .font(.system(size: 11))
                        if step.optional {
                            Text("可选").font(.system(size: 9)).foregroundStyle(.secondary)
                        }
                    }
                    .padding(.horizontal, 6)
                    .padding(.vertical, 4)
                    .background(model.stepIndex == idx ? Color.accentColor.opacity(0.12) : Color.clear)
                    .cornerRadius(6)
                }
                .buttonStyle(.plain)
                .disabled(model.busy)
            }
            Spacer()
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
    }

    @ViewBuilder
    private var panel: some View {
        switch model.step {
        case .detect:
            VStack(alignment: .leading, spacing: 10) {
                Text("环境检测").font(.headline)
                Text("自动检测本机平台与依赖状态，可随时重新检测。")
                    .font(.system(size: 11)).foregroundStyle(.secondary)
                if let deps = model.status?.deps {
                    row("平台", "\(deps.platform.os) / \(deps.platform.arch)\(deps.platform.osVersion.map { " · \($0)" } ?? "")")
                    probe("Homebrew", deps.brew)
                    probe("Splash", deps.splash)
                    probe("Node", deps.node)
                    probe("Deno", deps.deno)
                }
                Button("重新检测") { Task { await model.refresh() } }.disabled(model.busy)
            }
        case .brew:
            VStack(alignment: .leading, spacing: 10) {
                Text("Homebrew").font(.headline)
                if let brew = model.status?.deps.brew {
                    probe("状态", brew)
                    if !brew.found {
                        Text(model.status?.deps.brewInstallUrl ?? "https://brew.sh")
                            .font(.system(size: 11, design: .monospaced))
                        Text("请先在终端安装 Homebrew，再回来继续。")
                            .font(.system(size: 11)).foregroundStyle(.secondary)
                    }
                }
            }
        case .splash:
            VStack(alignment: .leading, spacing: 10) {
                Text("Splash").font(.headline)
                if let deps = model.status?.deps {
                    probe("Splash", deps.splash)
                    Button(deps.splash.found ? "已安装" : "安装 Splash") {
                        Task { await model.install("splash") }
                    }
                    .disabled(model.busy || deps.splash.found || !deps.brew.found || !deps.platform.splashBrewSupported)
                }
                if !model.installOutput.isEmpty {
                    Text(model.installOutput).font(.system(size: 10, design: .monospaced))
                }
            }
        case .runtimes:
            VStack(alignment: .leading, spacing: 10) {
                Text("运行时（可选）").font(.headline)
                if let deps = model.status?.deps {
                    probe("Node", deps.node)
                    probe("Deno", deps.deno)
                    HStack {
                        Button("安装 Node") { Task { await model.install("node") } }
                            .disabled(model.busy || deps.node.found)
                        Button("安装 Deno") { Task { await model.install("deno") } }
                            .disabled(model.busy || deps.deno.found)
                    }
                }
            }
        case .models:
            VStack(alignment: .leading, spacing: 10) {
                Text("模型目录").font(.headline)
                Text(model.status?.modelsRoot ?? "（未设置）")
                    .font(.system(size: 11, design: .monospaced))
                Text("已扫描 \(model.status?.modelsCount ?? 0) 个模型")
                    .font(.system(size: 11)).foregroundStyle(.secondary)
                if let err = model.status?.modelsError {
                    Text(err).foregroundStyle(.red).font(.system(size: 11))
                }
                HStack {
                    Button("选择模型目录…") { Task { await model.pickModels() } }
                    Button("选择 draft…") { Task { await model.pickDraft() } }
                }
                .disabled(model.busy)
            }
        case .pi:
            VStack(alignment: .leading, spacing: 10) {
                Text("Pi（可选）").font(.headline)
                if let pi = model.status?.pi {
                    let fmt = SettingsLogic.formatProbe(pi.pi, missing: "未检测到 pi")
                    Text(fmt.text)
                    Text(pi.modelsPath).font(.system(size: 11, design: .monospaced))
                    Text(pi.splashConfigured ? "Splash provider 已配置" : "尚未配置")
                        .font(.system(size: 11)).foregroundStyle(.secondary)
                }
                Button("配置 Pi") { Task { await model.configurePi() } }.disabled(model.busy)
            }
        case .done:
            VStack(alignment: .leading, spacing: 10) {
                Text("完成").font(.headline)
                Text("可以开始使用 Quickbar。设置可随时从菜单栏打开。")
                    .font(.system(size: 11)).foregroundStyle(.secondary)
                Button("完成") { Task { await model.finish(markCompleted: true) } }
                    .disabled(model.busy)
            }
        }
    }

    private var footer: some View {
        HStack {
            Text(model.note.isEmpty ? (model.busyLabel.isEmpty ? " " : model.busyLabel) : model.note)
                .font(.system(size: 11))
                .foregroundStyle(model.noteError ? Color.red : Color.secondary)
            Spacer()
            Button("上一步") { model.go(-1) }
                .disabled(model.busy || model.stepIndex == 0)
            if model.step == .done {
                Button("完成") { Task { await model.finish(markCompleted: true) } }
                    .disabled(model.busy)
                    .keyboardShortcut(.defaultAction)
            } else {
                Button(model.step.optional ? "跳过" : "下一步") { model.go(1) }
                    .disabled(model.busy)
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(12)
    }

    private func row(_ title: String, _ value: String) -> some View {
        HStack {
            Text(title).frame(width: 80, alignment: .leading)
            Text(value).font(.system(size: 11))
        }
    }

    private func probe(_ title: String, _ p: BinaryProbe) -> some View {
        let fmt = SettingsLogic.formatProbe(p, missing: "未安装")
        return HStack {
            Text(title).frame(width: 80, alignment: .leading)
            Text(fmt.text)
                .font(.system(size: 11))
                .foregroundStyle(fmt.ok ? Color.primary : Color.secondary)
        }
    }
}
