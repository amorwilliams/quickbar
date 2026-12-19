import AppKit
import Foundation
import QuickbarKit
import SwiftUI
import UserNotifications

@MainActor
final class SettingsViewModel: ObservableObject {
    let client: IPCClient

    @Published var tab: SettingsTabId = .general
    /// Bumped when the Settings window hides or shows so the content pane
    /// snaps back to the top.
    @Published var scrollResetGeneration = 0
    @Published var status = ""
    @Published var statusError = false
    @Published var version = AppVersion.current()
    @Published var updateStatus = ""
    @Published var updateStatusError = false
    @Published var updateBusy = false
    var onCheckUpdates: (() -> Void)?

    @Published var themePreference: ThemePreference = .followSystem
    @Published var spotlightOpacity: Double = Double(SettingsLogic.opacityDefault)
    @Published var autostart = false
    /// Raw prefs value: `off` | `on` | optional advanced `pi:…`.
    @Published var aiSuggestions = "off"
    /// Main Settings exposes an on/off toggle (follows unified default model when on).
    @Published var aiSuggestionsEnabled = false
    /// Empty id = auto discover. Persisted as prefs.default_llm_model.
    @Published var defaultLlmModel = ""
    @Published var defaultLlmEffective: String?
    @Published var defaultLlmSource: String?
    @Published var llmModels: [LlmModelOption] = []

    var defaultLlmSourceCaption: String? {
        switch defaultLlmSource {
        case "prefs": return "设置"
        case "discovered": return "自动发现"
        case "override": return "覆盖"
        case "none": return nil
        default: return defaultLlmSource
        }
    }

    @Published var globalShortcut = ""
    @Published var globalShortcutDisplay = Accelerator.defaultPanel
    @Published var creatorShortcut = ""
    @Published var creatorShortcutDisplay = Accelerator.defaultCreator
    @Published var recordingKind: ShortcutKind?
    @Published var globalShortcutConflict: String?
    @Published var creatorShortcutConflict: String?

    @Published var semantic = SemanticSettingsSnapshot()
    @Published var pullBusy = false
    /// Structured download progress for the ProgressView (not a scrolling log).
    @Published var pullProgress = SettingsLogic.PullProgressSnapshot()
    /// Error detail shown only after failure (capped).
    @Published var pullError = ""
    /// Retained only for failure diagnostics; not rendered while downloading.
    private var pullErrorLogBuffer = ""
    private var pullProgressFlushTask: Task<Void, Never>?
    private var pullProgressPending: SettingsLogic.PullProgressSnapshot?

    @Published var splashConfig: SplashConfigView?
    @Published var splashModels: [ModelListing] = []
    @Published var splashStatus: ToolRuntimeStatus?
    @Published var splashBusy = false

    @Published var tools: [ToolView] = []
    @Published var toolsDirs: ToolsDirsView?
    @Published var editingTool: ToolView?
    @Published var editName = ""
    @Published var editGroup = ""
    @Published var editIcon = ""
    @Published var editDescription = ""
    @Published var editKeywords = ""
    @Published var editAliases = ""
    @Published var editError = ""
    @Published var deletingTool: ToolView?

    @Published var deps: DepsStatus?
    @Published var depsBusy = false
    @Published var depsOutput = ""

    @Published var pi: PiStatus?
    @Published var piBusy = false
    @Published var piMessage = ""
    @Published var agents: AgentsStatusView?
    @Published var agentPiEnabled = true
    @Published var defaultAgentId = "pi"
    @Published var defaultEffort = "default"
    @Published var moduleSuggest = "follow"
    @Published var moduleSuggestEffort = "default"
    @Published var moduleChat = "follow"
    @Published var moduleChatEffort = "default"
    @Published var moduleAutomation = "follow"
    @Published var moduleAutomationEffort = "default"
    @Published var moduleCreator = "follow"
    @Published var moduleCreatorEffort = "default"
    /// Resolved `automation_timeout_secs` (default 600, clamped 30–3600).
    @Published var automationTimeoutSecs = AutomationTimeoutLogic.defaultSecs
    @Published var automationTimeoutDraft = "\(AutomationTimeoutLogic.defaultSecs)"
    @Published var automationTimeoutNote = ""
    @Published var expandedAgentId: String?
    @Published var agentForm = AgentProviderFormState()
    @Published var agentActionBusy = false
    @Published var agentActionMessage = ""
    @Published var agentPermissionDefault: AgentPermissionMode = .ask
    @Published var agentPermissionOverrides: [String: AgentPermissionMode] = [:]
    @Published var agentPermissionsBusy = false
    @Published var agentPermissionsError = ""

    @Published var engines: EnginesStatusView?
    @Published var expandedEngineId: String?
    @Published var engineForm = EngineProviderFormState()
    /// True only for explicit「刷新」/ actions that should show「检测中」.
    @Published var engineActionBusy = false
    /// Background cache refresh — never flashes loading or clears cards.
    @Published var engineSilentRefreshing = false
    @Published var engineActionMessage = ""
    @Published var engineModels: [String: [EngineModelView]] = [:]
    /// Last explicit or boot probe failed / timed out (cleared on success).
    @Published var enginesLastProbeFailed = false
    private var enginesTabAppearTask: Task<Void, Never>?

    var installedEngines: [EngineProviderView] {
        SettingsLogic.installedEngines(from: engines?.engines ?? [])
    }

    var addableEngines: [EngineProviderView] {
        SettingsLogic.addableEngines(
            from: engines?.engines ?? [],
            catalog: engines?.catalog.isEmpty == false
                ? (engines?.catalog ?? [])
                : SettingsLogic.builtinAddableEngineCatalog
        )
    }

    var detectedEnginesCount: Int {
        engines?.detectedCount ?? installedEngines.filter(\.installed).count
    }

    var hasCachedEngines: Bool { engines != nil }

    var hasCachedHealth: Bool { healthSummary != nil }

    var healthPresentation: HealthSummaryPresentation {
        HealthSummaryLogic.presentation(
            hasCachedSummary: hasCachedHealth,
            lastFetchFailed: healthLastFetchFailed
        )
    }

    var healthDisplay: HealthSummaryDisplay? {
        healthSummary.map { HealthSummaryLogic.display($0) }
    }

    var notificationDeniedHintVisible: Bool {
        NotificationPermissionLogic.hintVisible(denied: notificationPermissionDenied)
    }

    func toolUsageCaption(_ toolId: String) -> String {
        ToolUsageStatsLogic.caption(toolId: toolId, stats: toolUsageStats)
    }

    var engineProbePresentation: EngineProbePresentation {
        EngineSettingsLogic.probePresentation(
            hasCachedEngines: hasCachedEngines,
            installedCount: installedEngines.count,
            isExplicitRefresh: engineActionBusy,
            lastProbeFailed: enginesLastProbeFailed
        )
    }

    var showEngineDetecting: Bool {
        EngineSettingsLogic.shouldShowDetecting(
            hasCachedEngines: hasCachedEngines,
            isExplicitRefresh: engineActionBusy,
            lastProbeFailed: enginesLastProbeFailed
        )
    }

    var agentPiSubtitle: String {
        if let piAgent = agents?.agents.first(where: { $0.id == "pi" && !$0.placeholder }) {
            if !piAgent.installed {
                return piAgent.detail ?? "未安装 Pi"
            }
            if !piAgent.enabled {
                return "已禁用"
            }
            return piAgent.detail ?? "已启用 · 通过 pi CLI"
        }
        if let pi {
            let probe = SettingsLogic.formatProbe(pi.pi, missing: "未检测到 pi")
            return probe.text
        }
        return "检测中…"
    }

    var installedAgents: [AgentProviderView] {
        SettingsLogic.installedAgents(from: agents?.agents ?? [])
    }

    var addableAgents: [AgentProviderView] {
        SettingsLogic.addableAgents(
            from: agents?.agents ?? [],
            catalog: agents?.catalog.isEmpty == false
                ? (agents?.catalog ?? [])
                : SettingsLogic.builtinAddableCatalog
        )
    }

    var detectedAgentsCount: Int {
        agents?.detectedCount ?? installedAgents.filter(\.installed).count
    }

    @Published var cliStatus = CLIInstaller.status()
    @Published var cliBusy = false

    @Published var metricsText = ""
    @Published var permissionsText = ""
    @Published var notificationPermissionDenied = false
    @Published var auditText = ""

    /// Last successful `health_summary` snapshot. Painted immediately on 维护.
    @Published var healthSummary: HealthSummary?
    @Published var healthLastFetchFailed = false
    @Published var healthRefreshing = false
    private var healthRefreshTask: Task<Void, Never>?

    /// Per-tool last-used / count. Display only; does not change tool order.
    @Published var toolUsageStats: [String: ToolUsageStat] = [:]

    /// Startup / removable-volume guidance surfaced in 维护 → 启动诊断.
    @Published var startupGuidance: DaemonStartupGuidance.Message?

    var onOpenWizard: (() -> Void)?
    var onRetryDaemon: (() -> Void)?
    var onOpenPrivacySettings: ((String?) -> Void)?
    var onPrefsApplied: ((ThemeStatus?, UInt8?, ShortcutStatus?, ShortcutStatus?) -> Void)?

    enum ShortcutKind: Equatable { case global, creator }

    init(client: IPCClient) {
        self.client = client
    }

    func setStatus(_ text: String, error: Bool = false) {
        status = text
        statusError = error
    }

    func setStartupGuidance(_ message: DaemonStartupGuidance.Message?) {
        startupGuidance = message
    }

    func clearStartupGuidance() {
        startupGuidance = nil
    }

    func retryDaemonFromSettings() {
        setStatus("正在重试启动 daemon…")
        onRetryDaemon?()
    }

    func openPrivacySettingsFromGuidance() {
        onOpenPrivacySettings?(startupGuidance?.settingsURLString)
    }

    func resetScrollPosition() {
        scrollResetGeneration += 1
    }

    func boot() async {
        version = AppVersion.current()
        // Daemon version is diagnostic-only; keep app version in the header.
        _ = try? await client.ping()
        await refreshAll()
    }

    func checkUpdates() {
        onCheckUpdates?()
    }

    func installCLI() async {
        guard !cliBusy else { return }
        cliBusy = true
        defer { cliBusy = false }
        let result = CLIInstaller.install()
        cliStatus = result.status
        setStatus(result.message, error: !result.ok)
    }

    func refreshNotificationPermissionHint() {
        UNUserNotificationCenter.current().getNotificationSettings { [weak self] settings in
            DispatchQueue.main.async {
                self?.applyNotificationPermissionDenied(settings.authorizationStatus == .denied)
            }
        }
    }

    func applyNotificationPermissionDenied(_ denied: Bool) {
        notificationPermissionDenied = denied
    }

    func markNotificationPermissionGranted() {
        notificationPermissionDenied = false
    }

    func openNotificationSettings() {
        guard let url = URL(string: NotificationPermissionLogic.settingsURLString) else { return }
        NSWorkspace.shared.open(url)
    }

    func refreshAll() async {
        refreshNotificationPermissionHint()
        cliStatus = CLIInstaller.status()
        async let theme = client.themeGet()
        async let opacity = client.spotlightOpacityGet()
        async let auto = client.getAutostart()
        async let ai = client.getAiSuggestions()
        async let defaultLlm = client.getDefaultLlmModel()
        async let global = client.getGlobalShortcut()
        async let creator = client.getCreatorShortcut()
        async let sem = client.getSemanticSettings()
        async let cfg = client.splashConfigGet()
        async let splashModelsTask = client.models(tool: "splash")
        async let splashStatusTask = client.status(tool: "splash")
        async let toolsTask = client.listTools()
        async let dirs = client.getToolsDirs()
        async let depsTask = client.getDepsStatus()
        async let piTask = client.getPiStatus()
        async let agentsTask = client.getAgentsStatus()
        async let enginesTask = client.getEnginesStatus()
        async let metrics = client.getMetrics()
        async let perms = client.getPermissionsReport()
        async let audit = client.getAuditTail(limit: 40)
        async let healthTask = client.healthSummary()
        await refreshToolUsageStats()
        await loadAutomationTimeout()

        if let t = try? await theme {
            themePreference = t.preference
        }
        if let o = try? await opacity {
            spotlightOpacity = Double(o)
        }
        if let a = try? await auto {
            autostart = a.enabled
        }
        if let v = try? await ai {
            applyAiSuggestions(v)
        }
        if let d = try? await defaultLlm {
            applyDefaultLlm(d)
        }
        if let g = try? await global {
            globalShortcut = g.accelerator ?? ""
            globalShortcutDisplay = g.display.isEmpty ? g.default : g.display
        }
        if let c = try? await creator {
            creatorShortcut = c.accelerator ?? ""
            creatorShortcutDisplay = c.display.isEmpty ? c.default : c.display
        }
        refreshShortcutConflicts()
        if let s = try? await sem {
            var snap = semantic
            snap.apply(s)
            semantic = snap
        }
        splashConfig = try? await cfg
        splashModels = (try? await splashModelsTask) ?? []
        splashStatus = try? await splashStatusTask
        tools = (try? await toolsTask) ?? []
        toolsDirs = try? await dirs
        do {
            let health = try await healthTask
            healthSummary = health
            healthLastFetchFailed = false
        } catch {
            if healthSummary == nil {
                healthLastFetchFailed = true
            }
        }
        deps = try? await depsTask
        pi = try? await piTask
        do {
            let a = try await agentsTask
            applyAgents(a)
            if let err = a.modelsError, !err.isEmpty {
                agentActionMessage = err
            }
            // Model discovery runs in the daemon background; re-pull shortly so
            // the通用 default-model picker fills without blocking first paint.
            if a.modelsRefreshing || llmModels.filter({ !$0.id.isEmpty }).isEmpty {
                Task { await self.pullAgentModelsAfterDiscovery() }
            }
        } catch {
            agentActionMessage = error.localizedDescription
            setStatus("智能体检测失败：\(error.localizedDescription)", error: true)
        }
        await refreshAgentPermissions()
        do {
            let e = try await enginesTask
            applyEngines(e)
            enginesLastProbeFailed = false
            if let err = e.error, !err.isEmpty {
                engineActionMessage = err
            }
            // Daemon still probing in background — pull again without flashing「检测中」.
            if e.refreshing {
                Task { await self.pullEnginesAfterDiscovery() }
            }
        } catch {
            // Keep any prior cache painted; only mark failure for empty first paint.
            enginesLastProbeFailed = true
            engineActionMessage = error.localizedDescription
            setStatus("模型引擎检测失败：\(error.localizedDescription)", error: true)
        }
        if let m = try? await metrics {
            metricsText = SettingsLogic.metricsSummary(m)
        }
        if let p = try? await perms {
            permissionsText = SettingsLogic.permissionsSummary(p)
        }
        if let a = try? await audit {
            auditText = a.prefix(20).map { row in
                let mark = row.ok ? "ok" : "fail"
                return "\(row.toolId)/\(row.actionId) \(mark) \(row.message ?? row.error ?? "")"
            }.joined(separator: "\n")
        }
    }

    func markNotificationPermissionDenied() {
        applyNotificationPermissionDenied(true)
    }

    func handleEvent(_ frame: EventFrame) {
        switch frame.event {
        case "prefs-changed", "theme-changed", "spotlight-opacity-changed", "ai-suggestions-changed",
             "default-llm-model-changed":
            Task {
                await refreshPrefsSlice()
                await loadAutomationTimeout()
            }
        case "tools-changed", "status-changed":
            Task {
                tools = (try? await client.listTools()) ?? tools
                await refreshToolUsageStats()
                splashStatus = try? await client.status(tool: "splash")
                splashModels = (try? await client.models(tool: "splash")) ?? splashModels
                splashConfig = try? await client.splashConfigGet()
                if let e = try? await client.getEnginesStatus() {
                    applyEngines(e)
                }
            }
        case "ollama-pull-progress":
            let parsed = SettingsLogic.parsePullProgress(frame.payload)
            if parsed.phase == .error {
                flushPullProgressNow()
                let detail = parsed.line.isEmpty ? "下载失败" : parsed.line
                pullErrorLogBuffer = SettingsLogic.appendPullLog(pullErrorLogBuffer, lines: [detail])
                pullError = SettingsLogic.displayPullLog(pullErrorLogBuffer, maxLines: 30)
                pullBusy = false
                pullProgress = SettingsLogic.PullProgressSnapshot()
            } else if parsed.phase == .done {
                flushPullProgressNow()
                pullBusy = false
                pullProgress = SettingsLogic.PullProgressSnapshot()
                pullError = ""
                pullErrorLogBuffer = ""
                Task {
                    if let s = try? await client.refreshSemanticSettings() {
                        var snap = semantic
                        snap.apply(s)
                        semantic = snap
                    }
                }
            } else if parsed.phase == .start {
                pullBusy = true
                pullError = ""
                pullErrorLogBuffer = ""
                pullProgress = SettingsLogic.PullProgressSnapshot(status: "准备下载")
            } else {
                // Progress: update bar state only; keep a capped failure buffer silently.
                if !parsed.line.isEmpty {
                    pullErrorLogBuffer = SettingsLogic.appendPullLog(pullErrorLogBuffer, lines: [parsed.line])
                }
                enqueuePullProgress(parsed.progress)
            }
        default:
            break
        }
    }

    private func enqueuePullProgress(_ snap: SettingsLogic.PullProgressSnapshot) {
        pullProgressPending = snap
        guard pullProgressFlushTask == nil else { return }
        pullProgressFlushTask = Task { @MainActor in
            try? await Task.sleep(nanoseconds: SettingsLogic.pullLogFlushIntervalNs)
            pullProgressFlushTask = nil
            flushPullProgressNow()
        }
    }

    private func flushPullProgressNow() {
        pullProgressFlushTask?.cancel()
        pullProgressFlushTask = nil
        if let pending = pullProgressPending {
            pullProgress = pending
            pullProgressPending = nil
        }
    }

    private func refreshPrefsSlice() async {
        if let t = try? await client.themeGet() {
            themePreference = t.preference
            onPrefsApplied?(t, nil, nil, nil)
        }
        if let o = try? await client.spotlightOpacityGet() {
            spotlightOpacity = Double(o)
            onPrefsApplied?(nil, o, nil, nil)
        }
        if let g = try? await client.getGlobalShortcut(), let c = try? await client.getCreatorShortcut() {
            globalShortcut = g.accelerator ?? ""
            creatorShortcut = c.accelerator ?? ""
            onPrefsApplied?(nil, nil, g, c)
            refreshShortcutConflicts()
        }
        if let a = try? await client.getAiSuggestions() {
            applyAiSuggestions(a)
        }
        if let d = try? await client.getDefaultLlmModel() {
            applyDefaultLlm(d)
        }
        if let s = try? await client.getSemanticSettings() {
            var snap = semantic
            snap.apply(s)
            semantic = snap
        }
    }

    private func applyAiSuggestions(_ value: String) {
        aiSuggestions = value
        aiSuggestionsEnabled = value != "off" && !value.isEmpty
    }

    func loadAutomationTimeout() async {
        let path: String
        if let info = try? await client.prefsInfo(), !info.prefs.isEmpty {
            path = info.prefs
        } else {
            path = QuickbarPaths.dataDir().appendingPathComponent("preferences.json").path
        }
        let secs = AutomationTimeoutLogic.loadResolved(fromFile: URL(fileURLWithPath: path))
        automationTimeoutSecs = secs
        automationTimeoutDraft = "\(secs)"
    }

    /// Blur commit: invalid input is not written; out-of-range values clamp then save.
    func commitAutomationTimeoutDraft(_ text: String) async {
        let commit = AutomationTimeoutLogic.commit(text: text)
        automationTimeoutNote = AutomationTimeoutLogic.note(for: commit) ?? ""
        guard let secs = AutomationTimeoutLogic.valueToWrite(commit) else {
            automationTimeoutDraft = "\(automationTimeoutSecs)"
            return
        }
        do {
            let info = try await client.prefsInfo()
            let url: URL
            if !info.prefs.isEmpty {
                url = URL(fileURLWithPath: info.prefs)
            } else {
                url = QuickbarPaths.dataDir().appendingPathComponent("preferences.json")
            }
            let written = try AutomationTimeoutLogic.write(secs: secs, toFile: url)
            automationTimeoutSecs = written
            automationTimeoutDraft = "\(written)"
            if automationTimeoutNote.isEmpty {
                setStatus("已保存单次运行超时")
            } else {
                setStatus(automationTimeoutNote)
            }
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    private func applyDefaultLlm(_ view: DefaultLlmModelView) {
        defaultLlmModel = view.configured
        defaultLlmEffective = view.effective
        defaultLlmSource = view.source
        llmModels = view.models
    }

    // MARK: - General

    func setTheme(_ pref: ThemePreference) async {
        do {
            let t = try await client.themeSet(preference: pref)
            themePreference = t.preference
            onPrefsApplied?(t, nil, nil, nil)
            setStatus("已更新主题")
        } catch {
            setStatus("主题失败：\(error.localizedDescription)", error: true)
        }
    }

    func setOpacity(_ value: Double) async {
        let clamped = SettingsLogic.clampOpacity(Int(value.rounded()))
        spotlightOpacity = Double(clamped)
        do {
            let o = try await client.spotlightOpacitySet(percent: clamped)
            onPrefsApplied?(nil, o, nil, nil)
        } catch {
            setStatus("透明度失败：\(error.localizedDescription)", error: true)
        }
    }

    func setAutostart(_ enabled: Bool) async {
        do {
            let st = try await client.setAutostart(enabled: enabled)
            autostart = st.enabled
            setStatus(enabled ? "已开启自启动" : "已关闭自启动")
        } catch {
            setStatus("自启动失败：\(error.localizedDescription)", error: true)
        }
    }

    func setAiEnabled(_ enabled: Bool) async {
        do {
            let stored = try await client.setAiSuggestions(enabled ? "on" : "off")
            applyAiSuggestions(stored)
            setStatus(enabled ? "已开启 AI 建议（跟随默认本地模型）" : "已关闭 AI 建议")
        } catch {
            setStatus("AI 建议失败：\(error.localizedDescription)", error: true)
        }
    }

    func setDefaultLlm(_ id: String) async {
        do {
            let view = try await client.setDefaultLlmModel(id)
            applyDefaultLlm(view)
            let shown = view.effective ?? (id.isEmpty ? "自动" : id)
            setStatus("已更新默认本地模型：\(shown)")
        } catch {
            setStatus("默认模型失败：\(error.localizedDescription)", error: true)
        }
    }

    func applyRecordedShortcut(_ accelerator: String, kind: ShortcutKind) async {
        recordingKind = nil
        do {
            switch kind {
            case .global:
                let st = try await client.setGlobalShortcut(accelerator: accelerator)
                globalShortcut = st.accelerator ?? ""
                globalShortcutDisplay = st.display
                onPrefsApplied?(nil, nil, st, nil)
            case .creator:
                let st = try await client.setCreatorShortcut(accelerator: accelerator)
                creatorShortcut = st.accelerator ?? ""
                creatorShortcutDisplay = st.display
                onPrefsApplied?(nil, nil, nil, st)
            }
            refreshShortcutConflicts()
            if let hint = shortcutConflictMessage(for: kind) {
                setStatus("快捷键已保存 · \(hint)", error: true)
            } else {
                setStatus("快捷键已保存")
            }
        } catch {
            setStatus("快捷键失败：\(error.localizedDescription)", error: true)
        }
    }

    func resetShortcut(kind: ShortcutKind) async {
        do {
            switch kind {
            case .global:
                let st = try await client.setGlobalShortcut(accelerator: nil, restoreDefault: true)
                globalShortcut = st.accelerator ?? ""
                onPrefsApplied?(nil, nil, st, nil)
            case .creator:
                let st = try await client.setCreatorShortcut(accelerator: nil, restoreDefault: true)
                creatorShortcut = st.accelerator ?? ""
                onPrefsApplied?(nil, nil, nil, st)
            }
            refreshShortcutConflicts()
            setStatus("已重置快捷键")
        } catch {
            setStatus("重置失败：\(error.localizedDescription)", error: true)
        }
    }

    func clearShortcut(kind: ShortcutKind) async {
        do {
            switch kind {
            case .global:
                let st = try await client.setGlobalShortcut(accelerator: nil, clear: true)
                globalShortcut = st.accelerator ?? ""
                onPrefsApplied?(nil, nil, st, nil)
            case .creator:
                let st = try await client.setCreatorShortcut(accelerator: nil, clear: true)
                creatorShortcut = st.accelerator ?? ""
                onPrefsApplied?(nil, nil, nil, st)
            }
            refreshShortcutConflicts()
            setStatus("已清除快捷键")
        } catch {
            setStatus("清除失败：\(error.localizedDescription)", error: true)
        }
    }

    func shortcutConflictMessage(for kind: ShortcutKind) -> String? {
        switch kind {
        case .global: return globalShortcutConflict
        case .creator: return creatorShortcutConflict
        }
    }

    func refreshShortcutConflicts() {
        let actions = [
            ShortcutConflictLogic.Action(
                id: "global",
                title: "打开 Quickbar 面板",
                accelerator: globalShortcut
            ),
            ShortcutConflictLogic.Action(
                id: "creator",
                title: "用 AI 创建工具",
                accelerator: creatorShortcut
            ),
        ]
        let found = ShortcutConflictLogic.detectAll(actions)
        globalShortcutConflict = found["global"].flatMap { ShortcutConflictLogic.message(for: $0) }
        creatorShortcutConflict = found["creator"].flatMap { ShortcutConflictLogic.message(for: $0) }
    }

    // MARK: - Semantic

    func setSemanticEnabled(_ enabled: Bool) async {
        do {
            let s = try await client.setSemanticSettings(enabled: enabled)
            var snap = semantic
            snap.apply(s)
            semantic = snap
        } catch {
            setStatus("语义设置失败：\(error.localizedDescription)", error: true)
        }
    }

    func setEmbeddingModel(_ model: String) async {
        do {
            let s = try await client.setSemanticSettings(embeddingModel: model)
            var snap = semantic
            snap.apply(s)
            semantic = snap
            setStatus(model.isEmpty ? "已改为自动选择 embedding" : "已选择 \(model)")
        } catch {
            setStatus("embedding 失败：\(error.localizedDescription)", error: true)
        }
    }

    func refreshSemantic() async {
        var busySnap = semantic
        busySnap.detectBusy = true
        semantic = busySnap
        defer {
            var done = semantic
            done.detectBusy = false
            semantic = done
        }
        do {
            let s = try await client.refreshSemanticSettings()
            var snap = semantic
            snap.apply(s)
            semantic = snap
            setStatus("已重新检测 Ollama / embedding")
        } catch {
            setStatus("检测失败：\(error.localizedDescription)", error: true)
        }
    }

    func pullModel(_ model: String) async {
        guard !pullBusy else { return }
        pullBusy = true
        pullError = ""
        pullErrorLogBuffer = ""
        pullProgress = SettingsLogic.PullProgressSnapshot(status: "准备下载")
        pullProgressPending = nil
        pullProgressFlushTask?.cancel()
        pullProgressFlushTask = nil
        setStatus("正在下载 \(model)…")
        do {
            // IPC call runs off the main actor's cooperative pool; progress arrives via events.
            let result = try await client.pullEmbeddingModel(model)
            flushPullProgressNow()
            pullBusy = false
            pullProgress = SettingsLogic.PullProgressSnapshot()
            if result.ok {
                pullError = ""
                pullErrorLogBuffer = ""
                let s = try await client.refreshSemanticSettings()
                var snap = semantic
                snap.apply(s)
                semantic = snap
                _ = try? await client.setSemanticSettings(embeddingModel: model)
                if let again = try? await client.getSemanticSettings() {
                    var againSnap = semantic
                    againSnap.apply(again)
                    semantic = againSnap
                }
                setStatus("已下载并选中 \(model)")
            } else {
                let detail = result.error ?? "下载失败"
                if !result.log.isEmpty {
                    pullErrorLogBuffer = SettingsLogic.appendPullLog(
                        pullErrorLogBuffer,
                        lines: result.log.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
                    )
                }
                pullErrorLogBuffer = SettingsLogic.appendPullLog(pullErrorLogBuffer, lines: [detail])
                pullError = SettingsLogic.displayPullLog(pullErrorLogBuffer, maxLines: 30)
                setStatus(detail, error: true)
            }
        } catch {
            flushPullProgressNow()
            pullBusy = false
            pullProgress = SettingsLogic.PullProgressSnapshot()
            pullError = error.localizedDescription
            setStatus(pullError, error: true)
        }
    }

    // MARK: - Splash

    func pickModelsDir() async {
        guard let url = await pickDirectory(title: "选择 Splash 模型目录") else { return }
        do {
            splashConfig = try await client.splashConfigSet(modelsRoot: url.path)
            splashModels = (try? await client.models(tool: "splash")) ?? []
            setStatus("已保存模型目录，扫描到 \(splashModels.count) 个模型")
        } catch {
            setStatus("保存失败：\(error.localizedDescription)", error: true)
        }
    }

    func pickDraftDir() async {
        guard let url = await pickDirectory(title: "选择 Splash draft 目录") else { return }
        do {
            splashConfig = try await client.splashConfigSet(draftRoot: url.path)
            setStatus("已保存 draft 目录")
        } catch {
            setStatus("保存失败：\(error.localizedDescription)", error: true)
        }
    }

    func clearModelsDir() async {
        do {
            splashConfig = try await client.splashConfigSet(clearModelsRoot: true)
            splashModels = (try? await client.models(tool: "splash")) ?? []
            setStatus("已清除模型目录偏好")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func clearDraftDir() async {
        do {
            splashConfig = try await client.splashConfigSet(clearDraftRoot: true)
            setStatus("已清除 draft 目录偏好")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func runSplash(action: String, model: String? = nil) async {
        splashBusy = true
        defer { splashBusy = false }
        do {
            _ = try await client.run(tool: "splash", action: action, model: model, confirmed: true, source: "settings")
            splashStatus = try? await client.status(tool: "splash")
            splashModels = (try? await client.models(tool: "splash")) ?? []
            setStatus("已执行 \(action)")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func openSplashLog() {
        guard let path = splashStatus.flatMap({ _ in tools.first(where: { $0.id == "splash" })?.logPath })
            ?? tools.first(where: { $0.id == "splash" })?.logPath,
            !path.isEmpty
        else {
            setStatus("暂无 Splash 日志", error: true)
            return
        }
        NSWorkspace.shared.open(URL(fileURLWithPath: path))
    }

    // MARK: - Tools

    func beginEdit(_ tool: ToolView) {
        guard SettingsLogic.toolEditable(source: tool.source, editableFlag: tool.editable) else { return }
        editingTool = tool
        editName = tool.name
        editGroup = tool.group ?? ""
        editIcon = tool.icon ?? ""
        editDescription = tool.description ?? ""
        editKeywords = tool.keywords.joined(separator: ", ")
        editAliases = tool.aliases.joined(separator: ", ")
        editError = ""
    }

    func cancelEdit() { editingTool = nil }

    func saveEdit() async {
        guard let tool = editingTool else { return }
        let name = editName.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else {
            editError = "名称不能为空"
            return
        }
        do {
            try await client.updateToolMetadata(
                id: tool.id,
                name: name,
                group: editGroup.isEmpty ? nil : editGroup,
                icon: editIcon.isEmpty ? nil : editIcon,
                description: editDescription.isEmpty ? nil : editDescription,
                keywords: SettingsLogic.splitCSV(editKeywords),
                aliases: SettingsLogic.splitCSV(editAliases)
            )
            editingTool = nil
            tools = try await client.listTools()
            setStatus("已更新工具元数据")
        } catch {
            editError = error.localizedDescription
        }
    }

    func confirmDelete(_ tool: ToolView) {
        guard SettingsLogic.toolEditable(source: tool.source, editableFlag: tool.editable) else { return }
        deletingTool = tool
    }

    func cancelDelete() { deletingTool = nil }

    func performDelete() async {
        guard let tool = deletingTool else { return }
        do {
            let result = try await client.uninstallUserTool(id: tool.id)
            deletingTool = nil
            tools = try await client.listTools()
            if let backup = result.backup {
                setStatus("已删除 \(tool.id)，备份：\(backup)")
            } else {
                setStatus(result.message ?? "已删除 \(tool.id)")
            }
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func openPath(_ path: String) {
        guard !path.isEmpty else { return }
        let url = URL(fileURLWithPath: path)
        // Never "launch" a directory: the data dir is named `com.quickbar.app`,
        // so `NSWorkspace.open` treats it as an app bundle and macOS answers
        // "com.quickbar 可能已损坏或不完整". Reveal folders in Finder instead.
        if PathOpenLogic.isDirectory(path) {
            NSWorkspace.shared.activateFileViewerSelecting([url])
        } else {
            NSWorkspace.shared.open(url)
        }
    }

    // MARK: - Deps / Pi / Maintain

    func installDep(_ package: String) async {
        depsBusy = true
        defer { depsBusy = false }
        do {
            let result = try await client.depsInstall(package: package)
            deps = result.deps
            depsOutput = result.outputTail
            setStatus(result.message, error: !result.ok)
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    /// Apply a modules-only reply (fast module/effort update). Keeps the cached
    /// agent list so the picker does not wait for model discovery.
    private func applyModulesOnly(_ view: AgentsStatusView) {
        guard let m = view.modules else { return }
        moduleSuggest = m.suggest
        moduleChat = m.chat
        moduleAutomation = m.automation
        moduleCreator = m.creator
        moduleSuggestEffort = m.suggestEffort
        moduleChatEffort = m.chatEffort
        moduleAutomationEffort = m.automationEffort
        moduleCreatorEffort = m.creatorEffort
        if !m.defaultEffort.isEmpty { defaultEffort = m.defaultEffort }
        // The cached view stays as-is: only module fields changed, and a full
        // re-decode of the agents payload belongs to `get_agents`.
        _ = agents
    }

    func applyAgents(_ view: AgentsStatusView) {
        agents = view
        defaultAgentId = view.defaultAgent
        defaultEffort = view.defaultEffort.isEmpty ? "default" : view.defaultEffort
        if let piAgent = view.agents.first(where: { $0.id == "pi" && !$0.placeholder }) {
            agentPiEnabled = piAgent.enabled
        }
        if let m = view.modules {
            moduleSuggest = m.suggest
            moduleSuggestEffort = m.suggestEffort
            moduleChatEffort = m.chatEffort
            moduleAutomationEffort = m.automationEffort
            moduleCreatorEffort = m.creatorEffort
            moduleChat = m.chat
            moduleAutomation = m.automation
            moduleCreator = m.creator
            if !m.defaultEffort.isEmpty {
                defaultEffort = m.defaultEffort
            }
        }
        if let expanded = expandedAgentId {
            agentForm = SettingsLogic.providerConfigDraft(agentId: expanded, from: view)
        }
    }

    private func pullAgentModelsAfterDiscovery() async {
        try? await Task.sleep(nanoseconds: 1_200_000_000)
        if let refreshed = try? await client.getAgentsStatus() {
            applyAgents(refreshed)
        }
        if let d = try? await client.getDefaultLlmModel() {
            applyDefaultLlm(d)
        }
        // If still empty, one bounded refresh (timeout-protected on daemon + IPC).
        if llmModels.filter({ !$0.id.isEmpty }).isEmpty {
            if let refreshed = try? await client.refreshAgents() {
                applyAgents(refreshed)
            }
            if let d = try? await client.getDefaultLlmModel() {
                applyDefaultLlm(d)
            }
        }
    }

    func toggleExpandAgent(_ id: String) {
        if expandedAgentId == id {
            expandedAgentId = nil
        } else {
            expandedAgentId = id
            agentForm = SettingsLogic.providerConfigDraft(agentId: id, from: agents)
        }
    }

    func refreshAgentsList() async {
        agentActionBusy = true
        agentActionMessage = ""
        defer { agentActionBusy = false }
        do {
            let view = try await client.refreshAgents()
            applyAgents(view)
            if let d = try? await client.getDefaultLlmModel() {
                applyDefaultLlm(d)
            }
            await refreshAgentPermissions()
            if let err = view.modelsError, !err.isEmpty {
                agentActionMessage = err
                setStatus("检测完成（模型发现失败，可重试）：\(err)", error: true)
            } else {
                setStatus("已刷新智能体检测（已检测 \(view.detectedCount)）")
            }
        } catch {
            agentActionMessage = error.localizedDescription
            setStatus(error.localizedDescription, error: true)
        }
    }

    func applyAgentPermissions(_ view: AgentPermissionsView) {
        agentPermissionDefault = view.defaultMode
        agentPermissionOverrides = view.overrides
        agentPermissionsError = ""
    }

    func refreshAgentPermissions() async {
        do {
            let view = try await client.getAgentPermissions()
            applyAgentPermissions(view)
        } catch {
            // Backend may not have shipped yet — keep defaults, surface softly.
            agentPermissionsError = error.localizedDescription
        }
    }

    func setAgentPermissionDefault(_ mode: AgentPermissionMode) async {
        agentPermissionsBusy = true
        defer { agentPermissionsBusy = false }
        do {
            let view = try await client.setAgentPermissions(defaultMode: mode)
            applyAgentPermissions(view)
            setStatus("已更新默认权限：\(mode.label)")
        } catch {
            agentPermissionsError = error.localizedDescription
            setStatus(error.localizedDescription, error: true)
        }
    }

    func setAgentPermissionOverride(providerId: String, mode: AgentPermissionMode) async {
        agentPermissionsBusy = true
        defer { agentPermissionsBusy = false }
        let next = AgentPermissionsLogic.mergeOverrides(
            existing: agentPermissionOverrides,
            providerId: providerId,
            mode: mode
        )
        do {
            let view = try await client.setAgentPermissions(overrides: next)
            applyAgentPermissions(view)
            setStatus("已更新 \(providerId) 权限：\(mode.providerOverrideLabel)")
        } catch {
            agentPermissionsError = error.localizedDescription
            setStatus(error.localizedDescription, error: true)
        }
    }

    func permissionOverride(for providerId: String) -> AgentPermissionMode {
        agentPermissionOverrides[providerId] ?? .own
    }

    func setDefaultAgentId(_ agent: String) async {
        do {
            let view = try await client.setDefaultAgent(agent)
            applyAgents(view)
            setStatus("默认智能体：\(agent)")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func setDefaultEffortValue(_ effort: String) async {
        do {
            let view = try await client.setDefaultEffort(effort)
            applyAgents(view)
            setStatus("默认推理强度：\(effort)")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func setAgentEnabled(id: String, enabled: Bool) async {
        do {
            let view = try await client.setAgentEnabled(agent: id, enabled: enabled)
            applyAgents(view)
            if let d = try? await client.getDefaultLlmModel() {
                applyDefaultLlm(d)
            }
            setStatus(enabled ? "已启用 \(id)" : "已禁用 \(id)")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func setAgentPiEnabled(_ enabled: Bool) async {
        await setAgentEnabled(id: "pi", enabled: enabled)
    }

    func probeAgent(_ id: String) async {
        agentActionBusy = true
        defer { agentActionBusy = false }
        do {
            let result = try await client.probeAgent(id)
            agentActionMessage = result.probe.statusLabel
                ?? SettingsLogic.detectStatusLabel(result.probe.status)
            if let refreshed = try? await client.getAgentsStatus() {
                applyAgents(refreshed)
            }
            setStatus("\(id)：\(agentActionMessage)")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func testAgent(_ id: String) async {
        agentActionBusy = true
        defer { agentActionBusy = false }
        do {
            let result = try await client.testAgentConnection(id)
            agentActionMessage = result.result.message
            setStatus(result.result.message, error: !result.result.ok)
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func copyAgentDiagnostics(_ agent: AgentProviderView) {
        var lines: [String] = [
            "id=\(agent.id)",
            "name=\(agent.name)",
            "installed=\(agent.installed)",
            "enabled=\(agent.enabled)",
            "status=\(agent.detectStatus ?? "-")",
        ]
        if let path = agent.commandPath { lines.append("command=\(path)") }
        if let version = agent.version { lines.append("version=\(version)") }
        if let detail = agent.detail { lines.append("detail=\(detail)") }
        let text = lines.joined(separator: "\n")
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        setStatus("已复制 \(agent.id) 诊断")
    }

    func openAgentDocs(_ agent: AgentProviderView) {
        guard let raw = agent.docsUrl, let url = URL(string: raw) else {
            setStatus("无文档链接", error: true)
            return
        }
        NSWorkspace.shared.open(url)
    }

    func saveExpandedAgentForm() async {
        guard let id = expandedAgentId else { return }
        switch agentForm.ipcParams() {
        case .failure(let err):
            setStatus(err.message, error: true)
        case .success(let params):
            agentActionBusy = true
            defer { agentActionBusy = false }
            do {
                let view = try await client.updateAgentProviderConfig(agent: id, params: params)
                applyAgents(view)
                setStatus("已保存 \(id) 配置")
            } catch {
                setStatus(error.localizedDescription, error: true)
            }
        }
    }

    func setModuleAgent(module: String, value: String) async {
        do {
            let view = try await client.setModuleAgent(module: module, value: value)
            applyModulesOnly(view)
            setStatus("已更新 \(module) 模块智能体覆盖")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func setModuleAgentEffort(module: String, effort: String) async {
        do {
            let view = try await client.setModuleAgentEffort(module: module, effort: effort)
            applyModulesOnly(view)
            setStatus("已更新 \(module) 模块推理强度")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func moduleAllowedProviders(_ module: String) -> [String] {
        agents?.modules?.providersByModule[module] ?? ["pi"]
    }

    // MARK: - Engines

    func applyEngines(_ view: EnginesStatusView) {
        if EngineSettingsLogic.shouldReplaceStatus(previous: engines, next: view) {
            engines = view
        }
        let merged = EngineSettingsLogic.mergeEngineModels(existing: engineModels, incoming: view.models)
        if merged != engineModels {
            engineModels = merged
        }
        if let expanded = expandedEngineId {
            let eng = view.engines.first(where: { $0.id == expanded })
            let draft = SettingsLogic.engineConfigDraft(engineId: expanded, from: view, engine: eng)
            if draft != engineForm {
                engineForm = draft
            }
        }
    }

    private func pullEnginesAfterDiscovery() async {
        try? await Task.sleep(nanoseconds: 800_000_000)
        await silentRefreshEngines()
    }

    /// Called when the 模型引擎 tab becomes visible: paint cache, refresh in background.
    func onEnginesTabAppear() {
        enginesTabAppearTask?.cancel()
        enginesTabAppearTask = Task { await ensureEnginesOnAppear() }
    }

    private func ensureEnginesOnAppear() async {
        let hasCache = hasCachedEngines
        let busy = engineActionBusy || engineSilentRefreshing
        if EngineSettingsLogic.shouldSilentRefreshOnEnter(
            hasCachedEngines: hasCache,
            isExplicitRefresh: engineActionBusy,
            isAlreadyRefreshing: busy
        ) {
            await silentRefreshEngines()
            return
        }
        if EngineSettingsLogic.shouldVisibleProbeOnEnter(
            hasCachedEngines: hasCache,
            isAlreadyRefreshing: busy
        ) {
            await refreshEnginesList(explicit: true)
        }
    }

    /// Cache-first get_engines: never sets engineActionBusy / never clears cards.
    func silentRefreshEngines() async {
        guard !engineSilentRefreshing else { return }
        engineSilentRefreshing = true
        defer { engineSilentRefreshing = false }
        do {
            let view = try await client.getEnginesStatus()
            applyEngines(view)
            enginesLastProbeFailed = false
            if let err = view.error, !err.isEmpty {
                engineActionMessage = err
            }
            if view.refreshing {
                Task { await self.pullEnginesAfterDiscovery() }
            }
        } catch {
            // Keep showing last cache; mark failure only when nothing to show.
            if !hasCachedEngines {
                enginesLastProbeFailed = true
                engineActionMessage = error.localizedDescription
            }
        }
    }

    func toggleExpandEngine(_ id: String) {
        if expandedEngineId == id {
            expandedEngineId = nil
        } else {
            expandedEngineId = id
            let eng = engines?.engines.first(where: { $0.id == id })
            engineForm = SettingsLogic.engineConfigDraft(engineId: id, from: engines, engine: eng)
            Task { await refreshEngineModels(id) }
        }
    }

    func refreshEnginesList(explicit: Bool = true) async {
        if explicit {
            engineActionBusy = true
            engineActionMessage = ""
        }
        defer {
            if explicit { engineActionBusy = false }
        }
        do {
            let view = try await client.refreshEngines()
            applyEngines(view)
            enginesLastProbeFailed = false
            if let err = view.error, !err.isEmpty {
                engineActionMessage = err
                setStatus("检测完成（部分失败，可重试）：\(err)", error: true)
            } else if explicit {
                setStatus("已刷新模型引擎检测（已检测 \(view.detectedCount)）")
            }
        } catch {
            enginesLastProbeFailed = true
            engineActionMessage = error.localizedDescription
            setStatus(error.localizedDescription, error: true)
        }
    }

    func refreshEngineModels(_ id: String) async {
        do {
            let models = try await client.listEngineModels(engine: id)
            if engineModels[id] != models {
                engineModels[id] = models
            }
        } catch {
            engineActionMessage = error.localizedDescription
        }
    }

    func setEngineEnabled(id: String, enabled: Bool) async {
        do {
            let view = try await client.setEngineEnabled(engine: id, enabled: enabled)
            applyEngines(view)
            setStatus(enabled ? "已启用 \(id)" : "已禁用 \(id)")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func setEngineAutoStart(id: String, autoStart: Bool) async {
        do {
            let view = try await client.setEngineAutoStart(engine: id, autoStart: autoStart)
            applyEngines(view)
            setStatus(autoStart ? "已开启 \(id) 自动启动" : "已关闭 \(id) 自动启动")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func runEngineAction(id: String, action: String, model: String? = nil) async {
        engineActionBusy = true
        defer { engineActionBusy = false }
        do {
            let resp = try await client.engineAction(engine: id, action: action, model: model)
            if let engines = resp.engines {
                applyEngines(engines)
            } else if let refreshed = try? await client.getEnginesStatus() {
                applyEngines(refreshed)
            }
            await refreshEngineModels(id)
            let msg = resp.result?.message ?? action
            engineActionMessage = msg
            setStatus(msg, error: !(resp.result?.ok ?? true))
        } catch {
            engineActionMessage = error.localizedDescription
            setStatus(error.localizedDescription, error: true)
        }
    }

    func saveExpandedEngineForm() async {
        guard let id = expandedEngineId else { return }
        switch engineForm.ipcParams() {
        case .failure(let err):
            setStatus(err.message, error: true)
        case .success(let params):
            engineActionBusy = true
            defer { engineActionBusy = false }
            do {
                let view = try await client.updateEngineConfig(engine: id, params: params)
                applyEngines(view)
                if id == "splash" {
                    splashConfig = try? await client.splashConfigGet()
                }
                setStatus("已保存 \(id) 配置")
            } catch {
                setStatus(error.localizedDescription, error: true)
            }
        }
    }

    func pickEngineModelsDir() async {
        guard let id = expandedEngineId, id == "splash" else { return }
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = "选择"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        engineForm.modelsRoot = url.path
        await saveExpandedEngineForm()
    }

    func pickEngineDraftDir() async {
        guard let id = expandedEngineId, id == "splash" else { return }
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = "选择"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        engineForm.draftRoot = url.path
        await saveExpandedEngineForm()
    }

    func clearEngineModelsDir() async {
        guard let id = expandedEngineId else { return }
        switch engineForm.ipcParams(clearModelsRoot: true) {
        case .failure(let err):
            setStatus(err.message, error: true)
        case .success(let params):
            do {
                let view = try await client.updateEngineConfig(engine: id, params: params)
                applyEngines(view)
                engineForm.modelsRoot = ""
                splashConfig = try? await client.splashConfigGet()
                setStatus("已清除模型目录")
            } catch {
                setStatus(error.localizedDescription, error: true)
            }
        }
    }

    func clearEngineDraftDir() async {
        guard let id = expandedEngineId else { return }
        switch engineForm.ipcParams(clearDraftRoot: true) {
        case .failure(let err):
            setStatus(err.message, error: true)
        case .success(let params):
            do {
                let view = try await client.updateEngineConfig(engine: id, params: params)
                applyEngines(view)
                engineForm.draftRoot = ""
                splashConfig = try? await client.splashConfigGet()
                setStatus("已清除 Draft 目录")
            } catch {
                setStatus(error.localizedDescription, error: true)
            }
        }
    }

    func openEngineLogs(_ engine: EngineProviderView) {
        if let path = engine.logsPath, !path.isEmpty {
            openPath(path)
            return
        }
        Task {
            do {
                if let path = try await client.engineLogsPath(engine: engine.id), !path.isEmpty {
                    openPath(path)
                } else {
                    setStatus("未找到 \(engine.name) 日志", error: true)
                }
            } catch {
                setStatus(error.localizedDescription, error: true)
            }
        }
    }

    func openEngineDocs(_ engine: EngineProviderView) {
        guard let raw = engine.docsUrl, let url = URL(string: raw) else {
            setStatus("无文档链接", error: true)
            return
        }
        NSWorkspace.shared.open(url)
    }

    func copyEngineDiagnostics(_ engine: EngineProviderView) {
        var lines: [String] = [
            "id=\(engine.id)",
            "name=\(engine.name)",
            "installed=\(engine.installed)",
            "enabled=\(engine.enabled)",
            "runState=\(engine.runState)",
            "port=\(engine.port)",
        ]
        if let path = engine.commandPath { lines.append("command=\(path)") }
        if let version = engine.version { lines.append("version=\(version)") }
        if let model = engine.currentModel { lines.append("model=\(model)") }
        if let detail = engine.detail { lines.append("detail=\(detail)") }
        if let diag = engine.diagnostics { lines.append("diagnostics=\(diag)") }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(lines.joined(separator: "\n"), forType: .string)
        setStatus("已复制 \(engine.id) 诊断")
    }

    func configurePi() async {
        piBusy = true
        defer { piBusy = false }
        do {
            let result = try await client.configurePi()
            pi = result.status
            piMessage = result.message
            setStatus(result.message, error: !result.ok)
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func exportDiagnostics() async {
        do {
            let text = try await client.diagnosticsText(appVersion: version)
            let panel = NSSavePanel()
            panel.nameFieldStringValue = "quickbar-diagnostics.txt"
            guard panel.runModal() == .OK, let url = panel.url else { return }
            try text.write(to: url, atomically: true, encoding: .utf8)
            setStatus("已导出诊断到 \(url.path)")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    func clearStats() async {
        do {
            try await client.clearUsageStats()
            setStatus("已清零 usage stats")
            await refreshToolUsageStats()
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    /// Called when 维护 becomes visible: paint cache, refresh health in background.
    func onMaintainTabAppear() {
        refreshNotificationPermissionHint()
        healthRefreshTask?.cancel()
        healthRefreshTask = Task { await ensureHealthOnAppear() }
    }

    /// Called when 工具 becomes visible so usage captions stay current.
    func onToolsTabAppear() {
        Task { await refreshToolUsageStats() }
    }

    private func ensureHealthOnAppear() async {
        let hasCache = hasCachedHealth
        let busy = healthRefreshing
        if HealthSummaryLogic.shouldSilentRefreshOnEnter(
            hasCachedSummary: hasCache,
            isExplicitRefresh: false,
            isAlreadyRefreshing: busy
        ) {
            await silentRefreshHealth()
            return
        }
        if HealthSummaryLogic.shouldFetchOnEnter(
            hasCachedSummary: hasCache,
            isAlreadyRefreshing: busy
        ) {
            await silentRefreshHealth()
        }
    }

    /// Cache-first health_summary: never clears the last snapshot.
    func silentRefreshHealth() async {
        guard !healthRefreshing else { return }
        healthRefreshing = true
        defer { healthRefreshing = false }
        do {
            let summary = try await client.healthSummary()
            healthSummary = summary
            healthLastFetchFailed = false
        } catch {
            if healthSummary == nil {
                healthLastFetchFailed = true
            }
        }
    }

    func refreshHealth(explicit: Bool = true) async {
        if explicit {
            healthRefreshing = true
        }
        defer {
            if explicit { healthRefreshing = false }
        }
        do {
            let summary = try await client.healthSummary()
            healthSummary = summary
            healthLastFetchFailed = false
            if explicit {
                setStatus("已刷新运行状态")
            }
        } catch {
            healthLastFetchFailed = true
            if explicit {
                setStatus(HealthSummaryLogic.failedMessage, error: true)
            }
        }
    }

    func refreshToolUsageStats() async {
        let prefsURL = QuickbarPaths.dataDir().appendingPathComponent("preferences.json")
        var usage: [String: ToolUsageStat] = [:]
        if let data = try? Data(contentsOf: prefsURL) {
            usage = ToolUsageStatsLogic.aggregateFromPreferencesJSON(data)
        }
        var auditStats: [String: ToolUsageStat] = [:]
        if usage.isEmpty, let records = try? await client.getAuditTail(limit: 5000) {
            auditStats = ToolUsageStatsLogic.aggregateFromAudit(
                records.map { (toolId: $0.toolId, tsStart: $0.tsStart) }
            )
        }
        toolUsageStats = ToolUsageStatsLogic.merged(usage: usage, audit: auditStats)
    }

    func resetPrefsConfirm() async {
        let alert = NSAlert()
        alert.messageText = "重置偏好？"
        alert.informativeText = "将恢复主题、透明度、快捷键、AI/语义等默认值（工具文件不受影响）。"
        alert.addButton(withTitle: "重置")
        alert.addButton(withTitle: "取消")
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        do {
            try await client.resetPrefs()
            await refreshAll()
            setStatus("已重置偏好")
        } catch {
            setStatus(error.localizedDescription, error: true)
        }
    }

    private func pickDirectory(title: String) async -> URL? {
        await withCheckedContinuation { cont in
            let panel = NSOpenPanel()
            panel.canChooseFiles = false
            panel.canChooseDirectories = true
            panel.allowsMultipleSelection = false
            panel.message = title
            panel.prompt = "选择"
            cont.resume(returning: panel.runModal() == .OK ? panel.url : nil)
        }
    }
}

struct SemanticSettingsSnapshot {
    var enabled = true
    var embeddingModel = ""
    var resolvedModel = ""
    var provider = "lexical"
    var availableModels: [String] = []
    var recommended: [RecommendedEmbeddingModel] = []
    var keepAlive = "30m"
    var ollamaRunning = false
    var ollamaBinaryFound = false
    var detail = ""
    var detectBusy = false

    mutating func apply(_ s: SemanticSettingsView) {
        enabled = s.enabled
        embeddingModel = s.embeddingModel
        resolvedModel = s.resolvedModel
        provider = s.provider
        availableModels = s.availableModels
        recommended = s.recommendedModels
        keepAlive = s.keepAlive
        ollamaRunning = s.ollamaRunning
        ollamaBinaryFound = s.ollamaBinaryFound
        detail = s.detail ?? s.ollamaDetail ?? ""
    }
}
