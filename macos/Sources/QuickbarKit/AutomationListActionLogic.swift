import Foundation

/// Row-level actions on the automation list inside Spotlight.
public enum AutomationListRowAction: Equatable, Sendable {
    case delete
    case toggle
    case run
    case showRuns
    case clone
}

/// Pure rules for automation list mutations that must not close Spotlight.
///
/// Delete confirmation uses a modal alert, which resigns key on the Spotlight
/// panel. The panel controller suppresses resign-dismissal around that modal;
/// these helpers encode the post-action UI expectations for unit tests.
public enum AutomationListActionLogic: Sendable {
    /// In-panel row actions update data only — they never hide Spotlight.
    public static func shouldKeepPanelVisible(after action: AutomationListRowAction) -> Bool {
        switch action {
        case .delete, .toggle, .run, .showRuns, .clone:
            return true
        }
    }

    /// Empty list stays on the automation tab with empty-state copy; do not switch tabs or hide.
    public static func shouldShowEmptyState(listCount: Int) -> Bool {
        listCount <= 0
    }

    public static func shouldRemainOnAutomationTab(after action: AutomationListRowAction) -> Bool {
        shouldKeepPanelVisible(after: action)
    }

    /// Clamp selection after removing `deletedIndex` from a list of `countBefore` items.
    /// Returns `-1` when the list becomes empty (no selection).
    public static func selectionIndexAfterDelete(
        selectedIndex: Int,
        deletedIndex: Int,
        countBefore: Int
    ) -> Int {
        let countAfter = max(0, countBefore - 1)
        guard countAfter > 0 else { return -1 }
        var next = selectedIndex
        if deletedIndex < selectedIndex {
            next -= 1
        } else if deletedIndex == selectedIndex {
            next = min(selectedIndex, countAfter - 1)
        }
        return SpotlightKeyboard.clampSelectionAllowingNone(next, count: countAfter)
    }

    /// Deleting an automation clears its open runs/log overlay without sticky dismissal.
    /// Sticky dismiss is reserved for explicit user close / leaving the automation tab.
    public static func shouldStickyDismissRunsDetail(onDeleteOf deletedId: String, openRunsDetailId: String?) -> Bool {
        _ = deletedId
        _ = openRunsDetailId
        return false
    }

    /// Whether the open runs detail should be cleared because its automation was deleted.
    public static func shouldClearRunsDetail(deletedId: String, openRunsDetailId: String?) -> Bool {
        guard let open = openRunsDetailId?.trimmingCharacters(in: .whitespacesAndNewlines), !open.isEmpty else {
            return false
        }
        return open == deletedId.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Editing draft for a deleted automation is dropped without recording sticky dismissal.
    public static func shouldStickyDismissDraft(onDeleteOf deletedId: String, editingId: String?) -> Bool {
        _ = deletedId
        _ = editingId
        return false
    }

    public static func shouldClearDraft(deletedId: String, editingId: String?) -> Bool {
        guard let editing = editingId?.trimmingCharacters(in: .whitespacesAndNewlines), !editing.isEmpty else {
            return false
        }
        return editing == deletedId.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
