import CryptoKit
import XCTest
@testable import QuickbarKit

final class UpdateVerifierTests: XCTestCase {
    func testSHA256KnownVector() throws {
        // echo -n "abc" | shasum -a 256
        let data = Data("abc".utf8)
        let hex = UpdateVerifier.sha256Hex(data)
        XCTAssertEqual(hex, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        try UpdateVerifier.verifySHA256(data: data, expectedHex: hex)
        XCTAssertThrowsError(try UpdateVerifier.verifySHA256(data: data, expectedHex: String(repeating: "0", count: 64)))
        XCTAssertThrowsError(try UpdateVerifier.verifySHA256(data: data, expectedHex: "dead"))
    }

    func testEd25519RoundTripAndFailures() throws {
        let priv = Curve25519.Signing.PrivateKey()
        let pubB64 = priv.publicKey.rawRepresentation.base64EncodedString()
        let data = Data("quickbar-update-payload".utf8)
        let sig = try priv.signature(for: data)
        let sigB64 = sig.base64EncodedString()

        try UpdateVerifier.verifyEd25519(data: data, signatureBase64: sigB64, publicKeyBase64: pubB64)

        var tampered = data
        tampered[0] ^= 0xFF
        XCTAssertThrowsError(try UpdateVerifier.verifyEd25519(data: tampered, signatureBase64: sigB64, publicKeyBase64: pubB64))

        let other = Curve25519.Signing.PrivateKey()
        XCTAssertThrowsError(try UpdateVerifier.verifyEd25519(
            data: data,
            signatureBase64: sigB64,
            publicKeyBase64: other.publicKey.rawRepresentation.base64EncodedString()
        ))

        XCTAssertThrowsError(try UpdateVerifier.verifyEd25519(
            data: data,
            signatureBase64: Data(sig.prefix(10)).base64EncodedString(),
            publicKeyBase64: pubB64
        ))
        XCTAssertThrowsError(try UpdateVerifier.verifyEd25519(
            data: data,
            signatureBase64: "%%%not-base64%%%",
            publicKeyBase64: pubB64
        ))
    }

    func testValidateAppBundleFixture() throws {
        let root = FileManager.default.temporaryDirectory
            .appendingPathComponent("qb-bundle-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: root) }

        let app = root.appendingPathComponent("Quickbar.app", isDirectory: true)
        let contents = app.appendingPathComponent("Contents", isDirectory: true)
        let macos = contents.appendingPathComponent("MacOS", isDirectory: true)
        try FileManager.default.createDirectory(at: macos, withIntermediateDirectories: true)

        let plist: [String: Any] = [
            "CFBundleIdentifier": "com.quickbar.desktop",
            "CFBundleShortVersionString": "0.6.0",
            "CFBundleVersion": "0.6.0",
        ]
        let plistData = try PropertyListSerialization.data(fromPropertyList: plist, format: .xml, options: 0)
        try plistData.write(to: contents.appendingPathComponent("Info.plist"))

        for name in ["Quickbar", "quickbar-daemon", "quickbar-cli", "quickbar-app"] {
            let path = macos.appendingPathComponent(name)
            try "#!/bin/sh\n".write(to: path, atomically: true, encoding: .utf8)
            try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: path.path)
        }

        try UpdateVerifier.validateAppBundle(at: app, expectedVersion: "0.6.0")

        XCTAssertThrowsError(try UpdateVerifier.validateAppBundle(at: app, expectedVersion: "9.9.9"))

        try FileManager.default.removeItem(at: macos.appendingPathComponent("quickbar-cli"))
        XCTAssertThrowsError(try UpdateVerifier.validateAppBundle(at: app, expectedVersion: "0.6.0"))
    }
}
