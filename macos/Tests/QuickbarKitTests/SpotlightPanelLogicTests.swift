import XCTest
@testable import QuickbarKit

final class SpotlightPanelLogicTests: XCTestCase {
    func testFirstShowEmptyQueryShowsFullToolList() {
        // Regression: an empty show used to collapse to the 72pt capsule, which
        // hid the tab bar — the 工具 tab and ⌘1 looked dead.
        let first = SpotlightPanelLogic.firstShowHeight(
            queryIsEmpty: true,
            resultRowCount: 12,
            visibleHeight: 900
        )
        XCTAssertGreaterThan(first, SpotlightGeometry.collapsedHeight + 1)
        XCTAssertTrue(SpotlightPanelLogic.shouldPaintToolsResultsList(queryIsEmpty: true))
        XCTAssertEqual(SpotlightPanelLogic.toolsModeForShow(queryIsEmpty: true), "full")
        XCTAssertEqual(
            first,
            SpotlightHeight.toolsHeight(mode: "full", rowCount: 12, visibleHeight: 900),
            accuracy: 0.1
        )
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

    func testEmptyQueryIgnoresStaleExpandedMode() {
        XCTAssertEqual(
            SpotlightPanelLogic.effectiveToolsModeForPaint(queryIsEmpty: true, storedMode: "full"),
            "full"
        )
        XCTAssertEqual(
            SpotlightPanelLogic.effectiveToolsModeForPaint(queryIsEmpty: true, storedMode: "results"),
            "full"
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
}
