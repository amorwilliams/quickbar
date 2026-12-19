import XCTest
@testable import QuickbarKit

final class ToolUsageStatsLogicTests: XCTestCase {
    func testCaptionWithUsageRecord() {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        let threeMinutesAgo = UInt64(now.timeIntervalSince1970) - 180
        let caption = ToolUsageStatsLogic.caption(
            ToolUsageStat(lastUsedAt: threeMinutesAgo, count: 128),
            now: now
        )
        XCTAssertEqual(caption, "上次使用 3 分钟前 · 共 128 次")
    }

    func testCaptionWithoutRecordShowsUnused() {
        XCTAssertEqual(ToolUsageStatsLogic.caption(nil), "未使用")
        XCTAssertEqual(ToolUsageStatsLogic.caption(ToolUsageStat()), "未使用")
        XCTAssertEqual(
            ToolUsageStatsLogic.caption(toolId: "missing", stats: [:]),
            "未使用"
        )
    }

    func testAggregatePreferencesAndAuditFallback() throws {
        let json = """
        {"usage":[
          {"ts": 100, "tool": "splash", "action": "stop"},
          {"ts": 250, "tool": "splash", "action": "start"},
          {"ts": 180, "tool": "links", "action": "open"}
        ]}
        """
        let usage = ToolUsageStatsLogic.aggregateFromPreferencesJSON(Data(json.utf8))
        XCTAssertEqual(usage["splash"]?.count, 2)
        XCTAssertEqual(usage["splash"]?.lastUsedAt, 250)
        XCTAssertEqual(usage["links"]?.count, 1)

        let audit = ToolUsageStatsLogic.aggregateFromAudit([
            (toolId: "tool:us-time-notify:notify-ny", tsStart: 300),
            (toolId: "us-time-notify", tsStart: 280),
        ])
        XCTAssertEqual(audit["us-time-notify"]?.count, 2)
        XCTAssertEqual(audit["us-time-notify"]?.lastUsedAt, 300)

        let merged = ToolUsageStatsLogic.merged(usage: usage, audit: audit)
        XCTAssertEqual(merged["splash"]?.count, 2)
        XCTAssertEqual(merged["us-time-notify"]?.count, 2)
    }

    func testLongCaptionTruncatesAndKeepsFullTooltipSource() {
        let long = "上次使用 3 分钟前 · 共 128 次 · extra-long-tool-name-that-overflows"
        let truncated = ToolUsageStatsLogic.truncatedCaption(long, maxChars: 20)
        XCTAssertTrue(truncated.hasSuffix("…"))
        XCTAssertEqual(truncated.count, 21)
        XCTAssertEqual(ToolUsageStatsLogic.truncatedCaption("未使用", maxChars: 20), "未使用")
    }
}
