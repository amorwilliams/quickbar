import Foundation

/// Assistant-reply regenerate vs failure retry (item 69).
public enum ChatRegenerateLogic {
    public struct Plan: Equatable {
        /// Index of the assistant message being regenerated.
        public let assistantIndex: Int
        /// Conversation before the old reply. Does not include that reply or anything after it.
        public let context: [ChatMessageView]
        /// Prefix kept on screen: context plus an empty assistant placeholder.
        public let replacedMessages: [ChatMessageView]
        /// Model / session / effort are caller-owned and must stay unchanged.
        public let preservedModel: String
        public let preservedEffort: String
        public let preservedSessionId: String?

        public init(
            assistantIndex: Int,
            context: [ChatMessageView],
            replacedMessages: [ChatMessageView],
            preservedModel: String,
            preservedEffort: String,
            preservedSessionId: String?
        ) {
            self.assistantIndex = assistantIndex
            self.context = context
            self.replacedMessages = replacedMessages
            self.preservedModel = preservedModel
            self.preservedEffort = preservedEffort
            self.preservedSessionId = preservedSessionId
        }
    }

    /// Header 「重试」 is only for a failed turn, never for a normal assistant reply.
    public static func showsRetry(
        streaming: Bool,
        hasErrorBanner: Bool,
        lastAssistantContent: String?
    ) -> Bool {
        guard !streaming else { return false }
        if hasErrorBanner { return true }
        if let lastAssistantContent, ChatBubbleLayout.isErrorContent(lastAssistantContent) {
            return true
        }
        return false
    }

    /// 「重新生成」 sits on a finished, non-error assistant message.
    public static func showsRegenerate(
        role: String,
        content: String,
        streaming: Bool
    ) -> Bool {
        guard !streaming else { return false }
        guard role == "assistant" else { return false }
        let trimmed = content.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return false }
        return !ChatBubbleLayout.isErrorContent(content)
    }

    /// Build a replace plan. Returns nil while streaming or when the index is not a regenerable assistant.
    public static func plan(
        messages: [ChatMessageView],
        assistantIndex: Int,
        streaming: Bool,
        model: String,
        effort: String,
        sessionId: String?,
        now: UInt64
    ) -> Plan? {
        guard !streaming else { return nil }
        guard assistantIndex >= 0, assistantIndex < messages.count else { return nil }
        let target = messages[assistantIndex]
        guard showsRegenerate(role: target.role, content: target.content, streaming: false) else {
            return nil
        }
        let context = Array(messages.prefix(assistantIndex))
        var replaced = context
        replaced.append(
            ChatMessageView(
                role: "assistant",
                content: "",
                createdAt: now,
                id: target.messageId
            )
        )
        return Plan(
            assistantIndex: assistantIndex,
            context: context,
            replacedMessages: replaced,
            preservedModel: model,
            preservedEffort: effort,
            preservedSessionId: sessionId
        )
    }

    /// History passed to the model: everything before the old reply.
    public static func requestHistory(from plan: Plan) -> [(role: String, content: String)] {
        plan.context.map { (role: $0.role, content: $0.content) }
    }

    /// Apply the plan. The old reply is replaced, never appended.
    public static func apply(_ plan: Plan, to messages: inout [ChatMessageView]) {
        messages = plan.replacedMessages
    }

    /// Drop transcript items from the regenerated assistant message onward, then add a placeholder.
    public static func applyToItems(
        _ plan: Plan,
        items: inout [ChatEventItemView],
        now: UInt64
    ) {
        var kept: [ChatEventItemView] = []
        var seenMessages = 0
        for item in items {
            if item.kind == "message" {
                if seenMessages >= plan.assistantIndex {
                    break
                }
                seenMessages += 1
            } else if seenMessages >= plan.assistantIndex {
                break
            }
            kept.append(item)
        }
        let ordinal = (kept.last?.ordinal ?? -1) + 1
        kept.append(
            ChatEventItemView(
                ordinal: ordinal,
                kind: "message",
                role: "assistant",
                content: "",
                createdAt: now,
                ordinalPresent: kept.last?.ordinalPresent ?? false
            )
        )
        items = kept
    }
}
