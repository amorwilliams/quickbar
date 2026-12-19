import Foundation

/// Snapshot of fields copied when duplicating an automation.
public struct AutomationCloneSnapshot: Equatable, Sendable {
    public var name: String
    public var enabled: Bool
    public var prompt: String
    public var schedule: [String: String]
    public var allowedCapabilities: [String]
    public var resultsTo: String
    public var model: String?
    public var effort: String?
    public var provider: String

    public init(
        name: String,
        enabled: Bool,
        prompt: String,
        schedule: [String: String],
        allowedCapabilities: [String],
        resultsTo: String,
        model: String?,
        effort: String?,
        provider: String
    ) {
        self.name = name
        self.enabled = enabled
        self.prompt = prompt
        self.schedule = schedule
        self.allowedCapabilities = allowedCapabilities
        self.resultsTo = resultsTo
        self.model = model
        self.effort = effort
        self.provider = provider
    }
}

/// Pure clone rules for the automation list (item 78).
public enum AutomationCloneLogic: Sendable {
    public static let menuTitle = "复制一份"
    public static let nameSuffix = " 副本"
    public static let highlightDuration: TimeInterval = 1.6
    public static let missingSourceMessage = "找不到要复制的自动化"
    public static let genericFailureMessage = "复制自动化失败，请稍后重试"

    /// `原名 副本`；若已占用则 `原名 副本2`、`原名 副本3` …
    public static func uniqueCloneName(original: String, existingNames: [String]) -> String {
        let taken = Set(existingNames.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) })
        let base = original.trimmingCharacters(in: .whitespacesAndNewlines) + nameSuffix
        if !taken.contains(base) { return base }
        var n = 2
        while n < 10_000 {
            let candidate = original.trimmingCharacters(in: .whitespacesAndNewlines) + nameSuffix + "\(n)"
            if !taken.contains(candidate) { return candidate }
            n += 1
        }
        return original.trimmingCharacters(in: .whitespacesAndNewlines) + nameSuffix + String(UUID().uuidString.prefix(8))
    }

    public static func snapshot(from source: AutomationView, cloneName: String) -> AutomationCloneSnapshot {
        AutomationCloneSnapshot(
            name: cloneName,
            enabled: false,
            prompt: source.prompt,
            schedule: scheduleFields(from: source.trigger),
            allowedCapabilities: source.agent?.allowedCapabilities ?? [],
            resultsTo: source.resultsTo ?? "notification",
            model: nonempty(source.agent?.model),
            effort: nonempty(source.agent?.effort),
            provider: nonempty(source.agent?.provider) ?? "pi"
        )
    }

    /// IPC `automation_create` params: paused clone, no id, no overwrite.
    public static func createParams(from source: AutomationView, existingNames: [String]) -> [String: Any] {
        let cloneName = uniqueCloneName(original: source.name, existingNames: existingNames)
        let snap = snapshot(from: source, cloneName: cloneName)
        var params: [String: Any] = [
            "name": snap.name,
            "prompt": snap.prompt,
            "enabled": false,
            "overwrite": false,
            "resultsTo": snap.resultsTo,
            "trigger": triggerDictionary(from: source.trigger),
        ]
        var agent: [String: Any] = [
            "provider": snap.provider,
            "allowedCapabilities": snap.allowedCapabilities,
        ]
        if let model = snap.model {
            agent["model"] = model
        }
        if let effort = snap.effort {
            agent["effort"] = effort
        }
        params["agent"] = agent
        return params
    }

    public static func userFacingError(_ error: Error) -> String {
        let raw = error.localizedDescription.trimmingCharacters(in: .whitespacesAndNewlines)
        if raw.isEmpty { return genericFailureMessage }
        if raw.contains("找不到") || raw.hasPrefix("复制") { return raw }
        return "复制自动化失败：\(raw)"
    }

    public static func triggerDictionary(from trigger: AutomationTriggerView?) -> [String: Any] {
        guard let trigger else {
            return ["type": "manual", "kind": "manual"]
        }
        var dict: [String: Any] = ["type": trigger.type]
        if let kind = nonempty(trigger.kind) { dict["kind"] = kind }
        if let rrule = nonempty(trigger.rrule) { dict["rrule"] = rrule }
        if let every = trigger.everyMinutes, every > 0 { dict["everyMinutes"] = every }
        if let at = trigger.at, at > 0 { dict["at"] = at }
        if let tz = nonempty(trigger.timezone) { dict["timezone"] = tz }
        if let dtstart = trigger.dtstart, dtstart > 0 { dict["dtstart"] = dtstart }
        if let next = trigger.nextRunAt, next > 0 { dict["nextRunAt"] = next }
        return dict
    }

    private static func scheduleFields(from trigger: AutomationTriggerView?) -> [String: String] {
        guard let trigger else { return ["type": "manual", "kind": "manual"] }
        var fields: [String: String] = ["type": trigger.type]
        if let kind = nonempty(trigger.kind) { fields["kind"] = kind }
        if let rrule = nonempty(trigger.rrule) { fields["rrule"] = rrule }
        if let every = trigger.everyMinutes, every > 0 { fields["everyMinutes"] = String(every) }
        if let at = trigger.at, at > 0 { fields["at"] = String(at) }
        if let tz = nonempty(trigger.timezone) { fields["timezone"] = tz }
        if let dtstart = trigger.dtstart, dtstart > 0 { fields["dtstart"] = String(dtstart) }
        if let next = trigger.nextRunAt, next > 0 { fields["nextRunAt"] = String(next) }
        return fields
    }

    private static func nonempty(_ raw: String?) -> String? {
        guard let raw else { return nil }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }
}
