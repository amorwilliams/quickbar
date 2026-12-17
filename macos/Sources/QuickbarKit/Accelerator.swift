import Foundation

#if canImport(Carbon)
import Carbon
#endif

/// Parsed global hotkey accelerator (Tauri-style strings).
public struct Accelerator: Equatable, Sendable {
    public var keyCode: UInt32
    public var carbonModifiers: UInt32
    public var display: String
    public var raw: String

    public init(keyCode: UInt32, carbonModifiers: UInt32, display: String, raw: String) {
        self.keyCode = keyCode
        self.carbonModifiers = carbonModifiers
        self.display = display
        self.raw = raw
    }

    public static let defaultPanel = "CommandOrControl+Shift+Space"
    public static let defaultCreator = "CommandOrControl+Shift+K"

    public static func parse(_ raw: String) throws -> Accelerator {
        let parts = raw
            .split(separator: "+")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        guard let keyPart = parts.last else {
            throw ParseError.empty
        }

        var mods: UInt32 = 0
        for part in parts.dropLast() {
            switch part.lowercased() {
            case "commandorcontrol", "cmdorctrl", "cmd", "command", "super", "meta":
                mods |= UInt32(cmdKey)
            case "control", "ctrl":
                mods |= UInt32(controlKey)
            case "shift":
                mods |= UInt32(shiftKey)
            case "alt", "option", "opt":
                mods |= UInt32(optionKey)
            default:
                throw ParseError.unknownModifier(part)
            }
        }

        let keyCode = try keyCode(for: keyPart)
        let display = parts.map { pretty($0) }.joined(separator: "+")
        return Accelerator(keyCode: keyCode, carbonModifiers: mods, display: display, raw: raw)
    }

    public enum ParseError: Error, Equatable, LocalizedError {
        case empty
        case unknownModifier(String)
        case unknownKey(String)

        public var errorDescription: String? {
            switch self {
            case .empty: return "empty accelerator"
            case .unknownModifier(let m): return "unknown modifier: \(m)"
            case .unknownKey(let k): return "unknown key: \(k)"
            }
        }
    }

    private static func pretty(_ part: String) -> String {
        switch part.lowercased() {
        case "commandorcontrol", "cmdorctrl": return "Cmd"
        case "command", "cmd", "super", "meta": return "⌘"
        case "control", "ctrl": return "Ctrl"
        case "shift": return "⇧"
        case "alt", "option", "opt": return "⌥"
        case "space": return "Space"
        default: return part.uppercased()
        }
    }

    private static func keyCode(for raw: String) throws -> UInt32 {
        let s = raw.lowercased()
        let named: [String: Int] = [
            "space": kVK_Space,
            "tab": kVK_Tab,
            "return": kVK_Return,
            "enter": kVK_Return,
            "escape": kVK_Escape,
            "esc": kVK_Escape,
            "delete": kVK_Delete,
            "backspace": kVK_Delete,
            "up": kVK_UpArrow,
            "down": kVK_DownArrow,
            "left": kVK_LeftArrow,
            "right": kVK_RightArrow,
            "a": kVK_ANSI_A, "b": kVK_ANSI_B, "c": kVK_ANSI_C, "d": kVK_ANSI_D,
            "e": kVK_ANSI_E, "f": kVK_ANSI_F, "g": kVK_ANSI_G, "h": kVK_ANSI_H,
            "i": kVK_ANSI_I, "j": kVK_ANSI_J, "k": kVK_ANSI_K, "l": kVK_ANSI_L,
            "m": kVK_ANSI_M, "n": kVK_ANSI_N, "o": kVK_ANSI_O, "p": kVK_ANSI_P,
            "q": kVK_ANSI_Q, "r": kVK_ANSI_R, "s": kVK_ANSI_S, "t": kVK_ANSI_T,
            "u": kVK_ANSI_U, "v": kVK_ANSI_V, "w": kVK_ANSI_W, "x": kVK_ANSI_X,
            "y": kVK_ANSI_Y, "z": kVK_ANSI_Z,
            "0": kVK_ANSI_0, "1": kVK_ANSI_1, "2": kVK_ANSI_2, "3": kVK_ANSI_3,
            "4": kVK_ANSI_4, "5": kVK_ANSI_5, "6": kVK_ANSI_6, "7": kVK_ANSI_7,
            "8": kVK_ANSI_8, "9": kVK_ANSI_9,
            "`": kVK_ANSI_Grave,
            "-": kVK_ANSI_Minus,
            "=": kVK_ANSI_Equal,
            "[": kVK_ANSI_LeftBracket,
            "]": kVK_ANSI_RightBracket,
            "\\": kVK_ANSI_Backslash,
            ";": kVK_ANSI_Semicolon,
            "'": kVK_ANSI_Quote,
            ",": kVK_ANSI_Comma,
            ".": kVK_ANSI_Period,
            "/": kVK_ANSI_Slash,
        ]
        guard let code = named[s] else {
            throw ParseError.unknownKey(raw)
        }
        return UInt32(code)
    }
}
