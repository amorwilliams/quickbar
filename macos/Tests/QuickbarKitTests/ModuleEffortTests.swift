import XCTest
@testable import QuickbarKit

final class ModuleEffortTests: XCTestCase {
    func testEffortOptionsCoverDefaultAndLevels() {
        XCTAssertEqual(SettingsLogic.effortOptions.first, "default")
        for level in ["low", "medium", "high", "xhigh"] {
            XCTAssertTrue(SettingsLogic.effortOptions.contains(level), level)
        }
    }
}

final class ChatEffortOptionsTests: XCTestCase {
    func testPiThinkingMapping() {
        XCTAssertEqual(ChatEffortOptions.piThinkingLevel("default"), "off")
        XCTAssertEqual(ChatEffortOptions.piThinkingLevel("low"), "low")
        XCTAssertEqual(ChatEffortOptions.piThinkingLevel("medium"), "medium")
        XCTAssertEqual(ChatEffortOptions.piThinkingLevel("high"), "high")
        XCTAssertEqual(ChatEffortOptions.piThinkingLevel("xhigh"), "high")
        XCTAssertEqual(ChatEffortOptions.piThinkingLevel("bogus"), "off")
    }

    func testHeaderOptionsStartWithDefault() {
        XCTAssertEqual(ChatEffortOptions.all.first, "default")
        XCTAssertEqual(ChatEffortOptions.all.count, 5)
    }
}
