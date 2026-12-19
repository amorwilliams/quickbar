import XCTest
@testable import QuickbarKit

final class SettingsScrollLogicTests: XCTestCase {
    func testCanScrollOnlyWhenDocumentExceedsViewport() {
        XCTAssertFalse(SettingsScrollLogic.canScroll(documentHeight: 684, viewportHeight: 684))
        XCTAssertFalse(SettingsScrollLogic.canScroll(documentHeight: 684.4, viewportHeight: 684))
        XCTAssertTrue(SettingsScrollLogic.canScroll(documentHeight: 910, viewportHeight: 684))
        XCTAssertEqual(SettingsScrollLogic.maxOffset(documentHeight: 910, viewportHeight: 684), 226)
        XCTAssertEqual(SettingsScrollLogic.maxOffset(documentHeight: 400, viewportHeight: 684), 0)
    }

    func testClampOffsetKeepsTravelInsideDocument() {
        XCTAssertEqual(
            SettingsScrollLogic.clampOffset(-20, documentHeight: 910, viewportHeight: 684),
            0
        )
        XCTAssertEqual(
            SettingsScrollLogic.clampOffset(80, documentHeight: 910, viewportHeight: 684),
            80
        )
        XCTAssertEqual(
            SettingsScrollLogic.clampOffset(400, documentHeight: 910, viewportHeight: 684),
            226
        )
        XCTAssertEqual(
            SettingsScrollLogic.clampOffset(50, documentHeight: 500, viewportHeight: 684),
            0
        )
    }

    func testWheelDeltaMovesAndClampsOffset() {
        // Negative deltaY is a downward wheel / later content.
        XCTAssertEqual(
            SettingsScrollLogic.offsetAfterWheel(
                current: 0,
                deltaY: -40,
                documentHeight: 910,
                viewportHeight: 684
            ),
            40
        )
        XCTAssertEqual(
            SettingsScrollLogic.offsetAfterWheel(
                current: 40,
                deltaY: 15,
                documentHeight: 910,
                viewportHeight: 684
            ),
            25
        )
        XCTAssertEqual(
            SettingsScrollLogic.offsetAfterWheel(
                current: 210,
                deltaY: -40,
                documentHeight: 910,
                viewportHeight: 684
            ),
            226
        )
        XCTAssertEqual(
            SettingsScrollLogic.offsetAfterWheel(
                current: 0,
                deltaY: -40,
                documentHeight: 500,
                viewportHeight: 684
            ),
            0
        )
    }

    func testHideAndShowResetOffsetWhileTabChangeKeepsIt() {
        XCTAssertTrue(SettingsScrollLogic.shouldResetOffset(on: .hidden))
        XCTAssertTrue(SettingsScrollLogic.shouldResetOffset(on: .shown))
        XCTAssertFalse(SettingsScrollLogic.shouldResetOffset(on: .tabChanged))

        var session = SettingsScrollLogic.Session(
            documentHeight: 910,
            viewportHeight: 684
        )
        session.apply(.shown)
        XCTAssertTrue(session.isVisible)
        XCTAssertEqual(session.offset, 0)

        session.scroll(deltaY: -120)
        XCTAssertEqual(session.offset, 120)

        session.apply(.tabChanged)
        XCTAssertEqual(session.offset, 120)

        session.apply(.hidden)
        XCTAssertFalse(session.isVisible)
        XCTAssertEqual(session.offset, 0)

        session.scroll(deltaY: -80)
        XCTAssertEqual(session.offset, 0, "hidden sessions ignore wheel deltas")

        session.apply(.shown)
        XCTAssertTrue(session.isVisible)
        XCTAssertEqual(session.offset, 0)
        XCTAssertTrue(session.canScroll)
    }

    func testContentTopAnchorIDIsStable() {
        XCTAssertEqual(SettingsScrollLogic.contentTopID, "settings-content-top")
    }
}
