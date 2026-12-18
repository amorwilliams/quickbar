import XCTest
@testable import QuickbarKit

final class DaemonVersionPolicyTests: XCTestCase {
    private func ping(
        version: String?,
        protocolVersion: Int? = 2,
        service: String = "quickbar"
    ) throws -> PingResult {
        var obj: [String: Any] = ["service": service]
        if let version { obj["version"] = version }
        if let protocolVersion { obj["protocol"] = protocolVersion }
        let data = try JSONSerialization.data(withJSONObject: obj)
        return try JSONDecoder().decode(PingResult.self, from: data)
    }

    func testMatchingVersionAndProtocolIsCompatible() throws {
        let p = try ping(version: "0.7.0", protocolVersion: 2)
        XCTAssertEqual(
            DaemonVersionPolicy.evaluate(ping: p, appVersion: "0.7.0"),
            .compatible
        )
    }

    func testVersionMismatchNeedsRestart() throws {
        let p = try ping(version: "0.6.0", protocolVersion: 2)
        let d = DaemonVersionPolicy.evaluate(ping: p, appVersion: "0.7.0")
        guard case .needsRestart(let reason) = d else {
            return XCTFail("expected needsRestart, got \(d)")
        }
        XCTAssertTrue(reason.contains("0.6.0"))
        XCTAssertTrue(reason.contains("0.7.0"))
    }

    func testProtocolMismatchNeedsRestart() throws {
        let p = try ping(version: "0.7.0", protocolVersion: 1)
        let d = DaemonVersionPolicy.evaluate(ping: p, appVersion: "0.7.0")
        guard case .needsRestart(let reason) = d else {
            return XCTFail("expected needsRestart, got \(d)")
        }
        XCTAssertTrue(reason.contains("protocol"))
    }

    func testMissingVersionNeedsRestart() throws {
        let p = try ping(version: nil, protocolVersion: 2)
        let d = DaemonVersionPolicy.evaluate(ping: p, appVersion: "0.7.0")
        guard case .needsRestart(let reason) = d else {
            return XCTFail("expected needsRestart, got \(d)")
        }
        XCTAssertTrue(reason.contains("missing"))
    }

    func testEmptyVersionNeedsRestart() throws {
        let p = try ping(version: "   ", protocolVersion: 2)
        XCTAssertEqual(
            DaemonVersionPolicy.evaluate(ping: p, appVersion: "0.7.0"),
            .needsRestart(reason: "missing daemon version")
        )
    }
}
