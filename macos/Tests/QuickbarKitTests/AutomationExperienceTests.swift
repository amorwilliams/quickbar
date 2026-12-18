import XCTest
@testable import QuickbarKit

final class AutomationExperienceTests: XCTestCase {
    func testRunStatusKindsAndLatestIndex() {
        XCTAssertEqual(AutomationRunStatusKind.from(status: "succeeded").label, "成功")
        XCTAssertEqual(AutomationRunStatusKind.from(status: "failed").label, "失败")
        XCTAssertEqual(AutomationRunStatusKind.from(status: "running").label, "运行中")
        XCTAssertEqual(AutomationRunStatusKind.from(status: "skipped_precheck").label, "跳过")
        XCTAssertEqual(AutomationRunStatusKind.from(status: "needs_confirmation").label, "需要确认")
        XCTAssertTrue(AutomationRunStatusKind.from(status: "running").isBusy)
        XCTAssertTrue(AutomationRunStatusKind.from(status: "needs_confirmation").isBusy)
        XCTAssertTrue(AutomationRunStatusKind.from(status: "failed").showsFailureDot)
        XCTAssertTrue(AutomationRunStatusKind.from(status: "needs_confirmation").showsAttentionDot)

        let runs = [
            AutomationRunView(
                runId: "r1",
                automationId: "a1",
                status: "succeeded",
                triggeredAt: 100
            ),
            AutomationRunView(
                runId: "r2",
                automationId: "a1",
                status: "failed",
                error: "boom",
                triggeredAt: 200
            ),
            AutomationRunView(
                runId: "r3",
                automationId: "a2",
                status: "running",
                triggeredAt: 150
            ),
        ]
        let map = AutomationLatestRuns.indexLatest(from: runs)
        XCTAssertEqual(map["a1"]?.runId, "r2")
        XCTAssertEqual(map["a1"]?.kind, .failed)
        XCTAssertEqual(map["a2"]?.kind, .running)
        XCTAssertTrue(AutomationLatestRuns.isRunDisabled(latest: map["a2"], globalBusy: false))
        XCTAssertTrue(AutomationLatestRuns.isRunDisabled(latest: map["a1"], globalBusy: true))
        XCTAssertFalse(AutomationLatestRuns.isRunDisabled(latest: map["a1"], globalBusy: false))
    }

    func testLastRunRowSubtitleFormat() {
        var cal = Calendar(identifier: .gregorian)
        let tz = TimeZone(identifier: "Asia/Shanghai")!
        cal.timeZone = tz
        var comps = DateComponents()
        comps.year = 2026
        comps.month = 12
        comps.day = 18
        comps.hour = 12
        comps.minute = 34
        let at = cal.date(from: comps)!
        let ms = UInt64(at.timeIntervalSince1970 * 1000)

        let ok = AutomationLatestRunSummary(
            automationId: "a1",
            runId: "r1",
            status: "succeeded",
            triggeredAt: ms,
            error: nil,
            outputSummary: "done",
            startedAt: ms
        )
        XCTAssertEqual(
            ok.rowSubtitle(now: at, calendar: cal, timeZone: tz),
            "上次运行 · 12:34 · 成功"
        )

        let longReason = "权限被拒绝：需要确认屏幕录制权限才能继续执行自动化任务并写入结果"
        let failed = AutomationLatestRunSummary(
            automationId: "a1",
            runId: "r2",
            status: "failed",
            triggeredAt: ms,
            error: longReason,
            outputSummary: nil,
            startedAt: ms
        )
        let line = failed.rowSubtitle(now: at, calendar: cal, timeZone: tz)
        XCTAssertEqual(
            line,
            "上次运行 · 12:34 · 失败 · \(String(longReason.prefix(24)))…"
        )
        XCTAssertTrue(failed.rowTooltip(now: at, calendar: cal, timeZone: tz).contains("屏幕录制"))

        let confirm = AutomationLatestRunSummary(
            automationId: "a1",
            runId: "r3",
            status: "needs_confirmation",
            triggeredAt: ms,
            error: nil,
            outputSummary: nil,
            startedAt: ms,
            capabilityCalls: [
                AutomationCapabilityCallView(
                    capabilityId: "screen",
                    outcome: "needs_confirmation",
                    summary: "等待用户确认"
                ),
            ]
        )
        XCTAssertEqual(
            confirm.rowSubtitle(now: at, calendar: cal, timeZone: tz),
            "上次运行 · 12:34 · 需要确认 · 等待用户确认"
        )
    }

    func testDraftEditValidationAndApply() {
        var edit = AutomationDraftEdit(
            name: "",
            prompt: "",
            cron: "bad",
            timezone: "Not/AZone",
            resultsTo: "email"
        )
        let errors = edit.validationErrors()
        XCTAssertTrue(errors.contains(where: { $0.contains("名称") }))
        XCTAssertTrue(errors.contains(where: { $0.contains("Prompt") }))
        XCTAssertTrue(errors.contains(where: { $0.contains("Cron") }))
        XCTAssertTrue(errors.contains(where: { $0.contains("时区") }))
        XCTAssertTrue(errors.contains(where: { $0.contains("结果去向") }))

        edit.name = "晨检"
        edit.prompt = "检查 Splash"
        edit.cron = "0 9 * * 1-5"
        edit.timezone = "Asia/Shanghai"
        edit.resultsTo = "notification"
        edit.model = "qwen2.5"
        edit.allowedCapabilities = ["notify", "model-status"]
        XCTAssertTrue(edit.isValid)

        let payload = edit.toCreatePayload(existingId: "morning")
        XCTAssertEqual(payload["id"] as? String, "morning")
        XCTAssertEqual(payload["name"] as? String, "晨检")
        let trigger = payload["trigger"] as? [String: Any]
        XCTAssertEqual(trigger?["rrule"] as? String, "0 9 * * 1-5")
        XCTAssertEqual(trigger?["timezone"] as? String, "Asia/Shanghai")
        let agent = payload["agent"] as? [String: Any]
        XCTAssertEqual(agent?["model"] as? String, "qwen2.5")
        XCTAssertEqual(agent?["allowedCapabilities"] as? [String], ["notify", "model-status"])
    }

    func testCronValidationAndManualClear() {
        XCTAssertTrue(AutomationDraftEdit.isValidCron("0 9 * * *"))
        XCTAssertFalse(AutomationDraftEdit.isValidCron("0 9 *"))
        let edit = AutomationDraftEdit(name: "x", prompt: "y", cron: "")
        let payload = edit.apply(to: [:])
        let trigger = payload["trigger"] as? [String: Any]
        XCTAssertEqual(trigger?["type"] as? String, "manual")
    }

    func testRunDetailFormatting() {
        XCTAssertEqual(
            AutomationRunDetailFormatting.durationLabel(startedAt: 1000, endedAt: 1500),
            "500 ms"
        )
        XCTAssertEqual(AutomationRunDetailFormatting.triggerLabel(manual: true), "手动")
        XCTAssertEqual(AutomationRunDetailFormatting.triggerLabel(manual: false), "调度")
        let trail = AutomationRunDetailFormatting.capabilityTrail([
            AutomationCapabilityCallView(capabilityId: "notify", outcome: "ok"),
            AutomationCapabilityCallView(capabilityId: "model-status", outcome: "ok"),
        ])
        XCTAssertTrue(trail.contains("notify"))
        XCTAssertTrue(trail.contains("model-status"))
    }

    func testDraftSummaryParsesSchedulePreview() {
        let payload: [String: Any] = [
            "name": "早间",
            "prompt": "检查",
            "source": "ai",
            "scheduleSummary": "工作日 09:00",
            "nextRunsPreview": ["下次 今天 09:00", "下次 明天 09:00"],
            "trigger": [
                "rrule": "0 9 * * 1-5",
                "timezone": "Asia/Shanghai",
            ],
            "agent": [
                "model": "local-model",
                "allowedCapabilities": ["notify"],
            ],
            "resultsTo": "panel",
        ]
        let summary = AutomationDraftSummary.from(payload: payload)
        XCTAssertEqual(summary.source, "ai")
        XCTAssertEqual(summary.model, "local-model")
        XCTAssertEqual(summary.scheduleSummary, "工作日 09:00")
        XCTAssertEqual(summary.nextRunsPreview.count, 2)
        XCTAssertEqual(summary.resultsTo, "panel")
        let edit = AutomationDraftEdit.from(summary: summary, payload: payload)
        XCTAssertEqual(edit.source, "ai")
        XCTAssertEqual(edit.model, "local-model")
        XCTAssertEqual(edit.nextRunsPreview.count, 2)
    }
}
