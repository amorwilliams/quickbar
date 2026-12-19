import XCTest
@testable import QuickbarKit

final class HealthSummaryLogicTests: XCTestCase {
    func testDecodesLiveContractShapeIncludingZeroRows() throws {
        let json = """
        {
          "daemon": { "pid": 34129, "version": "0.11.0", "uptimeSecs": 4320, "protocol": 2 },
          "db": {
            "path": "/tmp/state.db",
            "schema": 3,
            "sizeBytes": 4096,
            "rows": {
              "automations": 1,
              "runs": 19,
              "chat_sessions": 20,
              "chat_messages": 0,
              "audit_log": 69,
              "confirmation_tokens": 1
            }
          },
          "automation": { "enabled": 0, "needsConfirmation": 1, "expiredPending": 0, "lastRunAt": 1797705018378 },
          "engines": { "splash": "stopped", "ollama": "running" },
          "problems": []
        }
        """
        let summary = try JSONDecoder().decode(HealthSummary.self, from: Data(json.utf8))
        XCTAssertEqual(summary.daemon.pid, 34129)
        XCTAssertEqual(summary.daemon.uptimeSecs, 4320)
        XCTAssertEqual(summary.db.rows.chatMessages, 0)
        XCTAssertEqual(summary.automation.needsConfirmation, 1)
        XCTAssertEqual(summary.engines.splash, "stopped")
        XCTAssertTrue(summary.problems.isEmpty)
    }

    func testUptimeFormattingIncludesSubMinuteAndHourMinute() {
        XCTAssertEqual(HealthSummaryLogic.formatUptime(seconds: 0), "<1m")
        XCTAssertEqual(HealthSummaryLogic.formatUptime(seconds: 59), "<1m")
        XCTAssertEqual(HealthSummaryLogic.formatUptime(seconds: 60), "1m")
        XCTAssertEqual(HealthSummaryLogic.formatUptime(seconds: 12 * 60), "12m")
        XCTAssertEqual(HealthSummaryLogic.formatUptime(seconds: 3600 + 12 * 60), "1h 12m")
    }

    func testSizeFormattingIncludesZeroKilobytesAndMegabytes() {
        XCTAssertEqual(HealthSummaryLogic.formatSize(bytes: 0), "0 KB")
        XCTAssertEqual(HealthSummaryLogic.formatSize(bytes: 4096), "4 KB")
        XCTAssertEqual(HealthSummaryLogic.formatSize(bytes: 1536), "1.5 KB")
        XCTAssertEqual(HealthSummaryLogic.formatSize(bytes: 1024 * 1024), "1 MB")
        XCTAssertEqual(HealthSummaryLogic.formatSize(bytes: 1024 * 1024 * 3 / 2), "1.5 MB")
        XCTAssertEqual(HealthSummaryLogic.formatSize(bytes: nil), "—")
    }

    func testRowCountFormattingIncludesZero() {
        XCTAssertEqual(HealthSummaryLogic.formatCount(0), "0")
        XCTAssertEqual(HealthSummaryLogic.formatCount(19), "19")
        XCTAssertEqual(HealthSummaryLogic.formatCount(nil), "—")
    }

    func testEmptyProblemsHideBanner() {
        let summary = HealthSummary(
            daemon: HealthDaemonInfo(pid: 1, version: "0.12.0", uptimeSecs: 12),
            db: HealthDatabaseInfo(
                schema: 3,
                sizeBytes: 0,
                rows: HealthDatabaseRows(
                    automations: 0, runs: 0, chatSessions: 0,
                    chatMessages: 0, auditLog: 0, confirmationTokens: 0
                )
            ),
            problems: []
        )
        let display = HealthSummaryLogic.display(summary)
        XCTAssertFalse(display.showProblemsBanner)
        XCTAssertTrue(display.problems.isEmpty)
        XCTAssertEqual(display.rowCounts.map(\.countText), Array(repeating: "0", count: 6))
        XCTAssertEqual(display.dbSize, "0 KB")
        let text = HealthSummaryLogic.renderText(summary)
        XCTAssertTrue(text.contains("problems: (none)"))
        XCTAssertFalse(text.contains("problems:\n"))
    }

    func testNonEmptyProblemsShowBannerLines() {
        let summary = HealthSummary(
            problems: ["有 2 条过期的待确认", "数据库文件不存在"]
        )
        let display = HealthSummaryLogic.display(summary)
        XCTAssertTrue(display.showProblemsBanner)
        XCTAssertEqual(display.problems, ["有 2 条过期的待确认", "数据库文件不存在"])
        let text = HealthSummaryLogic.renderText(summary)
        XCTAssertTrue(text.contains("problems:"))
        XCTAssertTrue(text.contains("- 有 2 条过期的待确认"))
        XCTAssertTrue(text.contains("- 数据库文件不存在"))
        XCTAssertFalse(text.contains("problems: (none)"))
    }

    func testNeedsConfirmationHighlightsWhenPositive() {
        let hot = HealthSummaryLogic.display(
            HealthSummary(automation: HealthAutomationInfo(needsConfirmation: 2))
        )
        XCTAssertTrue(hot.needsConfirmationHighlighted)
        let cool = HealthSummaryLogic.display(
            HealthSummary(automation: HealthAutomationInfo(needsConfirmation: 0))
        )
        XCTAssertFalse(cool.needsConfirmationHighlighted)
    }

    func testEngineDots() {
        XCTAssertEqual(HealthSummaryLogic.engineDot("running"), .running)
        XCTAssertEqual(HealthSummaryLogic.engineDot("stopped"), .stopped)
        XCTAssertEqual(HealthSummaryLogic.engineDot("unknown"), .unknown)
        XCTAssertEqual(HealthSummaryLogic.engineDot(nil), .unknown)
        XCTAssertEqual(HealthEngineDot.unknown.glyph, "?")
    }

    func testCacheFirstPresentationDoesNotFlashFailureWhenCached() {
        XCTAssertEqual(
            HealthSummaryLogic.presentation(hasCachedSummary: true, lastFetchFailed: true),
            .showCached
        )
        XCTAssertEqual(
            HealthSummaryLogic.presentation(hasCachedSummary: false, lastFetchFailed: true),
            .failed
        )
        XCTAssertEqual(
            HealthSummaryLogic.presentation(hasCachedSummary: false, lastFetchFailed: false),
            .loading
        )
        XCTAssertTrue(
            HealthSummaryLogic.shouldSilentRefreshOnEnter(
                hasCachedSummary: true,
                isExplicitRefresh: false,
                isAlreadyRefreshing: false
            )
        )
        XCTAssertFalse(
            HealthSummaryLogic.shouldSilentRefreshOnEnter(
                hasCachedSummary: false,
                isExplicitRefresh: false,
                isAlreadyRefreshing: false
            )
        )
    }

    func testFailedRenderCopy() {
        XCTAssertEqual(HealthSummaryLogic.failedRenderText(), "无法读取状态\n重试")
    }
}
