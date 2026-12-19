import Foundation

/// Persist regenerate by hiding the old assistant row (`chat_supersede_message`).
public enum ChatSupersedeLogic {
    public struct Request: Equatable, Sendable {
        public let sessionId: String
        public let ordinal: Int
        public let supersededBy: Int

        public init(sessionId: String, ordinal: Int, supersededBy: Int) {
            self.sessionId = sessionId
            self.ordinal = ordinal
            self.supersededBy = supersededBy
        }

        public var params: [String: Any] {
            [
                "id": sessionId,
                "ordinal": ordinal,
                "supersededBy": supersededBy,
            ]
        }
    }

    public enum SkipReason: String, Equatable, Sendable {
        case missingItems
        case missingOldOrdinal
        case missingNewOrdinal
        case invalidOrder
    }

    public enum ResolveResult: Equatable, Sendable {
        case request(Request)
        case skip(SkipReason)
    }

    public enum PersistResult: Equatable, Sendable {
        case skipped(SkipReason)
        case succeeded(Request)
        case failedSilent(retried: Bool, validation: Bool)
    }

    /// Resolve old/new ordinals from a `chat_show` snapshot taken after the new reply was appended.
    public static func resolve(
        sessionId: String,
        itemsFieldPresent: Bool,
        items: [ChatEventItemView],
        oldMessage: ChatMessageView,
        newContent: String
    ) -> ResolveResult {
        guard itemsFieldPresent, !items.isEmpty else {
            return .skip(.missingItems)
        }
        guard let oldOrdinal = oldAssistantOrdinal(in: items, oldMessage: oldMessage) else {
            return .skip(.missingOldOrdinal)
        }
        guard let newOrdinal = newAssistantOrdinal(
            in: items,
            oldOrdinal: oldOrdinal,
            newContent: newContent
        ) else {
            return .skip(.missingNewOrdinal)
        }
        guard newOrdinal > oldOrdinal else {
            return .skip(.invalidOrder)
        }
        return .request(Request(sessionId: sessionId, ordinal: oldOrdinal, supersededBy: newOrdinal))
    }

    /// Hint from local transcript items before regenerate rewrites them. Nil when ordinal is absent.
    public static func localOldOrdinal(
        items: [ChatEventItemView],
        assistantIndex: Int
    ) -> Int? {
        var seen = 0
        for item in items where item.kind == "message" {
            if seen == assistantIndex {
                guard item.ordinalPresent, (item.role ?? "") == "assistant" else { return nil }
                return item.ordinal
            }
            seen += 1
        }
        return nil
    }

    public static func isValidationError(_ message: String) -> Bool {
        let lower = message.lowercased()
        let needles = [
            "message not found",
            "ordinal",
            "supersededby must be greater",
            "session not found",
            "already superseded",
            "integer required",
            "invalid",
        ]
        return needles.contains { lower.contains($0) }
    }

    public static func shouldRetry(errorMessage: String, alreadyRetried: Bool) -> Bool {
        if alreadyRetried { return false }
        return !isValidationError(errorMessage)
    }

    /// Call supersede after a successful regenerate. Failures stay silent.
    public static func persist(
        resolved: ResolveResult,
        call: (Request) async throws -> Void
    ) async -> PersistResult {
        switch resolved {
        case .skip(let reason):
            return .skipped(reason)
        case .request(let request):
            do {
                try await call(request)
                return .succeeded(request)
            } catch {
                let message = errorMessage(error)
                let validation = isValidationError(message)
                if shouldRetry(errorMessage: message, alreadyRetried: false) {
                    do {
                        try await call(request)
                        return .succeeded(request)
                    } catch {
                        return .failedSilent(retried: true, validation: isValidationError(errorMessage(error)))
                    }
                }
                return .failedSilent(retried: false, validation: validation)
            }
        }
    }

    private static func oldAssistantOrdinal(
        in items: [ChatEventItemView],
        oldMessage: ChatMessageView
    ) -> Int? {
        let assistants = items.filter {
            $0.kind == "message" && ($0.role ?? "") == "assistant" && $0.ordinalPresent
        }
        if let match = assistants.first(where: {
            ($0.content ?? "") == oldMessage.content && $0.createdAt == oldMessage.createdAt
        }) {
            return match.ordinal
        }
        if let match = assistants.first(where: { ($0.content ?? "") == oldMessage.content }) {
            return match.ordinal
        }
        return nil
    }

    private static func newAssistantOrdinal(
        in items: [ChatEventItemView],
        oldOrdinal: Int,
        newContent: String
    ) -> Int? {
        let candidates = items.filter {
            $0.kind == "message"
                && ($0.role ?? "") == "assistant"
                && $0.ordinalPresent
                && $0.ordinal > oldOrdinal
        }
        if let match = candidates.last(where: { ($0.content ?? "") == newContent }) {
            return match.ordinal
        }
        return candidates.last?.ordinal
    }

    private static func errorMessage(_ error: Error) -> String {
        if let ipc = error as? IPCError {
            return ipc.errorDescription ?? String(describing: ipc)
        }
        return error.localizedDescription
    }
}
