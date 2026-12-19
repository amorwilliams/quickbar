import XCTest
@testable import QuickbarKit

final class AutomationCloneLogicTests: XCTestCase {
    func testCloneNameSequenceUsesCopyThenNumbers() {
        XCTAssertEqual(
            AutomationCloneLogic.uniqueCloneName(original: "早间检查", existingNames: ["早间检查"]),
            "早间检查 副本"
        )
        XCTAssertEqual(
            AutomationCloneLogic.uniqueCloneName(
                original: "早间检查",
                existingNames: ["早间检查", "早间检查 副本"]
            ),
            "早间检查 副本2"
        )
        XCTAssertEqual(
            AutomationCloneLogic.uniqueCloneName(
                original: "早间检查",
                existingNames: ["早间检查", "早间检查 副本", "早间检查 副本2"]
            ),
            "早间检查 副本3"
        )
    }

    func testCloneCopiesFieldsAndPauses() throws {
        let source = AutomationView(
            id: "auto-1",
            name: "日报",
            enabled: true,
            prompt: "汇总今日失败并通知我",
            trigger: AutomationTriggerView(
                type: "schedule",
                kind: "cron",
                rrule: "0 9 * * 1-5",
                timezone: "Asia/Shanghai",
                nextRunAt: 1_800_000_000_000
            ),
            agent: AutomationAgentView(
                provider: "pi",
                model: "splash/qwen",
                allowedCapabilities: ["notify", "model-status"],
                effort: "high"
            ),
            resultsTo: "panel"
        )
        let params = AutomationCloneLogic.createParams(
            from: source,
            existingNames: ["日报"]
        )
        XCTAssertEqual(params["name"] as? String, "日报 副本")
        XCTAssertEqual(params["enabled"] as? Bool, false)
        XCTAssertEqual(params["prompt"] as? String, "汇总今日失败并通知我")
        XCTAssertEqual(params["resultsTo"] as? String, "panel")
        XCTAssertEqual(params["overwrite"] as? Bool, false)
        XCTAssertNil(params["id"])

        let trigger = try XCTUnwrap(params["trigger"] as? [String: Any])
        XCTAssertEqual(trigger["kind"] as? String, "cron")
        XCTAssertEqual(trigger["rrule"] as? String, "0 9 * * 1-5")
        XCTAssertEqual(trigger["timezone"] as? String, "Asia/Shanghai")

        let agent = try XCTUnwrap(params["agent"] as? [String: Any])
        XCTAssertEqual(agent["model"] as? String, "splash/qwen")
        XCTAssertEqual(agent["effort"] as? String, "high")
        XCTAssertEqual(agent["allowedCapabilities"] as? [String], ["notify", "model-status"])
        XCTAssertEqual(agent["provider"] as? String, "pi")

        let snap = AutomationCloneLogic.snapshot(from: source, cloneName: "日报 副本")
        XCTAssertFalse(snap.enabled)
        XCTAssertEqual(snap.prompt, source.prompt)
        XCTAssertEqual(snap.allowedCapabilities, ["notify", "model-status"])
        XCTAssertEqual(snap.resultsTo, "panel")
        XCTAssertEqual(snap.model, "splash/qwen")
        XCTAssertEqual(snap.effort, "high")
        XCTAssertEqual(snap.schedule["rrule"], "0 9 * * 1-5")
    }

    func testCloneErrorsAreChinese() {
        XCTAssertEqual(AutomationCloneLogic.missingSourceMessage, "找不到要复制的自动化")
        let message = AutomationCloneLogic.userFacingError(
            NSError(domain: "ipc", code: 1, userInfo: [NSLocalizedDescriptionKey: "disk full"])
        )
        XCTAssertTrue(message.hasPrefix("复制自动化失败："))
        XCTAssertTrue(message.contains("disk full"))
    }

    func testExportCloneEvidence() throws {
        let names = ["早间检查"]
        let first = AutomationCloneLogic.uniqueCloneName(original: "早间检查", existingNames: names)
        let second = AutomationCloneLogic.uniqueCloneName(
            original: "早间检查",
            existingNames: names + [first]
        )
        let third = AutomationCloneLogic.uniqueCloneName(
            original: "早间检查",
            existingNames: names + [first, second]
        )
        let source = AutomationView(
            id: "auto-export",
            name: "早间检查",
            enabled: true,
            prompt: "检查 Splash",
            trigger: AutomationTriggerView(
                type: "schedule",
                kind: "cron",
                rrule: "0 9 * * *",
                timezone: "Asia/Shanghai"
            ),
            agent: AutomationAgentView(
                provider: "pi",
                model: "pi:splash/default",
                allowedCapabilities: ["notify"],
                effort: "medium"
            ),
            resultsTo: "notification"
        )
        let params = AutomationCloneLogic.createParams(from: source, existingNames: names)
        let dir = URL(fileURLWithPath: "/tmp/quickbar-clone-danger", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let sequence = [first, second, third].joined(separator: "\n") + "\n"
        try sequence.write(
            to: dir.appendingPathComponent("clone-name-sequence.txt"),
            atomically: true,
            encoding: .utf8
        )
        let data = try JSONSerialization.data(withJSONObject: params, options: [.prettyPrinted, .sortedKeys])
        try data.write(to: dir.appendingPathComponent("cloned-automation.json"))
    }
}
