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
