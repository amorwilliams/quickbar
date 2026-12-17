import XCTest
@testable import QuickbarKit
import Carbon

final class AcceleratorTests: XCTestCase {
    func testParseDefaultPanel() throws {
        let a = try Accelerator.parse("CommandOrControl+Shift+Space")
        XCTAssertEqual(a.keyCode, UInt32(kVK_Space))
        XCTAssertTrue(a.carbonModifiers & UInt32(cmdKey) != 0)
        XCTAssertTrue(a.carbonModifiers & UInt32(shiftKey) != 0)
    }

    func testParseCreator() throws {
        let a = try Accelerator.parse("CommandOrControl+Shift+K")
        XCTAssertEqual(a.keyCode, UInt32(kVK_ANSI_K))
    }

    func testParseAltOption() throws {
        let a = try Accelerator.parse("Shift+Alt+K")
        XCTAssertEqual(a.keyCode, UInt32(kVK_ANSI_K))
        XCTAssertTrue(a.carbonModifiers & UInt32(shiftKey) != 0)
        XCTAssertTrue(a.carbonModifiers & UInt32(optionKey) != 0)
        XCTAssertTrue(a.carbonModifiers & UInt32(cmdKey) == 0)
    }

    func testUnknownKey() {
        XCTAssertThrowsError(try Accelerator.parse("Command+F99"))
    }
}
