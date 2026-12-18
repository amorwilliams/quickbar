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
        let cron = trigger?["rrule"] as? String
        let timezone = trigger?["timezone"] as? String
        let nextMs = (trigger?["nextRunAt"] as? UInt64)
            ?? (trigger?["next_run_at"] as? UInt64)
            ?? (trigger?["nextRunAt"] as? Int).map(UInt64.init)
            ?? (trigger?["next_run_at"] as? Int).map(UInt64.init)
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
                if let u = value as? UInt64 { return TimeDisplay.formatNextRunAt(u) }
                if let i = value as? Int, i > 0 { return TimeDisplay.formatNextRunAt(UInt64(i)) }
                if let n = value as? NSNumber {
                    let v = n.uint64Value
                    return v > 0 ? TimeDisplay.formatNextRunAt(v) : n.stringValue
                }
                return nil
            }
        } else {
            nextRuns = []
        }
        let described = scheduleSummary
            ?? describeSchedule(cron: cron, timezone: timezone, nextRunAt: nextMs)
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

    public static func describeSchedule(cron: String?, timezone: String?, nextRunAt: UInt64?) -> String {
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

    /// Copy shown when automation-tab Enter is not classified as automation create.
    public static let notAutomationHintMessage =
        "这句话没识别为自动化任务，可补充时间/目标，或点聊天 Tab 提问"

    /// What the automation tab should do for a routed intent kind.
    /// Always stays on the automation tab — never auto-jumps to chat.
    public static func automationTabSubmitAction(forIntentKind kind: String) -> AutomationTabSubmitAction {
        if intentKindPrefersAutomationDraft(kind) {
            return .draftAutomation
        }
        return .stayWithNotAutomationHint
    }
}

/// Outcome of Enter on the automation tab after intent routing.
public enum AutomationTabSubmitAction: Equatable, Sendable {
    case draftAutomation
    case stayWithNotAutomationHint
}
