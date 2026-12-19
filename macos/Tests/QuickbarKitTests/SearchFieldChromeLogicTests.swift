import XCTest
@testable import QuickbarKit

final class SearchFieldChromeLogicTests: XCTestCase {
    func testSkipPlaceholderWhenUnchanged() {
        XCTAssertFalse(
            SearchFieldChromeLogic.shouldApplyPlaceholder(
                currentPlaceholder: "搜索工具",
                nextPlaceholder: "搜索工具"
            )
        )
        XCTAssertTrue(
            SearchFieldChromeLogic.shouldApplyPlaceholder(
                currentPlaceholder: "搜索工具",
                nextPlaceholder: "问点什么"
            )
        )
    }

    func testRefreshChromeWhenPlaceholderOrAppearanceChanges() {
        XCTAssertFalse(
            SearchFieldChromeLogic.shouldRefreshChrome(
                appliedPlaceholder: "搜索工具",
                placeholder: "搜索工具",
                appliedAppearance: "NSAppearanceNameDarkAqua",
                appearance: "NSAppearanceNameDarkAqua",
                force: false
            )
        )
        XCTAssertTrue(
            SearchFieldChromeLogic.shouldRefreshChrome(
                appliedPlaceholder: "搜索工具",
                placeholder: "问点什么",
                appliedAppearance: "NSAppearanceNameDarkAqua",
                appearance: "NSAppearanceNameDarkAqua",
                force: false
            )
        )
        XCTAssertTrue(
            SearchFieldChromeLogic.shouldRefreshChrome(
                appliedPlaceholder: "搜索工具",
                placeholder: "搜索工具",
                appliedAppearance: "NSAppearanceNameDarkAqua",
                appearance: "NSAppearanceNameAqua",
                force: false
            )
        )
        XCTAssertTrue(
            SearchFieldChromeLogic.shouldRefreshChrome(
                appliedPlaceholder: "搜索工具",
                placeholder: "搜索工具",
                appliedAppearance: "NSAppearanceNameDarkAqua",
                appearance: "NSAppearanceNameDarkAqua",
                force: true
            )
        )
        XCTAssertTrue(
            SearchFieldChromeLogic.shouldRefreshChrome(
                appliedPlaceholder: nil,
                placeholder: "搜索工具",
                appliedAppearance: nil,
                appearance: "NSAppearanceNameAqua",
                force: false
            )
        )
    }
}
