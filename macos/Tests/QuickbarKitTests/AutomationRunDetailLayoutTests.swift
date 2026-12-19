import XCTest
@testable import QuickbarKit

final class AutomationRunDetailLayoutTests: XCTestCase {
    func testPanelFrameIsCenteredAndCapped() {
        let bounds = CGRect(x: 0, y: 0, width: 640, height: 400)
        let frame = AutomationRunDetailLayout.panelFrame(in: bounds)
        XCTAssertEqual(frame.width, 420, accuracy: 0.01)
        XCTAssertEqual(frame.height, 300, accuracy: 0.01)
        XCTAssertEqual(frame.midX, bounds.midX, accuracy: 0.01)
        XCTAssertEqual(frame.midY, bounds.midY, accuracy: 0.01)
    }

    func testPanelShrinksOnAShortTab() {
        let bounds = CGRect(x: 0, y: 0, width: 300, height: 160)
        let size = AutomationRunDetailLayout.panelSize(in: bounds.size)
        XCTAssertEqual(size.width, 284, accuracy: 0.01)
        XCTAssertEqual(size.height, 160, accuracy: 0.01)
    }

    func testLongListNeedsAScroller() {
        XCTAssertTrue(
            AutomationRunDetailLayout.needsVerticalScroller(contentHeight: 640, visibleHeight: 220)
        )
        XCTAssertFalse(
            AutomationRunDetailLayout.needsVerticalScroller(contentHeight: 180, visibleHeight: 220)
        )
        XCTAssertEqual(
            AutomationRunDetailLayout.documentHeight(contentHeight: 640, visibleHeight: 220),
            640
        )
        XCTAssertEqual(
            AutomationRunDetailLayout.documentHeight(contentHeight: 80, visibleHeight: 220),
            220
        )
    }

    func testModalClicksStayOnThePanel() {
        let panel = CGRect(x: 100, y: 40, width: 420, height: 300)
        XCTAssertTrue(AutomationRunDetailModal.clickHitsPanel(panelFrame: panel, point: CGPoint(x: 500, y: 320)))
        XCTAssertFalse(AutomationRunDetailModal.clickHitsPanel(panelFrame: panel, point: CGPoint(x: 20, y: 20)))
        XCTAssertTrue(
            AutomationRunDetailModal.clickOutsidePanelShouldDismiss(
                panelFrame: panel,
                point: CGPoint(x: 20, y: 20)
            )
        )
        XCTAssertFalse(
            AutomationRunDetailModal.clickOutsidePanelShouldDismiss(
                panelFrame: panel,
                point: CGPoint(x: 120, y: 60)
            )
        )
    }

    func testEscapeClosesRunsBeforeLeavingTheTab() {
        XCTAssertEqual(
            AutomationEscLogic.automationTabAction(runsDetailOpen: true, draftOpen: false),
            .dismissRunsDetail
        )
        XCTAssertEqual(
            AutomationEscLogic.automationTabAction(runsDetailOpen: true, draftOpen: true),
            .dismissRunsDetail
        )
        XCTAssertEqual(
            AutomationEscLogic.automationTabAction(runsDetailOpen: false, draftOpen: true),
            .discardDraft
        )
        XCTAssertEqual(
            AutomationEscLogic.automationTabAction(runsDetailOpen: false, draftOpen: false),
            .leaveAutomationTab
        )
    }
}
