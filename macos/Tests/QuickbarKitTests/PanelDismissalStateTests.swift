import XCTest
@testable import QuickbarKit

final class PanelDismissalStateTests: XCTestCase {
    func testDismissStaysHiddenAcrossTabSwitchSimulation() {
        var state = PanelDismissalState()
        let eventId = PanelDismissalState.automationHintEventId(
            generation: 1,
            message: "这句话没识别为自动化任务"
        )

        XCTAssertTrue(state.isVisible(kind: .automationChatHint, eventId: eventId))
        state.dismiss(.automationChatHint, eventId: eventId)

        // Tab switch / refresh / re-layout: same event stays hidden.
        XCTAssertFalse(state.isVisible(kind: .automationChatHint, eventId: eventId))
        XCTAssertTrue(state.isDismissed(kind: .automationChatHint, eventId: eventId))
    }

    func testNewHintEventBecomesVisibleAgain() {
        var state = PanelDismissalState()
        let first = PanelDismissalState.automationHintEventId(generation: 1, message: "旧提示")
        let second = PanelDismissalState.automationHintEventId(generation: 2, message: "新提示")

        state.dismiss(.automationChatHint, eventId: first)
        XCTAssertFalse(state.isVisible(kind: .automationChatHint, eventId: first))
        XCTAssertTrue(state.isVisible(kind: .automationChatHint, eventId: second))
    }

    func testDismissDraftDoesNotResurfaceSameEvent() {
        var state = PanelDismissalState()
        let draftId = PanelDismissalState.automationDraftEventId(
            editingId: nil,
            name: "晨检",
            prompt: "检查 Splash"
        )
        state.dismiss(.automationDraft, eventId: draftId)
        XCTAssertFalse(state.isVisible(kind: .automationDraft, eventId: draftId))

        // New draft content → new event → visible.
        let next = PanelDismissalState.automationDraftEventId(
            editingId: nil,
            name: "晚间",
            prompt: "提醒喝水"
        )
        XCTAssertTrue(state.isVisible(kind: .automationDraft, eventId: next))
    }

    func testRunsDetailDismissAndReopenClear() {
        var state = PanelDismissalState()
        let id = PanelDismissalState.automationRunsEventId("auto-1")
        state.dismiss(.automationRunsDetail, eventId: id)
        XCTAssertFalse(state.isVisible(kind: .automationRunsDetail, eventId: id))

        // Explicit reopen clears sticky dismissal.
        state.clear(.automationRunsDetail)
        XCTAssertTrue(state.isVisible(kind: .automationRunsDetail, eventId: id))
    }

    func testToolsHintStickyUntilQueryChanges() {
        var state = PanelDismissalState()
        let q1 = PanelDismissalState.toolsHintEventId(query: "纽约", mode: "results")
        let q2 = PanelDismissalState.toolsHintEventId(query: "天气", mode: "results")
        state.dismiss(.toolsSelectionHint, eventId: q1)
        XCTAssertFalse(state.isVisible(kind: .toolsSelectionHint, eventId: q1))
        XCTAssertTrue(state.isVisible(kind: .toolsSelectionHint, eventId: q2))
    }

    func testErrorBannerClearsWhenResolved() {
        var state = PanelDismissalState()
        let err = PanelDismissalState.chatErrorEventId(title: "模型不可用", detail: "Splash 未启动")
        state.dismiss(.chatErrorBanner, eventId: err)
        XCTAssertFalse(state.isVisible(kind: .chatErrorBanner, eventId: err))
        state.clear(.chatErrorBanner)
        XCTAssertTrue(state.isVisible(kind: .chatErrorBanner, eventId: err))
    }

    func testEmptyEventNeverVisible() {
        var state = PanelDismissalState()
        XCTAssertFalse(state.isVisible(kind: .automationChatHint, eventId: nil))
        XCTAssertFalse(state.isVisible(kind: .automationChatHint, eventId: "  "))
        state.dismiss(.automationChatHint, eventId: "  ")
        XCTAssertTrue(state.dismissedKinds.isEmpty)
    }

    func testChatSuggestionPerMessage() {
        var state = PanelDismissalState()
        let a = PanelDismissalState.chatSuggestionEventId(messageId: "m1")
        let b = PanelDismissalState.chatSuggestionEventId(messageId: "m2")
        state.dismiss(.chatSuggestedActions, eventId: a)
        XCTAssertFalse(state.isVisible(kind: .chatSuggestedActions, eventId: a))
        XCTAssertTrue(state.isVisible(kind: .chatSuggestedActions, eventId: b))
    }

    func testLeavingAutomationTabStickyDismissesOpenRunsLogPanel() {
        var state = PanelDismissalState()
        let openId = "auto-logs-1"
        let eventId = PanelDismissalState.automationRunsEventId(openId)

        XCTAssertTrue(
            PanelDismissalState.shouldStickyDismissRunsDetailOnTabChange(
                fromAutomation: true,
                toAutomation: false,
                openRunsDetailId: openId
            )
        )

        let afterLeave = PanelDismissalState.applyRunsDetailDismissOnTabChange(
            fromAutomation: true,
            toAutomation: false,
            openRunsDetailId: openId,
            state: &state
        )
        XCTAssertNil(afterLeave)
        XCTAssertFalse(state.isVisible(kind: .automationRunsDetail, eventId: eventId))
        XCTAssertTrue(state.isDismissed(kind: .automationRunsDetail, eventId: eventId))

        // Returning to automation must not revive the panel.
        XCTAssertFalse(
            PanelDismissalState.shouldStickyDismissRunsDetailOnTabChange(
                fromAutomation: false,
                toAutomation: true,
                openRunsDetailId: nil
            )
        )
        XCTAssertFalse(state.isVisible(kind: .automationRunsDetail, eventId: eventId))

        // User manually opens 日志 again → clear sticky dismissal → visible.
        state.clear(.automationRunsDetail)
        XCTAssertTrue(state.isVisible(kind: .automationRunsDetail, eventId: eventId))
    }

    func testTabChangeDoesNotDismissWhenStayingOnAutomationOrPanelClosed() {
        var state = PanelDismissalState()
        let openId = "auto-2"

        XCTAssertFalse(
            PanelDismissalState.shouldStickyDismissRunsDetailOnTabChange(
                fromAutomation: true,
                toAutomation: true,
                openRunsDetailId: openId
            )
        )
        XCTAssertFalse(
            PanelDismissalState.shouldStickyDismissRunsDetailOnTabChange(
                fromAutomation: true,
                toAutomation: false,
                openRunsDetailId: nil
            )
        )
        XCTAssertFalse(
            PanelDismissalState.shouldStickyDismissRunsDetailOnTabChange(
                fromAutomation: false,
                toAutomation: false,
                openRunsDetailId: openId
            )
        )

        let kept = PanelDismissalState.applyRunsDetailDismissOnTabChange(
            fromAutomation: true,
            toAutomation: true,
            openRunsDetailId: openId,
            state: &state
        )
        XCTAssertEqual(kept, openId)
        XCTAssertTrue(state.dismissedKinds.isEmpty)
    }
}
