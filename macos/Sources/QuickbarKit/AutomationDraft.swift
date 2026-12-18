import Foundation

/// Parsed automation draft for the Automation Tab inline editor and create IPC.
public struct AutomationDraftSummary: Equatable, Sendable {
    public let name: String
    public let prompt: String
    public let scheduleDescription: String
    public let cron: String?
    public let timezone: String?
    public let allowedCapabilities: [String]
    public let resultsTo: String
    public let scheduleSummary: String?
    public let nextRunsPreview: [String]
    public let source: String?
    public let model: String?

    public init(
        name: String,
        prompt: String,
        scheduleDescription: String,
        cron: String?,
        timezone: String?,
        allowedCapabilities: [String],
        resultsTo: String,
        scheduleSummary: String? = nil,
        nextRunsPreview: [String] = [],
        source: String? = nil,
        model: String? = nil
    ) {
        self.name = name
        self.prompt = prompt
        self.scheduleDescription = scheduleDescription
        self.cron = cron
        self.timezone = timezone
        self.allowedCapabilities = allowedCapabilities
        self.resultsTo = resultsTo
        self.scheduleSummary = scheduleSummary
        self.nextRunsPreview = nextRunsPreview
        self.source = source
        self.model = model
    }

    public static func from(payload: [String: Any]) -> AutomationDraftSummary {
        let name = (payload["name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
        let prompt = (payload["prompt"] as? String) ?? ""
        let resultsTo = (payload["resultsTo"] as? String)
            ?? (payload["results_to"] as? String)
            ?? "notification"
        let trigger = payload["trigger"] as? [String: Any]
        let kind = (trigger?["kind"] as? String)?.lowercased()
        let cron = trigger?["rrule"] as? String
        let timezone = trigger?["timezone"] as? String
        let atMs = Self.uint64(trigger?["at"])
        let nextMs = Self.uint64(trigger?["nextRunAt"])
            ?? Self.uint64(trigger?["next_run_at"])
            ?? atMs
        let agent = payload["agent"] as? [String: Any]
        let caps = (agent?["allowedCapabilities"] as? [String])
            ?? (agent?["allowed_capabilities"] as? [String])
            ?? []
        let model = agent?["model"] as? String
        let scheduleSummary = payload["scheduleSummary"] as? String
        let previewRaw = payload["nextRunsPreview"]
        let nextRuns: [String]
        if let arr = previewRaw as? [String] {
            nextRuns = arr
        } else if let arr = previewRaw as? [Any] {
            nextRuns = arr.compactMap { value -> String? in
                if let s = value as? String { return s }
                if let u = value as? UInt64 {
                    return kind == "once"
                        ? TimeDisplay.formatOnceAt(u)
                        : TimeDisplay.formatNextRunAt(u)
                }
                if let i = value as? Int, i > 0 {
                    let u = UInt64(i)
                    return kind == "once"
                        ? TimeDisplay.formatOnceAt(u)
                        : TimeDisplay.formatNextRunAt(u)
                }
                if let n = value as? NSNumber {
                    let v = n.uint64Value
                    guard v > 0 else { return n.stringValue }
                    return kind == "once"
                        ? TimeDisplay.formatOnceAt(v)
                        : TimeDisplay.formatNextRunAt(v)
                }
                return nil
            }
        } else {
            nextRuns = []
        }
        let described = scheduleSummary
            ?? describeSchedule(
                kind: kind,
                cron: cron,
                timezone: timezone,
                at: atMs,
                nextRunAt: nextMs
            )
        return AutomationDraftSummary(
            name: (name?.isEmpty == false) ? name! : "自动化",
            prompt: prompt,
            scheduleDescription: described,
            cron: cron,
            timezone: timezone,
            allowedCapabilities: caps,
            resultsTo: resultsTo,
            scheduleSummary: scheduleSummary,
            nextRunsPreview: nextRuns,
            source: payload["source"] as? String,
            model: model
        )
    }

    private static func uint64(_ value: Any?) -> UInt64? {
        if let u = value as? UInt64 { return u }
        if let i = value as? Int, i > 0 { return UInt64(i) }
        if let n = value as? NSNumber {
            let v = n.uint64Value
            return v > 0 ? v : nil
        }
        return nil
    }

    public static func describeSchedule(cron: String?, timezone: String?, nextRunAt: UInt64?) -> String {
        describeSchedule(kind: nil, cron: cron, timezone: timezone, at: nil, nextRunAt: nextRunAt)
    }

    public static func describeSchedule(
        kind: String?,
        cron: String?,
        timezone: String?,
        at: UInt64?,
        nextRunAt: UInt64?
    ) -> String {
        if kind == "once" {
            let stamp = at ?? nextRunAt
            if let stamp, stamp > 0 {
                var parts = [TimeDisplay.formatOnceAt(stamp)]
                if let timezone, !timezone.isEmpty {
                    parts.append(timezone)
                }
                return parts.joined(separator: " · ")
            }
            return "一次性"
        }
        var parts: [String] = []
        if let cron, !cron.isEmpty {
            parts.append(humanizeCron(cron))
        }
        if let nextRunAt, nextRunAt > 0 {
            parts.append(TimeDisplay.formatNextRunAt(nextRunAt))
        }
        if let timezone, !timezone.isEmpty {
            parts.append(timezone)
        }
        if parts.isEmpty { return "手动触发" }
        return parts.joined(separator: " · ")
    }

    /// Status shown immediately after Enter on the automation tab (before route/draft returns).
    public static let draftingBusyMessage = "正在理解并生成草稿…"

    /// Lightweight cron → Chinese hint for common patterns.
    public static func humanizeCron(_ cron: String) -> String {
        let fields = cron.split(whereSeparator: { $0.isWhitespace }).map(String.init)
        guard fields.count >= 5 else { return "定时 \(cron)" }
        let minute = fields[0]
        let hour = fields[1]
        let dow = fields[4]
        let time: String
        if let h = Int(hour), let m = Int(minute) {
            time = String(format: "%02d:%02d", h, m)
        } else {
            time = "\(hour):\(minute)"
        }
        switch dow {
        case "1-5":
            return "工作日 \(time)"
        case "*", "0-6", "1-7":
            return "每天 \(time)"
        default:
            return "定时 \(cron)"
        }
    }

    /// Whether natural-language Enter should open automation draft vs chat/tool paths.
    public static func intentKindPrefersAutomationDraft(_ kind: String) -> Bool {
        kind == "automation_create"
    }

    /// Legacy copy (v0.9). Automation tab no longer classifies via route_intent.
    public static let notAutomationHintMessage =
        "这句话没识别为自动化任务，可补充时间/目标，或点聊天 Tab 提问"

    /// Automation Tab Always drafts (tab-mode); never routes away via intent.
    public static func automationTabSubmitAction(forIntentKind kind: String) -> AutomationTabSubmitAction {
        _ = kind
        return .draftAutomation
    }

    /// Parse clarification / error fields from `automation_draft` without treating them as drafts.
    public static func draftResponseKind(from payload: [String: Any]) -> AutomationDraftResponseKind {
        if let err = stringField(payload["error"]), !err.isEmpty {
            return .error(err)
        }
        if let clarify = stringField(payload["needsClarification"])
            ?? stringField(payload["needs_clarification"]),
           !clarify.isEmpty
        {
            return .needsClarification(clarify)
        }
        return .draft
    }

    private static func stringField(_ value: Any?) -> String? {
        guard let s = value as? String else { return nil }
        let t = s.trimmingCharacters(in: .whitespacesAndNewlines)
        return t.isEmpty ? nil : t
    }
}

/// Outcome of Enter on the automation tab after intent routing.
public enum AutomationTabSubmitAction: Equatable, Sendable {
    case draftAutomation
    case stayWithNotAutomationHint
}

public enum AutomationDraftResponseKind: Equatable, Sendable {
    case draft
    case needsClarification(String)
    case error(String)
}

/// Instant UI feedback ordering for automation-tab natural-language Enter.
public enum AutomationSubmitFeedback {
    public enum Step: String, Equatable, CaseIterable, Sendable {
        case clearInput
        case setBusyThinking
        case notifyUI
        case routeIntent
        case draftOrHint
        case automationDraft
    }

    public static let uiFirstSequence: [Step] = [
        .clearInput,
        .setBusyThinking,
        .notifyUI,
    ]

    /// v0.10: skip route_intent; go straight to automation_draft.
    public static let networkSequence: [Step] = [
        .automationDraft,
    ]

    public static let fullSequence: [Step] = uiFirstSequence + networkSequence

    public static var clearsInputBeforeModel: Bool { true }
    public static var busyMessage: String { AutomationDraftSummary.draftingBusyMessage }
}

/// Shared gate for automation-draft ⌘Return / confirm-button enablement.
/// Keep UI and unit tests aligned on the same rules.
public enum DraftConfirmationLogic: Sendable {
    /// Confirm/create is allowed only when a draft is visible, valid, and not busy generating.
    public static func canConfirmDraft(hasDraft: Bool, isValid: Bool, isBusy: Bool) -> Bool {
        hasDraft && isValid && !isBusy
    }

    /// ⌘Return runs the selected automation only when no draft is open.
    public static func canRunSelected(hasDraft: Bool, isBusy: Bool, hasSelection: Bool) -> Bool {
        !hasDraft && !isBusy && hasSelection
    }

    /// Visible hint under the draft editor actions.
    public static let shortcutHintLine = "⌘⏎ 确认 · Esc 取消草稿 · Return 换行"

    public static func confirmButtonTitle(isEditing: Bool) -> String {
        isEditing ? "保存 (⌘⏎)" : "创建 (⌘⏎)"
    }

    public static func cancelButtonTitle() -> String {
        "取消 (Esc)"
    }
}
