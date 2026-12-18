import Foundation

/// Stable identity for a navigable tools-list row (group / tool / action).
public enum ToolListSelectionIdentity: Equatable, Sendable {
    case group(String)
    case tool(String)
    case action(toolId: String, actionId: String, modelId: String?, key: String)
    case empty
}

/// Preserve selection by row identity when collapsing/expanding groups or tools.
public enum ToolListSelectionPreservation {
    public static func identity(of row: SpotlightRowKind) -> ToolListSelectionIdentity? {
        switch row {
        case .groupHeader(let name, _, _):
            return .group(name)
        case .toolHeader(let tool, _):
            return .tool(tool.id)
        case .action(let match):
            return .action(
                toolId: match.toolId,
                actionId: match.actionId,
                modelId: match.modelId,
                key: match.key
            )
        case .empty:
            return .empty
        case .history, .historyHit:
            return nil
        }
    }

    public static func identity(at index: Int, in rows: [SpotlightRowKind]) -> ToolListSelectionIdentity? {
        guard index >= 0, index < rows.count else { return nil }
        return identity(of: rows[index])
    }

    public static func index(
        of identity: ToolListSelectionIdentity,
        in rows: [SpotlightRowKind]
    ) -> Int? {
        for (idx, row) in rows.enumerated() {
            if self.identity(of: row) == identity {
                return idx
            }
        }
        return nil
    }

    /// Inclusive start / exclusive end of the toggled group's body in `rows`
    /// (body = tools+actions under the header; header itself is at `headerIndex`).
    public static func groupBodyRange(
        named groupName: String,
        in rows: [SpotlightRowKind]
    ) -> (headerIndex: Int, bodyEnd: Int)? {
        guard let headerIndex = rows.firstIndex(where: {
            if case .groupHeader(let name, _, _) = $0 { return name == groupName }
            return false
        }) else { return nil }
        var end = headerIndex + 1
        while end < rows.count {
            if case .groupHeader = rows[end] { break }
            end += 1
        }
        return (headerIndex, end)
    }

    public static func toolBodyRange(
        toolId: String,
        in rows: [SpotlightRowKind]
    ) -> (headerIndex: Int, bodyEnd: Int)? {
        guard let headerIndex = rows.firstIndex(where: {
            if case .toolHeader(let tool, _) = $0 { return tool.id == toolId }
            return false
        }) else { return nil }
        var end = headerIndex + 1
        while end < rows.count {
            switch rows[end] {
            case .action(let match) where match.toolId == toolId:
                end += 1
            default:
                return (headerIndex, end)
            }
        }
        return (headerIndex, end)
    }

    /// Remap selection after expanding/collapsing a group.
    public static func selectionAfterGroupToggle(
        beforeRows: [SpotlightRowKind],
        afterRows: [SpotlightRowKind],
        selectedIndex: Int,
        toggledGroup: String
    ) -> Int {
        let fallback = SpotlightKeyboard.clampSelection(
            selectedIndex,
            count: max(afterRows.count, 1)
        )
        guard let id = identity(at: selectedIndex, in: beforeRows) else {
            return fallback
        }

        // Selected group header (including the one being toggled) → stay on that header.
        if case .group(let name) = id {
            if let idx = index(of: .group(name), in: afterRows) {
                return idx
            }
            return fallback
        }

        // Selected inside the toggled group body → land on that group header after collapse
        // (or rematch if still visible when expanding).
        if let range = groupBodyRange(named: toggledGroup, in: beforeRows),
           selectedIndex > range.headerIndex,
           selectedIndex < range.bodyEnd {
            if let rematched = index(of: id, in: afterRows) {
                return rematched
            }
            if let header = index(of: .group(toggledGroup), in: afterRows) {
                return header
            }
            return fallback
        }

        // Selected elsewhere → keep the same identity (adjust index for row count change).
        if let rematched = index(of: id, in: afterRows) {
            return rematched
        }
        return fallback
    }

    /// Remap selection after expanding/collapsing a tool's action list.
    public static func selectionAfterToolToggle(
        beforeRows: [SpotlightRowKind],
        afterRows: [SpotlightRowKind],
        selectedIndex: Int,
        toggledToolId: String
    ) -> Int {
        let fallback = SpotlightKeyboard.clampSelection(
            selectedIndex,
            count: max(afterRows.count, 1)
        )
        guard let id = identity(at: selectedIndex, in: beforeRows) else {
            return fallback
        }

        if case .tool(let toolId) = id, toolId == toggledToolId {
            if let idx = index(of: .tool(toolId), in: afterRows) {
                return idx
            }
            return fallback
        }

        if let range = toolBodyRange(toolId: toggledToolId, in: beforeRows),
           selectedIndex > range.headerIndex,
           selectedIndex < range.bodyEnd {
            if let rematched = index(of: id, in: afterRows) {
                return rematched
            }
            if let header = index(of: .tool(toggledToolId), in: afterRows) {
                return header
            }
            return fallback
        }

        if let rematched = index(of: id, in: afterRows) {
            return rematched
        }
        return fallback
    }
}
