import Foundation

/// Automation tab empty-state examples. Clicks fill the Spotlight search field
/// as draft input; they never steal first-responder from that field on show.
public enum AutomationEmptyStateLogic {
    public static let hintCopy = "在上方用自然语言描述，Enter 后在此确认草稿再加入列表。"
    public static let examples: [String] = [
        "每天早上 9 点把天气发我",
        "30 分钟后提醒我喝水",
        "每周一早上汇总本周待办",
    ]

    public static func shouldShow(listCount: Int, showingDraft: Bool, showingHint: Bool) -> Bool {
        listCount <= 0 && !showingDraft && !showingHint
    }

    /// Text inserted into the main search box. Unknown indexes are ignored.
    public static func draftQuery(forExampleAt index: Int) -> String? {
        guard examples.indices.contains(index) else { return nil }
        return examples[index]
    }

    public static func dumpPayload() -> [String: Any] {
        [
            "hint": hintCopy,
            "examples": examples,
        ]
    }
}

/// Chat tab empty-state copy and the new-conversation tooltip.
public enum ChatEmptyStateLogic {
    public static let primaryCopy = "在上方输入，按 Enter 发送"
    public static let idleHintCopy = "30 分钟没说话会自动开新会话"
    public static let newChatTooltip = "开始一段新对话。当前会话会保留在历史记录中。"

    public static var emptyCopy: String {
        primaryCopy + "\n" + idleHintCopy
    }
}
