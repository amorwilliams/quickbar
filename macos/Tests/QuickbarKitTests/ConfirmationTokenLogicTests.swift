import XCTest
@testable import QuickbarKit

final class ConfirmationTokenLogicTests: XCTestCase {
    func testReadsConfirmationTokenFromCapabilityCallResult() throws {
        let json = """
        {
          "runId": "run-1",
          "automationId": "auto-1",
          "status": "needs_confirmation",
          "capabilityCalls": [
            {
              "capabilityId": "notify",
              "startedAt": 1,
              "endedAt": 2,
              "durationMs": 1,
              "outcome": "needs_confirmation",
              "summary": "此能力需要确认（AI 权限策略）",
              "result": {
                "message": "此能力需要确认（AI 权限策略）",
                "capability": "notify",
                "confirmationToken": "tok-from-result",
                "tokenId": "abc123"
              }
            }
          ]
        }
        """.data(using: .utf8)!
        let run = try JSONDecoder().decode(AutomationRunView.self, from: json)
        XCTAssertEqual(
            ConfirmationTokenLogic.confirmationToken(from: run.capabilityCalls),
            "tok-from-result"
        )
        let pending = ConfirmationTokenLogic.pendingConfirm(from: run)
        XCTAssertEqual(pending?.token, "tok-from-result")
        XCTAssertEqual(pending?.capabilityId, "notify")
        XCTAssertEqual(pending?.runId, "run-1")
        let params = ConfirmationTokenLogic.confirmInvokeParams(pending: pending!)
        XCTAssertEqual(params?["confirmed"] as? Bool, true)
        XCTAssertEqual(params?["confirmationToken"] as? String, "tok-from-result")
        XCTAssertNil(params?["allowedCapabilities"])
    }

    func testMissingConfirmationTokenReturnsNil() throws {
        let json = """
        {
          "runId": "run-2",
          "automationId": "auto-1",
          "status": "needs_confirmation",
          "capabilityCalls": [
            {
              "capabilityId": "notify",
              "outcome": "needs_confirmation",
              "result": {
                "message": "此能力需要确认（AI 权限策略）"
              }
            }
          ]
        }
        """.data(using: .utf8)!
        let run = try JSONDecoder().decode(AutomationRunView.self, from: json)
        XCTAssertNil(ConfirmationTokenLogic.confirmationToken(from: run.capabilityCalls))
        let pending = ConfirmationTokenLogic.pendingConfirm(from: run)
        XCTAssertNotNil(pending)
        XCTAssertNil(pending?.token)
        XCTAssertNil(ConfirmationTokenLogic.confirmInvokeParams(pending: pending!))
        XCTAssertNil(ConfirmationTokenLogic.confirmationToken(from: []))
    }

    func testMapsTokenErrorsToChinesePrompts() {
        XCTAssertEqual(
            ConfirmationTokenLogic.userMessage(forRemoteMessage: "confirmation token expired"),
            "确认已过期（5 分钟），请重新运行一次再确认"
        )
        XCTAssertEqual(
            ConfirmationTokenLogic.userMessage(forRemoteMessage: "confirmation token already used"),
            "这次确认已经用过了，请重新触发"
        )
        XCTAssertEqual(
            ConfirmationTokenLogic.userMessage(forRemoteMessage: "confirmation token required"),
            "没有拿到确认凭证，请重新触发该操作"
        )
        XCTAssertEqual(
            ConfirmationTokenLogic.userMessage(
                forRemoteMessage: "confirmation token does not match capability, arguments, or context"
            ),
            "确认凭证与当前操作不匹配，请重新触发"
        )
        XCTAssertEqual(
            ConfirmationTokenLogic.userMessage(for: .expired),
            ConfirmationTokenLogic.expiredMessage
        )
        XCTAssertEqual(
            ConfirmationTokenLogic.userMessage(for: .alreadyUsed),
            ConfirmationTokenLogic.alreadyUsedMessage
        )
        XCTAssertEqual(
            ConfirmationTokenLogic.userMessage(for: .missing),
            ConfirmationTokenLogic.missingMessage
        )
        XCTAssertEqual(
            ConfirmationTokenLogic.userMessage(for: .mismatch),
            ConfirmationTokenLogic.mismatchMessage
        )
        XCTAssertNil(ConfirmationTokenLogic.userMessage(forRemoteMessage: "network down"))
    }
}
