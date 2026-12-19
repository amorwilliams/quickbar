import Foundation

/// Unified confirmation copy for dangerous capabilities (item 78).
public enum DangerCopy {
    public enum Category: String, CaseIterable, Sendable {
        case files
        case shell
        case notify
        case network
        case clipboard
        case other
    }

    public struct Entry: Equatable, Sendable {
        public let category: Category
        public let title: String
        public let body: String
        public let confirmTitle: String
        public let cancelTitle: String

        public init(
            category: Category,
            title: String,
            body: String,
            confirmTitle: String,
            cancelTitle: String
        ) {
            self.category = category
            self.title = title
            self.body = body
            self.confirmTitle = confirmTitle
            self.cancelTitle = cancelTitle
        }
    }

    /// Request shown by NSAlert / pending-confirm UI.
    public struct Request: Equatable, Sendable {
        public let entry: Entry
        public let actionLabel: String?

        public init(entry: Entry, actionLabel: String? = nil) {
            self.entry = entry
            self.actionLabel = actionLabel
        }

        public var informativeText: String {
            let label = actionLabel?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            if label.isEmpty { return entry.body }
            return "「\(label)」\(entry.body)"
        }
    }

    public static let titleLimit = 24
    public static let bodyLimit = 80
    public static let confirmLimit = 8
    public static let cancelLimit = 4

    public static func entry(for category: Category) -> Entry {
        switch category {
        case .files:
            return Entry(
                category: .files,
                title: "允许改动文件？",
                body: "这项操作会写入或删除文件，确认后才会继续。",
                confirmTitle: "允许写入",
                cancelTitle: "取消"
            )
        case .shell:
            return Entry(
                category: .shell,
                title: "允许执行命令？",
                body: "这项操作会在本机执行 shell，确认后才会继续。",
                confirmTitle: "允许执行",
                cancelTitle: "取消"
            )
        case .notify:
            return Entry(
                category: .notify,
                title: "允许发送通知？",
                body: "这项操作会向你发送系统通知，确认后才会继续。",
                confirmTitle: "允许发送",
                cancelTitle: "取消"
            )
        case .network:
            return Entry(
                category: .network,
                title: "允许访问网络？",
                body: "这项操作会访问网络，确认后才会继续。",
                confirmTitle: "允许访问",
                cancelTitle: "取消"
            )
        case .clipboard:
            return Entry(
                category: .clipboard,
                title: "允许读取剪贴板？",
                body: "这项操作会读取剪贴板内容，确认后才会继续。",
                confirmTitle: "允许读取",
                cancelTitle: "取消"
            )
        case .other:
            return Entry(
                category: .other,
                title: "允许执行这项操作？",
                body: "这项操作可能影响本机状态，确认后才会继续。",
                confirmTitle: "允许继续",
                cancelTitle: "取消"
            )
        }
    }

    public static func entry(forCapabilityId capabilityId: String) -> Entry {
        entry(for: category(forCapabilityId: capabilityId))
    }

    public static func request(
        capabilityId: String,
        actionLabel: String? = nil
    ) -> Request {
        Request(entry: entry(forCapabilityId: capabilityId), actionLabel: actionLabel)
    }

    public static func request(
        toolId: String,
        actionId: String,
        permissions: [String] = [],
        actionLabel: String? = nil
    ) -> Request {
        Request(
            entry: entry(for: category(toolId: toolId, actionId: actionId, permissions: permissions)),
            actionLabel: actionLabel
        )
    }

    /// Unclassified ids fall back to `.other`.
    public static func category(forCapabilityId capabilityId: String) -> Category {
        let raw = capabilityId.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !raw.isEmpty else { return .other }
        let tokens = tokenize(raw)
        if matches(tokens, raw, any: fileNeedles) { return .files }
        if matches(tokens, raw, any: shellNeedles) { return .shell }
        if matches(tokens, raw, any: notifyNeedles) { return .notify }
        if matches(tokens, raw, any: networkNeedles) { return .network }
        if matches(tokens, raw, any: clipboardNeedles) { return .clipboard }
        return .other
    }

    public static func category(
        toolId: String,
        actionId: String,
        permissions: [String]
    ) -> Category {
        let permCats = permissions.compactMap { permissionCategory($0) }
        if permCats.contains(.shell) { return .shell }
        if permCats.contains(.files) { return .files }
        if permCats.contains(.network) { return .network }
        if permCats.contains(.clipboard) { return .clipboard }
        if permCats.contains(.notify) { return .notify }
        let combined = "\(toolId):\(actionId)"
        return category(forCapabilityId: combined)
    }

    public static func allEntries() -> [Entry] {
        Category.allCases.map { entry(for: $0) }
    }

    // MARK: - Classification

    private static let fileNeedles = [
        "write_file", "writefile", "delete_file", "deletefile", "fs.write", "fs.delete",
        "write", "delete", "unlink", "rm", "remove_file", "filesystem", "file.write", "file.delete",
    ]
    private static let shellNeedles = [
        "shell", "exec", "bash", "zsh", "command", "spawn", "run_command", "osascript",
    ]
    private static let notifyNeedles = [
        "notify", "notification", "usernotification",
    ]
    private static let networkNeedles = [
        "network", "http", "https", "fetch", "net.", "urlopen", "websocket",
    ]
    private static let clipboardNeedles = [
        "clipboard", "pasteboard", "pbpaste", "pbcopy",
    ]

    private static func tokenize(_ raw: String) -> [String] {
        raw.split { ch in
            !(ch.isLetter || ch.isNumber || ch == "." || ch == "_" || ch == "-")
        }.map(String.init)
    }

    private static func matches(_ tokens: [String], _ raw: String, any needles: [String]) -> Bool {
        for needle in needles {
            if raw == needle { return true }
            if tokens.contains(needle) { return true }
            if needle.hasSuffix(".") || needle.contains(".") {
                if raw.contains(needle) { return true }
            }
            if raw.hasSuffix(":\(needle)") || raw.contains(":\(needle):") || raw.contains(".\(needle)") {
                return true
            }
            if raw.contains(needle), needle.count >= 5 {
                return true
            }
        }
        return false
    }

    private static func permissionCategory(_ permission: String) -> Category? {
        let lower = permission.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !lower.isEmpty else { return nil }
        if lower == "allow-all" || lower == "allow_all" || lower.hasPrefix("run") || lower.contains("shell") {
            return .shell
        }
        if lower.hasPrefix("write") || lower.contains("write=") || lower.contains("delete") {
            return .files
        }
        if lower.hasPrefix("net") || lower.contains("network") || lower.contains("http") {
            return .network
        }
        if lower.contains("clipboard") || lower.contains("pasteboard") {
            return .clipboard
        }
        if lower.contains("notify") {
            return .notify
        }
        return nil
    }
}
