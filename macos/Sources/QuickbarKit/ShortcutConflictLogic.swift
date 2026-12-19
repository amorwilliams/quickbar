import Foundation

/// Pure shortcut conflict checks. Does not register or unregister global hotkeys.
public enum ShortcutConflictLogic {
    public struct Action: Equatable, Sendable {
        public var id: String
        public var title: String
        public var accelerator: String

        public init(id: String, title: String, accelerator: String) {
            self.id = id
            self.title = title
            self.accelerator = accelerator
        }
    }

    public enum Conflict: Equatable, Sendable {
        case none
        case duplicate(otherId: String, otherTitle: String)
        case reserved
    }

    /// Canonical chord: modifiers in a fixed order, then the key. Empty input is nil.
    public struct Chord: Equatable, Hashable, Sendable {
        public var command: Bool
        public var control: Bool
        public var option: Bool
        public var shift: Bool
        public var key: String

        public init(command: Bool, control: Bool, option: Bool, shift: Bool, key: String) {
            self.command = command
            self.control = control
            self.option = option
            self.shift = shift
            self.key = key
        }

        public var canonical: String {
            var parts: [String] = []
            if command { parts.append("cmd") }
            if control { parts.append("ctrl") }
            if option { parts.append("alt") }
            if shift { parts.append("shift") }
            parts.append(key)
            return parts.joined(separator: "+")
        }
    }

    /// macOS combinations that the system or common OS features already own.
    /// Stored as canonical `cmd+…+KEY` chords.
    public static let reservedCanonical: Set<String> = [
        "cmd+q",            // 退出应用
        "cmd+space",        // Spotlight
        "cmd+tab",          // 切换应用
        "cmd+`",            // 切换窗口
        "cmd+h",            // 隐藏
        "cmd+m",            // 最小化
        "cmd+w",            // 关闭窗口
        "cmd+,",            // 偏好设置
        "cmd+alt+esc",      // 强制退出
        "cmd+shift+q",      // 注销
        "cmd+ctrl+q",       // 锁定屏幕
        "cmd+ctrl+space",   // 表情与符号
        "cmd+shift+3",      // 截屏
        "cmd+shift+4",      // 截取所选区域
        "cmd+shift+5",      // 截屏工具
        "cmd+alt+d",        // 显示/隐藏 Dock
        "ctrl+up",          // Mission Control
        "ctrl+down",        // 应用程序窗口
        "ctrl+left",        // 向左切换空间
        "ctrl+right",       // 向右切换空间
    ]

    /// Human-readable reserved set for reports / settings copy.
    public static let reservedDisplay: [String] = [
        "⌘Q", "⌘Space", "⌘Tab", "⌘`", "⌘H", "⌘M", "⌘W", "⌘,",
        "⌘⌥Esc", "⌘⇧Q", "⌘⌃Q", "⌘⌃Space",
        "⌘⇧3", "⌘⇧4", "⌘⇧5", "⌘⌥D",
        "⌃↑", "⌃↓", "⌃←", "⌃→",
    ]

    public static func parse(_ raw: String) -> Chord? {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }

        var command = false
        var control = false
        var option = false
        var shift = false
        var key: String?

        let tokens = tokenize(trimmed)
        guard !tokens.isEmpty else { return nil }

        for (index, token) in tokens.enumerated() {
            let isLast = index == tokens.count - 1
            if let modifier = modifierKind(token) {
                switch modifier {
                case .command: command = true
                case .control: control = true
                case .option: option = true
                case .shift: shift = true
                }
                continue
            }
            if isLast || key == nil {
                key = normalizeKey(token)
            }
        }

        guard let key, !key.isEmpty else { return nil }
        return Chord(command: command, control: control, option: option, shift: shift, key: key)
    }

    public static func canonicalize(_ raw: String) -> String? {
        parse(raw)?.canonical
    }

    public static func equivalent(_ lhs: String, _ rhs: String) -> Bool {
        guard let a = canonicalize(lhs), let b = canonicalize(rhs) else { return false }
        return a == b
    }

    public static func isReserved(_ raw: String) -> Bool {
        guard let chord = canonicalize(raw) else { return false }
        return reservedCanonical.contains(chord)
    }

    public static func detect(
        accelerator: String,
        selfId: String,
        others: [Action]
    ) -> Conflict {
        let trimmed = accelerator.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, parse(trimmed) != nil else { return .none }
        if isReserved(trimmed) { return .reserved }
        for other in others where other.id != selfId {
            let otherAccel = other.accelerator.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !otherAccel.isEmpty else { continue }
            if equivalent(trimmed, otherAccel) {
                return .duplicate(otherId: other.id, otherTitle: other.title)
            }
        }
        return .none
    }

    public static func message(for conflict: Conflict) -> String? {
        switch conflict {
        case .none:
            return nil
        case .duplicate(_, let title):
            return "与「\(title)」冲突"
        case .reserved:
            return "系统保留"
        }
    }

    public static func detectAll(_ actions: [Action]) -> [String: Conflict] {
        var result: [String: Conflict] = [:]
        for action in actions {
            result[action.id] = detect(
                accelerator: action.accelerator,
                selfId: action.id,
                others: actions
            )
        }
        return result
    }

    // MARK: - Tokenize

    private enum ModifierKind {
        case command, control, option, shift
    }

    private static func modifierKind(_ token: String) -> ModifierKind? {
        switch token.lowercased() {
        case "commandorcontrol", "cmdorctrl", "cmd", "command", "super", "meta", "⌘":
            return .command
        case "control", "ctrl", "⌃":
            return .control
        case "alt", "option", "opt", "⌥":
            return .option
        case "shift", "⇧":
            return .shift
        default:
            return nil
        }
    }

    private static func normalizeKey(_ token: String) -> String {
        let trimmed = token.trimmingCharacters(in: .whitespacesAndNewlines)
        switch trimmed.lowercased() {
        case "space", "␣": return "space"
        case "return", "enter", "↩": return "enter"
        case "escape", "esc", "⎋": return "esc"
        case "tab", "⇥": return "tab"
        case "delete", "backspace", "⌫": return "backspace"
        case "up", "↑": return "up"
        case "down", "↓": return "down"
        case "left", "←": return "left"
        case "right", "→": return "right"
        case "comma": return ","
        default:
            if trimmed.count == 1 { return trimmed.lowercased() }
            return trimmed.lowercased()
        }
    }

    /// Split `Command+Shift+K`, `⌘+⇧+K`, and concatenated `⇧⌘K`.
    static func tokenize(_ raw: String) -> [String] {
        if raw.contains("+") {
            return raw
                .split(separator: "+", omittingEmptySubsequences: true)
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
        }

        var tokens: [String] = []
        var remainder = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let glyphs: [(String, String)] = [
            ("⌘", "⌘"), ("⌃", "⌃"), ("⌥", "⌥"), ("⇧", "⇧"),
        ]
        while !remainder.isEmpty {
            var matched = false
            for (glyph, token) in glyphs where remainder.hasPrefix(glyph) {
                tokens.append(token)
                remainder = String(remainder.dropFirst(glyph.count))
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                matched = true
                break
            }
            if matched { continue }

            let lower = remainder.lowercased()
            let words = [
                "commandorcontrol", "cmdorctrl", "command", "control",
                "option", "shift", "super", "meta", "cmd", "ctrl", "alt", "opt",
            ]
            if let word = words.first(where: { lower.hasPrefix($0) }) {
                tokens.append(String(remainder.prefix(word.count)))
                remainder = String(remainder.dropFirst(word.count))
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                continue
            }
            tokens.append(remainder)
            break
        }
        return tokens.filter { !$0.isEmpty }
    }
}
