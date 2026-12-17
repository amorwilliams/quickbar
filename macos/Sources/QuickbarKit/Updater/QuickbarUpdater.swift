import Foundation

public enum UpdateCheckResult: Equatable, Sendable {
    case upToDate(current: String)
    case available(UpdateInfo)
}

public protocol UpdateHTTPClient: Sendable {
    func get(url: URL) async throws -> (Data, HTTPURLResponse)
    func download(url: URL, to destination: URL) async throws
}

public struct URLSessionUpdateHTTPClient: UpdateHTTPClient {
    public let session: URLSession

    public init(session: URLSession = URLSessionUpdateHTTPClient.makeEphemeralSession()) {
        self.session = session
    }

    public static func makeEphemeralSession(timeout: TimeInterval = 15) -> URLSession {
        let config = URLSessionConfiguration.ephemeral
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        config.timeoutIntervalForRequest = timeout
        config.timeoutIntervalForResource = max(timeout * 4, 60)
        return URLSession(configuration: config)
    }

    public func get(url: URL) async throws -> (Data, HTTPURLResponse) {
        var request = URLRequest(url: url)
        request.cachePolicy = .reloadIgnoringLocalCacheData
        let (data, response) = try await session.data(for: request)
        guard let http = response as? HTTPURLResponse else {
            throw QuickbarUpdateError.network("无效响应")
        }
        return (data, http)
    }

    public func download(url: URL, to destination: URL) async throws {
        var request = URLRequest(url: url)
        request.cachePolicy = .reloadIgnoringLocalCacheData
        let (tempURL, response) = try await session.download(for: request)
        guard let http = response as? HTTPURLResponse else {
            throw QuickbarUpdateError.network("无效下载响应")
        }
        guard (200..<300).contains(http.statusCode) else {
            throw QuickbarUpdateError.httpStatus(http.statusCode)
        }
        let fm = FileManager.default
        if fm.fileExists(atPath: destination.path) {
            try fm.removeItem(at: destination)
        }
        try fm.moveItem(at: tempURL, to: destination)
    }
}

public final class QuickbarUpdater: @unchecked Sendable {
    public struct Configuration: Sendable {
        public var latestURL: URL
        public var publicKeyBase64: String
        public var currentVersion: String
        public var bundleId: String
        public var arch: String
        public var allowInsecureLocalURLs: Bool

        public init(
            latestURL: URL = URL(string: "https://github.com/amorwilliams/quickbar/releases/latest/download/latest.json")!,
            publicKeyBase64: String = UpdaterPublicKey.base64,
            currentVersion: String = AppVersion.current(),
            bundleId: String = "com.quickbar.desktop",
            arch: String = QuickbarUpdater.hostArch(),
            allowInsecureLocalURLs: Bool = false
        ) {
            self.latestURL = latestURL
            self.publicKeyBase64 = publicKeyBase64
            self.currentVersion = currentVersion
            self.bundleId = bundleId
            self.arch = arch
            self.allowInsecureLocalURLs = allowInsecureLocalURLs
        }

        /// Production defaults with optional env overrides for local testing.
        public static func fromEnvironment(
            env: [String: String] = ProcessInfo.processInfo.environment,
            currentVersion: String = AppVersion.current()
        ) -> Configuration {
            var config = Configuration(currentVersion: currentVersion)
            if let raw = env["QUICKBAR_UPDATE_URL"], let url = URL(string: raw), !raw.isEmpty {
                config.latestURL = url
                if url.scheme == "http" || url.scheme == "file" {
                    config.allowInsecureLocalURLs = true
                }
            }
            if env["QUICKBAR_UPDATE_DEV"] == "1",
               let key = env["QUICKBAR_UPDATE_PUBLIC_KEY"], !key.isEmpty {
                config.publicKeyBase64 = key
            }
            return config
        }
    }

    public let configuration: Configuration
    public let http: any UpdateHTTPClient
    public var processRunner: UpdateVerifier.ProcessRunner

    public init(
        configuration: Configuration = .fromEnvironment(),
        http: any UpdateHTTPClient = URLSessionUpdateHTTPClient(),
        processRunner: @escaping UpdateVerifier.ProcessRunner = UpdateVerifier.defaultRunner
    ) {
        self.configuration = configuration
        self.http = http
        self.processRunner = processRunner
    }

    public static func hostArch() -> String {
        #if arch(arm64)
        return "arm64"
        #else
        return "x86_64"
        #endif
    }

    public func check() async throws -> UpdateCheckResult {
        let data: Data
        let response: HTTPURLResponse
        do {
            (data, response) = try await http.get(url: configuration.latestURL)
        } catch let error as QuickbarUpdateError {
            throw error
        } catch {
            throw QuickbarUpdateError.network(error.localizedDescription)
        }
        guard (200..<300).contains(response.statusCode) else {
            throw QuickbarUpdateError.httpStatus(response.statusCode)
        }

        let manifest = try UpdateManifest.decode(from: data)
        let current = try SemVer.parse(configuration.currentVersion)
        let latest = try SemVer.parse(manifest.version)
        if latest == current {
            return .upToDate(current: configuration.currentVersion)
        }
        if latest < current {
            throw QuickbarUpdateError.notNewer(current: configuration.currentVersion, latest: manifest.version)
        }

        let entry = try manifest.entry(forArch: configuration.arch)
        guard entry.supportsAutoUpdate,
              let sha = entry.sha256, let sig = entry.signatureEd25519
        else {
            throw QuickbarUpdateError.unsupportedManifest(
                "该发布不支持自动更新签名（缺少 sha256 / signatureEd25519）。请手动下载 DMG。"
            )
        }
        guard let url = URL(string: entry.url) else {
            throw QuickbarUpdateError.decodeFailed("无效下载 URL")
        }
        try assertAllowedDownloadURL(url)

        let info = UpdateInfo(
            version: manifest.version,
            notes: manifest.notes,
            url: url,
            sha256: sha,
            signatureEd25519: sig,
            currentVersion: configuration.currentVersion
        )
        return .available(info)
    }

    public func downloadAndPrepare(_ info: UpdateInfo) async throws -> PreparedUpdate {
        try assertAllowedDownloadURL(info.url)

        let fm = FileManager.default
        let work = fm.temporaryDirectory.appendingPathComponent("quickbar-update-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: work, withIntermediateDirectories: true)
        let tarball = work.appendingPathComponent("Quickbar.app.tar.gz")
        let extractDir = work.appendingPathComponent("extract", isDirectory: true)
        try fm.createDirectory(at: extractDir, withIntermediateDirectories: true)

        do {
            try await http.download(url: info.url, to: tarball)
            let data = try Data(contentsOf: tarball)
            try UpdateVerifier.verifyEd25519(
                data: data,
                signatureBase64: info.signatureEd25519,
                publicKeyBase64: configuration.publicKeyBase64
            )
            try UpdateVerifier.verifySHA256(data: data, expectedHex: info.sha256)

            let extractResult = try processRunner("/usr/bin/tar", [
                "-xzf", tarball.path, "-C", extractDir.path,
            ])
            guard extractResult.exitCode == 0 else {
                throw QuickbarUpdateError.extractFailed(
                    extractResult.stderr.isEmpty ? "tar exit \(extractResult.exitCode)" : extractResult.stderr
                )
            }

            let staged = try findSingleApp(in: extractDir)
            try UpdateVerifier.validateAppBundle(
                at: staged,
                expectedVersion: info.version,
                bundleId: configuration.bundleId
            )
            try UpdateVerifier.verifyCodesign(at: staged, runner: processRunner)

            return PreparedUpdate(
                stagedAppURL: staged,
                version: info.version,
                notes: info.notes,
                workDirectory: work
            )
        } catch {
            try? fm.removeItem(at: work)
            throw error
        }
    }

    private func assertAllowedDownloadURL(_ url: URL) throws {
        let scheme = (url.scheme ?? "").lowercased()
        if scheme == "https" { return }
        if configuration.allowInsecureLocalURLs, scheme == "http" || scheme == "file" {
            return
        }
        throw QuickbarUpdateError.insecureDownloadURL(url.absoluteString)
    }

    private func findSingleApp(in directory: URL) throws -> URL {
        let fm = FileManager.default
        let contents = try fm.contentsOfDirectory(
            at: directory,
            includingPropertiesForKeys: [.isSymbolicLinkKey],
            options: [.skipsHiddenFiles]
        )
        let apps = contents.filter { $0.pathExtension == "app" }
        guard apps.count == 1, let app = apps.first else {
            throw QuickbarUpdateError.extractFailed("解压后应有且仅有一个 Quickbar.app")
        }
        // Reject escaping symlinks at top level
        let values = try app.resourceValues(forKeys: [.isSymbolicLinkKey])
        if values.isSymbolicLink == true {
            throw QuickbarUpdateError.extractFailed("拒绝符号链接形式的 .app")
        }
        guard app.lastPathComponent == "Quickbar.app" else {
            throw QuickbarUpdateError.extractFailed("顶层应用名应为 Quickbar.app")
        }
        return app
    }
}
