import Foundation

/// Last-run status presentation for automation list rows (item 17).
public enum AutomationRunStatusKind: Equatable, Sendable {
    case succeeded
    case failed
    case running
    case skipped
    case cancelled
    case queued
    case needsConfirmation
    case unknown

    public static func from(status: String) -> AutomationRunStatusKind {
        switch status.lowercased() {
        case "succeeded", "success", "ok":
            return .succeeded
        case "failed", "error", "denied":
            return .failed
        case "running", "in_progress", "in-progress":
            return .running
        case "skipped_precheck", "skipped", "skip":
            return .skipped
        case "cancelled", "canceled":
            return .cancelled
        case "queued":
            return .queued
        case "needs_confirmation", "needs-confirmation", "awaiting_confirmation":
            return .needsConfirmation
        default:
            return .unknown
        }
    }

    public var label: String {
        switch self {
        case .succeeded: return "成功"
        case .failed: return "失败"
        case .running: return "运行中"
        case .skipped: return "跳过"
        case .cancelled: return "已取消"
        case .queued: return "排队"
        case .needsConfirmation: return "待确认"
        case .unknown: return "未知"
        }
    }

    public var isBusy: Bool {
        self == .running || self == .queued || self == .needsConfirmation
    }

    public var showsFailureDot: Bool {
        self == .failed
    }

    public var showsAttentionDot: Bool {
        self == .failed || self == .needsConfirmation
    }
}

public struct AutomationLatestRunSummary: Equatable, Sendable {
    public let automationId: String
    public let runId: String
    public let status: String
    public let kind: AutomationRunStatusKind
    public let triggeredAt: UInt64?
    public let startedAt: UInt64?
    public let error: String?
    public let outputSummary: String?
    public let capabilityCalls: [AutomationCapabilityCallView]

    public init(
        automationId: String,
        runId: String,
        status: String,
        triggeredAt: UInt64?,
        error: String?,
        outputSummary: String?,
        startedAt: UInt64? = nil,
        capabilityCalls: [AutomationCapabilityCallView] = []
    ) {
        self.automationId = automationId
        self.runId = runId
        self.status = status
        self.kind = AutomationRunStatusKind.from(status: status)
        self.triggeredAt = triggeredAt
        self.startedAt = startedAt
        self.error = error
        self.outputSummary = outputSummary
        self.capabilityCalls = capabilityCalls
    }

    public init(run: AutomationRunView) {
        self.init(
            automationId: run.automationId,
            runId: run.runId,
            status: run.status,
            triggeredAt: run.triggeredAt,
            error: run.error,
            outputSummary: run.outputSummary,
            startedAt: run.startedAt,
            capabilityCalls: run.capabilityCalls
        )
    }

    /// Prefer startedAt, then triggeredAt, for the clock stamp.
    public var displayAt: UInt64? {
        if let startedAt, startedAt > 0 { return startedAt }
        if let triggeredAt, triggeredAt > 0 { return triggeredAt }
        return nil
    }

    /// Reason text for failure / needs_confirmation (error → summary → capability).
    public var reasonSummary: String? {
        if let error, !error.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return error.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        if let outputSummary, !outputSummary.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return outputSummary.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        for call in capabilityCalls.reversed() {
            let outcome = call.outcome.lowercased()
            if outcome == "denied"
                || outcome == "needs_confirmation"
                || outcome == "failed"
                || outcome == "error"
            {
                if let summary = call.summary?.trimmingCharacters(in: .whitespacesAndNewlines),
                   !summary.isEmpty
                {
                    return summary
                }
                if let err = call.error?.trimmingCharacters(in: .whitespacesAndNewlines), !err.isEmpty {
                    return err
                }
                return "\(call.capabilityId)：\(call.outcome)"
            }
        }
        return nil
    }

    /// Real output produced by a capability call (e.g. the New York time).
    /// Never the agent's plan text (`outputSummary`), which reads like an intent.
    public var capabilityResultText: String? {
        AutomationRunDetailFormatting.capabilityResultText(capabilityCalls)
    }

    /// Compact row line: `上次运行 12:34 · 成功 · 输出…` / `上次运行 12:34 · 失败 · 原因…`.
    public func rowSubtitle(
        now: Date = Date(),
        calendar: Calendar = .current,
        timeZone: TimeZone = .current,
        reasonLimit: Int = 24,
        resultLimit: Int = 32
    ) -> String {
        var parts: [String] = ["上次运行"]
        if let at = displayAt {
            parts.append(TimeDisplay.formatClock(at, timeZone: timeZone))
        } else {
            parts.append("—")
        }
        parts.append(kind.label)
        if kind == .failed || kind == .needsConfirmation,
           let reason = reasonSummary, !reason.isEmpty
        {
            let short = reason.count > reasonLimit
                ? String(reason.prefix(reasonLimit)) + "…"
                : reason
            parts.append(short)
        } else if kind == .succeeded, let result = capabilityResultText {
            let short = result.count > resultLimit
                ? String(result.prefix(resultLimit)) + "…"
                : result
            parts.append(short)
        }
        return parts.joined(separator: " · ")
    }

    /// Full tooltip (untruncated reason).
    public func rowTooltip(
        now: Date = Date(),
        calendar: Calendar = .current,
        timeZone: TimeZone = .current
    ) -> String {
        var parts: [String] = ["上次运行"]
        if let at = displayAt {
            parts.append(
                TimeDisplay.formatRelativePast(at, now: now, calendar: calendar, timeZone: timeZone)
            )
            parts.append(TimeDisplay.formatClock(at, timeZone: timeZone))
        }
        parts.append(kind.label)
        if kind == .cancelled {
            return parts.joined(separator: " · ")
        }
        if let result = capabilityResultText, result != kind.label {
            parts.append(result)
        } else if let reason = reasonSummary, !reason.isEmpty, reason != kind.label {
            parts.append(reason)
        } else if let outputSummary, !outputSummary.isEmpty, outputSummary != kind.label {
            parts.append(outputSummary)
        }
        return parts.joined(separator: " · ")
    }
}

public enum AutomationLatestRuns {
    /// Keep the newest run per automation id (by triggeredAt, then list order).
    public static func indexLatest(from runs: [AutomationRunView]) -> [String: AutomationLatestRunSummary] {
        var map: [String: AutomationLatestRunSummary] = [:]
        for run in runs {
            guard !run.automationId.isEmpty else { continue }
            let summary = AutomationLatestRunSummary(run: run)
            if let existing = map[run.automationId] {
                let existingAt = existing.triggeredAt ?? 0
                let nextAt = summary.triggeredAt ?? 0
                if nextAt >= existingAt {
                    map[run.automationId] = summary
                }
            } else {
                map[run.automationId] = summary
            }
        }
        return map
    }

    public static func isRunDisabled(latest: AutomationLatestRunSummary?, globalBusy: Bool) -> Bool {
        if globalBusy { return true }
        return latest?.kind.isBusy == true
    }
}

/// Editable draft fields + validation for the automation inline editor (item 17).
public struct AutomationDraftEdit: Equatable, Sendable {
    public var name: String
    public var prompt: String
    public var cron: String
    public var timezone: String
    public var model: String
    public var effort: String
    public var allowedCapabilities: [String]
    public var resultsTo: String
    public var scheduleSummary: String
    public var nextRunsPreview: [String]
    public var source: String
    /// `cron` | `once` | `manual` (and passthrough kinds).
    public var scheduleKind: String
    /// Absolute once-run unix ms when `scheduleKind == once`.
    public var atMs: UInt64?

    public static let commonCapabilities = [
        "notify", "model-status", "context", "history", "audit.search", "tool:*", "reminder",
    ]
    public static let resultsToOptions = ["notification", "panel", "history", "none", "reminder"]

    public init(
        name: String = "",
        prompt: String = "",
        cron: String = "",
        timezone: String = "",
        model: String = "",
        effort: String = "",
        allowedCapabilities: [String] = [],
        resultsTo: String = "notification",
        scheduleSummary: String = "",
        nextRunsPreview: [String] = [],
        source: String = "",
        scheduleKind: String = "",
        atMs: UInt64? = nil
    ) {
        self.name = name
        self.prompt = prompt
        self.cron = cron
        self.timezone = timezone
        self.model = model
        self.effort = effort
        self.allowedCapabilities = allowedCapabilities
        self.resultsTo = resultsTo
        self.scheduleSummary = scheduleSummary
        self.nextRunsPreview = nextRunsPreview
        self.source = source
        self.scheduleKind = scheduleKind
        self.atMs = atMs
    }

    public static func from(summary: AutomationDraftSummary, payload: [String: Any]?) -> AutomationDraftEdit {
        let source = (payload?["source"] as? String) ?? ""
        let scheduleSummary = (payload?["scheduleSummary"] as? String)
            ?? summary.scheduleDescription
        let trigger = payload?["trigger"] as? [String: Any]
        let kind = ((trigger?["kind"] as? String) ?? "").lowercased()
        let atMs: UInt64? = {
            if let u = trigger?["at"] as? UInt64 { return u }
            if let i = trigger?["at"] as? Int, i > 0 { return UInt64(i) }
            if let n = trigger?["at"] as? NSNumber {
                let v = n.uint64Value
                return v > 0 ? v : nil
            }
            return nil
        }()
        let previewRaw = payload?["nextRunsPreview"]
        let preview: [String]
        if let arr = previewRaw as? [String] {
            preview = arr
        } else if let arr = previewRaw as? [Any] {
            preview = arr.compactMap { value in
                if let s = value as? String { return s }
                if let n = value as? NSNumber {
                    let v = n.uint64Value
                    guard v > 0 else { return n.stringValue }
                    return kind == "once" ? TimeDisplay.formatOnceAt(v) : TimeDisplay.formatNextRunAt(v)
                }
                if let u = value as? UInt64 {
                    return kind == "once" ? TimeDisplay.formatOnceAt(u) : TimeDisplay.formatNextRunAt(u)
                }
                if let i = value as? Int, i > 0 {
                    let u = UInt64(i)
                    return kind == "once" ? TimeDisplay.formatOnceAt(u) : TimeDisplay.formatNextRunAt(u)
                }
                return nil
            }
        } else {
            preview = []
        }
        let agent = payload?["agent"] as? [String: Any]
        let model = (agent?["model"] as? String) ?? ""
        let effort = (agent?["effort"] as? String) ?? ""
        return AutomationDraftEdit(
            name: summary.name,
            prompt: summary.prompt,
            cron: summary.cron ?? "",
            timezone: summary.timezone ?? TimeZone.current.identifier,
            model: model,
            effort: effort,
            allowedCapabilities: summary.allowedCapabilities,
            resultsTo: summary.resultsTo,
            scheduleSummary: scheduleSummary,
            nextRunsPreview: preview,
            source: source,
            scheduleKind: kind,
            atMs: atMs
        )
    }

    public static func from(automation: AutomationView) -> AutomationDraftEdit {
        let kind = (automation.trigger?.kind ?? "").lowercased()
        return AutomationDraftEdit(
            name: automation.name,
            prompt: automation.prompt,
            cron: automation.trigger?.rrule ?? "",
            timezone: automation.trigger?.timezone ?? TimeZone.current.identifier,
            model: automation.agent?.model ?? "",
            effort: automation.agent?.effort ?? "",
            allowedCapabilities: automation.agent?.allowedCapabilities ?? [],
            resultsTo: automation.resultsTo ?? "notification",
            scheduleSummary: AutomationDraftSummary.describeSchedule(
                kind: kind.isEmpty ? nil : kind,
                cron: automation.trigger?.rrule,
                timezone: automation.trigger?.timezone,
                at: automation.trigger?.at,
                nextRunAt: automation.trigger?.nextRunAt
            ),
            nextRunsPreview: [],
            source: "edit",
            scheduleKind: kind,
            atMs: automation.trigger?.at
        )
    }

    /// Inline validation errors; empty means ready to submit.
    public func validationErrors() -> [String] {
        var errors: [String] = []
        if name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            errors.append("名称不能为空")
        }
        if prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            errors.append("Prompt 不能为空")
        }
        let cronTrim = cron.trimmingCharacters(in: .whitespacesAndNewlines)
        if !cronTrim.isEmpty, !Self.isValidCron(cronTrim) {
            errors.append("Cron 表达式无效（需要 5 段：分 时 日 月 周）")
        }
        let tz = timezone.trimmingCharacters(in: .whitespacesAndNewlines)
        if !tz.isEmpty, TimeZone(identifier: tz) == nil {
            errors.append("时区无效")
        }
        let results = resultsTo.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if !results.isEmpty, !Self.resultsToOptions.contains(results) {
            errors.append("结果去向无效")
        }
        return errors
    }

    public var isValid: Bool { validationErrors().isEmpty }

    public static func isValidCron(_ cron: String) -> Bool {
        let fields = cron.split(whereSeparator: { $0.isWhitespace }).map(String.init)
        guard fields.count == 5 else { return false }
        // Allow *, ranges, lists, steps — reject empty tokens only.
        return fields.allSatisfy { !$0.isEmpty }
    }

    /// Merge edits into an existing draft/create payload.
    public func apply(to payload: [String: Any]) -> [String: Any] {
        var draft = payload
        draft["name"] = name.trimmingCharacters(in: .whitespacesAndNewlines)
        draft["prompt"] = prompt.trimmingCharacters(in: .whitespacesAndNewlines)
        draft["resultsTo"] = resultsTo.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            ? "notification"
            : resultsTo.trimmingCharacters(in: .whitespacesAndNewlines)

        var trigger = (draft["trigger"] as? [String: Any]) ?? [:]
        let cronTrim = cron.trimmingCharacters(in: .whitespacesAndNewlines)
        let tz = timezone.trimmingCharacters(in: .whitespacesAndNewlines)
        let kind = scheduleKind.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        // Prefer explicit cron edits; otherwise keep one-shot `at`.
        if cronTrim.isEmpty, kind == "once", let atMs, atMs > 0 {
            trigger["type"] = "schedule"
            trigger["kind"] = "once"
            trigger["at"] = atMs
            trigger["nextRunAt"] = atMs
            trigger.removeValue(forKey: "rrule")
            trigger.removeValue(forKey: "everyMinutes")
        } else if cronTrim.isEmpty {
            trigger["type"] = "manual"
            trigger["kind"] = "manual"
            trigger.removeValue(forKey: "rrule")
            trigger.removeValue(forKey: "at")
            trigger.removeValue(forKey: "nextRunAt")
        } else {
            trigger["type"] = "schedule"
            trigger["kind"] = "cron"
            trigger["rrule"] = cronTrim
            trigger.removeValue(forKey: "at")
        }
        if !tz.isEmpty {
            trigger["timezone"] = tz
        }
        draft["trigger"] = trigger

        var agent = (draft["agent"] as? [String: Any]) ?? ["provider": "pi"]
        let modelTrim = model.trimmingCharacters(in: .whitespacesAndNewlines)
        if modelTrim.isEmpty {
            agent.removeValue(forKey: "model")
        } else {
            agent["model"] = modelTrim
        }
        let effortTrim = effort.trimmingCharacters(in: .whitespacesAndNewlines)
        if effortTrim.isEmpty {
            agent.removeValue(forKey: "effort")
        } else {
            agent["effort"] = effortTrim
        }
        agent["allowedCapabilities"] = allowedCapabilities
        draft["agent"] = agent
        return draft
    }

    public func toCreatePayload(existingId: String? = nil) -> [String: Any] {
        var base: [String: Any] = [
            "name": name,
            "prompt": prompt,
            "resultsTo": resultsTo,
            "enabled": true,
            "overwrite": true,
        ]
        if let existingId, !existingId.isEmpty {
            base["id"] = existingId
        }
        return apply(to: base)
    }

    public var sourceLabel: String {
        switch source.lowercased() {
        case "ai": return "来源：AI"
        case "edit": return "来源：编辑已有"
        case "rule", "rules", "":
            return source.isEmpty ? "来源：规则" : "来源：\(source)"
        default:
            return "来源：\(source)"
        }
    }
}

/// Run detail presentation helpers.
public enum AutomationRunDetailFormatting {
    public static func durationLabel(startedAt: UInt64?, endedAt: UInt64?) -> String {
        guard let startedAt, let endedAt, endedAt >= startedAt else { return "—" }
        let ms = endedAt - startedAt
        if ms < 1000 { return "\(ms) ms" }
        let secs = Double(ms) / 1000.0
        if secs < 60 { return String(format: "%.1f s", secs) }
        let mins = Int(secs) / 60
        let rem = Int(secs) % 60
        return "\(mins)m \(rem)s"
    }

    public static func triggerLabel(manual: Bool?) -> String {
        (manual ?? false) ? "手动" : "调度"
    }

    /// True when a capability call finished without error.
    public static func isSuccessOutcome(_ outcome: String) -> Bool {
        switch outcome.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "ok", "success", "succeeded": return true
        default: return false
        }
    }

    private static func trimmed(_ value: String?) -> String? {
        guard let t = value?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty else {
            return nil
        }
        return t
    }

    /// Last successful capability output — the real result, not the agent plan.
    public static func capabilityResultText(_ calls: [AutomationCapabilityCallView]) -> String? {
        for call in calls.reversed() where isSuccessOutcome(call.outcome) {
            if let text = trimmed(call.summary) { return text }
        }
        return nil
    }

    /// Output line for the run detail: real tool output first, plan text only as fallback.
    public static func outputLine(
        calls: [AutomationCapabilityCallView],
        outputSummary: String?
    ) -> String? {
        capabilityResultText(calls) ?? trimmed(outputSummary)
    }

    /// Friendly label for a capability id.
    ///
    /// `tool:us-time-notify:notify-ny` → `美国时间通知 · 纽约时间`; core ids such
    /// as `notify` → `系统通知`. Unknown parts fall back to the raw id so nothing
    /// is silently hidden.
    public static func capabilityLabel(
        _ capabilityId: String,
        toolNames: [String: String] = [:],
        actionNames: [String: String] = [:]
    ) -> String {
        let parts = capabilityId.split(separator: ":", omittingEmptySubsequences: false).map(String.init)
        if parts.count == 3, parts[0] == "tool" {
            let toolId = parts[1]
            let actionId = parts[2]
            let tool = toolNames[toolId].flatMap { $0.isEmpty ? nil : $0 } ?? toolId
            let action = actionNames["\(toolId)/\(actionId)"].flatMap { $0.isEmpty ? nil : $0 }
                ?? actionId
            return "\(tool) · \(action)"
        }
        switch capabilityId {
        case "notify": return "系统通知"
        case "chat": return "聊天"
        default: return capabilityId.isEmpty ? "未知能力" : capabilityId
        }
    }

    /// Short, localised outcome word for a capability call.
    public static func outcomeLabel(_ outcome: String) -> String {
        switch outcome.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "ok", "success", "succeeded": return "成功"
        case "error", "failed": return "失败"
        case "denied": return "已拒绝"
        case "needs_confirmation": return "待确认"
        case "cancelled", "canceled": return "已取消"
        default: return outcome.isEmpty ? "未知" : outcome
        }
    }

    /// One human line per capability call, e.g. `美国时间通知 · 纽约时间 成功`.
    public static func capabilityLines(
        _ calls: [AutomationCapabilityCallView],
        toolNames: [String: String] = [:],
        actionNames: [String: String] = [:]
    ) -> [String] {
        calls.map { call in
            "\(capabilityLabel(call.capabilityId, toolNames: toolNames, actionNames: actionNames)) \(outcomeLabel(call.outcome))"
        }
    }

    public static func capabilityTrail(_ calls: [AutomationCapabilityCallView]) -> String {
        guard !calls.isEmpty else { return "无能力调用" }
        return calls.map { call in
            let outcome = call.outcome.isEmpty ? "?" : call.outcome
            return "\(call.capabilityId) (\(outcome))"
        }.joined(separator: " → ")
    }
}
