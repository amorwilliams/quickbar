import XCTest
@testable import QuickbarKit

final class CreatorCreateFlowLogicTests: XCTestCase {
    func testTrialDecisionNoParamsRunsWhenEnabled() {
        let tool = CreatorCreateFlowLogic.ToolSnapshot(
            yamlText: "id: hello\nactions:\n  - id: run\n    args: []\n",
            scriptText: "#!/bin/bash\necho hello\n"
        )
        XCTAssertFalse(CreatorCreateFlowLogic.needsParameters(tool))
        XCTAssertFalse(CreatorCreateFlowLogic.isDangerous(tool))
        XCTAssertEqual(
            CreatorCreateFlowLogic.trialDecision(enabled: true, installed: true, tool: tool),
            .run
        )
    }

    func testTrialDecisionSkipsWhenParamsRequired() {
        let tool = CreatorCreateFlowLogic.ToolSnapshot(
            yamlText: "id: greet\nactions:\n  - id: run\n    args: []\n",
            scriptText: "#!/bin/bash\necho \"hello $1\"\n"
        )
        XCTAssertTrue(CreatorCreateFlowLogic.needsParameters(tool))
        XCTAssertEqual(
            CreatorCreateFlowLogic.trialDecision(enabled: true, installed: true, tool: tool),
            .skipNeedsParams
        )
        XCTAssertEqual(
            CreatorCreateFlowLogic.skipHint(for: .skipNeedsParams),
            "需要参数，请在工具页手动运行"
        )
    }

    func testTrialDecisionSkipsDangerousShellAndWrite() {
        let shell = CreatorCreateFlowLogic.ToolSnapshot(
            permissions: ["run:bash"],
            dangerousPermissions: true
        )
        XCTAssertTrue(CreatorCreateFlowLogic.isDangerous(shell))
        XCTAssertEqual(
            CreatorCreateFlowLogic.trialDecision(enabled: true, installed: true, tool: shell),
            .skipDangerous
        )

        let write = CreatorCreateFlowLogic.ToolSnapshot(
            permissions: ["write:/tmp"],
            dangerousPermissions: false
        )
        XCTAssertTrue(CreatorCreateFlowLogic.isDangerous(write))
        XCTAssertEqual(
            CreatorCreateFlowLogic.trialDecision(enabled: true, installed: true, tool: write),
            .skipDangerous
        )
    }

    func testTrialDecisionHonorsToggleAndInstall() {
        let tool = CreatorCreateFlowLogic.ToolSnapshot()
        XCTAssertEqual(
            CreatorCreateFlowLogic.trialDecision(enabled: false, installed: true, tool: tool),
            .skipDisabled
        )
        XCTAssertEqual(
            CreatorCreateFlowLogic.trialDecision(enabled: true, installed: false, tool: tool),
            .skipNotReady
        )
    }

    func testTrialCardSuccessFailureAndTimeoutCopy() {
        let ok = CreatorCreateFlowLogic.trialCard(
            .init(kind: .success, durationMs: 1200, output: "line1\nline2\nline3\nline4")
        )
        XCTAssertEqual(ok.statusLine, "试跑通过 · 耗时 1.2s")
        XCTAssertTrue(ok.isSuccess)
        XCTAssertEqual(ok.previewLines, ["line1", "line2", "line3"])
        XCTAssertTrue(ok.exportedText.contains("试跑通过 · 耗时 1.2s"))
        XCTAssertTrue(ok.exportedText.contains("line1"))

        let fail = CreatorCreateFlowLogic.trialCard(
            .init(kind: .failure, durationMs: 80, output: "stdout", error: "boom: missing file\nstack")
        )
        XCTAssertEqual(fail.statusLine, "试跑失败")
        XCTAssertTrue(fail.isFailure)
        XCTAssertEqual(fail.errorFirstLine, "boom: missing file")
        XCTAssertEqual(fail.fullOutputAction, "查看完整输出")
        XCTAssertTrue(fail.exportedText.contains("试跑失败"))
        XCTAssertTrue(fail.exportedText.contains("boom: missing file"))
        XCTAssertTrue(fail.exportedText.contains("查看完整输出"))

        let timeout = CreatorCreateFlowLogic.trialCard(
            .init(kind: .timeout, durationMs: 30_000, error: "preview trial exceeded 30s")
        )
        XCTAssertEqual(timeout.statusLine, "试跑超时")
        XCTAssertEqual(timeout.errorFirstLine, "preview trial exceeded 30s")
        XCTAssertEqual(timeout.fullOutputAction, "查看完整输出")
        XCTAssertTrue(timeout.exportedText.contains("试跑超时"))
    }

    func testFixRetryAllowsOnceThenRejectsSecondRequest() {
        var gate = CreatorFixRetryGate()
        let first = gate.request()
        XCTAssertTrue(first.allowed)
        XCTAssertEqual(first.hint, "已根据错误重新生成")
        XCTAssertEqual(gate.used, 1)

        let second = gate.request()
        XCTAssertFalse(second.allowed)
        XCTAssertEqual(second.hint, "已根据错误重新生成过一次，请修改需求后再试")
        XCTAssertEqual(gate.used, 1)
        XCTAssertFalse(CreatorCreateFlowLogic.canFixRetry(used: 1))
    }

    func testCancelStateMachine() {
        var machine = CreatorGenerateMachine()
        XCTAssertEqual(machine.phase, .idle)
        XCTAssertFalse(machine.requestCancel())

        machine.start(now: 100)
        XCTAssertEqual(machine.phase, .generating)
        XCTAssertTrue(CreatorCreateFlowLogic.canCancel(phase: machine.phase))
        XCTAssertEqual(
            CreatorCreateFlowLogic.generatingStatus(elapsed: 5, phase: machine.phase),
            "正在生成…"
        )
        XCTAssertEqual(
            CreatorCreateFlowLogic.generatingStatus(elapsed: 60, phase: machine.phase),
            "仍在生成，可继续等待或取消"
        )

        XCTAssertTrue(machine.requestCancel())
        XCTAssertEqual(machine.phase, .cancelling)
        XCTAssertFalse(machine.requestCancel(), "second cancel while cancelling is ignored")
        machine.cancelCompleted()
        XCTAssertEqual(machine.phase, .cancelled)
        XCTAssertEqual(
            CreatorCreateFlowLogic.generatingStatus(elapsed: 0, phase: machine.phase),
            "已取消生成"
        )
        XCTAssertFalse(CreatorCreateFlowLogic.canCancel(phase: machine.phase))
    }

    func testPreviewParseFromDraftPreview() throws {
        let json = """
        {"id":"hello","name":"Hello","toolType":"script","runtime":"bash","actions":[{"id":"run","label":"Run","confirm":false}],"permissions":[],"dangerousPermissions":false,"files":[{"path":"tool.yaml","name":"tool.yaml","content":"id: hello\\nactions:\\n  - id: run\\n    args: []\\n"},{"path":"run.sh","name":"run.sh","content":"#!/bin/bash\\necho ok\\n"}]}
        """.data(using: .utf8)!
        let preview = try JSONDecoder().decode(DraftPreview.self, from: json)
        let snap = CreatorCreateFlowLogic.ToolSnapshot(preview: preview)
        XCTAssertEqual(
            CreatorCreateFlowLogic.trialDecision(enabled: true, installed: true, tool: snap),
            .run
        )
    }
}
