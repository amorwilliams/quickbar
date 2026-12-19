import Foundation

public enum IPCError: Error, Equatable, LocalizedError {
    case notRunning
    case timeout
    case transport(String)
    case remote(String, code: String?)
    case decoding(String)
    case cancelled

    public var errorDescription: String? {
        switch self {
        case .notRunning: return "daemon not running"
        case .timeout: return "IPC timeout"
        case .transport(let m): return m
        case .remote(let m, let code):
            if let code { return "\(m) (\(code))" }
            return m
        case .decoding(let m): return "decode: \(m)"
        case .cancelled: return "cancelled"
        }
    }
}

public struct IPCClientConfiguration: Sendable {
    public var socketPath: String
    public var connectTimeout: TimeInterval
    public var writeTimeout: TimeInterval
    public var defaultReadTimeout: TimeInterval
    public var methodTimeouts: [String: TimeInterval]

    public init(
        socketPath: String = QuickbarPaths.socketPath(),
        connectTimeout: TimeInterval = 0.4,
        writeTimeout: TimeInterval = 5,
        defaultReadTimeout: TimeInterval = 5,
        methodTimeouts: [String: TimeInterval] = [
            "ping": 0.5,
            "list_tools": 5,
            "search_tools": 5,
            "status": 5,
            "suggest_tools": 120,
            "search_history": 30,
            "get_audit_tail": 5,
            "run": 300,
            "creator_start": 300,
            "creator_retry": 300,
            "creator_test": 300,
            "creator_install": 60,
            "deps_install": 300,
            "pull_embedding_model": 300,
            "automation_run": 360,
            "automation_confirm_run": 360,
            "automation_cancel_run": 12,
            "automation_cancel": 12,
            "cancel_automation_run": 12,
            "chat_complete": 180,
            "chat_search": 8,
            "chat_list": 8,
            "chat_show": 8,
            "chat_supersede_message": 8,
            "capability_invoke": 120,
            // Agent probe / model discovery can take longer than the 5s default.
            "get_agents": 30,
            "agents_status": 30,
            "list_agents": 30,
            "refresh_agents": 45,
            "probe_agent": 30,
            "agent_probe": 30,
            "test_agent_connection": 30,
            "list_agent_models": 30,
            "agent_models": 30,
            "get_default_llm_model": 30,
            "list_llm_models": 30,
            "update_agent_provider_config": 30,
            "set_agent_enabled": 20,
            "set_default_agent": 20,
            "set_default_effort": 20,
            "set_module_agent": 20,
            "chat_context": 15,
            "automation_draft": 120,
            "get_agent_permissions": 10,
            "set_agent_permissions": 10,
        ]
    ) {
        self.socketPath = socketPath
        self.connectTimeout = connectTimeout
        self.writeTimeout = writeTimeout
        self.defaultReadTimeout = defaultReadTimeout
        self.methodTimeouts = methodTimeouts
    }

    public func timeout(for method: String) -> TimeInterval {
        methodTimeouts[method] ?? defaultReadTimeout
    }
}

public final class IPCClient: @unchecked Sendable {
    public var configuration: IPCClientConfiguration

    public init(configuration: IPCClientConfiguration = IPCClientConfiguration()) {
        self.configuration = configuration
    }

    public func call<T: Decodable>(
        _ method: String,
        params: [String: Any] = [:],
        timeout: TimeInterval? = nil,
        as type: T.Type = T.self
    ) async throws -> T {
        try await withCheckedThrowingContinuation { cont in
            DispatchQueue.global(qos: .userInitiated).async {
                do {
                    let value: T = try self.callSync(method, params: params, timeout: timeout, as: type)
                    cont.resume(returning: value)
                } catch {
                    cont.resume(throwing: error)
                }
            }
        }
    }

    public func callSync<T: Decodable>(
        _ method: String,
        params: [String: Any] = [:],
        timeout: TimeInterval? = nil,
        as type: T.Type = T.self
    ) throws -> T {
        let id = UUID().uuidString
        let readTimeout = timeout ?? configuration.timeout(for: method)
        let request: [String: Any] = [
            "id": id,
            "method": method,
            "params": params,
        ]
        guard JSONSerialization.isValidJSONObject(request) else {
            throw IPCError.decoding("params not JSON-serializable")
        }
        let body = try JSONSerialization.data(withJSONObject: request, options: [])
        guard let line = String(data: body, encoding: .utf8) else {
            throw IPCError.decoding("request UTF-8")
        }

        let sock = UnixSocket()
        defer { sock.close() }
        do {
            try sock.connect(path: configuration.socketPath, timeout: configuration.connectTimeout)
        } catch let e as UnixSocket.Error {
            throw mapSocket(e, connecting: true)
        }

        do {
            try sock.writeLine(line, timeout: configuration.writeTimeout)
        } catch let e as UnixSocket.Error {
            throw mapSocket(e, connecting: false)
        }

        let responseLine: String
        do {
            responseLine = try sock.readLine(timeout: readTimeout)
        } catch let e as UnixSocket.Error {
            throw mapSocket(e, connecting: false)
        }

        return try decodeResponse(responseLine, expectedId: id, as: type)
    }

    public func decodeResponse<T: Decodable>(
        _ line: String,
        expectedId: String?,
        as type: T.Type
    ) throws -> T {
        guard let data = line.data(using: .utf8) else {
            throw IPCError.decoding("response UTF-8")
        }
        let obj: [String: Any]
        do {
            guard let parsed = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
                throw IPCError.decoding("response not object")
            }
            obj = parsed
        } catch let e as IPCError {
            throw e
        } catch {
            throw IPCError.decoding(error.localizedDescription)
        }

        if let expectedId, let rid = obj["id"] as? String, rid != expectedId {
            throw IPCError.decoding("response id mismatch")
        }

        let ok = obj["ok"] as? Bool ?? false
        if !ok {
            let err = (obj["error"] as? String) ?? "remote error"
            let code = obj["code"] as? String
            throw IPCError.remote(err, code: code)
        }

        guard obj["result"] != nil else {
            // Allow null/missing for Void-like Empty
            if T.self == EmptyResult.self {
                return EmptyResult() as! T
            }
            throw IPCError.decoding("missing result")
        }

        let resultData: Data
        let rawResult = obj["result"] as Any
        if rawResult is NSNull {
            if T.self == EmptyResult.self {
                return EmptyResult() as! T
            }
            throw IPCError.decoding("null result")
        }
        do {
            // `.fragmentsAllowed` accepts string/number/bool results without throwing
            // an uncatchable NSInvalidArgumentException from JSONSerialization.
            resultData = try JSONSerialization.data(
                withJSONObject: rawResult,
                options: [.fragmentsAllowed]
            )
        } catch {
            throw IPCError.decoding("result serialize: \(error.localizedDescription)")
        }

        do {
            return try JSONDecoder().decode(T.self, from: resultData)
        } catch {
            throw IPCError.decoding(String(describing: error))
        }
    }

    private func mapSocket(_ e: UnixSocket.Error, connecting: Bool) -> IPCError {
        switch e {
        case .connectTimeout, .readTimeout, .writeTimeout:
            return .timeout
        case .connectFailed:
            return .notRunning
        case .closed:
            return connecting ? .notRunning : .transport(e.localizedDescription)
        case .lineTooLarge:
            return .transport(e.localizedDescription)
        default:
            return .transport(e.localizedDescription)
        }
    }

    // MARK: - Method wrappers

    public func ping(timeout: TimeInterval = 0.5) async throws -> PingResult {
        try await call("ping", timeout: timeout)
    }

    public func listTools() async throws -> [ToolView] {
        try await call("list_tools")
    }

    public func searchTools(query: String, limit: Int? = nil) async throws -> [SearchHit] {
        var params: [String: Any] = ["query": query]
        if let limit { params["limit"] = limit }
        return try await call("search_tools", params: params)
    }

    public func suggestTools(query: String) async throws -> [SuggestionCandidate] {
        try await call("suggest_tools", params: ["query": query])
    }

    public func suggestCancel() async throws {
        let _: EmptyResult = try await call("suggest_cancel")
    }

    public func chatContext() async throws -> ChatContextView {
        try await call("chat_context")
    }

    public func getAgentPermissions() async throws -> AgentPermissionsView {
        try await call("get_agent_permissions")
    }

    public func setAgentPermissions(
        defaultMode: AgentPermissionMode? = nil,
        overrides: [String: AgentPermissionMode]? = nil
    ) async throws -> AgentPermissionsView {
        let params = AgentPermissionsView().setParams(defaultMode: defaultMode, overrides: overrides)
        return try await call("set_agent_permissions", params: params)
    }

    public func setAgentPermissions(params: [String: Any]) async throws -> AgentPermissionsView {
        try await call("set_agent_permissions", params: params)
    }

    public func run(
        tool: String,
        action: String,
        model: String? = nil,
        confirmed: Bool? = nil,
        source: String? = "panel"
    ) async throws -> ActionResult {
        var params: [String: Any] = ["tool": tool, "action": action]
        if let model { params["model"] = model }
        if let confirmed { params["confirmed"] = confirmed }
        if let source { params["source"] = source }
        return try await call("run", params: params)
    }

    public func status(tool: String? = nil) async throws -> ToolRuntimeStatus {
        var params: [String: Any] = [:]
        if let tool { params["tool"] = tool }
        return try await call("status", params: params)
    }

    public func reload() async throws -> [ToolView] {
        try await call("reload")
    }

    public func themeGet() async throws -> ThemeStatus {
        try await call("theme_get")
    }

    public func themeSet(preference: ThemePreference) async throws -> ThemeStatus {
        try await call("theme_set", params: ["preference": preference.rawValue])
    }

    public func spotlightOpacityGet() async throws -> UInt8 {
        try await call("spotlight_opacity_get")
    }

    public func spotlightOpacitySet(percent: UInt8) async throws -> UInt8 {
        try await call("spotlight_opacity_set", params: ["percent": percent])
    }

    public func getGlobalShortcut() async throws -> ShortcutStatus {
        try await call("get_global_shortcut")
    }

    public func setGlobalShortcut(accelerator: String?, clear: Bool = false, restoreDefault: Bool = false) async throws -> ShortcutStatus {
        var params: [String: Any] = [:]
        if let accelerator { params["accelerator"] = accelerator }
        if clear { params["clear"] = true }
        if restoreDefault { params["restoreDefault"] = true }
        return try await call("set_global_shortcut", params: params)
    }

    public func getCreatorShortcut() async throws -> ShortcutStatus {
        try await call("get_creator_shortcut")
    }

    public func setCreatorShortcut(accelerator: String?, clear: Bool = false, restoreDefault: Bool = false) async throws -> ShortcutStatus {
        var params: [String: Any] = [:]
        if let accelerator { params["accelerator"] = accelerator }
        if clear { params["clear"] = true }
        if restoreDefault { params["restoreDefault"] = true }
        return try await call("set_creator_shortcut", params: params)
    }

    public func shortcutGet(kind: String) async throws -> ShortcutStatus {
        try await call("shortcut_get", params: ["kind": kind])
    }

    public func shortcutSet(
        kind: String,
        accelerator: String? = nil,
        clear: Bool = false,
        restoreDefault: Bool = false
    ) async throws -> ShortcutStatus {
        var params: [String: Any] = ["kind": kind]
        if let accelerator { params["accelerator"] = accelerator }
        if clear { params["clear"] = true }
        if restoreDefault { params["restoreDefault"] = true }
        return try await call("shortcut_set", params: params)
    }

    public func getToolsDirs() async throws -> ToolsDirsView {
        try await call("tools_dirs")
    }

    public func getDepsStatus() async throws -> DepsStatus {
        try await call("deps_status")
    }

    public func depsInstall(package: String) async throws -> DepsInstallResult {
        try await call("deps_install", params: ["package": package])
    }

    public func splashConfigGet(tool: String? = "splash") async throws -> SplashConfigView {
        var params: [String: Any] = [:]
        if let tool { params["tool"] = tool }
        return try await call("get_splash_config", params: params)
    }

    public func splashConfigSet(
        modelsRoot: String? = nil,
        draftRoot: String? = nil,
        clearModelsRoot: Bool = false,
        clearDraftRoot: Bool = false
    ) async throws -> SplashConfigView {
        var params: [String: Any] = [:]
        if let modelsRoot { params["modelsRoot"] = modelsRoot }
        if let draftRoot { params["draftRoot"] = draftRoot }
        if clearModelsRoot { params["clearModelsRoot"] = true }
        if clearDraftRoot { params["clearDraftRoot"] = true }
        return try await call("splash_config_set", params: params)
    }

    public func models(tool: String? = nil) async throws -> [ModelListing] {
        var params: [String: Any] = [:]
        if let tool { params["tool"] = tool }
        return try await call("models", params: params)
    }

    public func getAiSuggestions() async throws -> String {
        try await call("get_ai_suggestions")
    }

    public func setAiSuggestions(_ provider: String) async throws -> String {
        try await call("set_ai_suggestions", params: ["provider": provider])
    }

    public func listSuggestionModels() async throws -> [SuggestionModelOption] {
        try await call("list_suggestion_models")
    }

    public func listLlmModels() async throws -> [LlmModelOption] {
        try await call("list_llm_models")
    }

    public func getDefaultLlmModel() async throws -> DefaultLlmModelView {
        try await call("get_default_llm_model")
    }

    public func setDefaultLlmModel(_ model: String) async throws -> DefaultLlmModelView {
        try await call("set_default_llm_model", params: ["model": model])
    }

    public func getAgentsStatus() async throws -> AgentsStatusView {
        try await call("get_agents")
    }

    public func refreshAgents() async throws -> AgentsStatusView {
        try await call("refresh_agents")
    }

    public func setDefaultAgent(_ agent: String) async throws -> AgentsStatusView {
        try await call("set_default_agent", params: ["agent": agent])
    }

    public func setDefaultEffort(_ effort: String) async throws -> AgentsStatusView {
        try await call("set_default_effort", params: ["effort": effort])
    }

    public func setAgentPiEnabled(_ enabled: Bool) async throws -> AgentsStatusView {
        try await call("set_agent_pi_enabled", params: ["enabled": enabled])
    }

    public func setAgentEnabled(agent: String, enabled: Bool) async throws -> AgentsStatusView {
        try await call("set_agent_enabled", params: ["agent": agent, "enabled": enabled])
    }

    public func setModuleAgent(module: String, value: String) async throws -> AgentsStatusView {
        try await call("set_module_agent", params: ["module": module, "value": value])
    }

    public func setModuleAgentEffort(module: String, effort: String) async throws -> AgentsStatusView {
        try await call("set_module_agent_effort", params: ["module": module, "effort": effort])
    }

    public func probeAgent(_ agent: String) async throws -> AgentProbeResultView {
        try await call("probe_agent", params: ["agent": agent])
    }

    public func testAgentConnection(_ agent: String) async throws -> AgentTestResultView {
        try await call("test_agent_connection", params: ["agent": agent])
    }

    public func updateAgentProviderConfig(agent: String, params: [String: Any]) async throws -> AgentsStatusView {
        var merged = params
        merged["agent"] = agent
        return try await call("update_agent_provider_config", params: merged)
    }

    public func agentEffortOptions(agent: String, model: String) async throws -> [String] {
        struct EffortOpts: Decodable {
            let options: [String]
        }
        let view: EffortOpts = try await call(
            "agent_effort_options",
            params: ["agent": agent, "model": model]
        )
        return view.options
    }

    public func getEnginesStatus() async throws -> EnginesStatusView {
        try await call("get_engines")
    }

    public func refreshEngines() async throws -> EnginesStatusView {
        try await call("refresh_engines")
    }

    public func setEngineEnabled(engine: String, enabled: Bool) async throws -> EnginesStatusView {
        try await call("set_engine_enabled", params: ["engine": engine, "enabled": enabled])
    }

    public func setEngineAutoStart(engine: String, autoStart: Bool) async throws -> EnginesStatusView {
        try await call("set_engine_auto_start", params: ["engine": engine, "autoStart": autoStart])
    }

    public func updateEngineConfig(engine: String, params: [String: Any]) async throws -> EnginesStatusView {
        var merged = params
        merged["engine"] = engine
        return try await call("update_engine_config", params: merged)
    }

    public func engineAction(engine: String, action: String, model: String? = nil) async throws -> EngineActionResponseView {
        var params: [String: Any] = ["engine": engine, "action": action]
        if let model { params["model"] = model }
        return try await call("engine_action", params: params)
    }

    public func listEngineModels(engine: String) async throws -> [EngineModelView] {
        struct ModelsPayload: Decodable {
            let models: [EngineModelView]
        }
        let view: ModelsPayload = try await call("list_engine_models", params: ["engine": engine])
        return view.models
    }

    public func engineLogsPath(engine: String) async throws -> String? {
        struct LogsPayload: Decodable {
            let path: String?
        }
        let view: LogsPayload = try await call("engine_logs", params: ["engine": engine])
        return view.path
    }

    public func getSemanticSettings() async throws -> SemanticSettingsView {
        try await call("get_semantic_settings")
    }

    public func refreshSemanticSettings() async throws -> SemanticSettingsView {
        try await call("refresh_semantic_settings")
    }

    public func setSemanticSettings(
        enabled: Bool? = nil,
        embeddingModel: String? = nil,
        embeddingKeepAlive: String? = nil
    ) async throws -> SemanticSettingsView {
        var params: [String: Any] = [:]
        if let enabled { params["enabled"] = enabled }
        if let embeddingModel { params["embeddingModel"] = embeddingModel }
        if let embeddingKeepAlive { params["embeddingKeepAlive"] = embeddingKeepAlive }
        return try await call("set_semantic_settings", params: params)
    }

    public func pullEmbeddingModel(_ model: String) async throws -> OllamaPullResult {
        try await call("pull_embedding_model", params: ["model": model])
    }

    public func getAutostart() async throws -> AutostartStatus {
        try await call("get_autostart")
    }

    public func setAutostart(enabled: Bool) async throws -> AutostartStatus {
        try await call("set_autostart", params: ["enabled": enabled])
    }

    public func getWizardStatus() async throws -> WizardStatus {
        try await call("get_wizard_status")
    }

    public func setWizardCompleted(_ completed: Bool) async throws -> WizardStatus {
        try await call("set_wizard_completed", params: ["completed": completed])
    }

    public func getPiStatus() async throws -> PiStatus {
        try await call("get_pi_status")
    }

    public func configurePi() async throws -> PiConfigureResult {
        try await call("configure_pi")
    }

    public func getMetrics() async throws -> MetricsReport {
        try await call("get_metrics")
    }

    public func healthSummary() async throws -> HealthSummary {
        try await call("health_summary")
    }

    /// Fire-and-forget friendly recorder. Callers should ignore errors so sampling never blocks UI.
    public func perfRecord(kind: String, durationMs: Int, detail: String? = nil) async throws {
        var params: [String: Any] = [
            "kind": kind,
            "durationMs": durationMs,
        ]
        if let detail, !detail.isEmpty {
            params["detail"] = detail
        }
        let _: EmptyResult = try await call("perf_record", params: params)
    }

    public func getPermissionsReport() async throws -> [PermissionRow] {
        try await call("get_permissions_report")
    }

    public func clearUsageStats() async throws {
        let _: EmptyResult = try await call("clear_usage_stats")
    }

    public func resetPrefs() async throws {
        let _: EmptyResult = try await call("reset_prefs")
    }

    /// Paths for the local prefs file (`prefs` IPC).
    public func prefsInfo() async throws -> PrefsInfoView {
        try await call("prefs")
    }

    /// Cancel a `running` / `needs_confirmation` automation run.
    public func automationCancelRun(runId: String) async throws {
        let _: EmptyResult = try await call(
            AutomationCancelRunLogic.ipcMethod,
            params: ["runId": runId]
        )
    }

    public func diagnosticsText(appVersion: String? = nil) async throws -> String {
        var params: [String: Any] = [:]
        if let appVersion { params["appVersion"] = appVersion }
        return try await call("diagnostics_text", params: params)
    }

    public func updateToolMetadata(
        id: String,
        name: String,
        group: String? = nil,
        icon: String? = nil,
        description: String? = nil,
        keywords: [String] = [],
        aliases: [String] = []
    ) async throws {
        var params: [String: Any] = [
            "id": id,
            "name": name,
            "keywords": keywords,
            "aliases": aliases,
        ]
        if let group { params["group"] = group }
        if let icon { params["icon"] = icon }
        if let description { params["description"] = description }
        let _: EmptyResult = try await call("update_tool_metadata", params: params)
    }

    public func uninstallUserTool(id: String, force: Bool = true) async throws -> UninstallResult {
        try await call("uninstall_user_tool", params: ["id": id, "force": force])
    }

    public func getCreatorBootstrap() async throws -> CreatorBootstrap {
        try await call("get_creator_bootstrap")
    }

    public func getCreatorProviders() async throws -> [ProviderStatus] {
        try await call("get_creator_providers")
    }

    public func getCreatorDraft() async throws -> CreatorDraftView? {
        do {
            let draft: CreatorDraftView = try await call("get_creator_draft")
            return draft
        } catch IPCError.decoding {
            return nil
        }
    }

    public func creatorStart(
        provider: String,
        prompt: String,
        runtime: String? = nil,
        toolId: String? = nil,
        name: String? = nil,
        model: String? = nil,
        timeoutSecs: UInt64? = nil,
        retryErrors: String? = nil
    ) async throws -> CreatorDraftView {
        var params: [String: Any] = ["provider": provider, "prompt": prompt]
        if let runtime { params["runtime"] = runtime }
        if let toolId { params["toolId"] = toolId }
        if let name { params["name"] = name }
        if let model { params["model"] = model }
        if let timeoutSecs { params["timeoutSecs"] = timeoutSecs }
        if let retryErrors { params["retryErrors"] = retryErrors }
        return try await call("creator_start", params: params)
    }

    public func creatorCancel() async throws -> CreatorDraftView? {
        do {
            return try await call("creator_cancel")
        } catch IPCError.decoding {
            return nil
        }
    }

    public func creatorDiscard() async throws -> CreatorDraftView? {
        do {
            return try await call("creator_discard")
        } catch IPCError.decoding {
            return nil
        }
    }

    public func creatorRetry() async throws -> CreatorDraftView {
        try await call("creator_retry")
    }

    public func creatorTest(action: String? = nil) async throws -> CreatorDraftView {
        var params: [String: Any] = [:]
        if let action { params["action"] = action }
        return try await call("creator_test", params: params)
    }

    public func creatorInstall(force: Bool = false) async throws -> CreatorDraftView {
        try await call("creator_install", params: ["force": force])
    }

    public func pinTool(_ toolId: String) async throws -> [ToolView] {
        try await call("pin_tool", params: ["tool": toolId])
    }

    public func unpinTool(_ toolId: String) async throws -> [ToolView] {
        try await call("unpin_tool", params: ["tool": toolId])
    }

    public func movePinnedTool(_ toolId: String, direction: String) async throws -> [ToolView] {
        try await call("move_pinned_tool", params: ["tool": toolId, "direction": direction])
    }

    public func getAuditTail(limit: Int = 80) async throws -> [AuditRecord] {
        try await call("get_audit_tail", params: ["limit": limit])
    }

    public func searchHistory(query: String, limit: Int? = 50, sinceTs: UInt64? = nil) async throws -> HistorySearchResult {
        var params: [String: Any] = ["query": query]
        if let limit { params["limit"] = limit }
        if let sinceTs { params["sinceTs"] = sinceTs }
        return try await call("search_history", params: params)
    }

    public func listChats(query: String? = nil) async throws -> [ChatSessionSummaryView] {
        var params: [String: Any] = [:]
        if let query, !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            params["query"] = query
        }
        return try await call("chat_list", params: params)
    }

    public func searchChats(query: String, limit: Int = ChatHistoryLogic.listLimit) async throws -> [ChatSearchHit] {
        try await call("chat_search", params: ["query": query, "limit": limit])
    }

    public func showChat(id: String) async throws -> ChatSessionView {
        try await call("chat_show", params: ["id": id])
    }

    public func supersedeChatMessage(id: String, ordinal: Int, supersededBy: Int) async throws {
        let _: EmptyResult = try await call(
            "chat_supersede_message",
            params: [
                "id": id,
                "ordinal": ordinal,
                "supersededBy": supersededBy,
            ]
        )
    }

    public func shutdown() async throws {
        let _: EmptyResult = try await call("shutdown", timeout: 2)
    }

    /// Invoke a catalog capability. Confirm retries must include `confirmationToken`.
    public func capabilityInvoke(params: [String: Any]) async throws -> CapabilityInvokeResult {
        try await call("capability_invoke", params: params)
    }

    /// Confirm a paused automation run and resume remaining planned calls.
    public func automationConfirmRun(
        runId: String,
        capabilityId: String,
        confirmationToken: String
    ) async throws -> AutomationRunView {
        try await call(
            "automation_confirm_run",
            params: [
                "runId": runId,
                "capabilityId": capabilityId,
                "confirmationToken": confirmationToken,
            ]
        )
    }
}

public struct EmptyResult: Decodable, Equatable {
    public init() {}

    public init(from decoder: Decoder) throws {
        // Accept null, empty object, or any ignored value.
        _ = try? decoder.singleValueContainer()
    }
}
