import Foundation

/// Pure policy for deciding when a live daemon must be replaced.
public enum DaemonVersionPolicy: Sendable {
    public static let expectedProtocol = 2

    public enum Decision: Equatable, Sendable {
        case compatible
        /// App should stop the old daemon and launch the bundled binary.
        case needsRestart(reason: String)
    }

    /// Compare a ping payload to the running app version / expected IPC protocol.
    ///
    /// - Missing `version` is treated as a stale/legacy daemon → restart.
    /// - Protocol mismatch always restarts.
    /// - Matching version + protocol is compatible.
    public static func evaluate(
        ping: PingResult,
        appVersion: String,
        expectedProtocol: Int = expectedProtocol
    ) -> Decision {
        if let proto = ping.protocolVersion, proto != expectedProtocol {
            return .needsRestart(
                reason: "protocol \(proto) != expected \(expectedProtocol)"
            )
        }
        let trimmedApp = appVersion.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let raw = ping.version?.trimmingCharacters(in: .whitespacesAndNewlines),
              !raw.isEmpty
        else {
            return .needsRestart(reason: "missing daemon version")
        }
        if raw != trimmedApp {
            return .needsRestart(reason: "version \(raw) != app \(trimmedApp)")
        }
        return .compatible
    }
}
