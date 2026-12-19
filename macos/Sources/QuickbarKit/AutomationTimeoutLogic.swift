import Foundation

/// Settings input for prefs key `automation_timeout_secs`.
public enum AutomationTimeoutLogic {
    public static let prefsKey = "automation_timeout_secs"
    public static let defaultSecs = 600
    public static let minSecs = 30
    public static let maxSecs = 3600
    public static let invalidMessage = "请输入 30–3600 之间的整数秒数"

    public enum Commit: Equatable, Sendable {
        /// Valid integer already in range — write this value.
        case save(Int)
        /// Out of range: write the clamped value and show `note`.
        case clamp(Int, note: String)
        /// Non-integer / empty: do not write disk.
        case reject(note: String)
    }

    public static func clamp(_ raw: Int) -> Int {
        min(max(raw, minSecs), maxSecs)
    }

    public static func resolved(stored: Int?) -> Int {
        clamp(stored ?? defaultSecs)
    }

    public static func clampNote(raw: Int, clamped: Int) -> String? {
        guard raw != clamped else { return nil }
        if clamped == minSecs {
            return "已调整为 \(minSecs) 秒（最小）"
        }
        if clamped == maxSecs {
            return "已调整为 \(maxSecs) 秒（最大）"
        }
        return "已调整为 \(clamped) 秒"
    }

    /// Parse a settings field. Integers only; surrounding whitespace is trimmed.
    public static func parseInteger(_ text: String) -> Int? {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        if trimmed.contains(where: { $0 == "." || $0 == "," }) { return nil }
        return Int(trimmed)
    }

    /// Blur / save: invalid input is rejected; out-of-range values clamp.
    public static func commit(text: String) -> Commit {
        guard let raw = parseInteger(text) else {
            return .reject(note: invalidMessage)
        }
        let clamped = clamp(raw)
        if clamped != raw, let note = clampNote(raw: raw, clamped: clamped) {
            return .clamp(clamped, note: note)
        }
        return .save(clamped)
    }

    public static func valueToWrite(_ commit: Commit) -> Int? {
        switch commit {
        case .save(let value), .clamp(let value, _):
            return value
        case .reject:
            return nil
        }
    }

    public static func note(for commit: Commit) -> String? {
        switch commit {
        case .save:
            return nil
        case .clamp(_, let note), .reject(let note):
            return note
        }
    }

    public static func readStored(from prefsJSON: [String: Any]) -> Int? {
        if let n = prefsJSON[prefsKey] as? Int { return n }
        if let n = prefsJSON[prefsKey] as? Int64 { return Int(n) }
        if let n = prefsJSON[prefsKey] as? NSNumber { return n.intValue }
        if let s = prefsJSON[prefsKey] as? String { return Int(s) }
        return nil
    }

    public static func loadResolved(fromFile url: URL) -> Int {
        guard let data = try? Data(contentsOf: url),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else {
            return defaultSecs
        }
        return resolved(stored: readStored(from: obj))
    }

    /// Merge `automation_timeout_secs` into an existing prefs object.
    public static func applying(secs: Int, to prefsJSON: [String: Any]) -> [String: Any] {
        var next = prefsJSON
        next[prefsKey] = clamp(secs)
        return next
    }

    @discardableResult
    public static func write(secs: Int, toFile url: URL) throws -> Int {
        let clamped = clamp(secs)
        let existing: [String: Any]
        if let data = try? Data(contentsOf: url),
           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        {
            existing = obj
        } else {
            existing = ["version": 1]
        }
        let next = applying(secs: clamped, to: existing)
        let data = try JSONSerialization.data(withJSONObject: next, options: [.prettyPrinted, .sortedKeys])
        try data.write(to: url, options: .atomic)
        return clamped
    }
}
