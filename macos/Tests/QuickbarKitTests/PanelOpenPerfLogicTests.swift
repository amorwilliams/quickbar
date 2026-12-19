import XCTest
@testable import QuickbarKit

final class PanelOpenPerfLogicTests: XCTestCase {
    func testFirstFrameRecordsOnce() {
        var machine = PanelOpenPerfMachine()
        machine.start(token: 1, startedAt: 10.0, detail: "capsule")

        let first = machine.completeFirstFrame(token: 1, windowVisible: true, now: 10.012)
        XCTAssertEqual(first, PanelOpenPerfSample(durationMs: 12, detail: "capsule"))
        XCTAssertEqual(machine.phase, .recorded)

        let second = machine.completeFirstFrame(token: 1, windowVisible: true, now: 10.040)
        XCTAssertNil(second)
        XCTAssertEqual(machine.phase, .recorded)
    }

    func testCancelDoesNotRecord() {
        var machine = PanelOpenPerfMachine()
        machine.start(token: 2, startedAt: 1.0, detail: "tab:chat")
        machine.cancel()

        XCTAssertEqual(machine.phase, .cancelled)
        XCTAssertNil(machine.completeFirstFrame(token: 2, windowVisible: true, now: 1.02))
        XCTAssertEqual(machine.phase, .cancelled)
    }

    func testFailDoesNotRecord() {
        var machine = PanelOpenPerfMachine()
        machine.start(token: 3, startedAt: 4.0, detail: "tab:tools")
        machine.fail()

        XCTAssertEqual(machine.phase, .failed)
        XCTAssertNil(machine.completeFirstFrame(token: 3, windowVisible: true, now: 4.03))
        XCTAssertEqual(machine.phase, .failed)
    }

    func testHiddenWindowDoesNotRecordUntilVisible() {
        var machine = PanelOpenPerfMachine()
        machine.start(token: 4, startedAt: 0, detail: "capsule")

        XCTAssertNil(machine.completeFirstFrame(token: 4, windowVisible: false, now: 0.01))
        XCTAssertEqual(machine.phase, .pending)

        let sample = machine.completeFirstFrame(token: 4, windowVisible: true, now: 0.008)
        XCTAssertEqual(sample?.durationMs, 8)
        XCTAssertEqual(machine.phase, .recorded)
    }

    func testStaleTokenDoesNotRecord() {
        var machine = PanelOpenPerfMachine()
        machine.start(token: 5, startedAt: 2.0, detail: "capsule")
        machine.start(token: 6, startedAt: 2.1, detail: "tab:chat")

        XCTAssertNil(machine.completeFirstFrame(token: 5, windowVisible: true, now: 2.2))
        let sample = machine.completeFirstFrame(token: 6, windowVisible: true, now: 2.115)
        XCTAssertEqual(sample, PanelOpenPerfSample(durationMs: 15, detail: "tab:chat"))
    }

    func testDetailUsesTabAndCapsule() {
        XCTAssertEqual(PanelOpenPerfLogic.detail(tabName: "tools", capsule: true), "capsule")
        XCTAssertEqual(PanelOpenPerfLogic.detail(tabName: "tools", capsule: false), "tab:tools")
        XCTAssertEqual(PanelOpenPerfLogic.detail(tabName: "chat", capsule: false), "tab:chat")
        XCTAssertEqual(PanelOpenPerfLogic.detail(tabName: "automation", capsule: false), "tab:automation")
        XCTAssertEqual(PanelOpenPerfLogic.detail(tabName: "create", capsule: false), "tab:create")
        XCTAssertEqual(PanelOpenPerfLogic.detail(tabName: "history", capsule: false), "tab:history")
        XCTAssertTrue(PanelOpenPerfLogic.isCapsuleOpen(tabName: "tools", toolsMode: "collapsed"))
        XCTAssertFalse(PanelOpenPerfLogic.isCapsuleOpen(tabName: "tools", toolsMode: "allTools"))
        XCTAssertFalse(PanelOpenPerfLogic.isCapsuleOpen(tabName: "chat", toolsMode: "collapsed"))
    }

    func testDurationRoundsAndNeverZero() {
        XCTAssertEqual(PanelOpenPerfLogic.durationMs(from: 1.0, to: 1.0), 1)
        XCTAssertEqual(PanelOpenPerfLogic.durationMs(from: 1.0, to: 1.0004), 1)
        XCTAssertEqual(PanelOpenPerfLogic.durationMs(from: 1.0, to: 1.0016), 2)
        XCTAssertEqual(PanelOpenPerfLogic.durationMs(from: 1.0, to: 1.0124), 12)
    }

    func testLatencyCopyWithAndWithoutSamples() {
        XCTAssertEqual(PanelOpenPerfLogic.formatLatency(p50: 12, p95: 34), "12 ms / 34 ms")
        XCTAssertEqual(PanelOpenPerfLogic.formatLatency(p50: nil, p95: nil), "暂无采样")
        XCTAssertEqual(PanelOpenPerfLogic.formatLatency(p50: 12, p95: nil), "暂无采样")
        XCTAssertEqual(PanelOpenPerfLogic.noSamplesCopy, "暂无采样")
        XCTAssertEqual(PanelOpenPerfLogic.latencyTitle, "面板打开延迟")

        let empty = HealthSummaryLogic.display(HealthSummary())
        XCTAssertEqual(empty.panelOpenLatency, "暂无采样")

        let sampled = HealthSummaryLogic.display(
            HealthSummary(perf: HealthPerfInfo(panelOpenP50: 12, panelOpenP95: 34))
        )
        XCTAssertEqual(sampled.panelOpenLatency, "12 ms / 34 ms")
        let text = HealthSummaryLogic.renderText(
            HealthSummary(perf: HealthPerfInfo(panelOpenP50: 12, panelOpenP95: 34))
        )
        XCTAssertTrue(text.contains("面板打开延迟 12 ms / 34 ms"))
        XCTAssertTrue(HealthSummaryLogic.renderText(HealthSummary()).contains("面板打开延迟 暂无采样"))
    }

    func testHealthSummaryDecodesPerfNullAndValues() throws {
        let missing = """
        { "daemon": {}, "db": {}, "automation": {}, "engines": {}, "problems": [] }
        """
        let noPerf = try JSONDecoder().decode(HealthSummary.self, from: Data(missing.utf8))
        XCTAssertNil(noPerf.perf.panelOpenP50)
        XCTAssertNil(noPerf.perf.panelOpenP95)

        let nulls = """
        { "perf": { "panelOpenP50": null, "panelOpenP95": null } }
        """
        let emptyPerf = try JSONDecoder().decode(HealthSummary.self, from: Data(nulls.utf8))
        XCTAssertNil(emptyPerf.perf.panelOpenP50)
        XCTAssertNil(emptyPerf.perf.panelOpenP95)

        let values = """
        { "perf": { "panelOpenP50": 12, "panelOpenP95": 34 } }
        """
        let sampled = try JSONDecoder().decode(HealthSummary.self, from: Data(values.utf8))
        XCTAssertEqual(sampled.perf.panelOpenP50, 12)
        XCTAssertEqual(sampled.perf.panelOpenP95, 34)
    }
}
