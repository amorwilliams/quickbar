import XCTest
@testable import QuickbarKit

final class AutomationTimeoutLogicTests: XCTestCase {
    func testDefaultAndClampBounds() {
        XCTAssertEqual(AutomationTimeoutLogic.resolved(stored: nil), 600)
        XCTAssertEqual(AutomationTimeoutLogic.clamp(5), 30)
        XCTAssertEqual(AutomationTimeoutLogic.clamp(30), 30)
        XCTAssertEqual(AutomationTimeoutLogic.clamp(600), 600)
        XCTAssertEqual(AutomationTimeoutLogic.clamp(3600), 3600)
        XCTAssertEqual(AutomationTimeoutLogic.clamp(9999), 3600)
    }

    func testBlurClampNotesAndInvalidReject() {
        XCTAssertEqual(AutomationTimeoutLogic.commit(text: "600"), .save(600))
        XCTAssertEqual(
            AutomationTimeoutLogic.commit(text: "5"),
            .clamp(30, note: "已调整为 30 秒（最小）")
        )
        XCTAssertEqual(
            AutomationTimeoutLogic.commit(text: "4000"),
            .clamp(3600, note: "已调整为 3600 秒（最大）")
        )
        XCTAssertEqual(
            AutomationTimeoutLogic.commit(text: "abc"),
            .reject(note: AutomationTimeoutLogic.invalidMessage)
        )
        XCTAssertEqual(
            AutomationTimeoutLogic.commit(text: ""),
            .reject(note: AutomationTimeoutLogic.invalidMessage)
        )
        XCTAssertEqual(
            AutomationTimeoutLogic.commit(text: "12.5"),
            .reject(note: AutomationTimeoutLogic.invalidMessage)
        )
        XCTAssertNil(AutomationTimeoutLogic.valueToWrite(.reject(note: "x")))
        XCTAssertEqual(AutomationTimeoutLogic.valueToWrite(.clamp(30, note: "n")), 30)
    }

    func testWriteSkipsInvalidAndPersistsClampedValue() throws {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("quickbar-timeout-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let url = dir.appendingPathComponent("preferences.json")
        try #"{"version":1,"theme":"dark"}"#.data(using: .utf8)!.write(to: url)

        XCTAssertEqual(AutomationTimeoutLogic.loadResolved(fromFile: url), 600)

        let invalid = AutomationTimeoutLogic.commit(text: "nope")
        XCTAssertNil(AutomationTimeoutLogic.valueToWrite(invalid))
        let before = try String(contentsOf: url, encoding: .utf8)
        XCTAssertFalse(before.contains("automation_timeout_secs"))

        let commit = AutomationTimeoutLogic.commit(text: "5")
        let secs = try XCTUnwrap(AutomationTimeoutLogic.valueToWrite(commit))
        XCTAssertEqual(try AutomationTimeoutLogic.write(secs: secs, toFile: url), 30)
        XCTAssertEqual(AutomationTimeoutLogic.loadResolved(fromFile: url), 30)
        let saved = try JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any]
        XCTAssertEqual(saved?["theme"] as? String, "dark")
        XCTAssertEqual(AutomationTimeoutLogic.readStored(from: saved ?? [:]), 30)
    }
}
