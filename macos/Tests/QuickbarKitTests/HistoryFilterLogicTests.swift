import XCTest
@testable import QuickbarKit

final class HistoryFilterLogicTests: XCTestCase {
    private var calendar: Calendar!
    private var now: Date!
    private var todayTs: UInt64!
    private var yesterdayTs: UInt64!
    private var eightDaysAgoTs: UInt64!

    override func setUp() {
        super.setUp()
        calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Asia/Shanghai")!
        var comps = DateComponents()
        comps.year = 2026
        comps.month = 12
        comps.day = 20
        comps.hour = 15
        now = calendar.date(from: comps)!
        todayTs = ts(year: 2026, month: 12, day: 20, hour: 9)
        yesterdayTs = ts(year: 2026, month: 12, day: 19, hour: 18)
        eightDaysAgoTs = ts(year: 2026, month: 12, day: 12, hour: 10)
    }

    private func ts(year: Int, month: Int, day: Int, hour: Int) -> UInt64 {
        var comps = DateComponents()
        comps.year = year
        comps.month = month
        comps.day = day
        comps.hour = hour
        return UInt64(calendar.date(from: comps)!.timeIntervalSince1970)
    }

    private func sampleEntries() -> [HistoryFilterLogic.Entry] {
        [
            HistoryFilterLogic.Entry(
                ok: true, tsStart: todayTs, toolId: "splash", toolName: "Splash",
                haystack: "Splash 停止 splash stop"
            ),
            HistoryFilterLogic.Entry(
                ok: false, tsStart: todayTs, toolId: "splash", toolName: "Splash",
                haystack: "Splash 启动 splash start 失败"
            ),
            HistoryFilterLogic.Entry(
                ok: true, tsStart: yesterdayTs, toolId: "notify", toolName: "美国时间通知",
                haystack: "美国时间通知 纽约 notify-ny"
            ),
            HistoryFilterLogic.Entry(
                ok: false, tsStart: eightDaysAgoTs, toolId: "creator", toolName: "AI 创建工具",
                haystack: "AI 创建工具 生成草稿"
            ),
            HistoryFilterLogic.Entry(
                ok: true, tsStart: todayTs, toolId: "notify", toolName: "美国时间通知",
                haystack: "美国时间通知 伦敦"
            ),
            HistoryFilterLogic.Entry(
                ok: true, tsStart: yesterdayTs, toolId: "files", toolName: "文件",
                haystack: "文件 打开"
            ),
            HistoryFilterLogic.Entry(
                ok: false, tsStart: todayTs, toolId: "files", toolName: "文件",
                haystack: "文件 删除 失败"
            ),
        ]
    }

    func testStatusTimeAndToolFiltersIndependently() {
        let entries = sampleEntries()
        let success = HistoryFilterLogic.apply(
            entries,
            filters: .init(status: .success),
            now: now,
            calendar: calendar
        )
        XCTAssertEqual(success.count, 4)
        XCTAssertTrue(success.allSatisfy(\.ok))

        let failure = HistoryFilterLogic.apply(
            entries,
            filters: .init(status: .failure),
            now: now,
            calendar: calendar
        )
        XCTAssertEqual(failure.count, 3)
        XCTAssertTrue(failure.allSatisfy { !$0.ok })

        let today = HistoryFilterLogic.apply(
            entries,
            filters: .init(time: .today),
            now: now,
            calendar: calendar
        )
        XCTAssertEqual(today.count, 4)
        XCTAssertTrue(today.allSatisfy { $0.tsStart == todayTs })

        let week = HistoryFilterLogic.apply(
            entries,
            filters: .init(time: .last7Days),
            now: now,
            calendar: calendar
        )
        XCTAssertEqual(week.count, 6)
        XCTAssertFalse(week.contains(where: { $0.tsStart == eightDaysAgoTs }))

        let splash = HistoryFilterLogic.apply(
            entries,
            filters: .init(toolId: "splash"),
            now: now,
            calendar: calendar
        )
        XCTAssertEqual(splash.count, 2)
        XCTAssertTrue(splash.allSatisfy { $0.toolId == "splash" })
    }

    func testStackedFiltersCountAndEmptyResult() {
        let entries = sampleEntries()
        let stacked = HistoryFilterLogic.apply(
            entries,
            filters: .init(status: .failure, time: .today, toolId: "files"),
            now: now,
            calendar: calendar
        )
        XCTAssertEqual(stacked.count, 1)
        XCTAssertEqual(HistoryFilterLogic.countCopy(stacked.count), "1 条")
        XCTAssertEqual(stacked[0].toolId, "files")
        XCTAssertFalse(stacked[0].ok)

        let none = HistoryFilterLogic.apply(
            entries,
            filters: .init(status: .success, time: .today, toolId: "creator"),
            now: now,
            calendar: calendar
        )
        XCTAssertTrue(none.isEmpty)
        XCTAssertEqual(
            HistoryFilterLogic.emptyCopy(
                fetchedCount: entries.count,
                filteredCount: none.count,
                query: "",
                filters: .init(status: .success, time: .today, toolId: "creator")
            ),
            "没有匹配的记录"
        )
        XCTAssertEqual(HistoryFilterLogic.countCopy(0), "0 条")
    }

    func testKeywordAndFiltersOverlay() {
        let entries = sampleEntries()
        let matched = HistoryFilterLogic.apply(
            entries,
            filters: .init(status: .success, time: .last7Days),
            query: "纽约",
            now: now,
            calendar: calendar
        )
        XCTAssertEqual(matched.count, 1)
        XCTAssertEqual(matched[0].toolId, "notify")

        let missed = HistoryFilterLogic.apply(
            entries,
            filters: .init(status: .failure),
            query: "纽约",
            now: now,
            calendar: calendar
        )
        XCTAssertTrue(missed.isEmpty)
    }

    func testTopFiveHumanizedTools() {
        var entries = sampleEntries()
        entries.append(
            contentsOf: (0..<3).map { i in
                HistoryFilterLogic.Entry(
                    ok: true, tsStart: todayTs, toolId: "extra-\(i)", toolName: "Extra \(i)",
                    haystack: "extra"
                )
            }
        )
        // splash 2, notify 2, files 2, creator 1, extras 1 each → top 5 by count then name
        let chips = HistoryFilterLogic.topToolChips(from: entries)
        XCTAssertEqual(chips.first?.title, "全部")
        XCTAssertEqual(chips.dropFirst().count, 5)
        XCTAssertTrue(chips.contains(where: { $0.title == "Splash" }))
        XCTAssertTrue(chips.contains(where: { $0.title == "美国时间通知" }))
        XCTAssertEqual(
            HistoryFilterLogic.humanizedToolName(toolId: "creator"),
            "AI 创建工具"
        )
        XCTAssertEqual(
            HistoryFilterLogic.humanizedToolName(toolId: "x", registryName: "显示器"),
            "显示器"
        )
    }

    func testChatSegmentIgnoresStatusAndToolFilters() {
        XCTAssertFalse(HistoryFilterLogic.appliesOperationFilters(on: .chats))
        XCTAssertTrue(HistoryFilterLogic.appliesOperationFilters(on: .operations))

        let rows = [
            ChatHistoryRow(
                sessionId: "a", title: "行程讨论", snippet: "周末去纽约",
                createdAt: 1, timeLabel: "今天"
            ),
            ChatHistoryRow(
                sessionId: "b", title: "失败排查", snippet: "工具报错",
                createdAt: 2, timeLabel: "昨天"
            ),
        ]
        let leftover = HistoryFilterLogic.State(status: .failure, time: .today, toolId: "splash")
        let kept = HistoryFilterLogic.chatRows(rows, filters: leftover, query: "")
        XCTAssertEqual(kept.map(\.sessionId), ["a", "b"])

        let keyword = HistoryFilterLogic.chatRows(rows, filters: leftover, query: "纽约")
        XCTAssertEqual(keyword.map(\.sessionId), ["a"])
    }

    func testDecodeAuditAndHitEntries() throws {
        let auditJSON = """
        {"ts_start":\(todayTs!),"ts_end":\(todayTs! + 1),"duration_ms":12,
         "source":"spotlight","tool_id":"splash","action_id":"stop",
         "outcome":"error","error":"boom","requires_confirm":false,"confirmed":false}
        """.data(using: .utf8)!
        let record = try JSONDecoder().decode(AuditRecord.self, from: auditJSON)
        XCTAssertFalse(record.ok)
        let entry = HistoryFilterLogic.entry(from: record, title: "Splash · 停止", registryName: "Splash")
        XCTAssertEqual(entry.toolName, "Splash")
        XCTAssertFalse(entry.ok)

        let hitJSON = """
        {"toolId":"notify","toolName":"美国时间通知","actionId":"notify-ny",
         "actionLabel":"纽约时间","ok":true,"tsStart":\(todayTs!),"matchKind":"keyword"}
        """.data(using: .utf8)!
        let hit = try JSONDecoder().decode(HistoryHit.self, from: hitJSON)
        let hitEntry = HistoryFilterLogic.entry(from: hit)
        XCTAssertEqual(hitEntry.toolName, "美国时间通知")
        XCTAssertTrue(hitEntry.ok)
    }

    func testLiveAuditTailFiltersWhenEvidencePresent() throws {
        let url = URL(fileURLWithPath: "/tmp/quickbar-history-filters/live-audit.json")
        guard FileManager.default.fileExists(atPath: url.path) else {
            throw XCTSkip("live audit evidence not collected yet")
        }
        let records = try JSONDecoder().decode([AuditRecord].self, from: Data(contentsOf: url))
        XCTAssertFalse(records.isEmpty)
        let entries = records.map {
            HistoryFilterLogic.entry(from: $0, title: "\($0.toolId) · \($0.actionId)")
        }
        let calendar = Calendar.current
        let now = Date()
        let all = HistoryFilterLogic.apply(entries, filters: .init(), now: now, calendar: calendar)
        let success = HistoryFilterLogic.apply(entries, filters: .init(status: .success), now: now, calendar: calendar)
        let failure = HistoryFilterLogic.apply(entries, filters: .init(status: .failure), now: now, calendar: calendar)
        let today = HistoryFilterLogic.apply(entries, filters: .init(time: .today), now: now, calendar: calendar)
        let week = HistoryFilterLogic.apply(entries, filters: .init(time: .last7Days), now: now, calendar: calendar)
        let stacked = HistoryFilterLogic.apply(
            entries,
            filters: .init(status: .failure, time: .today),
            now: now,
            calendar: calendar
        )
        let keyword = HistoryFilterLogic.apply(
            entries,
            filters: .init(),
            query: "splash",
            now: now,
            calendar: calendar
        )
        let overlay = HistoryFilterLogic.apply(
            entries,
            filters: .init(status: .failure),
            query: "splash",
            now: now,
            calendar: calendar
        )
        XCTAssertEqual(success.count + failure.count, all.count)
        XCTAssertGreaterThan(success.count, 0)
        XCTAssertGreaterThan(failure.count, 0)

        let dir = URL(fileURLWithPath: "/tmp/quickbar-history-filters", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let chips = HistoryFilterLogic.topToolChips(from: entries)
        let report = """
        fetched=\(all.count)
        success=\(success.count)
        failure=\(failure.count)
        today=\(today.count)
        last7Days=\(week.count)
        failure+today=\(stacked.count)
        keyword-splash=\(keyword.count)
        keyword-splash+failure=\(overlay.count)
        empty=\(HistoryFilterLogic.emptyCopy(fetchedCount: all.count, filteredCount: 0, query: "no-such", filters: .init(status: .failure)) ?? "")
        tools=\(chips.map { $0.title }.joined(separator: ","))
        """
        try report.write(
            to: dir.appendingPathComponent("filter-counts.txt"),
            atomically: true,
            encoding: .utf8
        )
    }
}
