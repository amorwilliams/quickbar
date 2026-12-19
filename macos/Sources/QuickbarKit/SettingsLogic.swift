import Foundation

public enum SettingsTabId: String, CaseIterable, Identifiable, Sendable {
    case general
    case agents
    case engines
    case shortcuts
    case tools
    case deps
    case maintain

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .general: return "通用"
        case .agents: return "智能体"
        case .engines: return "模型引擎"
        case .shortcuts: return "快捷键"
        case .tools: return "工具与目录"
        case .deps: return "依赖"
        case .maintain: return "维护"
        }
    }

    /// Sidebar order: 通用 → 智能体 → 模型引擎 → …
    public static let sidebarOrder: [SettingsTabId] = Array(SettingsTabId.allCases)
}

public enum WizardStepId: String, CaseIterable, Identifiable, Sendable {
    case detect
    case brew
    case splash
    case runtimes
    case models
    case pi
    case done

    public var id: String { rawValue }

    public var label: String {
        switch self {
        case .detect: return "环境检测"
        case .brew: return "Homebrew"
        case .splash: return "Splash"
        case .runtimes: return "运行时"
        case .models: return "模型目录"
        case .pi: return "Pi"
        case .done: return "完成"
        }
    }

    public var optional: Bool {
        self == .runtimes || self == .pi
    }

    public static let ordered: [WizardStepId] = Array(WizardStepId.allCases)
}

public enum SettingsLogic {
    /// Short one-line subtitle for the local semantic-rerank row.
    ///
    /// The old copy stacked `使用 Ollama embedding (…keep_alive…)。backend: … ·
    /// resolved: …` over two lines; keep it to provider · model · keep_alive and
    /// leave the long detail for the tooltip.
    public static func semanticRerankSubtitle(
        provider: String,
        resolvedModel: String,
        keepAlive: String
    ) -> String {
        let label: String = {
            switch provider.trimmingCharacters(in: .whitespaces).lowercased() {
            case "ollama": return "Ollama"
            case "splash": return "Splash"
            case "": return "—"
            default: return provider
            }
        }()
        let model = resolvedModel.trimmingCharacters(in: .whitespaces)
        var parts = [label]
        if !model.isEmpty { parts.append(model) }
        let ka = keepAlive.trimmingCharacters(in: .whitespaces)
        if !ka.isEmpty { parts.append("keep_alive \(ka)") }
        return parts.joined(separator: " · ")
    }

    /// Distinct tag labels for a tool row: source, kind, group — de-duplicated
    /// (source `builtin` and type `builtin` are the same chip) and never empty.
    public static func toolManageTags(_ tool: ToolView) -> [String] {
        var seen = Set<String>()
        var out: [String] = []
        for raw in [tool.source, tool.toolType, tool.group ?? ""] {
            let tag = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !tag.isEmpty else { continue }
            let key = tag.lowercased()
            guard seen.insert(key).inserted else { continue }
            out.append(tag)
        }
        return out
    }

    public static let opacityMin: UInt8 = 55
    public static let opacityMax: UInt8 = 100
    public static let opacityDefault: UInt8 = 93

    public static func clampOpacity(_ value: Int) -> UInt8 {
        UInt8(max(Int(opacityMin), min(Int(opacityMax), value)))
    }

    public static func sourceLabel(_ source: String?) -> String {
        switch source {
        case "env": return "来源：环境变量"
        case "prefs": return "来源：用户设置"
        case "yaml": return "来源：tools/splash.yaml"
        default: return "来源：未设置"
        }
    }

    public static func formatProbe(_ probe: BinaryProbe?, missing: String) -> (text: String, ok: Bool) {
        guard let probe, probe.found else { return (missing, false) }
        var bits: [String] = []
        if let path = probe.path, !path.isEmpty { bits.append(path) }
        if let version = probe.version, !version.isEmpty { bits.append(version) }
        return (bits.isEmpty ? "已安装" : bits.joined(separator: " · "), true)
    }

    public static func toolEditable(source: String, editableFlag: Bool) -> Bool {
        editableFlag || source == "home" || source == "data"
    }

    public static func splitCSV(_ raw: String) -> [String] {
        raw
            .split(whereSeparator: { $0 == "," || $0 == "，" || $0 == "\n" })
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
    }

    public static func updateToolMetadataParams(
        id: String,
        name: String,
        group: String,
        icon: String,
        description: String,
        keywordsCSV: String,
        aliasesCSV: String
    ) -> [String: Any] {
        var params: [String: Any] = [
            "id": id,
            "name": name.trimmingCharacters(in: .whitespacesAndNewlines),
            "keywords": splitCSV(keywordsCSV),
            "aliases": splitCSV(aliasesCSV),
        ]
        let g = group.trimmingCharacters(in: .whitespacesAndNewlines)
        let i = icon.trimmingCharacters(in: .whitespacesAndNewlines)
        let d = description.trimmingCharacters(in: .whitespacesAndNewlines)
        if !g.isEmpty { params["group"] = g }
        if !i.isEmpty { params["icon"] = i }
        if !d.isEmpty { params["description"] = d }
        return params
    }

    public static func uninstallParams(id: String, force: Bool = true) -> [String: Any] {
        ["id": id, "force": force]
    }

    public static func wizardStepIndex(for id: WizardStepId) -> Int {
        WizardStepId.ordered.firstIndex(of: id) ?? 0
    }

    public static func clampWizardStep(_ index: Int) -> Int {
        max(0, min(WizardStepId.ordered.count - 1, index))
    }

    public static func shouldAutoOpenWizard(_ status: WizardStatus) -> Bool {
        status.shouldAutoOpen
    }

    public enum PullPhase: String, Equatable {
        case start, progress, done, error, unknown
    }

    /// Structured UI state for embedding model download (progress bar, not a log dump).
    public struct PullProgressSnapshot: Equatable, Sendable {
        public var status: String
        public var percent: Double?
        public var total: UInt64?
        public var completed: UInt64?
        public var determinate: Bool

        public init(
            status: String = "",
            percent: Double? = nil,
            total: UInt64? = nil,
            completed: UInt64? = nil
        ) {
            self.status = status
            self.total = total
            self.completed = completed
            if let p = percent {
                self.percent = min(100, max(0, p))
                self.determinate = true
            } else if let t = total, t > 0, let c = completed {
                self.percent = min(100, max(0, Double(c) * 100.0 / Double(t)))
                self.determinate = true
            } else {
                self.percent = nil
                self.determinate = false
            }
        }

        public var fraction: Double? {
            guard determinate, let p = percent else { return nil }
            return p / 100.0
        }

        public var statusLabel: String {
            if status.isEmpty { return "下载中…" }
            if let p = percent, determinate {
                let pct = Int(p.rounded())
                return "\(status) · \(pct)%"
            }
            return status
        }
    }

    /// Keep pull UI logs bounded so SwiftUI TextSelection does not freeze.
    public static let pullLogMaxLines = 80
    public static let pullLogMaxBytes = 24_000
    public static let pullLogMaxLineChars = 240
    /// ~20Hz main-thread flush for progress events.
    public static let pullLogFlushIntervalNs: UInt64 = 50_000_000

    public static func parsePullProgress(_ payload: AnyCodable?) -> (
        phase: PullPhase,
        model: String,
        line: String,
        ok: Bool?,
        progress: PullProgressSnapshot
    ) {
        guard let dict = payload?.value as? [String: Any] else {
            return (.unknown, "", "", nil, PullProgressSnapshot())
        }
        let phaseRaw = (dict["phase"] as? String) ?? ""
        let phase = PullPhase(rawValue: phaseRaw) ?? .unknown
        let model = (dict["model"] as? String) ?? ""
        let lineRaw = (dict["line"] as? String)
            ?? (dict["error"] as? String)
            ?? ""
        let line = truncatePullLine(lineRaw)
        let ok = dict["ok"] as? Bool

        let fromLine = parseOllamaPullLine(line)
        let status = (dict["status"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
        let percent = doubleValue(dict["percent"]) ?? doubleValue(dict["percentage"]) ?? fromLine.percent
        let total = uint64Value(dict["total"]) ?? fromLine.total
        let completed = uint64Value(dict["completed"]) ?? fromLine.completed
        let resolvedStatus: String = {
            if let status, !status.isEmpty { return status }
            if !fromLine.status.isEmpty { return fromLine.status }
            switch phase {
            case .start: return "准备下载"
            case .done: return "完成"
            case .error: return "失败"
            default: return line.isEmpty ? "下载中…" : String(line.prefix(48))
            }
        }()
        let progress = PullProgressSnapshot(
            status: resolvedStatus,
            percent: percent,
            total: total,
            completed: completed
        )
        return (phase, model, line, ok, progress)
    }

    /// Parse a raw ollama pull CLI/JSON line into structured progress.
    public static func parseOllamaPullLine(_ line: String) -> PullProgressSnapshot {
        let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
        let bare = trimmed.hasPrefix("[err] ")
            ? String(trimmed.dropFirst(6)).trimmingCharacters(in: .whitespacesAndNewlines)
            : trimmed
        guard !bare.isEmpty else { return PullProgressSnapshot() }

        if let data = bare.data(using: .utf8),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
            let status = (obj["status"] as? String) ?? "downloading"
            let total = uint64Value(obj["total"])
            let completed = uint64Value(obj["completed"])
            let percent = doubleValue(obj["percent"]) ?? doubleValue(obj["percentage"])
            return PullProgressSnapshot(status: status, percent: percent, total: total, completed: completed)
        }

        let percent = firstPercent(in: bare)
        let pair = firstBytePair(in: bare)
        let status = statusLabel(from: bare)
        return PullProgressSnapshot(
            status: status,
            percent: percent,
            total: pair?.total,
            completed: pair?.completed
        )
    }

    private static func doubleValue(_ any: Any?) -> Double? {
        if let d = any as? Double { return d }
        if let n = any as? NSNumber { return n.doubleValue }
        if let i = any as? Int { return Double(i) }
        if let s = any as? String { return Double(s) }
        return nil
    }

    private static func uint64Value(_ any: Any?) -> UInt64? {
        if let u = any as? UInt64 { return u }
        if let i = any as? Int, i >= 0 { return UInt64(i) }
        if let n = any as? NSNumber { return n.uint64Value }
        if let s = any as? String, let v = UInt64(s) { return v }
        return nil
    }

    private static func firstPercent(in line: String) -> Double? {
        var num = ""
        var sawDot = false
        for ch in line {
            if ch.isNumber {
                num.append(ch)
            } else if ch == ".", !sawDot, !num.isEmpty {
                num.append(ch)
                sawDot = true
            } else if ch == "%", !num.isEmpty {
                return Double(num).map { min(100, max(0, $0)) }
            } else {
                num = ""
                sawDot = false
            }
        }
        return nil
    }

    private static func firstBytePair(in line: String) -> (completed: UInt64, total: UInt64)? {
        // Match `450 MB/999 MB` style tokens.
        let pattern = #"(\d+(?:\.\d+)?)\s*(B|KB|MB|GB)\s*/\s*(\d+(?:\.\d+)?)\s*(B|KB|MB|GB)"#
        guard let re = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive]) else {
            return nil
        }
        let range = NSRange(line.startIndex..<line.endIndex, in: line)
        guard let match = re.firstMatch(in: line, options: [], range: range),
              match.numberOfRanges == 5,
              let r1 = Range(match.range(at: 1), in: line),
              let r2 = Range(match.range(at: 2), in: line),
              let r3 = Range(match.range(at: 3), in: line),
              let r4 = Range(match.range(at: 4), in: line),
              let n1 = Double(line[r1]),
              let n2 = Double(line[r3])
        else { return nil }
        let c = toBytes(n1, unit: String(line[r2]))
        let t = toBytes(n2, unit: String(line[r4]))
        return (c, t)
    }

    private static func toBytes(_ n: Double, unit: String) -> UInt64 {
        let mul: Double
        switch unit.uppercased() {
        case "GB": mul = 1_000_000_000
        case "MB": mul = 1_000_000
        case "KB": mul = 1_000
        default: mul = 1
        }
        return UInt64((n * mul).rounded())
    }

    private static func statusLabel(from line: String) -> String {
        let beforePct = line.split(separator: "%", maxSplits: 1, omittingEmptySubsequences: false).first
            .map(String.init) ?? line
        var cleaned = beforePct
        while let last = cleaned.last, last.isNumber || last == "." || last.isWhitespace {
            cleaned.removeLast()
        }
        cleaned = cleaned.trimmingCharacters(in: .whitespacesAndNewlines)
        if cleaned.hasSuffix(":") {
            cleaned.removeLast()
        }
        cleaned = String(cleaned.prefix(48)).trimmingCharacters(in: .whitespacesAndNewlines)
        return cleaned.isEmpty ? "下载中…" : cleaned
    }

    public static func truncatePullLine(_ line: String, maxChars: Int = pullLogMaxLineChars) -> String {
        guard maxChars > 0, line.count > maxChars else { return line }
        let end = line.index(line.startIndex, offsetBy: maxChars)
        return String(line[..<end]) + "…"
    }

    /// Append progress lines and drop from the head when over line/byte caps.
    public static func appendPullLog(
        _ existing: String,
        lines: [String],
        maxLines: Int = pullLogMaxLines,
        maxBytes: Int = pullLogMaxBytes
    ) -> String {
        var parts: [String] = existing
            .split(separator: "\n", omittingEmptySubsequences: false)
            .map(String.init)
        if parts.count == 1, parts[0].isEmpty {
            parts = []
        }
        for raw in lines {
            let line = truncatePullLine(raw)
            guard !line.isEmpty else { continue }
            parts.append(line)
        }
        if maxLines > 0, parts.count > maxLines {
            parts = Array(parts.suffix(maxLines))
        }
        var joined = parts.joined(separator: "\n")
        if maxBytes > 0, joined.utf8.count > maxBytes {
            // Drop whole lines from the head until under the byte budget.
            while parts.count > 1, parts.joined(separator: "\n").utf8.count > maxBytes {
                parts.removeFirst()
            }
            joined = parts.joined(separator: "\n")
            if joined.utf8.count > maxBytes {
                let bytes = Array(joined.utf8.suffix(maxBytes))
                joined = String(decoding: bytes, as: UTF8.self)
            }
        }
        return joined
    }

    /// Safe text for mono log views: last N lines + per-line truncation.
    public static func displayPullLog(
        _ text: String,
        maxLines: Int = 40,
        maxLineChars: Int = pullLogMaxLineChars
    ) -> String {
        let lines = text
            .split(separator: "\n", omittingEmptySubsequences: false)
            .map { truncatePullLine(String($0), maxChars: maxLineChars) }
        if maxLines > 0, lines.count > maxLines {
            return lines.suffix(maxLines).joined(separator: "\n")
        }
        return lines.joined(separator: "\n")
    }

    public static func themePreference(from raw: String) -> ThemePreference {
        ThemePreference(rawValue: raw) ?? .followSystem
    }

    public static func metricsSummary(_ m: MetricsReport) -> String {
        """
        pid=\(m.pid) uptime=\(m.uptimeSecs)s tools=\(m.toolCount)
        actions ok/fail/denied=\(m.actionsOk)/\(m.actionsFail)/\(m.actionsDenied)
        audit=\(m.auditPath) (\(m.auditBytes) B)
        daemon_log=\(m.daemonLogPath) (\(m.daemonLogBytes) B)
        data_dir=\(m.dataDir)
        """
        .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    public static func permissionsSummary(_ rows: [PermissionRow]) -> String {
        if rows.isEmpty { return "无权限条目" }
        return rows.map { row in
            let danger = row.dangerous ? " [dangerous]" : ""
            let perms = row.permissions.isEmpty ? "—" : row.permissions.joined(separator: ", ")
            return "\(row.name) (\(row.toolId))\(danger): \(perms)"
        }.joined(separator: "\n")
    }

    // MARK: - Agent settings

    public static let effortOptions = ["default", "low", "medium", "high", "xhigh"]

    public static func detectStatusLabel(_ status: String?) -> String {
        switch status?.lowercased() {
        case "available": return "可用"
        case "not_installed": return "未安装"
        case "needs_login": return "需登录"
        case "version_low": return "版本过低"
        case "disabled": return "已禁用"
        case "placeholder": return "可添加"
        default: return status?.isEmpty == false ? status! : "未知"
        }
    }

    public static func installedAgents(from agents: [AgentProviderView]) -> [AgentProviderView] {
        agents.filter { !$0.placeholder }
    }

    public static func addableAgents(from agents: [AgentProviderView]) -> [AgentProviderView] {
        agents.filter(\.placeholder)
    }

    /// Prefer live agent placeholders; fall back to catalog descriptors so the
    /// Settings page never shows an empty「可添加」section after a failed probe.
    public static func addableAgents(
        from agents: [AgentProviderView],
        catalog: [AgentCatalogEntryView]
    ) -> [AgentProviderView] {
        let live = addableAgents(from: agents)
        if !live.isEmpty { return live }
        let installedIds = Set(agents.filter { !$0.placeholder }.map(\.id))
        return catalog
            .filter { $0.placeholder && !installedIds.contains($0.id) }
            .map { entry in
                AgentProviderView(
                    id: entry.id,
                    name: entry.name,
                    installed: false,
                    available: false,
                    enabled: false,
                    detail: entry.installHint ?? "可添加智能体",
                    placeholder: true,
                    detectStatus: "placeholder",
                    docsUrl: entry.docsUrl,
                    icon: entry.icon
                )
            }
    }

    /// Built-in catalog used when daemon status is unavailable.
    public static let builtinAddableCatalog: [AgentCatalogEntryView] = [
        AgentCatalogEntryView(
            id: "claude",
            name: "Claude Code",
            icon: "brain.head.profile",
            executable: "claude",
            docsUrl: "https://docs.anthropic.com/en/docs/claude-code",
            installHint: "安装 Claude Code CLI 后可启用"
        ),
        AgentCatalogEntryView(
            id: "codex",
            name: "Codex",
            icon: "terminal",
            executable: "codex",
            docsUrl: "https://github.com/openai/codex",
            installHint: "安装 Codex CLI 后可启用"
        ),
        AgentCatalogEntryView(
            id: "gemini",
            name: "Gemini CLI",
            icon: "sparkles",
            executable: "gemini",
            docsUrl: "https://github.com/google-gemini/gemini-cli",
            installHint: "安装 Gemini CLI 后可启用"
        ),
        AgentCatalogEntryView(
            id: "custom",
            name: "自定义智能体…",
            icon: "plus.app",
            executable: "",
            installHint: "添加自定义 CLI 命令"
        ),
    ]

    public static let trailingPickerWidth: CGFloat = SettingsLayoutLogic.preferredTrailingPickerWidth
    public static let trailingPickerNarrowWidth: CGFloat = SettingsLayoutLogic.preferredTrailingPickerNarrowWidth
    /// Fixed label column for Agent provider config forms (Orca-style grid).
    public static let formLabelWidth: CGFloat = SettingsLayoutLogic.formLabelWidth
    public static let formTimeoutFieldWidth: CGFloat = 72
    public static let formEnvEditorHeight: CGFloat = 48
    public static let formCommandMaxWidth: CGFloat = 420
    public static let scrollGutterWidth: CGFloat = SettingsLayoutLogic.scrollGutter

    /// Settings card 「更多 / 参数配置」 expand/collapse duration (seconds).
    public static let expandCollapseDuration: Double = 0.2

    /// Chevron rotation for a single `chevron.down` (0 collapsed → 180 expanded).
    public static func chevronRotationDegrees(expanded: Bool) -> Double {
        expanded ? 180 : 0
    }

    public static func envMapToText(_ env: [String: String]) -> String {
        env.keys.sorted().map { key in
            let value = env[key] ?? ""
            if value.hasPrefix("$") { return value }
            if value == "$\(key)" { return "$\(key)" }
            return "\(key)=\(value)"
        }.joined(separator: "\n")
    }

    public static func parseEnvText(_ raw: String) -> Result<[String: String], AgentFormError> {
        var out: [String: String] = [:]
        for line in raw.split(separator: "\n", omittingEmptySubsequences: false) {
            let t = line.trimmingCharacters(in: .whitespaces)
            if t.isEmpty || t.hasPrefix("#") { continue }
            if t.hasPrefix("$") {
                let key = String(t.dropFirst()).trimmingCharacters(in: .whitespaces)
                if key.isEmpty || key.contains("=") {
                    return .failure(AgentFormError("无效环境引用: \(t)"))
                }
                out[key] = "$\(key)"
                continue
            }
            guard let eq = t.firstIndex(of: "=") else {
                return .failure(AgentFormError("环境变量需为 KEY=VALUE 或 $ENV_REF: \(t)"))
            }
            let key = String(t[..<eq]).trimmingCharacters(in: .whitespaces)
            let value = String(t[t.index(after: eq)...]).trimmingCharacters(in: .whitespaces)
            if key.isEmpty { return .failure(AgentFormError("环境变量 KEY 不能为空")) }
            let lower = value.lowercased()
            if (lower.hasPrefix("sk-") || lower.hasPrefix("sk_")) && value.count > 12 {
                return .failure(AgentFormError("请勿将密钥写入配置；请使用 $\(key) 引用环境变量"))
            }
            out[key] = value
        }
        return .success(out)
    }

    public static func extraArgsToText(_ args: [String]) -> String {
        args.joined(separator: " ")
    }

    public static func parseExtraArgs(_ raw: String) -> [String] {
        raw.split(whereSeparator: \.isWhitespace).map(String.init)
    }

    /// Module override picker: follow, or model ids filtered by capability-aware provider list.
    public static func moduleModelOptions(
        models: [LlmModelOption],
        allowedProviders: [String]
    ) -> [LlmModelOption] {
        if allowedProviders.isEmpty { return models }
        let allowed = Set(allowedProviders.map { $0.lowercased() })
        return models.filter { model in
            if model.id.isEmpty { return true }
            let agent = model.id.split(separator: ":", maxSplits: 1).first.map(String.init)?.lowercased()
                ?? model.kind.lowercased()
            return allowed.contains(agent)
        }
    }

    public static func globalFollowLabel(agent: String, model: String) -> String {
        let a = agent.isEmpty ? "pi" : agent
        if model.isEmpty { return "跟随全局（\(a) · 自动）" }
        return "跟随全局（\(a) · \(model)）"
    }

    public static func providerConfigDraft(
        agentId: String,
        from status: AgentsStatusView?
    ) -> AgentProviderFormState {
        let cfg = status?.providersConfig[agentId]
        let agent = status?.agents.first(where: { $0.id == agentId })
        return AgentProviderFormState(
            command: cfg?.command ?? agent?.commandPath ?? agentId,
            defaultModel: cfg?.defaultModel ?? "",
            defaultEffort: cfg?.defaultEffort ?? "default",
            extraArgs: extraArgsToText(cfg?.extraArgs ?? []),
            envText: envMapToText(cfg?.env ?? [:]),
            timeoutSecs: cfg?.timeoutSecs ?? 120,
            permissions: cfg?.permissions ?? ""
        )
    }

    // MARK: - Engine settings

    public static func runStateLabel(_ state: String?) -> String {
        switch state?.lowercased() {
        case "running": return "运行中"
        case "stopped": return "已停止"
        case "starting": return "启动中"
        case "error": return "错误"
        default: return state?.isEmpty == false ? state! : "未知"
        }
    }

    public static func installedEngines(from engines: [EngineProviderView]) -> [EngineProviderView] {
        engines.filter { !$0.placeholder }
    }

    public static func addableEngines(from engines: [EngineProviderView]) -> [EngineProviderView] {
        engines.filter(\.placeholder)
    }

    public static func addableEngines(
        from engines: [EngineProviderView],
        catalog: [EngineCatalogEntryView]
    ) -> [EngineProviderView] {
        let live = addableEngines(from: engines)
        if !live.isEmpty { return live }
        let installedIds = Set(engines.filter { !$0.placeholder }.map(\.id))
        return catalog
            .filter { $0.placeholder && !installedIds.contains($0.id) }
            .map { entry in
                EngineProviderView(
                    id: entry.id,
                    name: entry.name,
                    detectStatus: "placeholder",
                    port: entry.defaultPort ?? 0,
                    detail: entry.installHint ?? "可添加引擎",
                    placeholder: true,
                    icon: entry.icon,
                    docsUrl: entry.docsUrl
                )
            }
    }

    public static let builtinAddableEngineCatalog: [EngineCatalogEntryView] = [
        EngineCatalogEntryView(id: "llama_cpp", name: "llama.cpp", icon: "terminal", executable: "llama-server", defaultPort: 8080, installHint: "安装 llama-server 后可启用"),
        EngineCatalogEntryView(id: "mlx", name: "MLX", icon: "cpu", executable: "mlx_lm.server", defaultPort: 8080, installHint: "安装 mlx-lm 后可启用"),
        EngineCatalogEntryView(id: "lmstudio", name: "LM Studio", icon: "laptopcomputer", executable: "lms", defaultPort: 1234, installHint: "安装 LM Studio 后可启用"),
        EngineCatalogEntryView(id: "vllm", name: "vLLM", icon: "server.rack", executable: "vllm", defaultPort: 8000, installHint: "安装 vLLM 后可启用"),
        EngineCatalogEntryView(id: "custom", name: "自定义引擎…", icon: "plus.app", executable: "", installHint: "添加自定义本地模型服务"),
    ]

    public static func engineConfigDraft(
        engineId: String,
        from status: EnginesStatusView?,
        engine: EngineProviderView?
    ) -> EngineProviderFormState {
        let cfg = status?.providersConfig[engineId]
        return EngineProviderFormState(
            command: cfg?.command ?? engine?.commandPath ?? engineId,
            port: cfg?.port ?? engine?.port ?? 0,
            baseUrl: cfg?.baseUrl ?? engine?.baseUrl ?? "",
            modelsRoot: cfg?.modelsRoot ?? "",
            draftRoot: cfg?.draftRoot ?? "",
            extraArgs: extraArgsToText(cfg?.extraArgs ?? []),
            envText: envMapToText(cfg?.env ?? [:]),
            autoStart: cfg?.autoStart ?? engine?.autoStart ?? false,
            preferredModel: cfg?.preferredModel ?? engine?.currentModel ?? ""
        )
    }
}

public struct EngineProviderFormState: Equatable {
    public var command: String
    public var port: Int
    public var baseUrl: String
    public var modelsRoot: String
    public var draftRoot: String
    public var extraArgs: String
    public var envText: String
    public var autoStart: Bool
    public var preferredModel: String

    public init(
        command: String = "",
        port: Int = 0,
        baseUrl: String = "",
        modelsRoot: String = "",
        draftRoot: String = "",
        extraArgs: String = "",
        envText: String = "",
        autoStart: Bool = false,
        preferredModel: String = ""
    ) {
        self.command = command
        self.port = port
        self.baseUrl = baseUrl
        self.modelsRoot = modelsRoot
        self.draftRoot = draftRoot
        self.extraArgs = extraArgs
        self.envText = envText
        self.autoStart = autoStart
        self.preferredModel = preferredModel
    }

    public func ipcParams(clearModelsRoot: Bool = false, clearDraftRoot: Bool = false) -> Result<[String: Any], AgentFormError> {
        switch SettingsLogic.parseEnvText(envText) {
        case .failure(let err):
            return .failure(err)
        case .success:
            break
        }
        var params: [String: Any] = [
            "command": command,
            "port": port,
            "baseUrl": baseUrl,
            "extraArgs": SettingsLogic.parseExtraArgs(extraArgs),
            "envText": envText,
            "autoStart": autoStart,
            "preferredModel": preferredModel,
        ]
        if clearModelsRoot {
            params["clearModelsRoot"] = true
        } else if !modelsRoot.isEmpty {
            params["modelsRoot"] = modelsRoot
        }
        if clearDraftRoot {
            params["clearDraftRoot"] = true
        } else if !draftRoot.isEmpty {
            params["draftRoot"] = draftRoot
        }
        return .success(params)
    }
}

public struct AgentProviderFormState: Equatable {
    public var command: String
    public var defaultModel: String
    public var defaultEffort: String
    public var extraArgs: String
    public var envText: String
    public var timeoutSecs: Int
    public var permissions: String

    public init(
        command: String = "",
        defaultModel: String = "",
        defaultEffort: String = "default",
        extraArgs: String = "",
        envText: String = "",
        timeoutSecs: Int = 120,
        permissions: String = ""
    ) {
        self.command = command
        self.defaultModel = defaultModel
        self.defaultEffort = defaultEffort
        self.extraArgs = extraArgs
        self.envText = envText
        self.timeoutSecs = timeoutSecs
        self.permissions = permissions
    }

    public func ipcParams() -> Result<[String: Any], AgentFormError> {
        switch SettingsLogic.parseEnvText(envText) {
        case .failure(let err):
            return .failure(err)
        case .success:
            break
        }
        return .success([
            "command": command,
            "defaultModel": defaultModel,
            "defaultEffort": defaultEffort,
            "extraArgs": SettingsLogic.parseExtraArgs(extraArgs),
            "envText": envText,
            "timeoutSecs": timeoutSecs,
            "permissions": permissions,
        ])
    }
}

public struct AgentFormError: Error, Equatable, CustomStringConvertible {
    public let message: String
    public init(_ message: String) { self.message = message }
    public var description: String { message }
    public var localizedDescription: String { message }
}
