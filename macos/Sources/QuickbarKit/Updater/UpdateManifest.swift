import Foundation

public struct UpdateManifest: Decodable, Equatable, Sendable {
    public let version: String
    public let notes: String?
    public let pubDate: String?
    public let platforms: [String: PlatformEntry]

    public struct PlatformEntry: Decodable, Equatable, Sendable {
        public let signature: String?
        public let url: String
        public let sha256: String?
        public let signatureEd25519: String?

        public init(
            signature: String? = nil,
            url: String,
            sha256: String? = nil,
            signatureEd25519: String? = nil
        ) {
            self.signature = signature
            self.url = url
            self.sha256 = sha256
            self.signatureEd25519 = signatureEd25519
        }

        public var supportsAutoUpdate: Bool {
            guard let sha256, !sha256.isEmpty,
                  let signatureEd25519, !signatureEd25519.isEmpty
            else { return false }
            return true
        }
    }

    enum CodingKeys: String, CodingKey {
        case version, notes, platforms
        case pubDate = "pub_date"
    }

    public init(version: String, notes: String?, pubDate: String?, platforms: [String: PlatformEntry]) {
        self.version = version
        self.notes = notes
        self.pubDate = pubDate
        self.platforms = platforms
    }

    public static func decode(from data: Data) throws -> UpdateManifest {
        do {
            return try JSONDecoder().decode(UpdateManifest.self, from: data)
        } catch {
            throw QuickbarUpdateError.decodeFailed(error.localizedDescription)
        }
    }

    public static func platformKey(forArch arch: String) -> String {
        let normalized = arch.lowercased()
        if normalized == "arm64" || normalized == "aarch64" {
            return "darwin-aarch64"
        }
        return "darwin-x86_64"
    }

    public func entry(forArch arch: String) throws -> PlatformEntry {
        let key = Self.platformKey(forArch: arch)
        guard let entry = platforms[key] else {
            throw QuickbarUpdateError.missingPlatform(key)
        }
        guard !entry.url.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw QuickbarUpdateError.missingPlatform(key)
        }
        return entry
    }
}

public struct UpdateInfo: Equatable, Sendable {
    public let version: String
    public let notes: String?
    public let url: URL
    public let sha256: String
    public let signatureEd25519: String
    public let currentVersion: String

    public init(
        version: String,
        notes: String?,
        url: URL,
        sha256: String,
        signatureEd25519: String,
        currentVersion: String
    ) {
        self.version = version
        self.notes = notes
        self.url = url
        self.sha256 = sha256
        self.signatureEd25519 = signatureEd25519
        self.currentVersion = currentVersion
    }
}

public struct PreparedUpdate: Equatable, Sendable {
    public let stagedAppURL: URL
    public let version: String
    public let notes: String?
    public let workDirectory: URL

    public init(stagedAppURL: URL, version: String, notes: String?, workDirectory: URL) {
        self.stagedAppURL = stagedAppURL
        self.version = version
        self.notes = notes
        self.workDirectory = workDirectory
    }
}
