import XCTest
@testable import QuickbarKit

final class AppMenuEditSpecTests: XCTestCase {
    func testEditMenuCoversSelectAllAndClipboard() {
        let keys = AppMenuLogic.editMenuItems.map { ($0.selector, $0.key, $0.shift) }
        XCTAssertTrue(keys.contains(where: { $0.0 == "selectAll:" && $0.1 == "a" && !$0.2 }))
        XCTAssertTrue(keys.contains(where: { $0.0 == "copy:" && $0.1 == "c" }))
        XCTAssertTrue(keys.contains(where: { $0.0 == "cut:" && $0.1 == "x" }))
        XCTAssertTrue(keys.contains(where: { $0.0 == "paste:" && $0.1 == "v" }))
        XCTAssertTrue(keys.contains(where: { $0.0 == "undo:" && $0.1 == "z" && !$0.2 }))
        XCTAssertTrue(keys.contains(where: { $0.0 == "redo:" && $0.1 == "z" && $0.2 }))
    }

    func testEveryEditItemHasTitleAndSelector() {
        XCTAssertFalse(AppMenuLogic.editMenuItems.isEmpty)
        for item in AppMenuLogic.editMenuItems {
            XCTAssertFalse(item.title.isEmpty)
            XCTAssertTrue(item.selector.hasSuffix(":"))
            XCTAssertEqual(item.key.count, 1)
        }
    }
}
