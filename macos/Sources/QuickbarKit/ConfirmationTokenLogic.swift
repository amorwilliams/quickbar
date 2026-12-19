import Foundation

/// Pure helpers for AI confirmation tokens (item 57).
///
/// Automation runs only persist the inner invoke `result`, so the panel reads
/// `capabilityCalls[].result.confirmationToken`. Confirm retries must send
/// `confirmed: true` together with that token; a bare `confirmed=true` is not
/// approval.
public enum ConfirmationTokenLogic {
    public static let missingTokenPrompt = "确认已过期，请重新触发"
    public static let expiredMessage = "确认已过期（5 分钟），请重新运行一次再确认"
    public static let alreadyUsedMessage = "这次确认已经用过了，请重新触发"
    public static let missingMessage = "没有拿到确认凭证，请重新触发该操作"
    public static let mismatchMessage = "确认凭证与当前操作不匹配，请重新触发"

    public enum Failure: Equatable, Sendable {
        case expired
        case alreadyUsed
        case missing
        case mismatch
    }

    /// Pending AI capability confirmation extracted from a run record.
    public struct PendingConfirm: Equatable, Sendable {
        public let capabilityId: String
        public let token: String?
        public let argsJSON: Data
        public let automationId: String
        public let runId: String

        public init(
            capabilityId: String,
            token: String?,
            argsJSON: Data = Data("{}".utf8),
            automationId: String,
            runId: String
        ) {
            self.capabilityId = capabilityId
            self.token = token
            self.argsJSON = argsJSON
            self.automationId = automationId
            self.runId = runId
        }

        public var argsObject: [String: Any] {
            ConfirmationTokenLogic.jsonObject(from: argsJSON) ?? [:]
        }
    }

    /// Read `capabilityCalls[].result.confirmationToken` from the latest
    /// `needs_confirmation` call. Missing token returns `nil`.
    public static func confirmationToken(
        from calls: [AutomationCapabilityCallView]
    ) -> String? {
        pendingCall(in: calls).flatMap { normalizedToken($0.resolvedConfirmationToken) }
    }

    /// Latest `needs_confirmation` call on a run, including a missing token.
    public static func pendingConfirm(from run: AutomationRunView) -> PendingConfirm? {
        guard let call = pendingCall(in: run.capabilityCalls) else { return nil }
        return PendingConfirm(
            capabilityId: call.capabilityId,
            token: normalizedToken(call.resolvedConfirmationToken),
            argsJSON: call.argsJSON ?? Data("{}".utf8),
            automationId: run.automationId,
            runId: run.runId
        )
    }

    public static func pendingCall(
        in calls: [AutomationCapabilityCallView]
    ) -> AutomationCapabilityCallView? {
        calls.reversed().first { call in
            call.outcome.trimmingCharacters(in: .whitespacesAndNewlines)
                .lowercased()
                .replacingOccurrences(of: "-", with: "_") == "needs_confirmation"
        }
    }

    /// Build `capability_invoke` params for a user confirm retry.
    /// Returns `nil` when the token is missing so callers never send bare
    /// `confirmed=true`.
    public static func confirmInvokeParams(
        pending: PendingConfirm,
        providerId: String? = nil
    ) -> [String: Any]? {
        guard let token = normalizedToken(pending.token) else { return nil }
        var params: [String: Any] = [
            "id": pending.capabilityId,
            "args": pending.argsObject,
            "confirmed": true,
            "confirmationToken": token,
            "unattended": true,
            "ai": true,
            "automationId": pending.automationId,
            "runId": pending.runId,
        ]
        if let providerId, !providerId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            params["providerId"] = providerId
        }
        return params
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
        case .missing: return missingMessage
        case .mismatch: return mismatchMessage
        }
    }

    /// Map daemon token errors to an actionable Chinese prompt.
    public static func userMessage(forRemoteMessage message: String) -> String? {
        guard let failure = failure(fromRemoteMessage: message) else { return nil }
        return userMessage(for: failure)
    }

    public static func displayMessage(forRemoteMessage message: String) -> String {
        userMessage(forRemoteMessage: message) ?? message
    }

    public static func jsonObject(from data: Data) -> [String: Any]? {
        (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }

    public static func jsonData(from object: Any?) -> Data? {
        guard let object, JSONSerialization.isValidJSONObject(object) else { return nil }
        return try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
    }

    private static func normalizedToken(_ raw: String?) -> String? {
        guard let raw else { return nil }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }
}
