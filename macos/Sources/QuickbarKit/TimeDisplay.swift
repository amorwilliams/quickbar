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
        return "下次 \(formatDayClock(millis, now: now, calendar: calendar, timeZone: timeZone))"
    }

    /// One-shot schedule label. Examples: `一次性 · 今天 02:30（1 分钟后）`.
    public static func formatOnceAt(
        _ millis: UInt64,
        now: Date = Date(),
        calendar: Calendar = .current,
        timeZone: TimeZone = .current
    ) -> String {
        guard millis > 0 else { return "一次性" }
        let dayClock = formatDayClock(millis, now: now, calendar: calendar, timeZone: timeZone)
        let date = Date(timeIntervalSince1970: TimeInterval(millis) / 1000.0)
        let delta = date.timeIntervalSince(now)
        let relative: String
        if delta >= 45 && delta < 90 {
            relative = "（1 分钟后）"
        } else if delta >= 90 && delta < 3600 {
            relative = "（\(max(1, Int((delta + 30) / 60))) 分钟后）"
        } else if delta >= 5 && delta < 45 {
            relative = "（\(max(1, Int(delta))) 秒后）"
        } else if delta >= 3600 {
            relative = "（\(max(1, Int((delta + 1800) / 3600))) 小时后）"
        } else {
            relative = ""
        }
        return "一次性 · \(dayClock)\(relative)"
    }

    private static func formatDayClock(
        _ millis: UInt64,
        now: Date,
        calendar: Calendar,
        timeZone: TimeZone
    ) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(millis) / 1000.0)
        var cal = calendar
        cal.timeZone = timeZone
        let clock = Self.makeClockFormatter(timeZone: timeZone)
        let stamp = Self.makeStampFormatter(timeZone: timeZone)
        if cal.isDate(date, inSameDayAs: now) {
            return "今天 \(clock.string(from: date))"
        }
        if let tomorrow = cal.date(byAdding: .day, value: 1, to: now),
           cal.isDate(date, inSameDayAs: tomorrow) {
            return "明天 \(clock.string(from: date))"
        }
        return stamp.string(from: date)
    }

    /// Clock-only stamp for last-run rows. Example: `12:34`.
    public static func formatClock(
        _ millis: UInt64,
        timeZone: TimeZone = .current
    ) -> String {
        guard millis > 0 else { return "—" }
        let date = Date(timeIntervalSince1970: TimeInterval(millis) / 1000.0)
        return makeClockFormatter(timeZone: timeZone).string(from: date)
    }

    /// Relative/past time for last-run rows. Examples: `刚刚`, `3 分钟前`, `今天 09:00`.
    public static func formatRelativePast(
        _ millis: UInt64,
        now: Date = Date(),
        calendar: Calendar = .current,
        timeZone: TimeZone = .current
    ) -> String {
        guard millis > 0 else { return "—" }
        let date = Date(timeIntervalSince1970: TimeInterval(millis) / 1000.0)
        let delta = now.timeIntervalSince(date)
        if delta < 45 {
            return "刚刚"
        }
        if delta < 3600 {
            let mins = max(1, Int(delta / 60))
            return "\(mins) 分钟前"
        }
        if delta < 86_400 {
            let hours = max(1, Int(delta / 3600))
            return "\(hours) 小时前"
        }
        var cal = calendar
        cal.timeZone = timeZone
        let clock = Self.makeClockFormatter(timeZone: timeZone)
        let stamp = Self.makeStampFormatter(timeZone: timeZone)
        if cal.isDate(date, inSameDayAs: now) {
            return "今天 \(clock.string(from: date))"
        }
        if let yesterday = cal.date(byAdding: .day, value: -1, to: now),
           cal.isDate(date, inSameDayAs: yesterday) {
            return "昨天 \(clock.string(from: date))"
        }
        return stamp.string(from: date)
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
