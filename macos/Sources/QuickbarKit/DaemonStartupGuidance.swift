import AppKit
import Foundation

/// User-facing guidance when the daemon fails to start or Splash models need
/// removable-volume / Files-and-Folders permission on macOS.
public enum DaemonStartupGuidance: Equatable, Sendable {
    public enum Kind: Equatable, Sendable {
        case daemonTimeout
        case daemonFailed
        case removableVolumeAccess
        case generic
    }

    public struct Message: Equatable, Sendable {
        public var kind: Kind
        public var title: String
        public var body: String
        /// Preferred System Settings deep link (may fall back at open time).
        public var settingsURLString: String
        public var showRetryDaemon: Bool
        public var showOpenSettings: Bool

        public init(
            kind: Kind,
            title: String,
            body: String,
            settingsURLString: String = Self.removableVolumesURLString,
            showRetryDaemon: Bool = true,
            showOpenSettings: Bool = true
        ) {
            self.kind = kind
            self.title = title
            self.body = body
            self.settingsURLString = settingsURLString
            self.showRetryDaemon = showRetryDaemon
            self.showOpenSettings = showOpenSettings
        }

        public static let removableVolumesURLString =
            "x-apple.systempreferences:com.apple.preference.security?Privacy_RemovableVolumes"
        public static let filesAndFoldersURLString =
            "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders"
    }

    /// Map daemon status / errors / model hints into actionable Chinese copy.
    public static func message(
        for status: DaemonStatus? = nil,
        error: Error? = nil,
        modelsHint: String? = nil
    ) -> Message? {
        if let hint = modelsHint, looksLikeRemovableVolumeIssue(hint) {
            return removableVolumeMessage(detail: hint)
        }
        if let error {
            let text = error.localizedDescription
            if looksLikeRemovableVolumeIssue(text) {
                return removableVolumeMessage(detail: text)
            }
            if isTimeoutError(text) || isNotRunning(error) {
                return Message(
                    kind: .daemonTimeout,
                    title: "Quickbar 后台服务启动超时",
                    body: """
                    后台 daemon 未在时限内就绪。若模型目录在可移除卷上，可能卡在系统权限确认。\
                    请打开「系统设置 → 隐私与安全性 → 文件与文件夹/可移除卷」允许 Quickbar，然后重试启动。
                    """
                )
            }
            return Message(
                kind: .daemonFailed,
                title: "Quickbar 后台服务启动失败",
                body: "无法启动 quickbar-daemon：\(text)。可尝试打开系统隐私设置（可移除卷）后重试。"
            )
        }
        if let status {
            switch status {
            case .failed(let reason):
                if looksLikeRemovableVolumeIssue(reason) {
                    return removableVolumeMessage(detail: reason)
                }
                if isTimeoutError(reason) {
                    return Message(
                        kind: .daemonTimeout,
                        title: "Quickbar 后台服务启动超时",
                        body: """
                        后台 daemon 未在时限内就绪（\(reason)）。若模型在可移除卷上，请先授权可移除卷访问，再点「重试启动 daemon」。
                        """
                    )
                }
                return Message(
                    kind: .daemonFailed,
                    title: "Quickbar 后台服务异常",
                    body: reason,
                    showOpenSettings: looksLikeRemovableVolumeIssue(reason)
                )
            case .stopped, .starting, .running, .reconnecting:
                return nil
            }
        }
        return nil
    }

    public static func looksLikeRemovableVolumeIssue(_ text: String) -> Bool {
        let lower = text.lowercased()
        return text.contains("可移除卷")
            || text.contains("可移动")
            || lower.contains("/volumes/")
            || lower.contains("removable")
            || text.contains("文件与文件夹")
    }

    public static func isTimeoutError(_ text: String) -> Bool {
        let lower = text.lowercased()
        return lower.contains("did not become ready")
            || lower.contains("timeout")
            || text.contains("超时")
            || lower.contains("not running")
    }

    private static func isNotRunning(_ error: Error) -> Bool {
        if let ipc = error as? IPCError {
            if case .notRunning = ipc { return true }
        }
        return isTimeoutError(error.localizedDescription)
    }

    private static func removableVolumeMessage(detail: String) -> Message {
        Message(
            kind: .removableVolumeAccess,
            title: "需要访问可移除卷",
            body: """
            Quickbar 需要访问可移除卷才能读取模型。\
            请打开「系统设置 → 隐私与安全性 → 文件与文件夹/可移除卷」允许 Quickbar，然后重试。

            \(detail)
            """
        )
    }

    /// Candidate System Settings URLs (first that `NSWorkspace` can open wins).
    public static func settingsURLCandidates(preferred: String? = nil) -> [URL] {
        var raw: [String] = []
        if let preferred, !preferred.isEmpty {
            raw.append(preferred)
        }
        raw.append(contentsOf: [
            Message.removableVolumesURLString,
            Message.filesAndFoldersURLString,
            "x-apple.systempreferences:com.apple.preference.security",
        ])
        var seen = Set<String>()
        return raw.compactMap { s in
            guard seen.insert(s).inserted else { return nil }
            return URL(string: s)
        }
    }

    @discardableResult
    public static func openPrivacySettings(preferred: String? = nil) -> Bool {
        let workspace = NSWorkspace.shared
        for url in settingsURLCandidates(preferred: preferred) {
            if workspace.open(url) {
                return true
            }
        }
        return false
    }
}
