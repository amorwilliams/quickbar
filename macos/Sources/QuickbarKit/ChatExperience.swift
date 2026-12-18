import Foundation

/// Session list search/filter for the chat sessions panel (item 16).
public enum ChatSessionFiltering {
    /// Case-insensitive match on title, preview, model, and id.
    public static func filter(
        _ sessions: [ChatSessionSummaryView],
        query: String
    ) -> [ChatSessionSummaryView] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return sessions }
        let needle = q.lowercased()
        return sessions.filter { session in
            if session.title.lowercased().contains(needle) { return true }
            if session.id.lowercased().contains(needle) { return true }
            if let preview = session.preview, preview.lowercased().contains(needle) { return true }
            if let model = session.model, model.lowercased().contains(needle) { return true }
            return false
        }
    }
}

/// Stick-to-bottom vs user-scrolled-away policy for chat streaming (item 16).
public enum ChatScrollPolicy {
    public static let nearBottomThreshold: CGFloat = 48

    /// Whether the visible viewport is near the document bottom.
    public static func isNearBottom(
        visibleMaxY: CGFloat,
        contentHeight: CGFloat,
        threshold: CGFloat = nearBottomThreshold
    ) -> Bool {
        guard contentHeight > 0 else { return true }
        return visibleMaxY >= contentHeight - threshold
    }

    /// Auto-follow while streaming unless the user has scrolled away.
    public static func shouldAutoFollow(userScrolledAway: Bool) -> Bool {
        !userScrolledAway
    }

    /// Show the jump-to-bottom control when the user scrolled away and is not near bottom.
    public static func shouldShowJumpToBottom(
        userScrolledAway: Bool,
        nearBottom: Bool
    ) -> Bool {
        userScrolledAway && !nearBottom
    }

    /// After a user scroll event, decide if they left the bottom.
    public static func userScrolledAwayAfterScroll(nearBottom: Bool) -> Bool {
        !nearBottom
    }
}

/// Message copy helpers for chat transcript actions (item 16).
public enum ChatMessageActions {
    /// Last non-empty assistant reply (skips empty streaming placeholders).
    public static func lastAssistantContent(in messages: [ChatMessageView]) -> String? {
        for msg in messages.reversed() where msg.role == "assistant" {
            let trimmed = msg.content.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty { return msg.content }
        }
        return nil
    }

    /// Fenced markdown code blocks (` ``` ` … ` ``` `), body only.
    public static func extractCodeBlocks(from content: String) -> [String] {
        var blocks: [String] = []
        var remaining = content[...]
        while let open = remaining.range(of: "```") {
            let afterOpen = remaining[open.upperBound...]
            let bodyStart: Substring
            if let nl = afterOpen.firstIndex(of: "\n") {
                bodyStart = afterOpen[afterOpen.index(after: nl)...]
            } else {
                bodyStart = afterOpen
            }
            guard let close = bodyStart.range(of: "```") else { break }
            let body = String(bodyStart[..<close.lowerBound])
                .trimmingCharacters(in: .whitespacesAndNewlines)
            if !body.isEmpty {
                blocks.append(body)
            }
            remaining = bodyStart[close.upperBound...]
        }
        return blocks
    }

    /// Prefer the last code block when present; otherwise the full message.
    public static func preferredCopyPayload(for content: String) -> String {
        if let last = extractCodeBlocks(from: content).last {
            return last
        }
        return content
    }
}

/// Left/right bubble alignment for the chat transcript (V0.8-M1).
public enum ChatBubbleSide: String, Equatable, Sendable {
    /// Assistant / system — left-aligned.
    case leading
    /// User — right-aligned.
    case trailing
}

public enum ChatBubbleLayout {
    public static let thinkingPlaceholder = "正在思考…"
    /// Max bubble width as a fraction of the transcript width.
    public static let maxWidthFraction: CGFloat = 0.78

    public static func side(forRole role: String) -> ChatBubbleSide {
        role == "user" ? .trailing : .leading
    }

    public static func isErrorContent(_ content: String) -> Bool {
        content.hasPrefix("⚠️")
    }

    /// Visible text for a row; empty streaming assistant → thinking placeholder.
    public static func displayContent(
        for message: ChatMessageView,
        streaming: Bool,
        isLast: Bool
    ) -> String {
        if message.role == "assistant",
           message.content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
           streaming,
           isLast
        {
            return thinkingPlaceholder
        }
        return message.content
    }
}

/// Optimistic send ordering: clear input + show bubbles before model / daemon I/O.
public enum ChatOptimisticSend {
    public enum Step: String, Equatable, CaseIterable, Sendable {
        case clearInput
        case appendUserBubble
        case appendThinkingPlaceholder
        case notifyUI
        case ensureSession
        case chatAppendUser
        case streamModel
    }

    /// Required order for Enter → first paint (tests assert this).
    public static let uiFirstSequence: [Step] = [
        .clearInput,
        .appendUserBubble,
        .appendThinkingPlaceholder,
        .notifyUI,
    ]

    /// Full send pipeline after UI feedback.
    public static let networkSequence: [Step] = [
        .ensureSession,
        .chatAppendUser,
        .streamModel,
    ]

    public static let fullSequence: [Step] = uiFirstSequence + networkSequence

    public static var clearsInputBeforeModel: Bool { true }

    /// Append user + empty assistant placeholder; caller must `notify()` next.
    public static func applyOptimisticMessages(
        to messages: inout [ChatMessageView],
        text: String,
        now: UInt64
    ) {
        messages.append(ChatMessageView(role: "user", content: text, createdAt: now))
        messages.append(ChatMessageView(role: "assistant", content: "", createdAt: now))
    }

    /// On session-create failure: keep the user bubble, drop empty placeholder.
    public static func retainUserDropEmptyAssistant(messages: inout [ChatMessageView]) {
        guard let last = messages.last else { return }
        if last.role == "assistant",
           last.content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        {
            messages.removeLast()
        }
    }

    /// Whether a step must complete before the first UI paint.
    public static func blocksFirstPaint(_ step: Step) -> Bool {
        switch step {
        case .clearInput, .appendUserBubble, .appendThinkingPlaceholder, .notifyUI:
            return true
        case .ensureSession, .chatAppendUser, .streamModel:
            return false
        }
    }
}
