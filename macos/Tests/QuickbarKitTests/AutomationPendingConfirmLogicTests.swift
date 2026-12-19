import XCTest
@testable import QuickbarKit

final class AutomationPendingConfirmLogicTests: XCTestCase {
    private let now = Date(timeIntervalSince1970: 1_800_000_000)

    func testPendingConfirmationsMapToPanelRows() throws {
        let json = """
        {
          "runId": "run-1",
          "automationId": "auto-1",
          "status": "needs_confirmation",
          "pendingConfirmations": [
            {
              "capabilityId": "notify",
              "argsHash": "deadbeef",
              "argsJson": { "title": "pending-e2e", "body": "hello-from-e2e" },
              "tokenId": "tokid",
              "confirmationToken": "secret-token",
              "issuedAt": 1800000000000,
              "expiresAt": 1800000180000
            }
          ]
        }
        """.data(using: .utf8)!
        let run = try JSONDecoder().decode(AutomationRunView.self, from: json)
        XCTAssertEqual(run.pendingConfirmations.count, 1)
        XCTAssertEqual(run.pendingConfirmations[0].capabilityId, "notify")

        let rows = AutomationPendingConfirmLogic.rows(from: run, now: now)
        XCTAssertEqual(rows.count, 1)
        XCTAssertEqual(rows[0].capabilityLabel, "系统通知")
        XCTAssertEqual(rows[0].argsSummary, "body=hello-from-e2e · title=pending-e2e")
        XCTAssertFalse(rows[0].argsSummary?.contains("deadbeef") ?? true)
        XCTAssertTrue(rows[0].issuedLabel.hasPrefix("签发 "))
        XCTAssertTrue(rows[0].expiresLabel.hasPrefix("过期 "))
        XCTAssertEqual(rows[0].countdownLabel, "还剩 3 分 0 秒")
        XCTAssertTrue(rows[0].confirmEnabled)
        XCTAssertFalse(rows[0].expired)

        let later = now.addingTimeInterval(200)
        let expiredRows = AutomationPendingConfirmLogic.rows(from: run, now: later)
        XCTAssertEqual(expiredRows[0].countdownLabel, "已过期")
        XCTAssertFalse(expiredRows[0].confirmEnabled)
        XCTAssertTrue(expiredRows[0].expired)

        let busy = AutomationPendingConfirmLogic.rows(
            from: run,
            now: now,
            confirmingCapabilityId: "notify"
        )
        XCTAssertFalse(busy[0].confirmEnabled)
    }

    func testMapsFourChineseConfirmErrors() {
        XCTAssertEqual(
            AutomationPendingConfirmLogic.userMessage(forRemoteMessage: "confirmation token expired"),
            "确认已过期（5 分钟），请重新运行"
        )
        XCTAssertEqual(
            AutomationPendingConfirmLogic.userMessage(forRemoteMessage: "confirmation token already used"),
            "这次确认已经用过了"
        )
        XCTAssertEqual(
            AutomationPendingConfirmLogic.userMessage(
                forRemoteMessage: "confirmation token does not match capability, arguments, or context"
            ),
            "确认凭证与当前操作不匹配"
        )
        XCTAssertEqual(
            AutomationPendingConfirmLogic.userMessage(forRemoteMessage: "confirmation token required"),
            "没有拿到确认凭证，请重新运行"
        )
        XCTAssertEqual(
            AutomationPendingConfirmLogic.userMessage(for: .expired),
            AutomationPendingConfirmLogic.expiredMessage
        )
        XCTAssertEqual(
            AutomationPendingConfirmLogic.userMessage(for: .alreadyUsed),
            AutomationPendingConfirmLogic.alreadyUsedMessage
        )
        XCTAssertEqual(
            AutomationPendingConfirmLogic.userMessage(for: .mismatch),
            AutomationPendingConfirmLogic.mismatchMessage
        )
        XCTAssertEqual(
            AutomationPendingConfirmLogic.userMessage(for: .missing),
            AutomationPendingConfirmLogic.missingMessage
        )
    }

    func testConfirmSuccessClearsPendingInPanelState() {
        let pending = PendingConfirmationView(
            capabilityId: "notify",
            argsHash: "abc",
            tokenId: "t1",
            confirmationToken: "tok",
            issuedAt: 1_800_000_000_000,
            expiresAt: 1_800_000_300_000,
            argsJSON: Data(#"{"title":"pending-e2e","body":"hello"}"#.utf8)
        )
        let waiting = AutomationRunView(
            runId: "run-1",
            automationId: "auto-1",
            status: "needs_confirmation",
            pendingConfirmations: [pending]
        )
        var state = AutomationPendingConfirmPanelState(run: waiting)
        XCTAssertFalse(state.pendingCleared)
        XCTAssertEqual(state.run.pendingConfirmations.count, 1)

        state.beginConfirm(capabilityId: "notify")
        XCTAssertTrue(state.isConfirming)
        XCTAssertFalse(
            AutomationPendingConfirmLogic.rows(
                from: state.run,
                now: now,
                confirmingCapabilityId: state.confirmingCapabilityId
            )[0].confirmEnabled
        )

        let finished = AutomationRunView(
            runId: "run-1",
            automationId: "auto-1",
            status: "succeeded",
            outputSummary: "notified",
            capabilityCalls: [
                AutomationCapabilityCallView(
                    capabilityId: "notify",
                    outcome: "ok",
                    summary: "已发送通知"
                ),
            ],
            pendingConfirmations: []
        )
        state.applyUpdatedRun(finished)
        XCTAssertTrue(state.pendingCleared)
        XCTAssertEqual(state.run.status, "succeeded")
        XCTAssertTrue(state.run.pendingConfirmations.isEmpty)
        XCTAssertFalse(state.isConfirming)
        XCTAssertNil(state.errorMessage)
        XCTAssertFalse(state.showRerun)
        XCTAssertEqual(
            AutomationRunDetailFormatting.capabilityResultText(state.run.capabilityCalls),
            "已发送通知"
        )

        state.applyFailure(remoteMessage: "confirmation token already used")
        XCTAssertEqual(state.errorMessage, "这次确认已经用过了")
        XCTAssertTrue(state.showRerun)
    }

    func testListConfirmEntryAndParams() {
        XCTAssertTrue(AutomationPendingConfirmLogic.shouldShowListConfirm(status: "needs_confirmation"))
        XCTAssertFalse(AutomationPendingConfirmLogic.shouldShowListConfirm(status: "succeeded"))
        let pending = PendingConfirmationView(
            capabilityId: "notify",
            confirmationToken: "tok-1"
        )
        let params = AutomationPendingConfirmLogic.confirmParams(runId: "run-1", pending: pending)
        XCTAssertEqual(params?["runId"] as? String, "run-1")
        XCTAssertEqual(params?["capabilityId"] as? String, "notify")
        XCTAssertEqual(params?["confirmationToken"] as? String, "tok-1")
        XCTAssertNil(
            AutomationPendingConfirmLogic.confirmParams(
                runId: "run-1",
                pending: PendingConfirmationView(capabilityId: "notify")
            )
        )
    }

    func testTargetedRefreshOnlyUpdatesThatAutomation() {
        let pending = PendingConfirmationView(
            capabilityId: "notify",
            confirmationToken: "tok"
        )
        let waiting = AutomationRunView(
            runId: "run-a",
            automationId: "auto-a",
            status: "needs_confirmation",
            triggeredAt: 20,
            pendingConfirmations: [pending]
        )
        let other = AutomationLatestRunSummary(
            automationId: "auto-b",
            runId: "run-b",
            status: "succeeded",
            triggeredAt: 10,
            error: nil,
            outputSummary: "keep-me"
        )
        let beforeLatest: [String: AutomationLatestRunSummary] = [
            "auto-a": AutomationLatestRunSummary(run: waiting),
            "auto-b": other,
        ]
        let finished = AutomationRunView(
            runId: "run-a",
            automationId: "auto-a",
            status: "succeeded",
            triggeredAt: 20,
            capabilityCalls: [
                AutomationCapabilityCallView(capabilityId: "notify", outcome: "ok", summary: "已发送通知"),
            ]
        )
        let refreshed = AutomationPendingConfirmLogic.applyTargetedRunRefresh(
            automationId: "auto-a",
            fetchedRuns: [finished],
            latestRuns: beforeLatest,
            detailAutomationId: "auto-a",
            detailRuns: [waiting]
        )
        XCTAssertEqual(refreshed.latestRuns["auto-a"]?.status, "succeeded")
        XCTAssertEqual(refreshed.latestRuns["auto-a"]?.runId, "run-a")
        XCTAssertEqual(refreshed.latestRuns["auto-b"], other)
        XCTAssertEqual(refreshed.detailRuns, [finished])
        XCTAssertTrue(refreshed.detailRuns[0].pendingConfirmations.isEmpty)

        let untouchedDetail = AutomationPendingConfirmLogic.applyTargetedRunRefresh(
            automationId: "auto-a",
            fetchedRuns: [finished],
            latestRuns: beforeLatest,
            detailAutomationId: "auto-b",
            detailRuns: [
                AutomationRunView(runId: "run-b", automationId: "auto-b", status: "succeeded"),
            ]
        )
        XCTAssertEqual(untouchedDetail.detailRuns.map(\.runId), ["run-b"])
        XCTAssertEqual(untouchedDetail.latestRuns["auto-b"], other)
    }
}
