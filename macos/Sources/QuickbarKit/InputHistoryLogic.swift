import Foundation

/// In-memory shell-style prompt history for the Spotlight search field.
/// Survives only for the current app run; global across tabs/sessions.
public struct InputHistoryLogic: Equatable, Sendable {
    public static let maxCount = 50

    /// Oldest → newest. Duplicate text keeps only the latest send.
    public private(set) var entries: [String] = []
    /// `nil` while editing the live draft; `0` is the newest history entry.
    public private(set) var browseOffset: Int?
    public private(set) var draft: String = ""

    public init() {}

    public var isBrowsing: Bool { browseOffset != nil }

    public var count: Int { entries.count }

    /// Record a successfully sent prompt. Empty strings are ignored.
    public mutating func push(_ text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        entries.removeAll { $0 == trimmed }
        entries.append(trimmed)
        if entries.count > Self.maxCount {
            entries.removeFirst(entries.count - Self.maxCount)
        }
        browseOffset = nil
        draft = ""
    }

    /// Older prompt (newest first). Saves `liveInput` as the draft on first step.
    /// Returns the text to show, or `nil` when history is empty.
    public mutating func up(savingDraftIfNeeded liveInput: String) -> String? {
        guard !entries.isEmpty else { return nil }
        if browseOffset == nil {
            draft = liveInput
            browseOffset = 0
        } else if let offset = browseOffset, offset + 1 < entries.count {
            browseOffset = offset + 1
        }
        return currentHistoryText()
    }

    /// Newer prompt. Walking past the newest entry restores the saved draft.
    /// Returns `nil` when not currently browsing.
    public mutating func down() -> String? {
        guard let offset = browseOffset else { return nil }
        if offset == 0 {
            browseOffset = nil
            let restored = draft
            draft = ""
            return restored
        }
        browseOffset = offset - 1
        return currentHistoryText()
    }

    /// Text currently shown from history, or the saved draft when not browsing.
    public var current: String {
        if let text = currentHistoryText() {
            return text
        }
        return draft
    }

    /// User typed or otherwise replaced the field; leave browse mode.
    public mutating func noteEdited() {
        browseOffset = nil
        draft = ""
    }

    private func currentHistoryText() -> String? {
        guard let offset = browseOffset, offset >= 0, offset < entries.count else { return nil }
        return entries[entries.count - 1 - offset]
    }
}

public enum InputHistoryArrowDirection: Equatable, Sendable {
    case up
    case down
}

public enum InputHistoryArrowDecision: Equatable, Sendable {
    /// Keep existing list / tool-row keyboard navigation.
    case listNavigation
    case historyUp
    case historyDown
    /// Existing SearchField handler (`moveSelection` / expand).
    case passThrough
}

/// Arrow-key priority for the Spotlight search field.
public enum InputHistoryNavLogic {
    /// `↑` may recall history only with a caret on the first line and no selection.
    public static func caretAllowsHistoryUp(
        hasTextSelection: Bool,
        caretOnFirstLine: Bool
    ) -> Bool {
        !hasTextSelection && caretOnFirstLine
    }

    public static func isCaretOnFirstLine(text: String, selectedLocation: Int) -> Bool {
        let ns = text as NSString
        let loc = min(max(0, selectedLocation), ns.length)
        let prefix = ns.substring(to: loc)
        return !prefix.contains("\n")
    }

    /// List selection wins. Otherwise history, then the previous SearchField behavior.
    public static func decide(
        direction: InputHistoryArrowDirection,
        hasSelectedListItem: Bool,
        hasTextSelection: Bool,
        caretOnFirstLine: Bool,
        isBrowsingHistory: Bool,
        historyCount: Int,
        historyBrowseEnabled: Bool = true
    ) -> InputHistoryArrowDecision {
        if hasSelectedListItem {
            return .listNavigation
        }
        guard historyBrowseEnabled else { return .passThrough }
        switch direction {
        case .up:
            guard caretAllowsHistoryUp(
                hasTextSelection: hasTextSelection,
                caretOnFirstLine: caretOnFirstLine
            ) else {
                return .passThrough
            }
            if historyCount > 0 || isBrowsingHistory {
                return .historyUp
            }
            return .passThrough
        case .down:
            if isBrowsingHistory {
                return .historyDown
            }
            return .passThrough
        }
    }
}
