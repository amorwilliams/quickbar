import XCTest
@testable import QuickbarKit

final class AutomationNotificationLogicTests: XCTestCase {
    func testSuccessBodyUsesRealOutputNotPlanText() throws {
        let plan = "调用只读纽约时间工具获取当前纽约时间，然后用系统通知把结果告知用户。"
        let result = "纽约 (美东) 2026-12-18 15:00:53"
        let run = AutomationRunView(
            runId: "r-ok",
            automationId: "a1",
            status: "succeeded",
            outputSummary: plan,
            capabilityCalls: [
                AutomationCapabilityCallView(
                    capabilityId: "tool:us-time-notify:notify-ny",
                    outcome: "ok",
                    summary: "summary fallback",
                    resultJSON: try jsonData(["message": result])
                ),
            ]
        )
        let content = AutomationNotificationLogic.content(automationName: "纽约时间", run: run)
        XCTAssertEqual(content.title, "纽约时间")
        XCTAssertEqual(content.body, result)
        XCTAssertFalse(content.body.contains("调用"))
        XCTAssertFalse(content.body.contains(plan))
        XCTAssertEqual(content.userInfo["automationId"], "a1")
        XCTAssertEqual(content.userInfo["runId"], "r-ok")
    }

    func testSuccessFallsBackToSummaryWhenResultHasNoText() {
        let plan = "计划文本不应出现在通知正文"
        let summary = "模型状态：Pi 就绪"
        let run = AutomationRunView(
            runId: "r-sum",
            automationId: "a1",
            status: "succeeded",
            outputSummary: plan,
            capabilityCalls: [
                AutomationCapabilityCallView(
                    capabilityId: "model-status",
                    outcome: "ok",
                    summary: summary
                ),
            ]
        )
        let content = AutomationNotificationLogic.content(automationName: "状态", run: run)
        XCTAssertEqual(content.body, summary)
        XCTAssertFalse(content.body.contains(plan))
    }

    func testFailureBodyUsesReasonNotPlanText() {
        let plan = "计划文本不应作为失败原因"
        let run = AutomationRunView(
            runId: "r-fail",
            automationId: "a1",
            status: "failed",
            outputSummary: plan,
            error: "capability denied",
            capabilityCalls: [
                AutomationCapabilityCallView(
                    capabilityId: "notify",
                    outcome: "denied",
                    summary: "ignored summary",
                    error: "capability denied"
                ),
            ]
        )
        let content = AutomationNotificationLogic.content(automationName: "提醒喝水", run: run)
        XCTAssertEqual(content.title, "提醒喝水")
        XCTAssertEqual(content.body, "capability denied")
        XCTAssertFalse(content.body.contains(plan))
    }

    func testClickTargetParsesAutomationIdAndRunId() {
        let target = AutomationNotificationLogic.clickTarget(userInfo: [
            "automationId": "auto-9",
            "runId": "run-3",
        ])
        XCTAssertEqual(target?.automationId, "auto-9")
        XCTAssertEqual(target?.runId, "run-3")
        XCTAssertNil(AutomationNotificationLogic.clickTarget(userInfo: ["automationId": "auto-9"]))
        XCTAssertNil(AutomationNotificationLogic.clickTarget(userInfo: [:]))
    }

    func testDedupAndDestinationRules() {
        XCTAssertTrue(
            AutomationNotificationLogic.shouldPost(
                resultsTo: "notification",
                status: "succeeded",
                alreadyPosted: false
            )
        )
        XCTAssertTrue(
            AutomationNotificationLogic.shouldPost(
                resultsTo: "notification",
                status: "failed",
                alreadyPosted: false
            )
        )
        XCTAssertFalse(
            AutomationNotificationLogic.shouldPost(
                resultsTo: "panel",
                status: "succeeded",
                alreadyPosted: false
            )
        )
        XCTAssertFalse(
            AutomationNotificationLogic.shouldPost(
                resultsTo: "notification",
                status: "needs_confirmation",
                alreadyPosted: false
            )
        )
        XCTAssertFalse(
            AutomationNotificationLogic.shouldPost(
                resultsTo: "notification",
                status: "succeeded",
                alreadyPosted: true
            )
        )

        let deduper = AutomationNotificationDeduper()
        XCTAssertTrue(deduper.record(runId: "run-1"))
        XCTAssertFalse(deduper.record(runId: "run-1"))
        XCTAssertTrue(deduper.alreadyPosted(runId: "run-1"))
        XCTAssertTrue(deduper.record(runId: "run-2"))
        XCTAssertFalse(
            AutomationNotificationLogic.shouldPost(
                resultsTo: "notification",
                status: "succeeded",
                alreadyPosted: deduper.alreadyPosted(runId: "run-1")
            )
        )
    }

    func testParseFinishedEvent() {
        let parsed = AutomationNotificationLogic.parseFinishedEvent(payload: [
            "runId": "r1",
            "automationId": "a1",
            "status": "succeeded",
        ])
        XCTAssertEqual(parsed?.runId, "r1")
        XCTAssertEqual(parsed?.automationId, "a1")
        XCTAssertEqual(parsed?.status, "succeeded")
        XCTAssertNil(AutomationNotificationLogic.parseFinishedEvent(payload: ["runId": "r1"]))
    }

    private func jsonData(_ object: [String: Any]) throws -> Data {
        try JSONSerialization.data(withJSONObject: object)
    }
}
