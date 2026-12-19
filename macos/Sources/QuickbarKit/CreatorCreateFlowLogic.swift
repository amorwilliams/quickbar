import Foundation

/// Pure helpers for the AI create-tool flow: post-create trial, regenerate-once,
/// and generation/cancel status. Trial uses the creator preview call, not `run`.
public enum CreatorCreateFlowLogic {
    public static let trialToggleDefault = true
    public static let needsParamsHint = "需要参数，请在工具页手动运行"
    public static let dangerousSkipHint = "危险能力需确认后才能试跑"
    public static let trialPreviewNote = "预览试跑，不写入历史、不使用缓存"
    public static let regeneratingHint = "已根据错误重新生成"
    public static let retryLimitHint = "已根据错误重新生成过一次，请修改需求后再试"
    public static let generatingText = "正在生成…"
    public static let longWaitText = "仍在生成，可继续等待或取消"
    public static let cancelledText = "已取消生成"
    public static let longWaitSeconds: TimeInterval = 60
    public static let trialTimeoutSeconds: TimeInterval = 30
    public static let maxFixRetries = 1
    public static let previewLineLimit = 3

    public enum TrialDecision: Equatable, Sendable {
        case run
        case skipDisabled
        case skipNeedsParams
        case skipDangerous
        case skipNotReady
    }

    public enum TrialKind: Equatable, Sendable {
        case success
        case failure
        case timeout
    }

    public struct TrialOutcome: Equatable, Sendable {
        public var kind: TrialKind
        public var durationMs: UInt64?
        public var output: String
        public var error: String

        public init(kind: TrialKind, durationMs: UInt64? = nil, output: String = "", error: String = "") {
            self.kind = kind
            self.durationMs = durationMs
            self.output = output
            self.error = error
        }
    }

    public struct TrialCard: Equatable, Sendable {
        public var statusLine: String
        public var isSuccess: Bool
        public var isFailure: Bool
        public var previewLines: [String]
        public var errorFirstLine: String?
        public var fullOutputAction: String?
        public var exportedText: String
    }

    public struct ToolSnapshot: Equatable, Sendable {
        public var toolType: String
        public var runtime: String?
        public var permissions: [String]
        public var dangerousPermissions: Bool
        public var actionConfirms: [Bool]
        public var actionArgs: [[String]]
        public var yamlText: String
        public var scriptText: String

        public init(
            toolType: String = "script",
            runtime: String? = "bash",
            permissions: [String] = [],
            dangerousPermissions: Bool = false,
            actionConfirms: [Bool] = [false],
            actionArgs: [[String]] = [[]],
            yamlText: String = "",
            scriptText: String = ""
        ) {
            self.toolType = toolType
            self.runtime = runtime
            self.permissions = permissions
            self.dangerousPermissions = dangerousPermissions
            self.actionConfirms = actionConfirms
            self.actionArgs = actionArgs
            self.yamlText = yamlText
            self.scriptText = scriptText
        }

        public init(preview: DraftPreview) {
            toolType = preview.toolType ?? "script"
            runtime = preview.runtime
            permissions = preview.permissions
            dangerousPermissions = preview.dangerousPermissions
            actionConfirms = preview.actions.map(\.confirm)
            yamlText = Self.yamlText(from: preview.files)
            scriptText = Self.scriptText(from: preview.files)
            actionArgs = Self.parseActionArgs(yamlText)
            if actionArgs.isEmpty {
                actionArgs = preview.actions.map { _ in [] }
            }
        }

        private static func yamlText(from files: [DraftFile]) -> String {
            files.first(where: {
                let n = $0.name.lowercased()
                return n == "tool.yaml" || n == "tool.yml" || n.hasSuffix(".yaml") || n.hasSuffix(".yml")
            })?.content ?? files.first?.content ?? ""
        }

        private static func scriptText(from files: [DraftFile]) -> String {
            files.filter {
                let n = $0.name.lowercased()
                return n.hasSuffix(".sh") || n.hasSuffix(".mjs") || n.hasSuffix(".js")
                    || n.hasSuffix(".ts") || n.hasSuffix(".bash")
            }
            .map(\.content)
            .joined(separator: "\n")
        }

        /// Best-effort parse of `args:` lists under `actions:`.
        public static func parseActionArgs(_ yaml: String) -> [[String]] {
            var result: [[String]] = []
            var current: [String]?
            var inActions = false
            for raw in yaml.split(separator: "\n", omittingEmptySubsequences: false) {
                let line = String(raw)
                let trimmed = line.trimmingCharacters(in: .whitespaces)
                if trimmed.hasPrefix("actions:") {
                    inActions = true
                    continue
                }
                guard inActions else { continue }
                if !line.hasPrefix(" ") && !line.hasPrefix("\t") && !trimmed.isEmpty && !trimmed.hasPrefix("-") {
                    if current != nil { result.append(current ?? []) }
                    break
                }
                if trimmed.hasPrefix("- id:") || trimmed.hasPrefix("-id:") {
                    if let current { result.append(current) }
                    current = []
                    continue
                }
                if trimmed.hasPrefix("args:") {
                    let rest = trimmed.dropFirst(5).trimmingCharacters(in: .whitespaces)
                    current = parseInlineArgs(String(rest))
                }
            }
            if let current { result.append(current) }
            return result
        }

        private static func parseInlineArgs(_ raw: String) -> [String] {
            let t = raw.trimmingCharacters(in: .whitespaces)
            guard t.hasPrefix("[") else { return t.isEmpty ? [] : [t] }
            let inner = t.dropFirst().dropLast(t.hasSuffix("]") ? 1 : 0)
            return inner.split(separator: ",").map {
                $0.trimmingCharacters(in: .whitespacesAndNewlines)
                    .trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
            }.filter { !$0.isEmpty }
        }
    }

    // MARK: - Trial decision

    public static func needsParameters(_ tool: ToolSnapshot) -> Bool {
        let type = tool.toolType.lowercased()
        if type == "splash" || type == "engine" { return true }
        let yaml = tool.yamlText.lowercased()
        if yaml.contains("\nparams:") || yaml.hasPrefix("params:")
            || yaml.contains("\nparameters:") || yaml.contains("\ninputs:") {
            return true
        }
        let baked = defaultActionArgs(tool)
        if baked.contains(where: looksLikePlaceholder) { return true }
        if baked.isEmpty && scriptRequiresPositionalArgs(tool.scriptText) { return true }
        return false
    }

    public static func isDangerous(_ tool: ToolSnapshot) -> Bool {
        if tool.dangerousPermissions { return true }
        if tool.actionConfirms.contains(true) { return true }
        for perm in tool.permissions {
            let lower = perm.lowercased()
            if lower == "allow_all" || lower == "allow-all" { return true }
            if lower.hasPrefix("write") || lower.hasPrefix("run") { return true }
            if lower.contains("shell") { return true }
        }
        return false
    }

    public static func trialDecision(
        enabled: Bool,
        installed: Bool,
        tool: ToolSnapshot?
    ) -> TrialDecision {
        guard installed, let tool else { return .skipNotReady }
        if !enabled { return .skipDisabled }
        if needsParameters(tool) { return .skipNeedsParams }
        if isDangerous(tool) { return .skipDangerous }
        return .run
    }

    public static func skipHint(for decision: TrialDecision) -> String? {
        switch decision {
        case .run: return nil
        case .skipDisabled: return nil
        case .skipNeedsParams: return needsParamsHint
        case .skipDangerous: return dangerousSkipHint
        case .skipNotReady: return nil
        }
    }

    // MARK: - Card copy

    public static func formatDuration(_ durationMs: UInt64?) -> String {
        guard let durationMs else { return "" }
        if durationMs < 1000 { return "\(durationMs)ms" }
        let seconds = Double(durationMs) / 1000.0
        return String(format: "%.1fs", seconds)
    }

    public static func firstLine(_ text: String) -> String {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "" }
        return trimmed.split(whereSeparator: \.isNewline).first.map(String.init) ?? trimmed
    }

    public static func previewLines(from output: String, limit: Int = previewLineLimit) -> [String] {
        var lines: [String] = []
        for raw in output.split(whereSeparator: \.isNewline) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            guard !line.isEmpty else { continue }
            lines.append(line)
            if lines.count == limit { break }
        }
        return lines
    }

    public static func trialCard(_ outcome: TrialOutcome) -> TrialCard {
        switch outcome.kind {
        case .success:
            let duration = formatDuration(outcome.durationMs)
            let status = duration.isEmpty ? "试跑通过" : "试跑通过 · 耗时 \(duration)"
            let lines = previewLines(from: outcome.output.isEmpty ? outcome.error : outcome.output)
            var exported = [status]
            exported.append(contentsOf: lines)
            return TrialCard(
                statusLine: status,
                isSuccess: true,
                isFailure: false,
                previewLines: lines,
                errorFirstLine: nil,
                fullOutputAction: nil,
                exportedText: exported.joined(separator: "\n")
            )
        case .failure:
            let err = firstLine(outcome.error.isEmpty ? outcome.output : outcome.error)
            let status = "试跑失败"
            var exported = [status]
            if !err.isEmpty { exported.append(err) }
            exported.append("查看完整输出")
            return TrialCard(
                statusLine: status,
                isSuccess: false,
                isFailure: true,
                previewLines: [],
                errorFirstLine: err.isEmpty ? nil : err,
                fullOutputAction: "查看完整输出",
                exportedText: exported.joined(separator: "\n")
            )
        case .timeout:
            let err = firstLine(outcome.error.isEmpty ? "试跑超时" : outcome.error)
            let status = "试跑超时"
            var exported = [status]
            if !err.isEmpty && err != status { exported.append(err) }
            exported.append("查看完整输出")
            return TrialCard(
                statusLine: status,
                isSuccess: false,
                isFailure: true,
                previewLines: [],
                errorFirstLine: err,
                fullOutputAction: "查看完整输出",
                exportedText: exported.joined(separator: "\n")
            )
        }
    }

    public static func outcome(from test: TestSummary, timedOut: Bool = false) -> TrialOutcome {
        if timedOut {
            return TrialOutcome(
                kind: .timeout,
                durationMs: test.durationMs,
                output: test.output ?? "",
                error: test.error ?? test.message
            )
        }
        if test.ok {
            return TrialOutcome(
                kind: .success,
                durationMs: test.durationMs,
                output: test.output ?? test.message,
                error: ""
            )
        }
        return TrialOutcome(
            kind: .failure,
            durationMs: test.durationMs,
            output: test.output ?? "",
            error: test.error ?? test.message
        )
    }

    // MARK: - Retry once

    public static func canFixRetry(used: Int) -> Bool {
        used < maxFixRetries
    }

    public static func retryRequestAllowed(used: Int) -> (allowed: Bool, hint: String?) {
        if canFixRetry(used: used) {
            return (true, regeneratingHint)
        }
        return (false, retryLimitHint)
    }

    public static func retryErrorsPayload(from outcome: TrialOutcome) -> String {
        let card = trialCard(outcome)
        var parts: [String] = [card.statusLine]
        if let err = card.errorFirstLine { parts.append(err) }
        let full = [outcome.error, outcome.output]
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
            .joined(separator: "\n")
        if !full.isEmpty { parts.append(full) }
        return parts.joined(separator: "\n")
    }

    // MARK: - Generate / cancel status

    public static func generatingStatus(elapsed: TimeInterval, phase: CreatorGenerateMachine.Phase) -> String {
        switch phase {
        case .cancelled:
            return cancelledText
        case .cancelling:
            return "正在取消…"
        case .generating:
            return elapsed >= longWaitSeconds ? longWaitText : generatingText
        default:
            return generatingText
        }
    }

    public static func canCancel(phase: CreatorGenerateMachine.Phase) -> Bool {
        phase == .generating
    }

    private static func defaultActionArgs(_ tool: ToolSnapshot) -> [String] {
        if let idx = tool.actionConfirms.firstIndex(of: false), idx < tool.actionArgs.count {
            return tool.actionArgs[idx]
        }
        return tool.actionArgs.first ?? []
    }

    private static func looksLikePlaceholder(_ arg: String) -> Bool {
        let t = arg.trimmingCharacters(in: .whitespaces)
        if t.contains("$1") || t.contains("${") || t.contains("{{") { return true }
        if t.hasPrefix("<") && t.hasSuffix(">") { return true }
        if t.uppercased() == "REQUIRED" { return true }
        return false
    }

    private static func scriptRequiresPositionalArgs(_ script: String) -> Bool {
        if script.isEmpty { return false }
        let markers = ["$1", "${1}", "\"$@\"", "$@", "process.argv[2]", "Deno.args[0]", "CommandLine.arguments"]
        return markers.contains(where: { script.contains($0) })
    }
}

/// Generation / cancel state machine for the create-tool panel.
public struct CreatorGenerateMachine: Equatable, Sendable {
    public enum Phase: String, Equatable, Sendable {
        case idle
        case generating
        case cancelling
        case cancelled
        case finished
        case failed
    }

    public private(set) var phase: Phase = .idle
    public private(set) var startedAt: TimeInterval?
    public private(set) var lastError: String?

    public init() {}

    public mutating func start(now: TimeInterval) {
        phase = .generating
        startedAt = now
        lastError = nil
    }

    /// Returns true when a cancel request is accepted.
    @discardableResult
    public mutating func requestCancel() -> Bool {
        guard phase == .generating else { return false }
        phase = .cancelling
        return true
    }

    public mutating func cancelCompleted() {
        phase = .cancelled
        startedAt = nil
    }

    public mutating func succeed() {
        phase = .finished
        startedAt = nil
        lastError = nil
    }

    public mutating func fail(_ message: String) {
        phase = .failed
        startedAt = nil
        lastError = message
    }

    public mutating func reset() {
        phase = .idle
        startedAt = nil
        lastError = nil
    }

    public func elapsed(now: TimeInterval) -> TimeInterval {
        guard let startedAt, phase == .generating || phase == .cancelling else { return 0 }
        return max(0, now - startedAt)
    }
}

/// In-session "fix with AI" counter. The second request is rejected.
public struct CreatorFixRetryGate: Equatable, Sendable {
    public private(set) var used: Int = 0

    public init(used: Int = 0) {
        self.used = used
    }

    public mutating func reset() { used = 0 }

    /// First call is allowed and consumes the quota. Later calls are rejected.
    public mutating func request() -> (allowed: Bool, hint: String) {
        let decision = CreatorCreateFlowLogic.retryRequestAllowed(used: used)
        if decision.allowed {
            used += 1
        }
        return (decision.allowed, decision.hint ?? CreatorCreateFlowLogic.retryLimitHint)
    }
}
