import XCTest
@testable import QuickbarKit

final class AppMenuLogicTests: XCTestCase {
    func testCloseMenuUsesCommandW() {
        XCTAssertEqual(AppMenuLogic.closeKeyEquivalent, "w")
        XCTAssertEqual(AppMenuLogic.closeWindowTitle, "关闭窗口")
        XCTAssertEqual(AppMenuLogic.fileMenuTitle, "文件")
    }

    func testCmdWClosesTitledClosableDocumentWindow() {
        XCTAssertTrue(
            AppMenuLogic.shouldPerformCloseOnKeyWindow(
                isPanel: false,
                isVisible: true,
                isClosable: true,
                isTitled: true
            )
        )
    }

    func testCmdWDoesNotCloseSpotlightPanel() {
        XCTAssertFalse(
            AppMenuLogic.shouldPerformCloseOnKeyWindow(
                isPanel: true,
                isVisible: true,
                isClosable: false,
                isTitled: false
            )
        )
    }

    func testCmdWIgnoresHiddenOrNonClosableWindows() {
        XCTAssertFalse(
            AppMenuLogic.shouldPerformCloseOnKeyWindow(
                isPanel: false,
                isVisible: false,
                isClosable: true,
                isTitled: true
            )
        )
        XCTAssertFalse(
            AppMenuLogic.shouldPerformCloseOnKeyWindow(
                isPanel: false,
                isVisible: true,
                isClosable: false,
                isTitled: true
            )
        )
    }
}
