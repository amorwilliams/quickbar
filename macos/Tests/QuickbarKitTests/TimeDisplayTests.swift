import XCTest
@testable import QuickbarKit

final class TimeDisplayTests: XCTestCase {
    private var calendar: Calendar!
    private var timeZone: TimeZone!

    override func setUp() {
        super.setUp()
        timeZone = TimeZone(identifier: "Asia/Shanghai")!
        calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
    }

    func testFormatsAbsoluteLocalDateTime() {
        // 2026-12-18 09:00 Asia/Shanghai
        var comps = DateComponents()
        comps.year = 2026
        comps.month = 12
        comps.day = 18
        comps.hour = 9
        comps.minute = 0
        let date = calendar.date(from: comps)!
        let ms = UInt64(date.timeIntervalSince1970 * 1000)

        // "now" two days earlier → absolute stamp
        let earlier = calendar.date(byAdding: .day, value: -2, to: date)!
        let text = TimeDisplay.formatNextRunAt(
            ms,
            now: earlier,
            calendar: calendar,
            timeZone: timeZone
        )
        XCTAssertEqual(text, "下次 2026-12-18 09:00")
    }

    func testFormatsTodayAndTomorrowRelative() {
        var comps = DateComponents()
        comps.year = 2026
        comps.month = 12
        comps.day = 18
        comps.hour = 8
        comps.minute = 0
        let now = calendar.date(from: comps)!

        comps.hour = 9
        let todayRun = calendar.date(from: comps)!
        let todayMs = UInt64(todayRun.timeIntervalSince1970 * 1000)
        XCTAssertEqual(
            TimeDisplay.formatNextRunAt(todayMs, now: now, calendar: calendar, timeZone: timeZone),
            "下次 今天 09:00"
        )

        comps.day = 19
        comps.hour = 9
        let tomorrowRun = calendar.date(from: comps)!
        let tomorrowMs = UInt64(tomorrowRun.timeIntervalSince1970 * 1000)
        XCTAssertEqual(
            TimeDisplay.formatNextRunAt(tomorrowMs, now: now, calendar: calendar, timeZone: timeZone),
            "下次 明天 09:00"
        )
    }

    func testZeroMillisIsManual() {
        XCTAssertEqual(TimeDisplay.formatNextRunAt(0), "手动")
    }

    func testFormatOnceAtRelative() {
        var comps = DateComponents()
        comps.year = 2026
        comps.month = 12
        comps.day = 18
        comps.hour = 2
        comps.minute = 30
        let at = calendar.date(from: comps)!
        let now = at.addingTimeInterval(-60)
        let text = TimeDisplay.formatOnceAt(
            UInt64(at.timeIntervalSince1970 * 1000),
            now: now,
            calendar: calendar,
            timeZone: timeZone
        )
        XCTAssertTrue(text.contains("一次性"), text)
        XCTAssertTrue(text.contains("今天 02:30"), text)
        XCTAssertTrue(text.contains("1 分钟后"), text)
    }

    func testFormatRelativePast() {
        var comps = DateComponents()
        comps.year = 2026
        comps.month = 12
        comps.day = 18
        comps.hour = 12
        comps.minute = 0
        let now = calendar.date(from: comps)!

        let justNow = now.addingTimeInterval(-10)
        XCTAssertEqual(
            TimeDisplay.formatRelativePast(
                UInt64(justNow.timeIntervalSince1970 * 1000),
                now: now,
                calendar: calendar,
                timeZone: timeZone
            ),
            "刚刚"
        )

        let minsAgo = now.addingTimeInterval(-180)
        XCTAssertEqual(
            TimeDisplay.formatRelativePast(
                UInt64(minsAgo.timeIntervalSince1970 * 1000),
                now: now,
                calendar: calendar,
                timeZone: timeZone
            ),
            "3 分钟前"
        )

        let hoursAgo = now.addingTimeInterval(-3 * 3600)
        XCTAssertEqual(
            TimeDisplay.formatRelativePast(
                UInt64(hoursAgo.timeIntervalSince1970 * 1000),
                now: now,
                calendar: calendar,
                timeZone: timeZone
            ),
            "3 小时前"
        )

        comps.day = 17
        comps.hour = 9
        let yesterday = calendar.date(from: comps)!
        XCTAssertEqual(
            TimeDisplay.formatRelativePast(
                UInt64(yesterday.timeIntervalSince1970 * 1000),
                now: now,
                calendar: calendar,
                timeZone: timeZone
            ),
            "昨天 09:00"
        )
    }
}
