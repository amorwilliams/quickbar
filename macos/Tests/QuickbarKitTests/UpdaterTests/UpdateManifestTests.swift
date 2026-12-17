import XCTest
@testable import QuickbarKit

final class UpdateManifestTests: XCTestCase {
    func testDecodeLegacyAndNew() throws {
        let legacy = """
        {
          "version": "0.5.0",
          "notes": "old",
          "pub_date": "2026-01-01T00:00:00Z",
          "platforms": {
            "darwin-aarch64": {
              "signature": "legacy-sig",
              "url": "https://example.com/Quickbar.app.tar.gz"
            }
          }
        }
        """.data(using: .utf8)!
        let m1 = try UpdateManifest.decode(from: legacy)
        XCTAssertEqual(m1.version, "0.5.0")
        let e1 = try m1.entry(forArch: "arm64")
        XCTAssertFalse(e1.supportsAutoUpdate)
        XCTAssertEqual(e1.signature, "legacy-sig")

        let m2 = try UpdateManifest.decode(from: """
        {
          "version": "0.6.0",
          "notes": "new",
          "pub_date": "2026-01-02T00:00:00Z",
          "platforms": {
            "darwin-aarch64": {
              "signature": "legacy",
              "url": "https://example.com/a.tar.gz",
              "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
              "signatureEd25519": "bbbb",
              "futureField": 1
            },
            "darwin-x86_64": {
              "signature": "legacy",
              "url": "https://example.com/a.tar.gz",
              "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
              "signatureEd25519": "bbbb"
            }
          },
          "unknownTop": true
        }
        """.data(using: .utf8)!)
        XCTAssertEqual(m2.version, "0.6.0")
        XCTAssertTrue(try m2.entry(forArch: "arm64").supportsAutoUpdate)
        XCTAssertEqual(UpdateManifest.platformKey(forArch: "x86_64"), "darwin-x86_64")
        XCTAssertEqual(UpdateManifest.platformKey(forArch: "aarch64"), "darwin-aarch64")
    }

    func testMissingPlatform() throws {
        let data = """
        {"version":"0.6.0","platforms":{"darwin-x86_64":{"url":"https://example.com/x"}}}
        """.data(using: .utf8)!
        let m = try UpdateManifest.decode(from: data)
        XCTAssertThrowsError(try m.entry(forArch: "arm64"))
    }

    func testBadJSON() {
        XCTAssertThrowsError(try UpdateManifest.decode(from: Data("not-json".utf8)))
    }
}
