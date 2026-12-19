import XCTest
@testable import QuickbarKit

final class AutomationCancelRunLogicTests: XCTestCase {
    func testStopButtonVisibilityByStatus() {
        XCTAssertTrue(AutomationCancelRunLogic.shouldShowStop(status: "running"))
        XCTAssertTrue(AutomationCancelRunLogic.shouldShowStop(status: "needs_confirmation"))
        XCTAssertFalse(AutomationCancelRunLogic.shouldShowStop(status: "succeeded"))
        XCTAssertFalse(AutomationCancelRunLogic.shouldShowStop(status: "failed"))
        XCTAssertFalse(AutomationCancelRunLogic.shouldShowStop(status: "cancelled"))
        XCTAssertFalse(AutomationCancelRunLogic.shouldShowStop(status: "queued"))
        XCTAssertFalse(AutomationCancelRunLogic.shouldShowStop(status: "skipped"))
        XCTAssertEqual(AutomationCancelRunLogic.buttonTitle(phase: .idle), "停止")
        XCTAssertEqual(AutomationCancelRunLogic.buttonTitle(phase: .stopping), "正在停止…")
    }

    func testClickStateMachineIdleStoppingSuccessAndTimeout() {
        var machine = AutomationCancelRunMachine()
        XCTAssertEqual(machine.phase, .idle)
        XCTAssertTrue(AutomationCancelRunLogic.canTap(phase: machine.phase, status: "running"))

        let token = machine.tap(status: "running")
        XCTAssertEqual(token, 1)
        XCTAssertEqual(machine.phase, .stopping)
        XCTAssertEqual(AutomationCancelRunLogic.buttonTitle(phase: machine.phase), "正在停止…")
        XCTAssertFalse(AutomationCancelRunLogic.buttonEnabled(phase: machine.phase, status: "running"))
        XCTAssertNil(machine.tap(status: "running"), "in-flight cancel must ignore a second tap")

        machine.succeed(generation: 1)
        XCTAssertEqual(machine.phase, .idle)
        XCTAssertNil(machine.lastError)

        let needs = machine.tap(status: "needs_confirmation")
        XCTAssertEqual(needs, 2)
        XCTAssertEqual(machine.phase, .stopping)
        XCTAssertTrue(machine.timeoutIfStopping(generation: 2))
        XCTAssertEqual(machine.phase, .idle)
        XCTAssertEqual(machine.lastError, AutomationCancelRunLogic.timeoutMessage)
        XCTAssertTrue(AutomationCancelRunLogic.buttonEnabled(phase: machine.phase, status: "needs_confirmation"))

        let retry = machine.tap(status: "running")
        XCTAssertEqual(retry, 3)
        machine.fail(generation: 3, message: "运行已成功结束，无法取消")
        XCTAssertEqual(machine.phase, .idle)
        XCTAssertEqual(machine.lastError, "运行已成功结束，无法取消")
    }

    func testRemoteErrorUsesBackendCopyWithoutWrapping() {
        let wrapped = IPCError.remote("运行已失败，无法取消", code: "invalid_params")
        XCTAssertEqual(
            AutomationCancelRunLogic.userFacingError(wrapped),
            "运行已失败，无法取消"
        )
        XCTAssertFalse(
            AutomationCancelRunLogic.userFacingError(wrapped).contains("invalid_params")
        )
    }

    func testCancelledRunClearsPendingConfirmations() {
        let run = AutomationRunView(
            runId: "r1",
            automationId: "a1",
            status: "needs_confirmation",
            error: nil,
            pendingConfirmations: [
                PendingConfirmationView(
                    capabilityId: "notify",
                    argsHash: "h",
                    tokenId: "t",
                    confirmationToken: "tok",
                    issuedAt: 1,
                    expiresAt: 2
                ),
            ]
        )
        let cancelled = AutomationCancelRunLogic.cancelledRun(run)
        XCTAssertEqual(cancelled.status, "cancelled")
        XCTAssertEqual(cancelled.error, "已取消")
        XCTAssertTrue(cancelled.pendingConfirmations.isEmpty)
        XCTAssertFalse(AutomationCancelRunLogic.shouldShowStop(status: cancelled.status))
    }
}
