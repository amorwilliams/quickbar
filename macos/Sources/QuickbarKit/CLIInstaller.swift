import Foundation

/// Detects and installs a `quickbar` command on PATH by linking the CLI that
/// ships inside the app bundle into `~/.local/bin/quickbar`.
public enum CLIInstaller {
    public struct Status: Equatable, Sendable {
        public let installed: Bool
        public let commandPath: String?
        public let targetPath: String
        public let bundledPath: String?

        public var summary: String {
            if let commandPath, installed {
                return "已安装 · \(commandPath)"
            }
            return "未安装（将链接到 \(targetPath)）"
        }
    }

    public struct InstallResult: Equatable, Sendable {
        public let ok: Bool
        public let message: String
        public let status: Status
    }

    public static func installDirectoryURL() -> URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".local", isDirectory: true)
            .appendingPathComponent("bin", isDirectory: true)
    }

    public static func targetURL() -> URL {
        installDirectoryURL().appendingPathComponent("quickbar")
    }

    /// Path to `quickbar-cli` inside the app bundle, with dev fallbacks.
    public static func bundledCLIPath() -> String? {
        let fm = FileManager.default
        var candidates: [String] = []

        let bundle = Bundle.main.bundleURL
        candidates.append(bundle.appendingPathComponent("Contents/MacOS/quickbar-cli").path)
        if let exe = Bundle.main.executableURL {
            let dir = exe.deletingLastPathComponent()
            candidates.append(dir.appendingPathComponent("quickbar-cli").path)
            var cur = dir
            for _ in 0..<6 {
                for rel in [
                    "rust/target/release/quickbar-cli", "rust/target/release/quickbar",
                    "rust/target/debug/quickbar-cli", "rust/target/debug/quickbar",
                    "target/release/quickbar-cli", "target/release/quickbar",
                    "target/debug/quickbar-cli", "target/debug/quickbar",
                ] {
                    candidates.append(cur.appendingPathComponent(rel).path)
                }
                let parent = cur.deletingLastPathComponent()
                if parent.path == cur.path { break }
                cur = parent
            }
        }
        let cwd = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
        for rel in [
            "rust/target/release/quickbar-cli", "rust/target/release/quickbar",
            "rust/target/debug/quickbar-cli", "rust/target/debug/quickbar",
            "target/debug/quickbar-cli", "target/debug/quickbar",
        ] {
            candidates.append(cwd.appendingPathComponent(rel).path)
        }

        for path in candidates where fm.isExecutableFile(atPath: path) {
            return path
        }
        return nil
    }

    private static func searchDirectories() -> [String] {
        let env = ProcessInfo.processInfo.environment["PATH"] ?? ""
        var dirs = env.split(separator: ":").map(String.init)
        // GUI apps launched by launchd get a minimal PATH; always probe the
        // usual user/Homebrew locations too.
        dirs.append(contentsOf: [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/usr/bin",
            installDirectoryURL().path,
        ])
        var seen = Set<String>()
        return dirs.filter { !$0.isEmpty && seen.insert($0).inserted }
    }

    public static func findCommandInPath() -> String? {
        let fm = FileManager.default
        for dir in searchDirectories() {
            let path = (dir as NSString).appendingPathComponent("quickbar")
            if fm.isExecutableFile(atPath: path) {
                return path
            }
        }
        return nil
    }

    public static func status() -> Status {
        let found = findCommandInPath()
        return Status(
            installed: found != nil,
            commandPath: found,
            targetPath: targetURL().path,
            bundledPath: bundledCLIPath()
        )
    }

    public static func install() -> InstallResult {
        let fm = FileManager.default
        let target = targetURL()
        guard let bundled = bundledCLIPath() else {
            return InstallResult(
                ok: false,
                message: "找不到内置的 quickbar-cli，请重新安装 Quickbar",
                status: status()
            )
        }
        do {
            try fm.createDirectory(at: installDirectoryURL(), withIntermediateDirectories: true)
            // Remove an existing symlink (possibly a stale link after moving the
            // app). Never silently overwrite a regular file owned by the user.
            if let dest = try? fm.destinationOfSymbolicLink(atPath: target.path) {
                if dest != bundled {
                    try fm.removeItem(at: target)
                }
            } else if fm.fileExists(atPath: target.path) {
                return InstallResult(
                    ok: false,
                    message: "\(target.path) 已存在且不是符号链接，请先手动移除后再试",
                    status: status()
                )
            }
            if !fm.fileExists(atPath: target.path) {
                try fm.createSymbolicLink(atPath: target.path, withDestinationPath: bundled)
            }
            let st = status()
            let message = st.installed
                ? "已安装命令行工具：\(target.path) → \(bundled)"
                : "已链接到 \(target.path)，但命令行未在 PATH 中找到；请把 ~/.local/bin 加入 PATH"
            return InstallResult(ok: true, message: message, status: st)
        } catch {
            return InstallResult(
                ok: false,
                message: "安装命令行工具失败：\(error.localizedDescription)",
                status: status()
            )
        }
    }
}
