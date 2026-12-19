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

final class ChatSessionEffortDecodingTests: XCTestCase {
    func testSessionViewDecodesEffort() throws {
        let json = """
        {"id":"chat-1","title":"A","createdAt":1,"updatedAt":2,"model":"pi:splash/local","effort":"high","messages":[]}
        """.data(using: .utf8)!
        let session = try JSONDecoder().decode(ChatSessionView.self, from: json)
        XCTAssertEqual(session.model, "pi:splash/local")
        XCTAssertEqual(session.effort, "high")
    }

    func testLegacySessionWithoutEffortDecodesNil() throws {
        let json = """
        {"id":"chat-old","title":"旧","createdAt":1,"updatedAt":1,"model":"m","messages":[]}
        """.data(using: .utf8)!
        let session = try JSONDecoder().decode(ChatSessionView.self, from: json)
        XCTAssertNil(session.effort)
        XCTAssertEqual(session.model, "m")
    }
}
