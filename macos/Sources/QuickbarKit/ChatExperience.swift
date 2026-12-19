import Foundation

/// Auto-split idle chat sessions. Threshold is a named constant so it is easy to retune.
public enum ChatSessionIdlePolicy {
    /// Idle duration after which the next send opens a new session (30 minutes).
    public static let idleTimeoutMs: UInt64 = 30 * 60 * 1000

    /// Last activity: last message time if present, otherwise session update/create time.
    public static func lastActivityAt(
        createdAt: UInt64,
        updatedAt: UInt64,
        lastMessageAt: UInt64?
    ) -> UInt64 {
        max(createdAt, updatedAt, lastMessageAt ?? 0)
    }

    /// `true` when the current session has been idle long enough that the next send
    /// should start a new session. Boundary: 29:59 stays; 30:00 and 30:01 split.
    public static func shouldStartNewSession(
        lastActivityAt: UInt64,
        now: UInt64,
        hasExistingSession: Bool
    ) -> Bool {
        guard hasExistingSession, lastActivityAt > 0, now >= lastActivityAt else { return false }
        return now - lastActivityAt >= idleTimeoutMs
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
    /// Strips `quickbar-actions` fences so copied text is user-facing prose.
    public static func preferredCopyPayload(for content: String) -> String {
        let stripped = ChatSuggestedActions.parse(content).displayText
        let blocks = extractCodeBlocks(from: stripped)
        if let last = blocks.last {
            return last
        }
        return stripped
    }
}

/// Left/right message alignment for the chat transcript (V0.8).
public enum ChatBubbleSide: String, Equatable, Sendable {
    /// Assistant / system — left-aligned.
    case leading
    /// User — right-aligned.
    case trailing
}

/// Flat transcript layout flags shared by ChatTabView and tests (item 24).
public struct ChatTranscriptLayoutAttributes: Equatable, Sendable {
    public let side: ChatBubbleSide
    /// Whether rows draw bubble fill / corner radius / border.
    public let usesBubbleChrome: Bool
    /// Whether the text column shrinks to glyph width (causes short-text clipping).
    public let shrinksWidthToFitContent: Bool
    /// Fraction of transcript width available for message text.
    public let maxWidthFraction: CGFloat

    public init(
        side: ChatBubbleSide,
        usesBubbleChrome: Bool,
        shrinksWidthToFitContent: Bool,
        maxWidthFraction: CGFloat
    ) {
        self.side = side
        self.usesBubbleChrome = usesBubbleChrome
        self.shrinksWidthToFitContent = shrinksWidthToFitContent
        self.maxWidthFraction = maxWidthFraction
    }
}

public enum ChatBubbleLayout {
    public static let thinkingPlaceholder = "正在思考…"
    /// Flat rows span the full transcript width (no fixed-width bubble card).
    public static let maxWidthFraction: CGFloat = 1.0
    /// Bubble chrome (fill / corner radius / border) is off for the flat style.
    public static let usesBubbleChrome = false
    /// Never shrink the text column to measured glyph width (avoids truncating short CJK).
    public static let shrinksWidthToFitContent = false
    /// Horizontal inset inside each row.
    public static let horizontalInset: CGFloat = 2
    /// Vertical padding around message text.
    public static let verticalPadding: CGFloat = 4

    public static func side(forRole role: String) -> ChatBubbleSide {
        role == "user" ? .trailing : .leading
    }

    public static func layoutAttributes(forRole role: String) -> ChatTranscriptLayoutAttributes {
        ChatTranscriptLayoutAttributes(
            side: side(forRole: role),
            usesBubbleChrome: usesBubbleChrome,
            shrinksWidthToFitContent: shrinksWidthToFitContent,
            maxWidthFraction: maxWidthFraction
        )
    }

    /// Text column width for a transcript row — full usable width, independent of content length.
    public static func rowContentWidth(transcriptWidth: CGFloat) -> CGFloat {
        let fractioned = max(1, transcriptWidth * maxWidthFraction)
        return max(1, fractioned - horizontalInset * 2)
    }

    /// Row height from a measured text-used height (layoutManager.usedRect).
    public static func rowHeight(forTextHeight textHeight: CGFloat) -> CGFloat {
        max(28, textHeight + verticalPadding * 2)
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
