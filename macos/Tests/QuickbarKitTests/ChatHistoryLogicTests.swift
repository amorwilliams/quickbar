import XCTest
@testable import QuickbarKit

final class ChatHistoryLogicTests: XCTestCase {
    private var calendar: Calendar!
    private var timeZone: TimeZone!
    private var now: Date!

    override func setUp() {
        super.setUp()
        timeZone = TimeZone(identifier: "Asia/Shanghai")!
        calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        var comps = DateComponents()
        comps.year = 2026
        comps.month = 12
        comps.day = 20
        comps.hour = 15
        comps.minute = 0
        now = calendar.date(from: comps)!
    }

    func testSearchHitMapsTitleSnippetAndTime() {
        let created = millis(year: 2026, month: 12, day: 20, hour: 9, minute: 30)
        let sessions = [
            ChatSessionSummaryView(
                id: "s-nyc",
                title: "行程讨论",
                createdAt: created,
                updatedAt: created,
                model: "pi:splash/qwen",
                effort: "high",
                messageCount: 2,
                preview: "我们去纽约吗"
            ),
        ]
        let hits = [
            ChatSearchHit(sessionId: "s-nyc", role: "user", snippet: "周末去纽约看展", createdAt: created),
        ]
        let rows = ChatHistoryLogic.rowsFromSearch(
            hits: hits,
            sessions: sessions,
            query: "纽约",
            now: now,
            calendar: calendar,
            timeZone: timeZone
        )
        XCTAssertEqual(rows.count, 1)
        XCTAssertEqual(rows[0].sessionId, "s-nyc")
        XCTAssertEqual(rows[0].title, "行程讨论")
        XCTAssertEqual(rows[0].snippet, "周末去纽约看展")
        XCTAssertEqual(rows[0].timeLabel, "今天 09:30")
        XCTAssertEqual(rows[0].highlightQuery, "纽约")
        XCTAssertEqual(rows[0].model, "pi:splash/qwen")
        XCTAssertEqual(rows[0].effort, "high")
    }

    func testUntitledSessionUsesFirstMessagePreview() {
        let created = millis(year: 2026, month: 12, day: 19, hour: 18, minute: 5)
        let sessions = [
            ChatSessionSummaryView(
                id: "s-blank",
                title: "新聊天",
                createdAt: created,
                updatedAt: created,
                preview: "帮我订一张去纽约的票"
            ),
        ]
        let hits = [
            ChatSearchHit(sessionId: "s-blank", role: "user", snippet: "去纽约的票", createdAt: created),
        ]
        let rows = ChatHistoryLogic.rowsFromSearch(
            hits: hits,
            sessions: sessions,
            query: "纽约",
            now: now,
            calendar: calendar,
            timeZone: timeZone
        )
        XCTAssertEqual(rows[0].title, "帮我订一张去纽约的票")
        XCTAssertEqual(rows[0].timeLabel, "昨天 18:05")
    }

    func testEmptyQueryShowsRecentChats() {
        let sessions = [
            ChatSessionSummaryView(id: "a", title: "A", updatedAt: 1, preview: "hello"),
            ChatSessionSummaryView(id: "b", title: "", updatedAt: 2, preview: "首条摘要"),
        ]
        let state = ChatHistoryLogic.listState(
            query: "   ",
            searchHits: [
                ChatSearchHit(sessionId: "ignored", role: "user", snippet: "x", createdAt: 1),
            ],
            recentSessions: sessions,
            now: now,
            calendar: calendar,
            timeZone: timeZone
        )
        guard case .recent(let rows) = state else {
            return XCTFail("expected recent list, got \(state)")
        }
        XCTAssertEqual(rows.map(\.sessionId), ["a", "b"])
        XCTAssertEqual(rows[1].title, "首条摘要")
        XCTAssertNil(ChatHistoryLogic.emptyCopy(for: state))
    }

    func testNoSearchResultsShowsEmptyCopy() {
        let state = ChatHistoryLogic.listState(
            query: "纽约",
            searchHits: [],
            recentSessions: [
                ChatSessionSummaryView(id: "a", title: "别的会话"),
            ]
        )
        XCTAssertEqual(state, .noMatches)
        XCTAssertEqual(ChatHistoryLogic.emptyCopy(for: state), "没有匹配的聊天")
        XCTAssertTrue(ChatHistoryLogic.rows(from: state).isEmpty)
    }

    func testSelectingRowYieldsSessionIdAndStoredModel() {
        let rows = [
            ChatHistoryRow(
                sessionId: "s1",
                title: "一",
                snippet: "a",
                createdAt: 1,
                timeLabel: "t",
                model: "pi:ollama/m1",
                effort: "low"
            ),
            ChatHistoryRow(
                sessionId: "s2",
                title: "二",
                snippet: "纽约",
                createdAt: 2,
                timeLabel: "t",
                model: "pi:splash/m2",
                effort: "xhigh"
            ),
        ]
        let target = ChatHistoryLogic.openTarget(rows: rows, selectedIndex: 1)
        XCTAssertEqual(target?.sessionId, "s2")
        XCTAssertEqual(target?.model, "pi:splash/m2")
        XCTAssertEqual(target?.effort, "xhigh")
    }

    func testChatSearchHitDecodesCamelCaseIPC() throws {
        let json = """
        {"sessionId":"abc","role":"assistant","snippet":"纽约很好","createdAt":1700000000000}
        """.data(using: .utf8)!
        let hit = try JSONDecoder().decode(ChatSearchHit.self, from: json)
        XCTAssertEqual(hit.sessionId, "abc")
        XCTAssertEqual(hit.role, "assistant")
        XCTAssertEqual(hit.snippet, "纽约很好")
        XCTAssertEqual(hit.createdAt, 1_700_000_000_000)
    }

    func testHighlightRangesFindChineseKeyword() {
        let ranges = ChatHistoryLogic.highlightRanges(in: "周末去纽约看展", query: "纽约")
        XCTAssertEqual(ranges.count, 1)
        XCTAssertEqual(ranges[0].location, 3)
        XCTAssertEqual(ranges[0].length, 2)
    }

    private func millis(year: Int, month: Int, day: Int, hour: Int, minute: Int) -> UInt64 {
        var comps = DateComponents()
        comps.year = year
        comps.month = month
        comps.day = day
        comps.hour = hour
        comps.minute = minute
        let date = calendar.date(from: comps)!
        return UInt64(date.timeIntervalSince1970 * 1000)
    }
}
