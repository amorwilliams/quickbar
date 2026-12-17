import CoreGraphics
import Foundation

public enum ResultBadge: String, Equatable, Sendable {
    case local
    case localSemantic = "local_semantic"
    case aiSuggest = "ai_suggest"
    case aiCreate = "ai_create"
    case model
    case history

    public var label: String {
        switch self {
        case .local: return "本地"
        case .localSemantic: return "本地语义"
        case .aiSuggest: return "AI 建议"
        case .aiCreate: return "AI 新建"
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

    public static func clampSelection(_ index: Int, count: Int) -> Int {
        guard count > 0 else { return 0 }
        return min(max(0, index), count - 1)
    }
}

public enum SpotlightHeight {
    public static let searchChrome: CGFloat = SpotlightGeometry.collapsedHeight
    public static let tabChrome: CGFloat = SpotlightLayout.tabBarHeight
    public static let createInputChrome: CGFloat = 160
    public static let historyChrome: CGFloat = 110
    public static let rowHeight: CGFloat = 44
    public static let groupHeaderHeight: CGFloat = 26
    public static let toolHeaderHeight: CGFloat = 48

    public static func toolsHeight(
        mode: String,
        rowCount: Int,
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
            if rowCount == 0 {
                return SpotlightGeometry.clampHeight(
                    top + pad + tabChrome + 72 + bottom,
                    visible: CGRect(x: 0, y: 0, width: 1000, height: visibleHeight)
                )
            }
            let list = CGFloat(rowCount) * rowHeight + 12
            return SpotlightGeometry.clampHeight(
                top + pad + tabChrome + min(list, 520) + bottom,
                visible: CGRect(x: 0, y: 0, width: 1000, height: visibleHeight)
            )
        }
    }

    public static func historyHeight(rowCount: Int, visibleHeight: CGFloat) -> CGFloat {
        let top = SpotlightLayout.topChromeHeight(for: .full)
        let bottom = SpotlightLayout.bottomChromeHeight(for: .full)
        return ContentFitHeight.listHeight(
            rowCount: rowCount,
            rowHeight: 44,
            chrome: top + bottom + historyChrome - SpotlightLayout.windowInset,
            visibleHeight: visibleHeight,
            emptyChrome: 72
        )
    }

    public static func createHeight(chatLines: Int, phase: CreatorUIPhase, visibleHeight: CGFloat) -> CGFloat {
        let top = SpotlightLayout.topChromeHeight(for: .full)
        let bottom = SpotlightLayout.bottomChromeHeight(for: .full)
        let chrome = top + bottom
        let base: CGFloat
        switch phase {
        case .input:
            base = chrome + createInputChrome
        case .running:
            let body = max(CGFloat(chatLines) * 22, 48)
            base = chrome + 48 + min(body, 280)
        case .result, .done:
            let body = max(CGFloat(chatLines) * 22 + 120, 160)
            base = chrome + 48 + min(body, 360)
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
            if s.kind == .aiCreate { return true }
            guard tools.contains(where: { $0.id == s.toolId }) else { return false }
            if let tool = tools.first(where: { $0.id == s.toolId }) {
                if s.actionId == "start" { return true }
                return tool.actions.contains(where: { $0.id == s.actionId })
            }
            return false
        }
    }
}
