import Foundation

/// Local, human-readable time strings for Spotlight UI.
public enum TimeDisplay {
    /// Format an automation `nextRunAt` unix-millisecond timestamp for list rows.
    /// Examples: `下次 今天 09:00`, `下次 明天 09:00`, `下次 2026-12-18 09:00`.
    public static func formatNextRunAt(
        _ millis: UInt64,
        now: Date = Date(),
        calendar: Calendar = .current,
        timeZone: TimeZone = .current
    ) -> String {
        guard millis > 0 else { return "手动" }
        let date = Date(timeIntervalSince1970: TimeInterval(millis) / 1000.0)
        var cal = calendar
        cal.timeZone = timeZone

        let clock = Self.makeClockFormatter(timeZone: timeZone)
        let stamp = Self.makeStampFormatter(timeZone: timeZone)

        if cal.isDate(date, inSameDayAs: now) {
            return "下次 今天 \(clock.string(from: date))"
        }
        if let tomorrow = cal.date(byAdding: .day, value: 1, to: now),
           cal.isDate(date, inSameDayAs: tomorrow) {
            return "下次 明天 \(clock.string(from: date))"
        }
        return "下次 \(stamp.string(from: date))"
    }

    private static func makeClockFormatter(timeZone: TimeZone) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.timeZone = timeZone
        f.dateFormat = "HH:mm"
        return f
    }

    private static func makeStampFormatter(timeZone: TimeZone) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.timeZone = timeZone
        f.dateFormat = "yyyy-MM-dd HH:mm"
        return f
    }
}
