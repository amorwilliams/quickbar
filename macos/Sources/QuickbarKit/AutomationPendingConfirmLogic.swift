import Foundation

/// Panel row for one `pendingConfirmations[]` item.
public struct AutomationPendingConfirmRow: Equatable, Sendable {
    public let runId: String
    public let capabilityId: String
    public let capabilityLabel: String
    public let argsSummary: String?
    public let issuedLabel: String
    public let expiresLabel: String
    public let countdownLabel: String
    public let confirmEnabled: Bool
    public let confirmationToken: String
    public let expired: Bool
    public let confirmTitle: String
    public let cancelTitle: String
    public let dangerTitle: String
    public let dangerBody: String

    public init(
        runId: String,
        capabilityId: String,
        capabilityLabel: String,
        argsSummary: String?,
        issuedLabel: String,
        expiresLabel: String,
        countdownLabel: String,
        confirmEnabled: Bool,
        confirmationToken: String,
        expired: Bool,
        confirmTitle: String = DangerCopy.entry(for: .other).confirmTitle,
        cancelTitle: String = DangerCopy.entry(for: .other).cancelTitle,
        dangerTitle: String = DangerCopy.entry(for: .other).title,
        dangerBody: String = DangerCopy.entry(for: .other).body
    ) {
        self.runId = runId
        self.capabilityId = capabilityId
        self.capabilityLabel = capabilityLabel
        self.argsSummary = argsSummary
        self.issuedLabel = issuedLabel
        self.expiresLabel = expiresLabel
        self.countdownLabel = countdownLabel
        self.confirmEnabled = confirmEnabled
        self.confirmationToken = confirmationToken
        self.expired = expired
        self.confirmTitle = confirmTitle
        self.cancelTitle = cancelTitle
        self.dangerTitle = dangerTitle
        self.dangerBody = dangerBody
    }
}

/// In-memory panel state after a confirm attempt (fixture-friendly, no IPC).
public struct AutomationPendingConfirmPanelState: Equatable {
    public var run: AutomationRunView
    public var confirmingCapabilityId: String?
    public var errorMessage: String?
    public var showRerun: Bool

    public init(
        run: AutomationRunView,
        confirmingCapabilityId: String? = nil,
        errorMessage: String? = nil,
        showRerun: Bool = false
    ) {
        self.run = run
        self.confirmingCapabilityId = confirmingCapabilityId
        self.errorMessage = errorMessage
        self.showRerun = showRerun
    }

    public var pendingCleared: Bool {
        run.pendingConfirmations.isEmpty
    }

    public var isConfirming: Bool {
        confirmingCapabilityId != nil
    }

    public mutating func beginConfirm(capabilityId: String) {
        confirmingCapabilityId = capabilityId
        errorMessage = nil
        showRerun = false
    }

    /// Apply the run returned by `automation_confirm_run`.
    public mutating func applyUpdatedRun(_ updated: AutomationRunView) {
        run = updated
        confirmingCapabilityId = nil
        errorMessage = nil
        showRerun = false
    }

    public mutating func applyFailure(remoteMessage: String) {
        confirmingCapabilityId = nil
        errorMessage = AutomationPendingConfirmLogic.userMessage(forRemoteMessage: remoteMessage)
        showRerun = true
    }
}

/// Pure mapping for the automation pending-confirmation panel (item 63).
public enum AutomationPendingConfirmLogic {
    public static let listStatusLabel = "待确认"
    public static let listConfirmTitle = "确认"
    public static let panelConfirmTitle = DangerCopy.entry(for: .other).confirmTitle
    public static let panelCancelTitle = DangerCopy.entry(for: .other).cancelTitle
    public static let rerunTitle = "重新运行"
    public static let confirmingTitle = "确认中…"

    public static let expiredMessage = "确认已过期（5 分钟），请重新运行"
    public static let alreadyUsedMessage = "这次确认已经用过了"
    public static let mismatchMessage = "确认凭证与当前操作不匹配"
    public static let missingMessage = "没有拿到确认凭证，请重新运行"

    public static let argsSummaryLimit = 48

    public enum Failure: Equatable, Sendable {
        case expired
        case alreadyUsed
        case mismatch
        case missing
    }

    public static func failure(fromRemoteMessage message: String) -> Failure? {
        let lower = message.lowercased()
        if lower.contains("already used") || lower.contains("已用") || lower.contains("用过") {
            return .alreadyUsed
        }
        if lower.contains("expired") || lower.contains("过期") {
            return .expired
        }
        if lower.contains("does not match")
            || lower.contains("mismatch")
            || lower.contains("不匹配")
        {
            return .mismatch
        }
        if lower.contains("token required")
            || lower.contains("token not found")
            || lower.contains("confirmation token")
            || lower.contains("没有拿到确认")
            || lower.contains("缺失")
        {
            return .missing
        }
        return nil
    }

    public static func userMessage(for failure: Failure) -> String {
        switch failure {
        case .expired: return expiredMessage
        case .alreadyUsed: return alreadyUsedMessage
        case .mismatch: return mismatchMessage
        case .missing: return missingMessage
        }
    }

    public static func userMessage(forRemoteMessage message: String) -> String {
        if let failure = failure(fromRemoteMessage: message) {
            return userMessage(for: failure)
        }
        return message
    }

    /// Compact args preview. `argsHash` is omitted because it is not readable.
    public static func argsSummary(from argsJSON: Data?, limit: Int = argsSummaryLimit) -> String? {
        guard let argsJSON,
              let obj = ConfirmationTokenLogic.jsonObject(from: argsJSON),
              !obj.isEmpty
        else { return nil }
        let parts = obj.keys.sorted().compactMap { key -> String? in
            guard let value = obj[key] else { return nil }
            let rendered: String
            if let s = value as? String {
                rendered = s
            } else if JSONSerialization.isValidJSONObject(value),
                      let data = try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]),
                      let text = String(data: data, encoding: .utf8)
            {
                rendered = text
            } else {
                rendered = String(describing: value)
            }
            let trimmed = rendered.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { return nil }
            return "\(key)=\(trimmed)"
        }
        guard !parts.isEmpty else { return nil }
        let joined = parts.joined(separator: " · ")
        if joined.count <= limit { return joined }
        return String(joined.prefix(limit)) + "…"
    }

    public static func countdownLabel(expiresAt: UInt64, now: Date = Date()) -> String {
        guard expiresAt > 0 else { return "过期时间未知" }
        let nowMs = UInt64(now.timeIntervalSince1970 * 1000)
        if nowMs >= expiresAt { return "已过期" }
        let remaining = expiresAt - nowMs
        let seconds = Int((remaining + 999) / 1000)
        if seconds >= 60 {
            let mins = seconds / 60
            let secs = seconds % 60
            return "还剩 \(mins) 分 \(secs) 秒"
        }
        return "还剩 \(max(1, seconds)) 秒"
    }

    public static func isExpired(_ pending: PendingConfirmationView, now: Date = Date()) -> Bool {
        guard pending.expiresAt > 0 else { return false }
        return UInt64(now.timeIntervalSince1970 * 1000) >= pending.expiresAt
    }

    public static func confirmEnabled(
        pending: PendingConfirmationView,
        confirmingCapabilityId: String?,
        now: Date = Date()
    ) -> Bool {
        let token = pending.confirmationToken.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !token.isEmpty else { return false }
        guard !isExpired(pending, now: now) else { return false }
        if let confirmingCapabilityId, !confirmingCapabilityId.isEmpty { return false }
        return true
    }

    public static func rows(
        from run: AutomationRunView,
        now: Date = Date(),
        toolNames: [String: String] = [:],
        actionNames: [String: String] = [:],
        confirmingCapabilityId: String? = nil,
        timeZone: TimeZone = .current
    ) -> [AutomationPendingConfirmRow] {
        run.pendingConfirmations.map { pending in
            let expired = isExpired(pending, now: now)
            let issued = pending.issuedAt > 0
                ? TimeDisplay.formatClock(pending.issuedAt, timeZone: timeZone)
                : "—"
            let expires = pending.expiresAt > 0
                ? TimeDisplay.formatClock(pending.expiresAt, timeZone: timeZone)
                : "—"
            let copy = DangerCopy.entry(forCapabilityId: pending.capabilityId)
            return AutomationPendingConfirmRow(
                runId: run.runId,
                capabilityId: pending.capabilityId,
                capabilityLabel: AutomationRunDetailFormatting.capabilityLabel(
                    pending.capabilityId,
                    toolNames: toolNames,
                    actionNames: actionNames
                ),
                argsSummary: argsSummary(from: pending.argsJSON),
                issuedLabel: "签发 \(issued)",
                expiresLabel: "过期 \(expires)",
                countdownLabel: countdownLabel(expiresAt: pending.expiresAt, now: now),
                confirmEnabled: confirmEnabled(
                    pending: pending,
                    confirmingCapabilityId: confirmingCapabilityId,
                    now: now
                ),
                confirmationToken: pending.confirmationToken,
                expired: expired,
                confirmTitle: copy.confirmTitle,
                cancelTitle: copy.cancelTitle,
                dangerTitle: copy.title,
                dangerBody: copy.body
            )
        }
    }

    public static func shouldShowListConfirm(status: String) -> Bool {
        AutomationRunStatusKind.from(status: status) == .needsConfirmation
    }

    public static func confirmParams(
        runId: String,
        pending: PendingConfirmationView
    ) -> [String: Any]? {
        let token = pending.confirmationToken.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !runId.isEmpty, !pending.capabilityId.isEmpty, !token.isEmpty else { return nil }
        return [
            "runId": runId,
            "capabilityId": pending.capabilityId,
            "confirmationToken": token,
        ]
    }

    public static func pending(
        in run: AutomationRunView,
        capabilityId: String
    ) -> PendingConfirmationView? {
        run.pendingConfirmations.first { $0.capabilityId == capabilityId }
    }

    /// Apply a targeted refresh for one automation: update only that id's
    /// latest-run row and, if open, that id's detail list. Other automations stay.
    public static func applyTargetedRunRefresh(
        automationId: String,
        fetchedRuns: [AutomationRunView],
        latestRuns: [String: AutomationLatestRunSummary],
        detailAutomationId: String?,
        detailRuns: [AutomationRunView]
    ) -> (
        latestRuns: [String: AutomationLatestRunSummary],
        detailRuns: [AutomationRunView]
    ) {
        var nextLatest = latestRuns
        if let latest = AutomationLatestRuns.indexLatest(from: fetchedRuns)[automationId] {
            nextLatest[automationId] = latest
        }
        let nextDetail = detailAutomationId == automationId ? fetchedRuns : detailRuns
        return (nextLatest, nextDetail)
    }
}
