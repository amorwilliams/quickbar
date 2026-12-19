import XCTest
@testable import QuickbarKit

final class DangerCopyTests: XCTestCase {
    func testEachCategoryHasFourNonEmptyFieldsWithinLimits() {
        for category in DangerCopy.Category.allCases {
            let entry = DangerCopy.entry(for: category)
            XCTAssertEqual(entry.category, category)
            XCTAssertFalse(entry.title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, "\(category) title")
            XCTAssertFalse(entry.body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, "\(category) body")
            XCTAssertFalse(entry.confirmTitle.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, "\(category) confirm")
            XCTAssertFalse(entry.cancelTitle.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, "\(category) cancel")
            XCTAssertLessThanOrEqual(entry.title.count, DangerCopy.titleLimit, "\(category) title too long")
            XCTAssertLessThanOrEqual(entry.body.count, DangerCopy.bodyLimit, "\(category) body too long")
            XCTAssertLessThanOrEqual(entry.confirmTitle.count, DangerCopy.confirmLimit, "\(category) confirm too long")
            XCTAssertLessThanOrEqual(entry.cancelTitle.count, DangerCopy.cancelLimit, "\(category) cancel too long")
            XCTAssertNotEqual(entry.confirmTitle, "确认", "\(category) confirm must be specific")
        }
        XCTAssertEqual(DangerCopy.entry(for: .files).confirmTitle, "允许写入")
        XCTAssertEqual(DangerCopy.entry(for: .shell).confirmTitle, "允许执行")
    }

    func testUnclassifiedCapabilityFallsBackToOther() {
        XCTAssertEqual(DangerCopy.category(forCapabilityId: "model-status"), .other)
        XCTAssertEqual(DangerCopy.category(forCapabilityId: "history"), .other)
        XCTAssertEqual(DangerCopy.category(forCapabilityId: ""), .other)
        XCTAssertEqual(DangerCopy.category(forCapabilityId: "unknown.capability"), .other)
        XCTAssertEqual(DangerCopy.entry(forCapabilityId: "context").category, .other)
        XCTAssertEqual(
            DangerCopy.category(toolId: "splash", actionId: "status", permissions: []),
            .other
        )
    }

    func testKnownCapabilitiesMapToCategories() {
        XCTAssertEqual(DangerCopy.category(forCapabilityId: "write_file"), .files)
        XCTAssertEqual(DangerCopy.category(forCapabilityId: "delete_file"), .files)
        XCTAssertEqual(DangerCopy.category(forCapabilityId: "shell"), .shell)
        XCTAssertEqual(DangerCopy.category(forCapabilityId: "notify"), .notify)
        XCTAssertEqual(DangerCopy.category(forCapabilityId: "tool:us-time-notify:notify-ny"), .notify)
        XCTAssertEqual(DangerCopy.category(forCapabilityId: "http.fetch"), .network)
        XCTAssertEqual(DangerCopy.category(forCapabilityId: "clipboard.read"), .clipboard)
        XCTAssertEqual(
            DangerCopy.category(toolId: "notes", actionId: "save", permissions: ["write=/tmp"]),
            .files
        )
        XCTAssertEqual(
            DangerCopy.category(toolId: "runner", actionId: "go", permissions: ["run"]),
            .shell
        )
    }

    func testPendingConfirmRowsUseDangerCopy() throws {
        let json = """
        {
          "runId": "run-1",
          "automationId": "auto-1",
          "status": "needs_confirmation",
          "pendingConfirmations": [
            {
              "capabilityId": "notify",
              "argsHash": "deadbeef",
              "tokenId": "tokid",
              "confirmationToken": "secret-token",
              "issuedAt": 1800000000000,
              "expiresAt": 1800000180000
            }
          ]
        }
        """.data(using: .utf8)!
        let run = try JSONDecoder().decode(AutomationRunView.self, from: json)
        let rows = AutomationPendingConfirmLogic.rows(
            from: run,
            now: Date(timeIntervalSince1970: 1_800_000_000)
        )
        XCTAssertEqual(rows[0].confirmTitle, DangerCopy.entry(for: .notify).confirmTitle)
        XCTAssertEqual(rows[0].cancelTitle, DangerCopy.entry(for: .notify).cancelTitle)
        XCTAssertEqual(rows[0].dangerTitle, DangerCopy.entry(for: .notify).title)
        XCTAssertEqual(rows[0].dangerBody, DangerCopy.entry(for: .notify).body)
        XCTAssertEqual(rows[0].countdownLabel, "还剩 3 分 0 秒")
    }

    func testExportDangerCopyTable() throws {
        let dir = URL(fileURLWithPath: "/tmp/quickbar-clone-danger", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        var lines: [String] = ["category\ttitle\tbody\tconfirm\tcancel"]
        for entry in DangerCopy.allEntries() {
            lines.append(
                [entry.category.rawValue, entry.title, entry.body, entry.confirmTitle, entry.cancelTitle]
                    .joined(separator: "\t")
            )
        }
        try (lines.joined(separator: "\n") + "\n").write(
            to: dir.appendingPathComponent("danger-copy-table.txt"),
            atomically: true,
            encoding: .utf8
        )
    }
}
