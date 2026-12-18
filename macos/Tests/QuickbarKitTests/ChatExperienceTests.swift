import XCTest
@testable import QuickbarKit

final class ChatExperienceTests: XCTestCase {
    func testSessionFilterMatchesTitlePreviewModelAndId() {
        let sessions = [
            ChatSessionSummaryView(
                id: "s1",
                title: "早间计划",
                updatedAt: 1,
                model: "qwen2.5",
                preview: "今天做什么"
            ),
            ChatSessionSummaryView(
                id: "debug-42",
                title: "其它",
                updatedAt: 2,
                model: "llama",
                preview: "hello"
            ),
        ]
        XCTAssertEqual(ChatSessionFiltering.filter(sessions, query: "").count, 2)
        XCTAssertEqual(ChatSessionFiltering.filter(sessions, query: "早间").map(\.id), ["s1"])
        XCTAssertEqual(ChatSessionFiltering.filter(sessions, query: "qwen").map(\.id), ["s1"])
        XCTAssertEqual(ChatSessionFiltering.filter(sessions, query: "debug").map(\.id), ["debug-42"])
        XCTAssertEqual(ChatSessionFiltering.filter(sessions, query: "今天").map(\.id), ["s1"])
        XCTAssertTrue(ChatSessionFiltering.filter(sessions, query: "zzz").isEmpty)
    }

    func testScrollPolicyStickiness() {
        XCTAssertTrue(ChatScrollPolicy.isNearBottom(visibleMaxY: 500, contentHeight: 520))
        XCTAssertFalse(ChatScrollPolicy.isNearBottom(visibleMaxY: 400, contentHeight: 520))
        XCTAssertTrue(ChatScrollPolicy.shouldAutoFollow(userScrolledAway: false))
        XCTAssertFalse(ChatScrollPolicy.shouldAutoFollow(userScrolledAway: true))
        XCTAssertTrue(
            ChatScrollPolicy.shouldShowJumpToBottom(userScrolledAway: true, nearBottom: false)
        )
        XCTAssertFalse(
            ChatScrollPolicy.shouldShowJumpToBottom(userScrolledAway: true, nearBottom: true)
        )
        XCTAssertTrue(ChatScrollPolicy.userScrolledAwayAfterScroll(nearBottom: false))
        XCTAssertFalse(ChatScrollPolicy.userScrolledAwayAfterScroll(nearBottom: true))
    }

    func testMessageCopyHelpers() {
        let messages = [
            ChatMessageView(role: "user", content: "hi", createdAt: 1),
            ChatMessageView(role: "assistant", content: "", createdAt: 2),
            ChatMessageView(
                role: "assistant",
                content: "见代码：\n```swift\nprint(1)\n```\nok",
                createdAt: 3
            ),
        ]
        XCTAssertEqual(
            ChatMessageActions.lastAssistantContent(in: messages),
            "见代码：\n```swift\nprint(1)\n```\nok"
        )
        XCTAssertEqual(
            ChatMessageActions.extractCodeBlocks(from: messages[2].content),
            ["print(1)"]
        )
        XCTAssertEqual(
            ChatMessageActions.preferredCopyPayload(for: messages[2].content),
            "print(1)"
        )
        XCTAssertEqual(
            ChatMessageActions.preferredCopyPayload(for: "plain text"),
            "plain text"
        )
    }
}
