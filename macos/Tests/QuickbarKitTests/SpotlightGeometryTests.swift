import XCTest
@testable import QuickbarKit

final class SpotlightGeometryTests: XCTestCase {
    func testInitialFrameTopAnchored() {
        let visible = CGRect(x: 0, y: 0, width: 1440, height: 900)
        let frame = SpotlightGeometry.initialFrame(visibleFrame: visible, height: 72)
        let expectedTop = SpotlightGeometry.topY(for: visible)
        XCTAssertEqual(frame.width, 680)
        XCTAssertEqual(frame.height, 72)
        XCTAssertEqual(frame.maxY, expectedTop, accuracy: 0.5)
        XCTAssertEqual(frame.midX, visible.midX, accuracy: 0.5)
    }

    func testResizeKeepsTop() {
        let visible = CGRect(x: 100, y: 50, width: 1200, height: 800)
        let initial = SpotlightGeometry.initialFrame(visibleFrame: visible, height: 72)
        let top = initial.maxY
        let resized = SpotlightGeometry.resizeTopAnchored(current: initial, newHeight: 320, visibleFrame: visible)
        XCTAssertEqual(resized.maxY, top, accuracy: 0.5)
        XCTAssertEqual(resized.height, 320, accuracy: 0.5)
        XCTAssertEqual(resized.width, 680)
    }

    func testSelectScreenByMouse() {
        let screens = [
            CGRect(x: 0, y: 0, width: 1000, height: 800),
            CGRect(x: 1000, y: 0, width: 1000, height: 800),
        ]
        let hit = SpotlightGeometry.selectScreen(mousePoint: CGPoint(x: 1200, y: 100), screens: screens)
        XCTAssertEqual(hit, screens[1])
    }

    func testClampHeight() {
        let visible = CGRect(x: 0, y: 0, width: 800, height: 600)
        XCTAssertEqual(SpotlightGeometry.clampHeight(10, visible: visible), 64)
        XCTAssertEqual(SpotlightGeometry.clampHeight(9999, visible: visible), 420, accuracy: 0.5)
    }

    func testInterpolatedFrameKeepsTop() {
        let visible = CGRect(x: 100, y: 50, width: 1200, height: 800)
        let start = SpotlightGeometry.initialFrame(visibleFrame: visible, height: 72)
        let top = start.maxY
        for progress in [CGFloat(0), 0.5, 1.0] {
            let frame = SpotlightGeometry.interpolatedFrame(
                from: start,
                toHeight: 320,
                progress: progress,
                visibleFrame: visible
            )
            XCTAssertEqual(frame.maxY, top, accuracy: 0.5)
        }
        let mid = SpotlightGeometry.interpolatedFrame(
            from: start,
            toHeight: 320,
            progress: 0.5,
            visibleFrame: visible
        )
        XCTAssertEqual(mid.height, 72 + (320 - 72) * 0.5, accuracy: 0.5)
    }

    func testHeightsApproximatelyEqualNoOp() {
        XCTAssertTrue(SpotlightGeometry.heightsApproximatelyEqual(200, 200.4))
        XCTAssertFalse(SpotlightGeometry.heightsApproximatelyEqual(200, 201))
    }

    func testEaseInEaseOutEndpoints() {
        XCTAssertEqual(SpotlightGeometry.easeInEaseOut(0), 0, accuracy: 0.0001)
        XCTAssertEqual(SpotlightGeometry.easeInEaseOut(1), 1, accuracy: 0.0001)
        XCTAssertEqual(SpotlightGeometry.easeInEaseOut(0.5), 0.5, accuracy: 0.0001)
    }
}
