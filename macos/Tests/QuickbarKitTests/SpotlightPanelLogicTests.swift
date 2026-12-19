import XCTest
@testable import QuickbarKit

final class SpotlightPanelLogicTests: XCTestCase {
    func testFirstShowEmptyQueryUsesCollapsedHeightNotListHeight() {
        let first = SpotlightPanelLogic.firstShowHeight(
            queryIsEmpty: true,
            resultRowCount: 12,
            visibleHeight: 900
        )
        XCTAssertEqual(first, SpotlightGeometry.collapsedHeight, accuracy: 0.1)
        XCTAssertEqual(SpotlightPanelLogic.toolsModeForShow(queryIsEmpty: true), "collapsed")
        // Stale full/list row counts must not inflate the empty show height.
        let staleList = SpotlightHeight.toolsHeight(
            mode: "full",
            rowCount: 12,
            visibleHeight: 900
        )
        XCTAssertGreaterThan(staleList, first + 1)
    }

    func testFirstShowWithResultsUsesResultsHeight() {
        let first = SpotlightPanelLogic.firstShowHeight(
            queryIsEmpty: false,
            resultRowCount: 3,
            visibleHeight: 900
        )
        let expected = SpotlightHeight.toolsHeight(
            mode: "results",
            rowCount: 3,
            visibleHeight: 900
        )
        XCTAssertEqual(first, expected, accuracy: 0.1)
        XCTAssertTrue(SpotlightPanelLogic.shouldPaintToolsResultsList(queryIsEmpty: false))
        XCTAssertEqual(SpotlightPanelLogic.toolsModeForShow(queryIsEmpty: false), "results")
    }

    func testFirstShowHeightEqualsSettledHeight() {
        let cases: [(Bool, Int)] = [
            (true, 0),
            (true, 8),
            (false, 0),
            (false, 1),
            (false, 5),
        ]
        for (empty, rows) in cases {
            let first = SpotlightPanelLogic.firstShowHeight(
                queryIsEmpty: empty,
                resultRowCount: rows,
                visibleHeight: 900
            )
            let settled = SpotlightPanelLogic.settledHeight(
                queryIsEmpty: empty,
                resultRowCount: rows,
                visibleHeight: 900
            )
            XCTAssertEqual(
                first,
                settled,
                accuracy: 0.1,
                "firstShowHeight must equal settledHeight (empty=\(empty), rows=\(rows))"
            )
        }
    }

    func testEmptyQueryKeepsRequestedMode() {
        // ⌘1 on the capsule sets .allTools with an empty query: the panel must
        // expand to the full list instead of snapping back to collapsed.
        XCTAssertEqual(
            SpotlightPanelLogic.effectiveToolsModeForPaint(queryIsEmpty: true, storedMode: "allTools"),
            "full"
        )
        XCTAssertEqual(
            SpotlightPanelLogic.effectiveToolsModeForPaint(queryIsEmpty: true, storedMode: "full"),
            "full"
        )
        XCTAssertEqual(
            SpotlightPanelLogic.effectiveToolsModeForPaint(queryIsEmpty: true, storedMode: "results"),
            "results"
        )
        XCTAssertEqual(
            SpotlightPanelLogic.effectiveToolsModeForPaint(queryIsEmpty: true, storedMode: "collapsed"),
            "collapsed"
        )
        XCTAssertEqual(
            SpotlightPanelLogic.effectiveToolsModeForPaint(queryIsEmpty: false, storedMode: "allTools"),
            "full"
        )
        XCTAssertEqual(
            SpotlightPanelLogic.effectiveToolsModeForPaint(queryIsEmpty: false, storedMode: "searchResults"),
            "results"
        )
    }

    func testRevealFrameDisablesHeightAnimation() {
        XCTAssertFalse(SpotlightPanelLogic.shouldAnimateHeightDuringReveal(true))
        XCTAssertTrue(SpotlightPanelLogic.shouldAnimateHeightDuringReveal(false))
    }

    func testPrepareForShowDoesNotPaint() {
        XCTAssertFalse(SpotlightPanelLogic.paintsDuringPrepareForShow)
    }

    func testShowMakesPanelKeyImmediately() {
        XCTAssertTrue(SpotlightPanelLogic.makesKeyDuringShow)
    }

    func testAppActivationAndImeFocusFollowFirstFrame() {
        XCTAssertTrue(SpotlightPanelLogic.activatesAppAndFocusAfterFirstFrame)
    }
}
