import XCTest
@testable import QuickbarKit

final class EmptyStateCopyTests: XCTestCase {
    func testAutomationExamplesAndClickFillText() {
        XCTAssertEqual(AutomationEmptyStateLogic.examples.count, 3)
        XCTAssertEqual(AutomationEmptyStateLogic.examples[0], "每天早上 9 点把天气发我")
        XCTAssertEqual(AutomationEmptyStateLogic.examples[1], "30 分钟后提醒我喝水")
        XCTAssertEqual(
            AutomationEmptyStateLogic.draftQuery(forExampleAt: 0),
            "每天早上 9 点把天气发我"
        )
        XCTAssertEqual(
            AutomationEmptyStateLogic.draftQuery(forExampleAt: 1),
            "30 分钟后提醒我喝水"
        )
        XCTAssertNil(AutomationEmptyStateLogic.draftQuery(forExampleAt: 9))
        XCTAssertTrue(
            AutomationEmptyStateLogic.shouldShow(
                listCount: 0,
                showingDraft: false,
                showingHint: false
            )
        )
        XCTAssertFalse(
            AutomationEmptyStateLogic.shouldShow(
                listCount: 1,
                showingDraft: false,
                showingHint: false
            )
        )
        XCTAssertFalse(
            AutomationEmptyStateLogic.shouldShow(
                listCount: 0,
                showingDraft: true,
                showingHint: false
            )
        )
        XCTAssertEqual(
            AutomationEmptyStateLogic.hintCopy,
            "在上方用自然语言描述，Enter 后在此确认草稿再加入列表。"
        )
    }

    func testChatEmptyCopyAndNewChatTooltip() {
        XCTAssertEqual(ChatEmptyStateLogic.primaryCopy, "在上方输入，按 Enter 发送")
        XCTAssertEqual(ChatEmptyStateLogic.idleHintCopy, "30 分钟没说话会自动开新会话")
        XCTAssertTrue(ChatEmptyStateLogic.emptyCopy.contains(ChatEmptyStateLogic.primaryCopy))
        XCTAssertTrue(ChatEmptyStateLogic.emptyCopy.contains(ChatEmptyStateLogic.idleHintCopy))
        XCTAssertTrue(ChatEmptyStateLogic.newChatTooltip.contains("新对话"))
    }
}
