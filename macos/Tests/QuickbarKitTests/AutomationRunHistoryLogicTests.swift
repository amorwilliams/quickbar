import XCTest
@testable import QuickbarKit

final class AutomationRunHistoryLogicTests: XCTestCase {
    private func run(_ id: String, _ status: String) -> AutomationRunView {
        AutomationRunView(runId: id, automationId: "a1", status: status)
    }

    func testCancelledFilterCountAndGrayRoleDistinctFromFailed() {
        let runs = [
            run("1", "succeeded"),
            run("2", "failed"),
            run("3", "cancelled"),
            run("4", "canceled"),
            run("5", "running"),
            run("6", "needs_confirmation"),
            run("7", "failed"),
        ]
        let cancelled = AutomationRunHistoryLogic.apply(runs, filter: .cancelled)
        XCTAssertEqual(cancelled.map(\.runId), ["3", "4"])
        let failed = AutomationRunHistoryLogic.apply(runs, filter: .failed)
        XCTAssertEqual(failed.map(\.runId), ["2", "7"])

        let counts = AutomationRunHistoryLogic.counts(in: runs)
        XCTAssertEqual(counts[.all], 7)
        XCTAssertEqual(counts[.cancelled], 2)
        XCTAssertEqual(counts[.failed], 2)
        XCTAssertEqual(
            AutomationRunHistoryLogic.countCopy(runs: runs, filter: .all),
            "7 次 · 失败 2 · 已取消 2"
        )
        XCTAssertEqual(AutomationRunHistoryLogic.countCopy(runs: runs, filter: .cancelled), "2 次")

        XCTAssertEqual(AutomationRunHistoryLogic.colorRole(for: "cancelled"), .muted)
        XCTAssertEqual(AutomationRunHistoryLogic.colorRole(for: "failed"), .failure)
        XCTAssertNotEqual(
            AutomationRunHistoryLogic.colorRole(for: "cancelled"),
            AutomationRunHistoryLogic.colorRole(for: "failed")
        )
        XCTAssertEqual(AutomationRunHistoryLogic.errorColorRole(for: "cancelled"), .muted)
        XCTAssertEqual(AutomationRunHistoryLogic.errorColorRole(for: "failed"), .failure)
        XCTAssertEqual(AutomationRunStatusKind.from(status: "cancelled").label, "已取消")
        XCTAssertFalse(AutomationRunStatusKind.from(status: "cancelled").showsFailureDot)
    }

    func testCancelledDetailDoesNotRepeatStatusError() {
        let cancelled = AutomationRunHistoryLogic.detailStatusBlock(
            status: "cancelled",
            error: "已取消"
        )
        XCTAssertEqual(cancelled, "已取消")
        XCTAssertEqual(cancelled.components(separatedBy: "已取消").count - 1, 1)
        XCTAssertNil(
            AutomationRunHistoryLogic.detailErrorLine(status: "cancelled", error: " 已取消 ")
        )

        let failed = AutomationRunHistoryLogic.detailStatusBlock(
            status: "failed",
            error: "运行超时：超过 30 秒"
        )
        XCTAssertTrue(failed.contains("失败"))
        XCTAssertTrue(failed.contains("运行超时：超过 30 秒"))
        XCTAssertEqual(
            AutomationRunHistoryLogic.detailErrorLine(
                status: "failed",
                error: "运行超时：超过 30 秒"
            ),
            "运行超时：超过 30 秒"
        )
    }
}
