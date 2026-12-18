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
}
