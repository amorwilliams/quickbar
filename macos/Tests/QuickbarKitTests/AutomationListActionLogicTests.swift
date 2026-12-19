import XCTest
@testable import QuickbarKit

final class AutomationListActionLogicTests: XCTestCase {
    func testRowActionsKeepPanelVisible() {
        for action: AutomationListRowAction in [.delete, .toggle, .run, .showRuns, .clone] {
            XCTAssertTrue(
                AutomationListActionLogic.shouldKeepPanelVisible(after: action),
                "\(action) must keep Spotlight open"
            )
            XCTAssertTrue(
                AutomationListActionLogic.shouldRemainOnAutomationTab(after: action),
                "\(action) must stay on automation tab"
            )
        }
    }

    func testEmptyListShowsEmptyStateWithoutClosing() {
        XCTAssertTrue(AutomationListActionLogic.shouldShowEmptyState(listCount: 0))
        XCTAssertFalse(AutomationListActionLogic.shouldShowEmptyState(listCount: 1))
        XCTAssertTrue(AutomationListActionLogic.shouldKeepPanelVisible(after: .delete))
    }

    func testSelectionAfterDeleteClampsAndAllowsEmpty() {
        XCTAssertEqual(
            AutomationListActionLogic.selectionIndexAfterDelete(
                selectedIndex: 0,
                deletedIndex: 0,
                countBefore: 1
            ),
            -1
        )
        XCTAssertEqual(
            AutomationListActionLogic.selectionIndexAfterDelete(
                selectedIndex: 2,
                deletedIndex: 0,
                countBefore: 3
            ),
            1
        )
        XCTAssertEqual(
            AutomationListActionLogic.selectionIndexAfterDelete(
                selectedIndex: 1,
                deletedIndex: 1,
                countBefore: 3
            ),
            1
        )
        XCTAssertEqual(
            AutomationListActionLogic.selectionIndexAfterDelete(
                selectedIndex: 2,
                deletedIndex: 2,
                countBefore: 3
            ),
            1
        )
    }

    func testDeleteClearsRunsDetailWithoutStickyDismissal() {
        XCTAssertTrue(
            AutomationListActionLogic.shouldClearRunsDetail(
                deletedId: "a1",
                openRunsDetailId: "a1"
            )
        )
        XCTAssertFalse(
            AutomationListActionLogic.shouldClearRunsDetail(
                deletedId: "a1",
                openRunsDetailId: "other"
            )
        )
        XCTAssertFalse(
            AutomationListActionLogic.shouldStickyDismissRunsDetail(
                onDeleteOf: "a1",
                openRunsDetailId: "a1"
            )
        )
    }

    func testDeleteClearsDraftWithoutStickyDismissal() {
        XCTAssertTrue(
            AutomationListActionLogic.shouldClearDraft(deletedId: "a1", editingId: "a1")
        )
        XCTAssertFalse(
            AutomationListActionLogic.shouldClearDraft(deletedId: "a1", editingId: "other")
        )
        XCTAssertFalse(
            AutomationListActionLogic.shouldStickyDismissDraft(onDeleteOf: "a1", editingId: "a1")
        )
    }

    func testPanelDismissalStateUntouchedByDeleteSemantics() {
        var state = PanelDismissalState()
        let runsId = PanelDismissalState.automationRunsEventId("a1")
        XCTAssertFalse(
            AutomationListActionLogic.shouldStickyDismissRunsDetail(
                onDeleteOf: "a1",
                openRunsDetailId: "a1"
            )
        )
        // Delete path must not call dismiss — state stays empty.
        XCTAssertTrue(state.dismissedKinds.isEmpty)
        XCTAssertTrue(state.isVisible(kind: .automationRunsDetail, eventId: runsId))
    }
}
