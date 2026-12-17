import AppKit
import QuickbarKit
import SwiftUI

struct SettingsRootView: View {
    @ObservedObject var model: SettingsViewModel

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            HStack(alignment: .top, spacing: 0) {
                sidebar
                    .frame(width: 168)
                Divider()
                ScrollView {
                    content
                        .padding(16)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            Divider()
            footer
        }
        .background(Color(nsColor: .windowBackgroundColor))
        .sheet(item: Binding(
            get: { model.editingTool.map(IdentifiableTool.init) },
            set: { if $0 == nil { model.cancelEdit() } }
        )) { wrap in
            ToolEditSheet(model: model, tool: wrap.tool)
        }
        .alert(
            "删除工具？",
            isPresented: Binding(
                get: { model.deletingTool != nil },
                set: { if !$0 { model.cancelDelete() } }
            )
        ) {
            Button("取消", role: .cancel) { model.cancelDelete() }
            Button("删除", role: .destructive) {
                Task { await model.performDelete() }
            }
        } message: {
            Text("将卸载 \(model.deletingTool?.id ?? "")。若可能，daemon 会保留备份。")
        }
    }

    private var header: some View {
        HStack {
            Text("Quickbar 设置")
                .font(.system(size: 14, weight: .semibold))
            Spacer()
            Text(model.version)
                .font(.system(size: 11, design: .monospaced))
                .foregroundStyle(.secondary)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
    }

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(SettingsTabId.allCases) { tab in
                Button {
                    model.tab = tab
                } label: {
                    Text(tab.label)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .background(model.tab == tab ? Color.accentColor.opacity(0.18) : Color.clear)
                        .cornerRadius(6)
                }
                .buttonStyle(.plain)
            }
            Spacer()
        }
        .padding(8)
    }

    @ViewBuilder
    private var content: some View {
        switch model.tab {
        case .general: generalTab
        case .splash: splashTab
        case .tools: toolsTab
        case .deps: depsTab
        case .pi: piTab
        case .maintain: maintainTab
        }
    }

    private var footer: some View {
        HStack {
            Text(model.status.isEmpty ? " " : model.status)
                .font(.system(size: 11))
                .foregroundStyle(model.statusError ? Color.red : Color.secondary)
                .lineLimit(2)
            Spacer()
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
    }

    // MARK: Tabs

    private var generalTab: some View {
        VStack(alignment: .leading, spacing: 16) {
            section("外观") {
                Picker("主题", selection: Binding(
                    get: { model.themePreference },
                    set: { pref in Task { await model.setTheme(pref) } }
                )) {
                    Text("跟随系统").tag(ThemePreference.followSystem)
                    Text("浅色").tag(ThemePreference.light)
                    Text("深色").tag(ThemePreference.dark)
                }
                .pickerStyle(.segmented)

                HStack {
                    Text("Spotlight 透明度")
                    Slider(
                        value: Binding(
                            get: { model.spotlightOpacity },
                            set: { v in Task { await model.setOpacity(v) } }
                        ),
                        in: Double(SettingsLogic.opacityMin)...Double(SettingsLogic.opacityMax),
                        step: 1
                    )
                    Text("\(Int(model.spotlightOpacity))%")
                        .frame(width: 40, alignment: .trailing)
                        .font(.system(size: 11, design: .monospaced))
                }
            }

            section("全局快捷键") {
                shortcutRow(
                    title: "打开面板",
                    value: model.globalShortcut.isEmpty ? "（已禁用）" : model.globalShortcutDisplay,
                    kind: .global
                )
                shortcutRow(
                    title: "打开创建",
                    value: model.creatorShortcut.isEmpty ? "（已禁用）" : model.creatorShortcutDisplay,
                    kind: .creator
                )
                if model.recordingKind != nil {
                    Text("请按下新快捷键…（Esc 取消）")
                        .font(.system(size: 11))
                        .foregroundStyle(.secondary)
                    ShortcutRecorderView { accel in
                        if let kind = model.recordingKind {
                            Task { await model.applyRecordedShortcut(accel, kind: kind) }
                        }
                    } onCancel: {
                        model.recordingKind = nil
                    }
                    .frame(height: 1)
                }
            }

            section("AI 建议") {
                Picker("模型", selection: Binding(
                    get: { model.aiSuggestions },
                    set: { id in Task { await model.setAi(id) } }
                )) {
                    ForEach(model.aiModels) { m in
                        Text(m.label + (m.available ? "" : "（不可用）")).tag(m.id)
                    }
                    if model.aiModels.isEmpty {
                        Text("关闭").tag("off")
                        Text("Splash").tag("splash")
                    }
                }
            }

            section("本地语义重排") {
                Toggle("启用 semantic rerank", isOn: Binding(
                    get: { model.semantic.enabled },
                    set: { v in Task { await model.setSemanticEnabled(v) } }
                ))
                Text(model.semantic.detail)
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
                Text("backend: \(model.semantic.provider) · resolved: \(model.semantic.resolvedModel.isEmpty ? "—" : model.semantic.resolvedModel)")
                    .font(.system(size: 11, design: .monospaced))
                HStack {
                    Picker("embedding", selection: Binding(
                        get: { model.semantic.embeddingModel },
                        set: { m in Task { await model.setEmbeddingModel(m) } }
                    )) {
                        Text("自动").tag("")
                        ForEach(model.semantic.availableModels, id: \.self) { m in
                            Text(m).tag(m)
                        }
                    }
                    Button(model.semantic.detectBusy ? "检测中…" : "重新检测") {
                        Task { await model.refreshSemantic() }
                    }
                    .disabled(model.semantic.detectBusy)
                }
                if model.semantic.availableModels.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("未检测到 embedding 模型，可按需下载（不会自动拉取）：")
                            .font(.system(size: 11))
                        ForEach(model.semantic.recommended) { rec in
                            Button("下载 \(rec.label)（\(rec.sizeHint)）") {
                                Task { await model.pullModel(rec.id) }
                            }
                            .disabled(model.pullBusy)
                        }
                    }
                }
                if model.pullBusy || !model.pullLog.isEmpty || !model.pullError.isEmpty {
                    Text(model.pullError.isEmpty ? model.pullLog : model.pullError)
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundStyle(model.pullError.isEmpty ? Color.secondary : Color.red)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }

            section("启动") {
                Toggle("登录时启动 Quickbar", isOn: Binding(
                    get: { model.autostart },
                    set: { v in Task { await model.setAutostart(v) } }
                ))
            }

            section("更新") {
                Text("当前版本 v\(model.version)")
                    .font(.system(size: 12))
                Button("检查更新…") {
                    model.checkUpdates()
                }
                .disabled(model.updateBusy)
                if !model.updateStatus.isEmpty {
                    Text(model.updateStatus)
                        .font(.system(size: 11))
                        .foregroundStyle(model.updateStatusError ? Color.red : Color.secondary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
        }
    }

    private var splashTab: some View {
        VStack(alignment: .leading, spacing: 14) {
            section("目录") {
                pathRow(
                    title: "模型目录",
                    value: model.splashConfig?.splashModelsRoot.value ?? "（未设置）",
                    source: SettingsLogic.sourceLabel(model.splashConfig?.splashModelsRoot.source),
                    onPick: { Task { await model.pickModelsDir() } },
                    onClear: { Task { await model.clearModelsDir() } }
                )
                pathRow(
                    title: "Draft 目录",
                    value: model.splashConfig?.splashDraftRoot.value ?? "（未设置）",
                    source: SettingsLogic.sourceLabel(model.splashConfig?.splashDraftRoot.source),
                    onPick: { Task { await model.pickDraftDir() } },
                    onClear: { Task { await model.clearDraftDir() } }
                )
            }
            section("状态") {
                Text(model.splashStatus.map { "\($0.label) · \($0.kind.rawValue)" } ?? "未知")
                if let detail = model.splashStatus?.detail { Text(detail).font(.system(size: 11)).foregroundStyle(.secondary) }
                HStack {
                    Button("启动") { Task { await model.runSplash(action: "start") } }
                        .disabled(model.splashBusy)
                    Button("停止") { Task { await model.runSplash(action: "stop") } }
                        .disabled(model.splashBusy)
                    Button("打开日志") { model.openSplashLog() }
                }
            }
            section("模型") {
                if model.splashModels.isEmpty {
                    Text("未扫描到模型").foregroundStyle(.secondary)
                } else {
                    ForEach(model.splashModels) { m in
                        HStack {
                            Text(m.label)
                            Spacer()
                            if m.active { Text("当前").font(.system(size: 10)).foregroundStyle(.secondary) }
                            Button("切换") {
                                Task { await model.runSplash(action: "switch", model: m.model) }
                            }
                            .disabled(model.splashBusy || m.active)
                        }
                    }
                }
            }
        }
    }

    private var toolsTab: some View {
        VStack(alignment: .leading, spacing: 14) {
            section("目录") {
                if let dirs = model.toolsDirs {
                    pathOpenRow("家目录 tools", dirs.homeDirDisplay.isEmpty ? dirs.homeDir : dirs.homeDirDisplay, dirs.homeDir)
                    pathOpenRow("数据 tools", dirs.dataDir, dirs.dataDir)
                    pathOpenRow("内置 tools", dirs.builtinDir, dirs.builtinDir)
                }
            }
            section("工具管理") {
                ForEach(model.tools) { tool in
                    HStack(alignment: .top, spacing: 8) {
                        Text(tool.iconGlyph ?? "·")
                            .frame(width: 22)
                        VStack(alignment: .leading, spacing: 2) {
                            Text("\(tool.name)  ·  \(tool.id)")
                                .font(.system(size: 12, weight: .medium))
                            Text("\(tool.source) · \(tool.toolType)\(tool.group.map { " · \($0)" } ?? "")")
                                .font(.system(size: 10))
                                .foregroundStyle(.secondary)
                            if let d = tool.description, !d.isEmpty {
                                Text(d).font(.system(size: 11)).foregroundStyle(.secondary).lineLimit(2)
                            }
                        }
                        Spacer()
                        let editable = SettingsLogic.toolEditable(source: tool.source, editableFlag: tool.editable)
                        Button("编辑") { model.beginEdit(tool) }.disabled(!editable)
                        Button("删除") { model.confirmDelete(tool) }.disabled(!editable)
                    }
                    .padding(.vertical, 4)
                    Divider()
                }
            }
        }
    }

    private var depsTab: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let deps = model.deps {
                depRow("Splash", deps.splash)
                depRow("Homebrew", deps.brew)
                depRow("Node", deps.node)
                depRow("Deno", deps.deno)
                HStack {
                    Button(deps.splash.found ? "已安装 Splash" : "安装 Splash") {
                        Task { await model.installDep("splash") }
                    }
                    .disabled(model.depsBusy || deps.splash.found || !deps.brew.found || !deps.platform.splashBrewSupported)
                    Button("安装 Node") { Task { await model.installDep("node") } }
                        .disabled(model.depsBusy || deps.node.found)
                    Button("安装 Deno") { Task { await model.installDep("deno") } }
                        .disabled(model.depsBusy || deps.deno.found)
                    Button("打开安装向导") { model.onOpenWizard?() }
                }
                if !model.depsOutput.isEmpty {
                    Text(model.depsOutput)
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundStyle(.secondary)
                }
            } else {
                Text("正在检测…")
            }
        }
    }

    private var piTab: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let pi = model.pi {
                let probe = SettingsLogic.formatProbe(pi.pi, missing: "未检测到 pi")
                Text(probe.text).foregroundStyle(probe.ok ? Color.primary : Color.secondary)
                Text(pi.modelsPath)
                    .font(.system(size: 11, design: .monospaced))
                Text(pi.splashConfigured
                     ? "已配置 Splash · \(pi.splashModelCount) 模型"
                     : (pi.modelsExists ? "models.json 存在但未配置 splash" : "尚未创建 models.json"))
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
                Button(model.piBusy ? "配置中…" : "配置 Pi Splash provider") {
                    Task { await model.configurePi() }
                }
                .disabled(model.piBusy)
                if !model.piMessage.isEmpty {
                    Text(model.piMessage).font(.system(size: 11)).foregroundStyle(.secondary)
                }
            } else {
                Text("正在检测…")
            }
        }
    }

    private var maintainTab: some View {
        VStack(alignment: .leading, spacing: 14) {
            section("日志与目录") {
                Button("打开数据目录") {
                    model.openPath(QuickbarPaths.dataDir().path)
                }
                if let dirs = model.toolsDirs {
                    Button("打开家目录 tools") { model.openPath(dirs.homeDir) }
                    Button("打开数据 tools") { model.openPath(dirs.dataDir) }
                }
                Button("打开审计日志") {
                    let path = QuickbarPaths.dataDir().appendingPathComponent("audit.jsonl").path
                    model.openPath(path)
                }
                Button("打开 daemon 日志") {
                    let path = QuickbarPaths.dataDir().appendingPathComponent("daemon.log").path
                    model.openPath(path)
                }
            }
            section("诊断 / 指标") {
                Button("导出诊断…") { Task { await model.exportDiagnostics() } }
                Button("清零 usage stats") { Task { await model.clearStats() } }
                Button("重置偏好…") { Task { await model.resetPrefsConfirm() } }
                Button("重新运行向导") { model.onOpenWizard?() }
                Text("指标").font(.system(size: 11, weight: .semibold))
                Text(model.metricsText.isEmpty ? "—" : model.metricsText)
                    .font(.system(size: 10, design: .monospaced))
                Text("权限").font(.system(size: 11, weight: .semibold))
                Text(model.permissionsText.isEmpty ? "—" : model.permissionsText)
                    .font(.system(size: 10, design: .monospaced))
                Text("审计尾").font(.system(size: 11, weight: .semibold))
                Text(model.auditText.isEmpty ? "—" : model.auditText)
                    .font(.system(size: 10, design: .monospaced))
            }
        }
    }

    // MARK: Helpers

    private func section<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title).font(.system(size: 12, weight: .semibold))
            content()
        }
    }

    private func shortcutRow(title: String, value: String, kind: SettingsViewModel.ShortcutKind) -> some View {
        HStack {
            Text(title).frame(width: 72, alignment: .leading)
            Text(value)
                .font(.system(size: 11, design: .monospaced))
                .frame(maxWidth: .infinity, alignment: .leading)
            Button("记录") { model.recordingKind = kind }
            Button("重置") { Task { await model.resetShortcut(kind: kind) } }
            Button("清除") { Task { await model.clearShortcut(kind: kind) } }
        }
    }

    private func pathRow(title: String, value: String, source: String, onPick: @escaping () -> Void, onClear: @escaping () -> Void) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(title).font(.system(size: 11, weight: .medium))
            Text(value).font(.system(size: 11, design: .monospaced))
            Text(source).font(.system(size: 10)).foregroundStyle(.secondary)
            HStack {
                Button("选择…", action: onPick)
                Button("清除", action: onClear)
            }
        }
    }

    private func pathOpenRow(_ title: String, _ display: String, _ path: String) -> some View {
        HStack {
            VStack(alignment: .leading) {
                Text(title).font(.system(size: 11, weight: .medium))
                Text(display).font(.system(size: 11, design: .monospaced))
            }
            Spacer()
            Button("打开") { model.openPath(path) }
        }
    }

    private func depRow(_ name: String, _ probe: BinaryProbe) -> some View {
        let fmt = SettingsLogic.formatProbe(probe, missing: "未安装")
        return HStack {
            Text(name).frame(width: 80, alignment: .leading)
            Text(fmt.text)
                .font(.system(size: 11))
                .foregroundStyle(fmt.ok ? Color.primary : Color.secondary)
        }
    }
}

private struct IdentifiableTool: Identifiable {
    let tool: ToolView
    var id: String { tool.id }
    init(tool: ToolView) { self.tool = tool }
}

private struct ToolEditSheet: View {
    @ObservedObject var model: SettingsViewModel
    let tool: ToolView

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("编辑 \(tool.id)").font(.headline)
            TextField("名称", text: $model.editName)
            TextField("分组", text: $model.editGroup)
            TextField("图标", text: $model.editIcon)
            TextField("描述", text: $model.editDescription)
            TextField("关键词（逗号分隔）", text: $model.editKeywords)
            TextField("别名（逗号分隔）", text: $model.editAliases)
            if !model.editError.isEmpty {
                Text(model.editError).foregroundStyle(.red).font(.system(size: 11))
            }
            HStack {
                Spacer()
                Button("取消") { model.cancelEdit() }
                Button("保存") { Task { await model.saveEdit() } }
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(16)
        .frame(width: 420)
    }
}
