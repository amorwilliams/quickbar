import XCTest
@testable import QuickbarKit

final class SettingsLayoutLogicTests: XCTestCase {
    func testWindowMinimumMatchesGeometryStore() {
        XCTAssertEqual(SettingsLayoutLogic.windowMinWidth, 820)
        XCTAssertEqual(SettingsLayoutLogic.windowMinHeight, 560)
        XCTAssertEqual(WindowGeometryStore.minWidth, Double(SettingsLayoutLogic.windowMinWidth))
        XCTAssertEqual(WindowGeometryStore.minHeight, Double(SettingsLayoutLogic.windowMinHeight))
    }

    func testNarrowWindowIsSingleColumnAndTruncates() {
        // Preferred minimum window: single column, titles truncate when tight.
        let strategy = SettingsLayoutLogic.strategy(windowWidth: SettingsLayoutLogic.windowMinWidth)
        XCTAssertEqual(strategy.columns, .one)
        XCTAssertTrue(strategy.truncateTitles)
        XCTAssertLessThan(strategy.contentWidth, SettingsLayoutLogic.dualColumnMinUsableWidth)
        XCTAssertLessThanOrEqual(strategy.trailingPickerWidth, SettingsLayoutLogic.preferredTrailingPickerWidth)
        XCTAssertGreaterThanOrEqual(strategy.trailingPickerWidth, SettingsLayoutLogic.minTrailingPickerWidth)
    }

    func testMediumWindowUsesTwoColumnsWithoutTruncation() {
        let strategy = SettingsLayoutLogic.strategy(windowWidth: 1100)
        XCTAssertEqual(strategy.columns, .two)
        XCTAssertFalse(strategy.truncateTitles)
        XCTAssertEqual(strategy.trailingPickerWidth, SettingsLayoutLogic.preferredTrailingPickerWidth)
        XCTAssertGreaterThanOrEqual(strategy.contentWidth, SettingsLayoutLogic.dualColumnMinUsableWidth)
    }

    func testWideWindowCapsContentWidth() {
        let strategy = SettingsLayoutLogic.strategy(windowWidth: 1600)
        XCTAssertEqual(strategy.columns, .two)
        XCTAssertEqual(strategy.contentWidth, SettingsLayoutLogic.contentMaxWidth)
        XCTAssertEqual(strategy.trailingPickerWidth, SettingsLayoutLogic.preferredTrailingPickerWidth)
        XCTAssertEqual(strategy.sliderWidth, SettingsLayoutLogic.preferredSliderWidth)
        XCTAssertFalse(strategy.truncateTitles)
    }

    func testContentAreaExcludesFixedSidebar() {
        let window: CGFloat = 920
        let area = SettingsLayoutLogic.contentAreaWidth(windowWidth: window)
        XCTAssertEqual(
            area,
            window - SettingsLayoutLogic.sidebarWidth - SettingsLayoutLogic.sidebarDividerWidth
        )
    }

    func testUsableWidthAccountsForPaddingAndGutter() {
        let window: CGFloat = 920
        let area = SettingsLayoutLogic.contentAreaWidth(windowWidth: window)
        let usable = SettingsLayoutLogic.usableContentWidth(windowWidth: window)
        let expected = min(
            area - SettingsLayoutLogic.contentPadding - (SettingsLayoutLogic.contentPadding + SettingsLayoutLogic.scrollGutter),
            SettingsLayoutLogic.contentMaxWidth
        )
        XCTAssertEqual(usable, expected)
    }

    func testFormColumnThreshold() {
        XCTAssertEqual(SettingsLayoutLogic.formColumnCount(usableWidth: 559), .one)
        XCTAssertEqual(SettingsLayoutLogic.formColumnCount(usableWidth: 560), .two)
    }

    func testPickerWidthShrinksOnTightContent() {
        let tight = SettingsLayoutLogic.trailingPickerWidth(usableWidth: 280)
        XCTAssertLessThan(tight, SettingsLayoutLogic.preferredTrailingPickerWidth)
        XCTAssertGreaterThanOrEqual(tight, SettingsLayoutLogic.minTrailingPickerWidth)
    }
}
