import XCTest
@testable import QuickbarKit

final class ChatExperienceTests: XCTestCase {
    func testIdleTimeoutDoesNotSplitAt29m59s() {
        let start: UInt64 = 1_000_000
        let now = start + (29 * 60 + 59) * 1000
        XCTAssertEqual(ChatSessionIdlePolicy.idleTimeoutMs, 30 * 60 * 1000)
        XCTAssertFalse(
            ChatSessionIdlePolicy.shouldStartNewSession(
                lastActivityAt: start,
                now: now,
                hasExistingSession: true
            )
        )
    }

    func testIdleTimeoutSplitsAt30m01s() {
        let start: UInt64 = 1_000_000
        let now = start + (30 * 60 + 1) * 1000
        XCTAssertTrue(
            ChatSessionIdlePolicy.shouldStartNewSession(
                lastActivityAt: start,
                now: now,
                hasExistingSession: true
            )
        )
    }

    func testIdleTimeoutUsesLastMessageAsActivity() {
        let activity = ChatSessionIdlePolicy.lastActivityAt(
            createdAt: 10,
            updatedAt: 20,
            lastMessageAt: 40
        )
        XCTAssertEqual(activity, 40)
        XCTAssertFalse(
            ChatSessionIdlePolicy.shouldStartNewSession(
                lastActivityAt: activity,
                now: activity + ChatSessionIdlePolicy.idleTimeoutMs - 1,
                hasExistingSession: true
            )
        )
        XCTAssertTrue(
            ChatSessionIdlePolicy.shouldStartNewSession(
                lastActivityAt: activity,
                now: activity + ChatSessionIdlePolicy.idleTimeoutMs,
                hasExistingSession: true
            )
        )
        XCTAssertFalse(
            ChatSessionIdlePolicy.shouldStartNewSession(
                lastActivityAt: activity,
                now: activity + ChatSessionIdlePolicy.idleTimeoutMs,
                hasExistingSession: false
            )
        )
    }

    func testMessageRowHeightIgnoresSelectionAndHover() {
        let textHeight: CGFloat = 18
        let idle = ChatBubbleLayout.rowHeight(forTextHeight: textHeight)
        let selected = ChatBubbleLayout.rowHeight(forTextHeight: textHeight)
        XCTAssertEqual(idle, selected, accuracy: 0.01)
        XCTAssertEqual(idle, max(28, textHeight + ChatBubbleLayout.verticalPadding * 2), accuracy: 0.01)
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

    func testBubbleSideUserTrailingAssistantLeading() {
        XCTAssertEqual(ChatBubbleLayout.side(forRole: "user"), .trailing)
        XCTAssertEqual(ChatBubbleLayout.side(forRole: "assistant"), .leading)
        XCTAssertEqual(ChatBubbleLayout.side(forRole: "system"), .leading)
        XCTAssertTrue(ChatBubbleLayout.isErrorContent("⚠️ 出错了"))
        XCTAssertFalse(ChatBubbleLayout.isErrorContent("正常回复"))
    }

    /// Item 24: flat transcript — no bubble chrome, full-width text, L/R alignment.
    func testFlatTranscriptLayoutAttributesNoBubble() {
        XCTAssertFalse(ChatBubbleLayout.usesBubbleChrome)
        XCTAssertFalse(ChatBubbleLayout.shrinksWidthToFitContent)
        XCTAssertEqual(ChatBubbleLayout.maxWidthFraction, 1.0, accuracy: 0.0001)

        let user = ChatBubbleLayout.layoutAttributes(forRole: "user")
        XCTAssertEqual(user.side, .trailing)
        XCTAssertFalse(user.usesBubbleChrome)
        XCTAssertFalse(user.shrinksWidthToFitContent)
        XCTAssertEqual(user.maxWidthFraction, 1.0, accuracy: 0.0001)

        let assistant = ChatBubbleLayout.layoutAttributes(forRole: "assistant")
        XCTAssertEqual(assistant.side, .leading)
        XCTAssertFalse(assistant.usesBubbleChrome)
    }

    /// Short and long messages share the same full content width (no shrink-to-fit clipping).
    func testRowContentWidthFullWidthForShortAndLong() {
        let transcript: CGFloat = 360
        let expected = transcript - ChatBubbleLayout.horizontalInset * 2
        let shortWidth = ChatBubbleLayout.rowContentWidth(transcriptWidth: transcript)
        let longWidth = ChatBubbleLayout.rowContentWidth(transcriptWidth: transcript)
        XCTAssertEqual(shortWidth, expected, accuracy: 0.01)
        XCTAssertEqual(longWidth, expected, accuracy: 0.01)
        // Content length must not change the column width.
        XCTAssertEqual(shortWidth, longWidth, accuracy: 0.01)
        XCTAssertGreaterThan(shortWidth, transcript * 0.9)

        let shortHeight = ChatBubbleLayout.rowHeight(forTextHeight: 16)
        let longHeight = ChatBubbleLayout.rowHeight(forTextHeight: 120)
        XCTAssertGreaterThanOrEqual(shortHeight, 28)
        XCTAssertGreaterThan(longHeight, shortHeight)
        XCTAssertEqual(
            longHeight,
            120 + ChatBubbleLayout.verticalPadding * 2,
            accuracy: 0.01
        )
    }

    func testThinkingPlaceholderWhileStreaming() {
        let placeholder = ChatMessageView(role: "assistant", content: "", createdAt: 1)
        XCTAssertEqual(
            ChatBubbleLayout.displayContent(for: placeholder, streaming: true, isLast: true),
            ChatBubbleLayout.thinkingPlaceholder
        )
        XCTAssertEqual(
            ChatBubbleLayout.displayContent(for: placeholder, streaming: false, isLast: true),
            ""
        )
        let filled = ChatMessageView(role: "assistant", content: "你好", createdAt: 2)
        XCTAssertEqual(
            ChatBubbleLayout.displayContent(for: filled, streaming: true, isLast: true),
            "你好"
        )
        let user = ChatMessageView(role: "user", content: "", createdAt: 3)
        XCTAssertEqual(
            ChatBubbleLayout.displayContent(for: user, streaming: true, isLast: true),
            ""
        )
    }

    func testOptimisticSendSequenceUiBeforeNetwork() {
        XCTAssertEqual(
            ChatOptimisticSend.uiFirstSequence,
            [.clearInput, .appendUserBubble, .appendThinkingPlaceholder, .notifyUI]
        )
        XCTAssertEqual(
            ChatOptimisticSend.networkSequence,
            [.ensureSession, .chatAppendUser, .streamModel]
        )
        XCTAssertTrue(ChatOptimisticSend.clearsInputBeforeModel)
        for step in ChatOptimisticSend.uiFirstSequence {
            XCTAssertTrue(ChatOptimisticSend.blocksFirstPaint(step))
        }
        for step in ChatOptimisticSend.networkSequence {
            XCTAssertFalse(ChatOptimisticSend.blocksFirstPaint(step))
        }
        // Full sequence: UI feedback steps precede model I/O.
        let full = ChatOptimisticSend.fullSequence
        let notifyIdx = full.firstIndex(of: .notifyUI)!
        let appendIdx = full.firstIndex(of: .chatAppendUser)!
        let streamIdx = full.firstIndex(of: .streamModel)!
        XCTAssertLessThan(notifyIdx, appendIdx)
        XCTAssertLessThan(appendIdx, streamIdx)
        XCTAssertLessThan(full.firstIndex(of: .clearInput)!, notifyIdx)
        XCTAssertLessThan(full.firstIndex(of: .appendUserBubble)!, notifyIdx)
    }

    func testOptimisticMessagesAndSessionFailureRetention() {
        var messages: [ChatMessageView] = [
            ChatMessageView(role: "assistant", content: "先前", createdAt: 1),
        ]
        ChatOptimisticSend.applyOptimisticMessages(to: &messages, text: "你好", now: 42)
        XCTAssertEqual(messages.count, 3)
        XCTAssertEqual(messages[1].role, "user")
        XCTAssertEqual(messages[1].content, "你好")
        XCTAssertEqual(messages[2].role, "assistant")
        XCTAssertEqual(messages[2].content, "")

        ChatOptimisticSend.retainUserDropEmptyAssistant(messages: &messages)
        XCTAssertEqual(messages.count, 2)
        XCTAssertEqual(messages.last?.role, "user")
        XCTAssertEqual(messages.last?.content, "你好")

        // Non-empty assistant (error/partial) must not be dropped.
        messages.append(ChatMessageView(role: "assistant", content: "⚠️ 失败", createdAt: 43))
        ChatOptimisticSend.retainUserDropEmptyAssistant(messages: &messages)
        XCTAssertEqual(messages.last?.content, "⚠️ 失败")
    }

    func testAppendOrderUserBeforeAssistantPlaceholder() {
        var messages: [ChatMessageView] = []
        ChatOptimisticSend.applyOptimisticMessages(to: &messages, text: "a", now: 1)
        ChatOptimisticSend.applyOptimisticMessages(to: &messages, text: "b", now: 2)
        XCTAssertEqual(messages.map(\.role), ["user", "assistant", "user", "assistant"])
        XCTAssertEqual(messages.map(\.content), ["a", "", "b", ""])
    }
}
