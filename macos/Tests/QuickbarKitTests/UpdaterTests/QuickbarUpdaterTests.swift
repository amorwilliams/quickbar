import CryptoKit
import Foundation
import XCTest
@testable import QuickbarKit

private final class MockHTTP: UpdateHTTPClient, @unchecked Sendable {
    var getHandler: ((URL) throws -> (Data, HTTPURLResponse))?
    var downloadHandler: ((URL, URL) throws -> Void)?

    func get(url: URL) async throws -> (Data, HTTPURLResponse) {
        try getHandler!(url)
    }

    func download(url: URL, to destination: URL) async throws {
        try downloadHandler!(url, destination)
    }
}

final class QuickbarUpdaterTests: XCTestCase {
    private func makeResponse(status: Int, url: URL = URL(string: "https://example.com/latest.json")!) -> HTTPURLResponse {
        HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1", headerFields: nil)!
    }

    private func modernManifestJSON(
        version: String = "0.6.1",
        sha: String,
        sig: String,
        url: String = "https://example.com/Quickbar.app.tar.gz"
    ) -> Data {
        """
        {
          "version": "\(version)",
          "notes": "test",
          "pub_date": "2026-01-01T00:00:00Z",
          "platforms": {
            "darwin-aarch64": {
              "signature": "legacy",
              "url": "\(url)",
              "sha256": "\(sha)",
              "signatureEd25519": "\(sig)"
            },
            "darwin-x86_64": {
              "signature": "legacy",
              "url": "\(url)",
              "sha256": "\(sha)",
              "signatureEd25519": "\(sig)"
            }
          }
        }
        """.data(using: .utf8)!
    }

    func testUpToDate() async throws {
        let http = MockHTTP()
        let sha = String(repeating: "a", count: 64)
        let sig = Data(repeating: 1, count: 64).base64EncodedString()
        http.getHandler = { [self] url in
            (modernManifestJSON(version: "0.6.0", sha: sha, sig: sig), makeResponse(status: 200, url: url))
        }
        let updater = QuickbarUpdater(
            configuration: .init(currentVersion: "0.6.0", allowInsecureLocalURLs: true),
            http: http
        )
        let result = try await updater.check()
        guard case .upToDate(let v) = result else {
            return XCTFail("expected upToDate")
        }
        XCTAssertEqual(v, "0.6.0")
    }

    func testAvailable() async throws {
        let http = MockHTTP()
        let sha = String(repeating: "b", count: 64)
        let sig = Data(repeating: 2, count: 64).base64EncodedString()
        http.getHandler = { [self] url in
            (modernManifestJSON(version: "0.7.0", sha: sha, sig: sig), makeResponse(status: 200, url: url))
        }
        let updater = QuickbarUpdater(
            configuration: .init(currentVersion: "0.6.0", allowInsecureLocalURLs: true),
            http: http
        )
        let result = try await updater.check()
        guard case .available(let info) = result else {
            return XCTFail("expected available")
        }
        XCTAssertEqual(info.version, "0.7.0")
        XCTAssertEqual(info.sha256, sha)
    }

    func testNetworkAndHTTPErrors() async {
        let http = MockHTTP()
        http.getHandler = { _ in throw URLError(.notConnectedToInternet) }
        let updater = QuickbarUpdater(
            configuration: .init(currentVersion: "0.6.0"),
            http: http
        )
        do {
            _ = try await updater.check()
            XCTFail("expected throw")
        } catch let error as QuickbarUpdateError {
            if case .network = error {} else { XCTFail("\(error)") }
        } catch {
            XCTFail("\(error)")
        }

        http.getHandler = { [self] url in (Data(), makeResponse(status: 500, url: url)) }
        do {
            _ = try await updater.check()
            XCTFail("expected throw")
        } catch let error as QuickbarUpdateError {
            XCTAssertEqual(error, .httpStatus(500))
        } catch {
            XCTFail("\(error)")
        }
    }

    func testBadJSONAndMissingSignatures() async throws {
        let http = MockHTTP()
        http.getHandler = { [self] url in
            (Data("{bad".utf8), makeResponse(status: 200, url: url))
        }
        let updater = QuickbarUpdater(configuration: .init(currentVersion: "0.6.0"), http: http)
        do {
            _ = try await updater.check()
            XCTFail("expected decode failure")
        } catch let error as QuickbarUpdateError {
            if case .decodeFailed = error {} else { XCTFail("\(error)") }
        }

        let legacy = """
        {"version":"0.9.0","platforms":{"darwin-aarch64":{"signature":"x","url":"https://example.com/a"},"darwin-x86_64":{"signature":"x","url":"https://example.com/a"}}}
        """.data(using: .utf8)!
        http.getHandler = { [self] url in (legacy, makeResponse(status: 200, url: url)) }
        do {
            _ = try await updater.check()
            XCTFail("expected unsupported")
        } catch let error as QuickbarUpdateError {
            if case .unsupportedManifest = error {} else { XCTFail("\(error)") }
        }
    }

    func testDownloadChecksumAndSignatureFailure() async throws {
        let priv = Curve25519.Signing.PrivateKey()
        let pub = priv.publicKey.rawRepresentation.base64EncodedString()
        let payload = Data("hello-tarball".utf8)
        let goodSig = try priv.signature(for: payload).base64EncodedString()
        let goodSHA = UpdateVerifier.sha256Hex(payload)

        let http = MockHTTP()
        http.getHandler = { [self] url in
            (modernManifestJSON(version: "0.6.1", sha: goodSHA, sig: goodSig), makeResponse(status: 200, url: url))
        }
        http.downloadHandler = { _, dest in
            try payload.write(to: dest)
        }

        // Wrong public key → signature invalid before extract
        let updaterBadKey = QuickbarUpdater(
            configuration: .init(
                publicKeyBase64: Curve25519.Signing.PrivateKey().publicKey.rawRepresentation.base64EncodedString(),
                currentVersion: "0.6.0",
                allowInsecureLocalURLs: true
            ),
            http: http,
            processRunner: { _, _ in (0, "", "") }
        )
        let info: UpdateInfo
        do {
            // Fix public key for check, then swap for download test
            let updaterCheck = QuickbarUpdater(
                configuration: .init(publicKeyBase64: pub, currentVersion: "0.6.0", allowInsecureLocalURLs: true),
                http: http
            )
            guard case .available(let i) = try await updaterCheck.check() else {
                return XCTFail("expected available")
            }
            info = i
        }

        do {
            _ = try await updaterBadKey.downloadAndPrepare(info)
            XCTFail("expected signature failure")
        } catch let error as QuickbarUpdateError {
            if case .signatureInvalid = error {} else { XCTFail("\(error)") }
        }

        // Checksum mismatch
        http.downloadHandler = { _, dest in
            try Data("other".utf8).write(to: dest)
        }
        let updaterGood = QuickbarUpdater(
            configuration: .init(publicKeyBase64: pub, currentVersion: "0.6.0", allowInsecureLocalURLs: true),
            http: http,
            processRunner: { _, _ in (0, "", "") }
        )
        do {
            _ = try await updaterGood.downloadAndPrepare(info)
            XCTFail("expected checksum or signature failure")
        } catch let error as QuickbarUpdateError {
            switch error {
            case .signatureInvalid, .checksumMismatch:
                break
            default:
                XCTFail("\(error)")
            }
        }
        _ = goodSHA
    }

    func testInstallerTargetValidationAndHelperScript() throws {
        XCTAssertThrowsError(try UpdateInstaller.validateInstallTarget(URL(fileURLWithPath: "/tmp/not-an-app")))
        XCTAssertThrowsError(try UpdateInstaller.validateInstallTarget(
            URL(fileURLWithPath: "/AppTranslocation/xyz/Quickbar.app")
        ))

        let script = UpdateInstaller.makeHelperScript()
        XCTAssertTrue(script.contains("codesign --verify"))
        XCTAssertTrue(script.contains("ditto"))
        XCTAssertTrue(script.contains("xattr -dr com.apple.quarantine"))
        XCTAssertTrue(script.contains("rollback"))
        XCTAssertTrue(script.contains("/usr/bin/open"))
    }

    func testErrorChineseMessages() {
        XCTAssertTrue(QuickbarUpdateError.translocated.chineseMessage.contains("Translocation")
            || QuickbarUpdateError.translocated.chineseMessage.contains("临时"))
        XCTAssertTrue(QuickbarUpdateError.checksumMismatch.chineseMessage.contains("校验"))
        XCTAssertTrue(QuickbarUpdateError.permissionDenied("/Applications").chineseMessage.contains("权限"))
    }

    func testConfigFromEnvironment() {
        let cfg = QuickbarUpdater.Configuration.fromEnvironment(
            env: [
                "QUICKBAR_UPDATE_URL": "http://127.0.0.1:9/latest.json",
                "QUICKBAR_UPDATE_DEV": "1",
                "QUICKBAR_UPDATE_PUBLIC_KEY": "dGVzdA==",
            ],
            currentVersion: "0.6.0"
        )
        XCTAssertEqual(cfg.latestURL.absoluteString, "http://127.0.0.1:9/latest.json")
        XCTAssertEqual(cfg.publicKeyBase64, "dGVzdA==")
        XCTAssertTrue(cfg.allowInsecureLocalURLs)

        let prod = QuickbarUpdater.Configuration.fromEnvironment(
            env: ["QUICKBAR_UPDATE_PUBLIC_KEY": "should-ignore"],
            currentVersion: "0.6.0"
        )
        XCTAssertEqual(prod.publicKeyBase64, UpdaterPublicKey.base64)
    }
}
