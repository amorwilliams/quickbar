import XCTest
@testable import QuickbarKit

final class AutomationPanelResultLogicTests: XCTestCase {
    func testPanelDestinationDoesNotPostSystemNotification() {
        XCTAssertTrue(AutomationPanelResultLogic.isPanelDestination("panel"))
        XCTAssertTrue(AutomationPanelResultLogic.isPanelDestination(" Panel "))
        XCTAssertFalse(AutomationPanelResultLogic.postsSystemNotification(resultsTo: "panel"))
        XCTAssertTrue(AutomationPanelResultLogic.postsSystemNotification(resultsTo: "notification"))
        XCTAssertTrue(AutomationPanelResultLogic.postsSystemNotification(resultsTo: nil))
        XCTAssertFalse(AutomationPanelResultLogic.postsSystemNotification(resultsTo: "history"))
        XCTAssertFalse(AutomationPanelResultLogic.postsSystemNotification(resultsTo: "none"))
        XCTAssertEqual(AutomationPanelResultLogic.detailsButtonTitle(resultsTo: "panel"), "结果")
        XCTAssertEqual(AutomationPanelResultLogic.detailsButtonTitle(resultsTo: "notification"), "日志")
    }

    func testPanelResultUsesCapabilityOutputNotPlanText() {
        let plan = "调用只读纽约时间工具获取当前纽约时间，然后用系统通知把结果告知用户。"
        let result = "纽约 (美东) 2026-12-18 15:00:53（纽约 15:00 / 芝加哥 14:00 / 洛杉矶 12:00）"
        let latest = AutomationLatestRunSummary(
            automationId: "a1",
            runId: "r1",
            status: "succeeded",
            triggeredAt: 1_768_000_000_000,
            error: nil,
            outputSummary: plan,
            startedAt: 1_768_000_000_000,
            capabilityCalls: [
                AutomationCapabilityCallView(
                    capabilityId: "tool:us-time-notify:notify-ny",
                    outcome: "ok",
                    summary: result
                ),
            ]
        )
        XCTAssertEqual(AutomationPanelResultLogic.fullResultText(latest), result)
        XCTAssertFalse(AutomationPanelResultLogic.fullResultText(latest)?.contains("调用") ?? true)
        let line = AutomationPanelResultLogic.panelRowLine(latest: latest, limit: 12)
        XCTAssertTrue(line.contains("成功"))
        XCTAssertTrue(line.contains(String(result.prefix(12))))
        XCTAssertFalse(line.contains("调用"))
        let tip = AutomationPanelResultLogic.panelRowTooltip(latest: latest)
        XCTAssertTrue(tip.contains(result))
        XCTAssertFalse(tip.contains(plan))
    }

    func testRunningAndFailedStatesStayIdentifiable() {
        let running = AutomationLatestRunSummary(
            automationId: "a1",
            runId: "pending",
            status: "running",
            triggeredAt: 1,
            error: nil,
            outputSummary: nil
        )
        XCTAssertEqual(running.kind, .running)
        XCTAssertTrue(running.kind.isBusy)
        XCTAssertEqual(AutomationPanelResultLogic.fullResultText(running), "运行中")
        let runningLine = AutomationPanelResultLogic.panelRowLine(latest: running)
        XCTAssertTrue(runningLine.contains("运行中"))

        let failed = AutomationLatestRunSummary(
            automationId: "a1",
            runId: "r2",
            status: "failed",
            triggeredAt: 2,
            error: "capability denied",
            outputSummary: "计划文本不应作为失败原因的首选"
        )
        XCTAssertEqual(failed.kind, .failed)
        XCTAssertTrue(failed.kind.showsFailureDot)
        XCTAssertEqual(AutomationPanelResultLogic.fullResultText(failed), "capability denied")
        let failedLine = AutomationPanelResultLogic.panelRowLine(latest: failed)
        XCTAssertTrue(failedLine.contains("失败"))
        XCTAssertTrue(failedLine.contains("capability denied"))
    }

    func testTruncationAndDetailHeader() {
        let long = String(repeating: "测", count: 90)
        XCTAssertEqual(AutomationPanelResultLogic.truncated(long, limit: 8).count, 9)
        XCTAssertTrue(AutomationPanelResultLogic.truncated(long, limit: 8).hasSuffix("…"))
        XCTAssertEqual(AutomationPanelResultLogic.truncated("短", limit: 8), "短")

        let latest = AutomationLatestRunSummary(
            automationId: "a1",
            runId: "r3",
            status: "succeeded",
            triggeredAt: 3,
            error: nil,
            outputSummary: "计划",
            capabilityCalls: [
                AutomationCapabilityCallView(
                    capabilityId: "notify",
                    outcome: "ok",
                    summary: long
                ),
            ]
        )
        let header = AutomationPanelResultLogic.detailHeader(latest: latest, limit: 10)
        XCTAssertEqual(header?.status, "成功")
        XCTAssertEqual(header?.full, long)
        XCTAssertEqual(header?.body, AutomationPanelResultLogic.truncated(long, limit: 10))
        XCTAssertNil(AutomationPanelResultLogic.detailHeader(latest: nil))
    }

    func testCancelledPanelRowDoesNotRepeatStatusLabel() {
        let cancelled = AutomationLatestRunSummary(
            automationId: "a1",
            runId: "r-cancel",
            status: "cancelled",
            triggeredAt: 1_768_000_000_000,
            error: "已取消",
            outputSummary: nil
        )
        let line = AutomationPanelResultLogic.panelRowLine(
            latest: cancelled,
            timeZone: TimeZone(secondsFromGMT: 0)!
        )
        XCTAssertTrue(line.contains("已取消"))
        XCTAssertEqual(line.components(separatedBy: "已取消").count - 1, 1)
        XCTAssertNil(AutomationPanelResultLogic.extraRowText(cancelled))
        let header = AutomationPanelResultLogic.detailHeader(latest: cancelled)
        XCTAssertEqual(header?.status, "已取消")
        XCTAssertEqual(header?.body, "")

        let failed = AutomationLatestRunSummary(
            automationId: "a1",
            runId: "r-timeout",
            status: "failed",
            triggeredAt: 1_768_000_000_000,
            error: "运行超时：超过 30 秒",
            outputSummary: nil
        )
        let failedLine = AutomationPanelResultLogic.panelRowLine(
            latest: failed,
            timeZone: TimeZone(secondsFromGMT: 0)!
        )
        XCTAssertTrue(failedLine.contains("失败"))
        XCTAssertTrue(failedLine.contains("运行超时：超过 30 秒"))
    }
}
