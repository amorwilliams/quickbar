import Foundation

/// Click target carried on a local automation-finished notification.
public struct AutomationNotificationClickTarget: Equatable, Sendable {
    public let automationId: String
    public let runId: String

    public init(automationId: String, runId: String) {
        self.automationId = automationId
        self.runId = runId
    }
}

/// Local notification content for a finished automation run.
public struct AutomationNotificationContent: Equatable, Sendable {
    public let title: String
    public let body: String
    public let automationId: String
    public let runId: String

    public init(title: String, body: String, automationId: String, runId: String) {
        self.title = title
        self.body = body
        self.automationId = automationId
        self.runId = runId
    }

    public var userInfo: [String: String] {
        [
            AutomationNotificationLogic.userInfoAutomationIdKey: automationId,
            AutomationNotificationLogic.userInfoRunIdKey: runId,
        ]
    }
}

/// Pure rules for posting clickable automation-finished notifications.
///
/// The daemon currently also posts `osascript` banners for `resultsTo=notification`.
/// Swift posts only for that destination and only for `succeeded` / `failed`,
/// and records each `runId` so a repeated event cannot create a second banner.
public enum AutomationNotificationLogic {
    public static let eventName = "automation-run-finished"
    public static let userInfoAutomationIdKey = "automationId"
    public static let userInfoRunIdKey = "runId"
    public static let notificationIdPrefix = "automation-run-"
    public static let bodyLimit = 180
    public static let successFallbackBody = "运行成功"
    public static let failureFallbackBody = "运行失败"
    public static let permissionDeniedHint =
        "系统通知已关闭。自动化完成时无法弹出可点击通知；请在「系统设置 › 通知」中允许 Quickbar。"

    public static func notificationIdentifier(runId: String) -> String {
        notificationIdPrefix + runId
    }

    public static func normalizedStatus(_ status: String) -> String {
        status.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    }

    /// `true` only for `notification` + succeeded/failed. `panel` stays silent.
    public static func shouldPost(
        resultsTo: String?,
        status: String,
        alreadyPosted: Bool
    ) -> Bool {
        guard !alreadyPosted else { return false }
        guard AutomationPanelResultLogic.normalizedDestination(resultsTo) == "notification" else {
            return false
        }
        switch AutomationRunStatusKind.from(status: status) {
        case .succeeded, .failed:
            return true
        default:
            return false
        }
    }

    public static func parseFinishedEvent(payload: [String: Any]?) -> (
        runId: String, automationId: String, status: String
    )? {
        guard let payload else { return nil }
        let runId = stringValue(payload["runId"] ?? payload["run_id"])
        let automationId = stringValue(payload["automationId"] ?? payload["automation_id"])
        let status = stringValue(payload["status"])
        guard !runId.isEmpty, !automationId.isEmpty, !status.isEmpty else { return nil }
        return (runId, automationId, status)
    }

    public static func clickTarget(userInfo: [AnyHashable: Any]) -> AutomationNotificationClickTarget? {
        let automationId = stringValue(
            userInfo[userInfoAutomationIdKey] ?? userInfo["automation_id"]
        )
        let runId = stringValue(userInfo[userInfoRunIdKey] ?? userInfo["run_id"])
        guard !automationId.isEmpty, !runId.isEmpty else { return nil }
        return AutomationNotificationClickTarget(automationId: automationId, runId: runId)
    }

    /// Title is the automation name. Success body is real tool output; failure
    /// body is the failure reason. Agent plan text (`outputSummary`) is never used.
    public static func content(
        automationName: String,
        run: AutomationRunView
    ) -> AutomationNotificationContent {
        let title = trimmed(automationName) ?? trimmed(run.automationId) ?? "自动化"
        let kind = AutomationRunStatusKind.from(status: run.status)
        let body: String
        if kind == .failed {
            body = truncated(failureReason(run) ?? failureFallbackBody, limit: bodyLimit)
        } else {
            body = truncated(successOutput(run) ?? successFallbackBody, limit: bodyLimit)
        }
        return AutomationNotificationContent(
            title: title,
            body: body,
            automationId: run.automationId,
            runId: run.runId
        )
    }

    /// Real tool output from `capabilityCalls[].result`, then `summary`.
    public static func successOutput(_ run: AutomationRunView) -> String? {
        for call in run.capabilityCalls.reversed()
        where AutomationRunDetailFormatting.isSuccessOutcome(call.outcome) {
            if let text = capabilityCallOutputText(call) { return text }
        }
        return nil
    }

    /// Failure reason: run error, then the last failed call's error / summary / result.
    public static func failureReason(_ run: AutomationRunView) -> String? {
        if let error = trimmed(run.error) { return error }
        for call in run.capabilityCalls.reversed() {
            let outcome = call.outcome.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            guard outcome == "error" || outcome == "failed" || outcome == "denied" else { continue }
            if let error = trimmed(call.error) { return error }
            if let text = capabilityCallOutputText(call) { return text }
            return "\(call.capabilityId)：\(call.outcome)"
        }
        return nil
    }

    public static func capabilityCallOutputText(_ call: AutomationCapabilityCallView) -> String? {
        if let fromResult = textFromResultJSON(call.resultJSON) { return fromResult }
        return trimmed(call.summary)
    }

    public static func textFromResultJSON(_ data: Data?) -> String? {
        guard let data, !data.isEmpty,
              let obj = try? JSONSerialization.jsonObject(with: data)
        else { return nil }
        if let s = obj as? String { return trimmed(s) }
        if let dict = obj as? [String: Any] {
            for key in ["message", "body", "output", "text", "stdout", "summary"] {
                if let s = dict[key] as? String, let t = trimmed(s) { return t }
            }
            if JSONSerialization.isValidJSONObject(dict),
               let encoded = try? JSONSerialization.data(
                withJSONObject: dict,
                options: [.sortedKeys]
               ),
               let s = String(data: encoded, encoding: .utf8),
               s != "{}"
            {
                return s
            }
        }
        if let arr = obj as? [Any], !arr.isEmpty,
           JSONSerialization.isValidJSONObject(arr),
           let encoded = try? JSONSerialization.data(withJSONObject: arr),
           let s = String(data: encoded, encoding: .utf8)
        {
            return s
        }
        return nil
    }

    public static func truncated(_ text: String, limit: Int = bodyLimit) -> String {
        guard limit > 0, text.count > limit else { return text }
        return String(text.prefix(limit)) + "…"
    }

    private static func stringValue(_ raw: Any?) -> String {
        if let s = raw as? String {
            return s.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        if let n = raw as? NSNumber {
            return n.stringValue
        }
        return ""
    }

    private static func trimmed(_ value: String?) -> String? {
        guard let t = value?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty else {
            return nil
        }
        return t
    }
}

/// In-memory `runId` set: the same finished event must produce at most one banner.
public final class AutomationNotificationDeduper: @unchecked Sendable {
    private let lock = NSLock()
    private var seen: Set<String> = []

    public init() {}

    public func alreadyPosted(runId: String) -> Bool {
        let id = runId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !id.isEmpty else { return true }
        lock.lock()
        defer { lock.unlock() }
        return seen.contains(id)
    }

    /// Returns `true` the first time this `runId` is recorded.
    @discardableResult
    public func record(runId: String) -> Bool {
        let id = runId.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !id.isEmpty else { return false }
        lock.lock()
        defer { lock.unlock() }
        if seen.contains(id) { return false }
        seen.insert(id)
        return true
    }
}

/// Optional evidence files for locked-screen E2E. Writes only when
/// `QUICKBAR_EVIDENCE_DIR` is set.
public enum PolishEvidenceDump {
    public static let envKey = "QUICKBAR_EVIDENCE_DIR"

    public static func directory(
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) -> URL? {
        guard let raw = environment[envKey]?.trimmingCharacters(in: .whitespacesAndNewlines),
              !raw.isEmpty
        else { return nil }
        return URL(fileURLWithPath: raw, isDirectory: true)
    }

    public static func writeJSON(
        _ name: String,
        object: [String: Any],
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) {
        guard let dir = directory(environment: environment) else { return }
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let url = dir.appendingPathComponent(name)
        guard JSONSerialization.isValidJSONObject(object),
              let data = try? JSONSerialization.data(
                withJSONObject: object,
                options: [.prettyPrinted, .sortedKeys]
              )
        else { return }
        try? data.write(to: url, options: .atomic)
    }
}
