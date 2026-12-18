import XCTest
@testable import QuickbarKit

final class AutomationDraftTests: XCTestCase {
    func testParsesDraftPayloadAndHumanizesCron() {
        let payload: [String: Any] = [
            "name": "早间检查",
            "prompt": "检查 Splash 并通知我",
            "trigger": [
                "type": "schedule",
                "kind": "cron",
                "rrule": "0 9 * * 1-5",
                "timezone": "Asia/Shanghai",
            ],
            "agent": [
                "provider": "pi",
                "allowedCapabilities": ["notify", "model-status"],
            ],
            "resultsTo": "notification",
        ]
        let summary = AutomationDraftSummary.from(payload: payload)
        XCTAssertEqual(summary.name, "早间检查")
        XCTAssertEqual(summary.prompt, "检查 Splash 并通知我")
        XCTAssertEqual(summary.cron, "0 9 * * 1-5")
        XCTAssertTrue(summary.scheduleDescription.contains("工作日"))
        XCTAssertTrue(summary.scheduleDescription.contains("09:00"))
        XCTAssertTrue(summary.scheduleDescription.contains("Asia/Shanghai"))
        XCTAssertEqual(summary.allowedCapabilities, ["notify", "model-status"])
        XCTAssertEqual(summary.resultsTo, "notification")
    }

    func testHumanizeCronDailyAndFallback() {
        XCTAssertEqual(AutomationDraftSummary.humanizeCron("30 8 * * *"), "每天 08:30")
        XCTAssertEqual(AutomationDraftSummary.humanizeCron("bad"), "定时 bad")
    }

    func testIntentKindPrefersAutomationDraft() {
        XCTAssertTrue(AutomationDraftSummary.intentKindPrefersAutomationDraft("automation_create"))
        XCTAssertFalse(AutomationDraftSummary.intentKindPrefersAutomationDraft("chat"))
        XCTAssertFalse(AutomationDraftSummary.intentKindPrefersAutomationDraft("tool_create"))
    }

    func testAutomationTabSubmitActionNeverRoutesAwayForNonAutomation() {
        XCTAssertEqual(
            AutomationDraftSummary.automationTabSubmitAction(forIntentKind: "automation_create"),
            .draftAutomation
        )
        for kind in ["chat", "tool_run", "tool_create", "reminder", "unknown", ""] {
            XCTAssertEqual(
                AutomationDraftSummary.automationTabSubmitAction(forIntentKind: kind),
                .stayWithNotAutomationHint,
                "kind \(kind) must stay on automation tab with hint"
            )
        }
        XCTAssertFalse(AutomationDraftSummary.notAutomationHintMessage.isEmpty)
        XCTAssertTrue(AutomationDraftSummary.notAutomationHintMessage.contains("自动化"))
    }

    func testSubmitNaturalLanguageVsToolSelection() {
        // No tool hits → natural language (chat / automation intent).
        XCTAssertTrue(
            SpotlightHeight.submitRoutesToChat(
                tabIsTools: true,
                toolsMode: "results",
                searchHitCount: 0,
                selectedIndex: 0
            )
        )
        // Selected tool hit → keep tool Enter.
        XCTAssertFalse(
            SpotlightHeight.submitRoutesToChat(
                tabIsTools: true,
                toolsMode: "results",
                searchHitCount: 2,
                selectedIndex: 0
            )
        )
        // Non-tools tabs → natural language path.
        XCTAssertTrue(
            SpotlightHeight.submitRoutesToChat(
                tabIsTools: false,
                toolsMode: "full",
                searchHitCount: 0,
                selectedIndex: 0
            )
        )
    }

    func testAutomationSubmitFeedbackClearsInputBeforeRoute() {
        XCTAssertEqual(
            AutomationSubmitFeedback.uiFirstSequence,
            [.clearInput, .setBusyThinking, .notifyUI]
        )
        XCTAssertTrue(AutomationSubmitFeedback.clearsInputBeforeModel)
        XCTAssertEqual(
            AutomationSubmitFeedback.busyMessage,
            AutomationDraftSummary.draftingBusyMessage
        )
        XCTAssertTrue(AutomationDraftSummary.draftingBusyMessage.contains("草稿"))
        let full = AutomationSubmitFeedback.fullSequence
        let clearIdx = full.firstIndex(of: .clearInput)!
        let busyIdx = full.firstIndex(of: .setBusyThinking)!
        let routeIdx = full.firstIndex(of: .routeIntent)!
        XCTAssertLessThan(clearIdx, busyIdx)
        XCTAssertLessThan(busyIdx, routeIdx)
    }

    func testOnceDraftPayloadDisplayAndEdit() {
        let at = UInt64(Date().timeIntervalSince1970 * 1000) + 60_000
        let payload: [String: Any] = [
            "name": "纽约时间提醒",
            "prompt": "调用 tool:us-time-notify:notify-ny 告知纽约时间",
            "source": "rules",
            "scheduleSummary": "一次性 · 今天 02:30（1 分钟后）",
            "nextRunsPreview": [at],
            "trigger": [
                "type": "schedule",
                "kind": "once",
                "at": at,
                "nextRunAt": at,
                "timezone": "Asia/Shanghai",
            ],
            "agent": [
                "allowedCapabilities": ["tool:us-time-notify:notify-ny", "notify"],
            ],
            "resultsTo": "notification",
        ]
        let summary = AutomationDraftSummary.from(payload: payload)
        XCTAssertEqual(summary.name, "纽约时间提醒")
        XCTAssertTrue(summary.scheduleDescription.contains("一次性"))
        XCTAssertTrue(summary.prompt.contains("us-time-notify"))
        let edit = AutomationDraftEdit.from(summary: summary, payload: payload)
        XCTAssertEqual(edit.scheduleKind, "once")
        XCTAssertEqual(edit.atMs, at)
        let created = edit.toCreatePayload(existingId: "ny-time")
        let trigger = created["trigger"] as? [String: Any]
        XCTAssertEqual(trigger?["kind"] as? String, "once")
        XCTAssertEqual(trigger?["at"] as? UInt64, at)
        XCTAssertNil(trigger?["rrule"])
    }
}
