import XCTest
@testable import QuickbarKit

final class AutomationRunDetailLabelTests: XCTestCase {
    func testToolCapabilityBecomesToolAndActionNames() {
        XCTAssertEqual(
            AutomationRunDetailFormatting.capabilityLabel(
                "tool:us-time-notify:notify-ny",
                toolNames: ["us-time-notify": "美国时间通知"],
                actionNames: ["us-time-notify/notify-ny": "纽约时间"]
            ),
            "美国时间通知 · 纽约时间"
        )
    }

    func testUnknownToolFallsBackToRawIds() {
        XCTAssertEqual(
            AutomationRunDetailFormatting.capabilityLabel("tool:ghost:run"),
            "ghost · run"
        )
    }

    func testCoreCapabilitiesHaveFriendlyNames() {
        XCTAssertEqual(AutomationRunDetailFormatting.capabilityLabel("notify"), "系统通知")
        XCTAssertEqual(AutomationRunDetailFormatting.capabilityLabel("chat"), "聊天")
        XCTAssertEqual(AutomationRunDetailFormatting.capabilityLabel(""), "未知能力")
    }

    func testOutcomeLabelsAreLocalised() {
        XCTAssertEqual(AutomationRunDetailFormatting.outcomeLabel("ok"), "成功")
        XCTAssertEqual(AutomationRunDetailFormatting.outcomeLabel("error"), "失败")
        XCTAssertEqual(AutomationRunDetailFormatting.outcomeLabel("needs_confirmation"), "待确认")
        XCTAssertEqual(AutomationRunDetailFormatting.outcomeLabel("denied"), "已拒绝")
        XCTAssertEqual(AutomationRunDetailFormatting.outcomeLabel("weird"), "weird")
    }

    func testCapabilityLinesJoinLabelAndOutcome() {
        let lines = AutomationRunDetailFormatting.capabilityLines(
            [
                AutomationCapabilityCallView(
                    capabilityId: "tool:us-time-notify:notify-ny",
                    outcome: "ok"
                ),
                AutomationCapabilityCallView(capabilityId: "notify", outcome: "error"),
            ],
            toolNames: ["us-time-notify": "美国时间通知"],
            actionNames: ["us-time-notify/notify-ny": "纽约时间"]
        )
        XCTAssertEqual(
            lines,
            ["美国时间通知 · 纽约时间 成功", "系统通知 失败"]
        )
    }
}
