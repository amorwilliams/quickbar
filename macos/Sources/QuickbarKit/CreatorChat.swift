import Foundation

public struct CreatorChatLine: Equatable, Sendable {
    public enum Role: String, Sendable {
        case assistant
        case system
        case error
    }

    public var role: Role
    public var text: String

    public init(role: Role, text: String) {
        self.role = role
        self.text = text
    }
}

public enum CreatorChat {
    public static func eventsToChatLines(_ events: [CreatorEvent]) -> [CreatorChatLine] {
        var out: [CreatorChatLine] = []
        var assistant = ""
        var seenFiles = Set<String>()
        var lastSystem = ""

        func flushAssistant() {
            let t = assistant.trimmingCharacters(in: .whitespacesAndNewlines)
            if !t.isEmpty {
                out.append(.init(role: .assistant, text: t))
            }
            assistant = ""
        }

        func pushSystem(_ text: String) {
            let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !t.isEmpty, t != lastSystem else { return }
            flushAssistant()
            out.append(.init(role: .system, text: t))
            lastSystem = t
        }

        for ev in events {
            switch ev {
            case .status(let message):
                let msg = message.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !msg.isEmpty else { break }
                if msg.hasPrefix("启动 pi"), msg.contains("prompt=") {
                    pushSystem("开始生成…")
                } else {
                    pushSystem(msg)
                }
            case .log(let stream, let line):
                guard !line.isEmpty, !looksLikeRawJson(line) else { break }
                if stream == "assistant" {
                    assistant += line
                } else if stream == "stderr" {
                    flushAssistant()
                    out.append(.init(role: .error, text: line.trimmingCharacters(in: .whitespacesAndNewlines)))
                } else {
                    pushSystem(line)
                }
            case .toolCall(let name, _):
                pushSystem("正在\(toolLabel(name))…")
            case .fileWritten(let path):
                let trimmed = path.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !trimmed.isEmpty, trimmed != "prompt.md" else { break }
                let key = basename(trimmed)
                guard !seenFiles.contains(key) else { break }
                seenFiles.insert(key)
                pushSystem("已写入 \(key)")
            case .validation(let ok, _, _):
                pushSystem(ok ? "校验通过" : "校验失败")
            case .done(let summary):
                let s = summary.trimmingCharacters(in: .whitespacesAndNewlines)
                pushSystem(s.isEmpty ? "完成" : s)
            case .error(let message):
                flushAssistant()
                let msg = message.trimmingCharacters(in: .whitespacesAndNewlines)
                if !msg.isEmpty {
                    out.append(.init(role: .error, text: msg))
                }
            }
        }
        flushAssistant()
        return out
    }

    public static func uiPhase(for draft: CreatorDraftView?) -> CreatorUIPhase {
        guard let draft else { return .input }
        switch draft.phase {
        case .idle, .discarded:
            return .input
        case .running, .validating:
            return .running
        case .ready, .failed:
            return .result
        case .installed:
            return .done
        }
    }

    private static func looksLikeRawJson(_ s: String) -> Bool {
        let t = s.trimmingCharacters(in: .whitespacesAndNewlines)
        return (t.hasPrefix("{") && (t.contains("\"type\"") || t.contains("\"delta\"")))
            || (t.hasPrefix("[") && t.count > 2)
    }

    private static func basename(_ path: String) -> String {
        let p = path.replacingOccurrences(of: "\\", with: "/")
        if let i = p.lastIndex(of: "/") {
            return String(p[p.index(after: i)...])
        }
        return p
    }

    private static func toolLabel(_ name: String) -> String {
        switch name.lowercased() {
        case "write", "write_file": return "写入文件"
        case "edit", "apply_patch": return "编辑文件"
        case "read", "read_file": return "读取文件"
        default: return name
        }
    }
}

public enum CreatorUIPhase: String, Equatable, Sendable {
    case input
    case running
    case result
    case done
}
