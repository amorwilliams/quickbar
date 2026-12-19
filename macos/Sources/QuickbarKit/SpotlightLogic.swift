import CoreGraphics
import Foundation

public enum ResultBadge: String, Equatable, Sendable {
    case local
    case localSemantic = "local_semantic"
    case aiSuggest = "ai_suggest"
    case aiCreate = "ai_create"
    case aiAutomation = "ai_automation"
    case model
    case history

    public var label: String {
        switch self {
        case .local: return "本地"
        case .localSemantic: return "本地语义"
        case .aiSuggest: return "AI 建议"
        case .aiCreate: return "AI 新建"
        case .aiAutomation: return "AI 建议 · 自动化"
        case .model: return "模型"
        case .history: return "历史"
        }
    }

    public static func from(source: ActionMatch.Source, kind: ActionMatch.Kind) -> ResultBadge {
        switch source {
        case .local, .index: return kind == .model ? .model : .local
        case .localSemantic: return .localSemantic
        case .aiSuggest: return .aiSuggest
        case .aiCreate: return .aiCreate
        case .automationCreate: return .aiAutomation
        case .history: return .history
        case .model: return .model
        }
    }
}

public enum SpotlightRowKind: Equatable {
    case groupHeader(name: String, collapsed: Bool, count: Int)
    case toolHeader(tool: ToolView, expanded: Bool)
    case action(match: ActionMatch)
    case empty(message: String, showCreate: Bool)
    case history(AuditRecord)
    case historyHit(HistoryHit)
}

public struct SpotlightKeyboard {
    public static func moveSelection(current: Int, delta: Int, count: Int) -> Int {
        guard count > 0 else { return 0 }
        return (current + delta + count) % count
    }

    /// Search-results mode: `current < 0` means none selected.
    /// `↓` from none → 0; `↑` from none → last. Once selected, wraps within 0..<count.
    public static func moveSelectionAllowingNone(current: Int, delta: Int, count: Int) -> Int {
        guard count > 0 else { return -1 }
        if current < 0 {
            return delta >= 0 ? 0 : count - 1
        }
        return (current + delta + count) % count
    }

    public static func clampSelection(_ index: Int, count: Int) -> Int {
        guard count > 0 else { return 0 }
        return min(max(0, index), count - 1)
    }

    /// Allow `-1` (no selection). Out-of-range positive indexes clamp to last.
    public static func clampSelectionAllowingNone(_ index: Int, count: Int) -> Int {
        guard count > 0 else { return -1 }
        if index < 0 { return -1 }
        return min(index, count - 1)
    }
}

public enum SpotlightHeight {
    public static let searchChrome: CGFloat = SpotlightGeometry.collapsedHeight
    public static let tabChrome: CGFloat = SpotlightLayout.tabBarHeight
    public static let createInputChrome: CGFloat = 268
    /// History pane: segment + optional in-tab search + meta row.
    public static let historyChrome: CGFloat = 202
    /// Action result row (title + subtitle), macOS Spotlight proportions.
    public static let rowHeight: CGFloat = 60
    public static let groupHeaderHeight: CGFloat = 30
    public static let toolHeaderHeight: CGFloat = 48
    public static let emptyHeight: CGFloat = 104
    /// Vertical breathing room above first / below last row inside the panel.
    public static let listVerticalPadding: CGFloat = 4

    public static func rowHeight(for kind: SpotlightRowKind) -> CGFloat {
        switch kind {
        case .groupHeader: return groupHeaderHeight
        case .toolHeader: return toolHeaderHeight
        case .action: return rowHeight
        case .empty: return emptyHeight
        case .history, .historyHit: return rowHeight
        }
    }

    public static func listContentHeight(rows: [SpotlightRowKind]) -> CGFloat {
        if rows.isEmpty { return emptyHeight }
        let sum = rows.reduce(CGFloat(0)) { $0 + rowHeight(for: $1) }
        return sum + listVerticalPadding * 2
    }

    public static func toolsHeight(
        mode: String,
        rowCount: Int,
        visibleHeight: CGFloat
    ) -> CGFloat {
        // Approximate when only a count is known (all action-sized rows).
        let list = rowCount == 0
            ? emptyHeight
            : CGFloat(rowCount) * rowHeight + listVerticalPadding * 2
        return toolsHeight(mode: mode, listContentHeight: list, visibleHeight: visibleHeight)
    }

    public static func toolsHeight(
        mode: String,
        listContentHeight: CGFloat,
        visibleHeight: CGFloat
    ) -> CGFloat {
        let chrome = SpotlightLayout.chromeMode(tabIsTools: true, toolsMode: mode)
        switch chrome {
        case .collapsed:
            return SpotlightGeometry.collapsedHeight
        case .results, .full:
            let top = SpotlightLayout.topChromeHeight(for: chrome)
            let bottom = SpotlightLayout.bottomChromeHeight(for: chrome)
            let pad = SpotlightLayout.bodyPadding * 2
            let tabChrome = SpotlightLayout.bodyTabChrome(for: chrome)
            let list = max(listContentHeight, emptyHeight)
            return SpotlightGeometry.clampHeight(
                top + pad + tabChrome + min(list, 520) + bottom,
                visible: CGRect(x: 0, y: 0, width: 1000, height: visibleHeight)
            )
        }
    }

    public static func historyHeight(rowCount: Int, visibleHeight: CGFloat) -> CGFloat {
        let top = SpotlightLayout.topChromeHeight(for: .full)
        let bottom = SpotlightLayout.bottomChromeHeight(for: .full)
        let raw = ContentFitHeight.listHeight(
            rowCount: rowCount,
            rowHeight: 56,
            chrome: top + bottom + historyChrome - SpotlightLayout.windowInset,
            visibleHeight: visibleHeight,
            emptyChrome: 72
        )
        let cap = min(visibleHeight * 0.70, 640)
        return max(min(raw, cap), min(raw, 220))
    }

    /// Chat input lives in the Spotlight search field; body is header + transcript.
    public static let chatChrome: CGFloat = 56
    /// Approximate vertical space claimed per message when sizing the panel.
    public static let chatMessageEstimate: CGFloat = 52
    /// Transcript floor when the session is empty (header/status still fit).
    public static let chatTranscriptMinEmpty: CGFloat = 156
    /// Transcript floor once at least one message exists.
    public static let chatTranscriptMinWithMessages: CGFloat = 260

    /// Panel height for the chat tab. Grows with messages up to ~70% of the
    /// screen; long transcripts scroll inside the tab rather than clipping.
    public static func chatHeight(messageCount: Int, visibleHeight: CGFloat) -> CGFloat {
        let top = SpotlightLayout.topChromeHeight(for: .full)
        let bottom = SpotlightLayout.bottomChromeHeight(for: .full)
        let tabChrome = SpotlightLayout.bodyTabChrome(for: .full)
        let pad = SpotlightLayout.bodyPadding * 2
        let fixed = top + bottom + tabChrome + pad + chatChrome
        let maxPanel = min(visibleHeight * 0.70, SpotlightGeometry.maxHeightCap)
        let maxTranscript = max(chatTranscriptMinEmpty, maxPanel - fixed)

        let count = max(messageCount, 0)
        let minTranscript = count == 0 ? chatTranscriptMinEmpty : chatTranscriptMinWithMessages
        let estimated = CGFloat(max(count, 1)) * chatMessageEstimate
        let preferred: CGFloat
        if count >= 2 {
            // Multi-turn: prefer most of the available transcript budget so
            // conversations are readable; overflow scrolls in ChatTabView.
            preferred = max(estimated, minTranscript, maxTranscript * 0.90)
        } else if count == 1 {
            preferred = max(estimated, minTranscript)
        } else {
            preferred = minTranscript
        }
        let transcript = min(max(preferred, minTranscript), maxTranscript)
        return SpotlightGeometry.clampHeight(
            fixed + transcript,
            visible: CGRect(x: 0, y: 0, width: 1000, height: visibleHeight)
        )
    }

    /// Whether Enter on the Spotlight search field should send to chat instead of
    /// running a tool. Tools tab with a selected hit keeps tool execution;
    /// search results with no selection (`selectedIndex < 0`) always route to chat.
    public static func submitRoutesToChat(
        tabIsTools: Bool,
        toolsMode: String,
        searchHitCount: Int,
        selectedIndex: Int
    ) -> Bool {
        guard tabIsTools else { return true }
        switch toolsMode {
        case "collapsed":
            return true
        case "searchResults", "results":
            return searchHitCount == 0
                || selectedIndex < 0
                || selectedIndex >= searchHitCount
        default:
            // allTools / full: keep Enter on the selected row (run / expand).
            return searchHitCount == 0
        }
    }

    /// Light hint under search results when nothing is selected.
    public static let toolsSelectionHint = "↓ 选择工具 · Enter 直接对话"
    public static let toolsSelectionHintHeight: CGFloat = 22

    public static func shouldShowToolsSelectionHint(
        tabIsTools: Bool,
        toolsMode: String,
        searchHitCount: Int,
        selectedIndex: Int
    ) -> Bool {
        guard tabIsTools else { return false }
        switch toolsMode {
        case "searchResults", "results":
            return searchHitCount > 0 && selectedIndex < 0
        default:
            return false
        }
    }

    /// Meta row above the automation list (input is the Spotlight search field).
    public static let automationChrome: CGFloat = 28
    public static let automationRowHeight: CGFloat = 64
    public static let automationEmptyHeight: CGFloat = 148
    /// Inline draft strip height at the top of the automation list (not a modal).
    /// Tall enough for one-field-per-row layout (no overlapping absolute rows).
    public static let automationConfirmHeight: CGFloat = 420
    /// Banner when Enter on automation tab did not produce a draft.
    public static let automationHintHeight: CGFloat = 48

    /// Panel height that grows with every automation row so the panel — not a
    /// nested scroll view — owns vertical space. `hasDraftConfirm` reserves
    /// space for the inline draft editor above the rows.
    public static func automationHeight(
        rowCount: Int,
        hasDraftConfirm: Bool = false,
        hasChatHint: Bool = false,
        visibleHeight: CGFloat
    ) -> CGFloat {
        let top = SpotlightLayout.topChromeHeight(for: .full)
        let bottom = SpotlightLayout.bottomChromeHeight(for: .full)
        let tabChrome = SpotlightLayout.bodyTabChrome(for: .full)
        let pad = SpotlightLayout.bodyPadding * 2
        let rows = max(rowCount, 0)
        let list: CGFloat
        if rows == 0 && !hasDraftConfirm {
            list = automationEmptyHeight
        } else {
            list = CGFloat(rows) * automationRowHeight + listVerticalPadding * 2
        }
        let confirm = hasDraftConfirm ? automationConfirmHeight + 8 : 0
        let hint = (hasChatHint && !hasDraftConfirm) ? automationHintHeight + 4 : 0
        let body = automationChrome + confirm + hint + list
        return SpotlightGeometry.clampHeight(
            top + bottom + tabChrome + pad + body,
            visible: CGRect(x: 0, y: 0, width: 1000, height: visibleHeight)
        )
    }

    public static func createHeight(chatLines: Int, phase: CreatorUIPhase, detailsExpanded: Bool = false, extraResultHeight: CGFloat = 0, visibleHeight: CGFloat) -> CGFloat {
        let top = SpotlightLayout.topChromeHeight(for: .full)
        let bottom = SpotlightLayout.bottomChromeHeight(for: .full)
        let chrome = top + bottom
        let base: CGFloat
        switch phase {
        case .input:
            base = chrome + createInputChrome + 28
        case .running:
            if detailsExpanded {
                let chat = min(max(CGFloat(chatLines) * 24, 72), 260)
                base = chrome + 210 + chat
            } else {
                base = chrome + 210
            }
        case .result, .done:
            base = chrome + 410 + extraResultHeight
        }
        return SpotlightGeometry.clampHeight(base, visible: CGRect(x: 0, y: 0, width: 1000, height: visibleHeight))
    }
}

/// Verify AI suggestion still matches current tools before merging.
public enum SuggestionValidator {
    public static func validated(
        _ suggestions: [ActionMatch],
        tools: [ToolView]
    ) -> [ActionMatch] {
        suggestions.filter { s in
            if s.kind == .aiCreate || s.kind == .automationCreate { return true }
            guard tools.contains(where: { $0.id == s.toolId }) else { return false }
            if let tool = tools.first(where: { $0.id == s.toolId }) {
                if s.actionId == "start" { return true }
                return tool.actions.contains(where: { $0.id == s.actionId })
            }
            return false
        }
    }
}

/// Left-arrow collapse rules for the grouped tool list.
public enum ToolGroupCollapse {
    /// Index of the tool header that owns `selectedIndex` (an action row) so ←
    /// can collapse one level at a time instead of jumping to the whole group.
    public static func parentToolIndex(
        rows: [SpotlightRowKind],
        selectedIndex: Int
    ) -> Int? {
        guard selectedIndex > 0, selectedIndex < rows.count else { return nil }
        guard case .action = rows[selectedIndex] else { return nil }
        var i = selectedIndex - 1
        while i >= 0 {
            switch rows[i] {
            case .toolHeader: return i
            case .groupHeader, .empty, .history, .historyHit: return nil
            case .action: i -= 1
            }
        }
        return nil
    }

    /// Index of the group header that owns `selectedIndex`, when the selected
    /// row sits inside that group (tool header or action). `nil` for the group
    /// header itself or for rows outside any group.
    public static func parentGroupIndex(
        rows: [SpotlightRowKind],
        selectedIndex: Int
    ) -> Int? {
        guard selectedIndex > 0, selectedIndex < rows.count else { return nil }
        switch rows[selectedIndex] {
        case .groupHeader, .empty, .history, .historyHit:
            return nil
        case .toolHeader, .action:
            break
        }
        var i = selectedIndex - 1
        while i >= 0 {
            if case .groupHeader = rows[i] { return i }
            i -= 1
        }
        return nil
    }
}
