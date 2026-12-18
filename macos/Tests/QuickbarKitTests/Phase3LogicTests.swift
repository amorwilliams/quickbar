import XCTest
@testable import QuickbarKit

final class Phase3LogicTests: XCTestCase {
    func testActionSearchRankingAndMerge() throws {
        let tool = try sampleTool()
        let local = ActionSearch.rankActionMatches(tools: [tool], query: "stop")
        XCTAssertFalse(local.isEmpty)
        XCTAssertEqual(local.first?.actionId, "stop")

        let index: [SearchHit] = [
            SearchHit(toolId: "splash", toolName: "Splash", actionId: "stop", modelId: nil, label: "停止", score: 90, matchKind: .exact),
        ]
        let merged = ActionSearch.mergeSearchHits(local: local, index: index, tools: [tool])
        XCTAssertEqual(merged.filter { $0.actionId == "stop" }.count, 1)
    }

    func testGhostCompletionAndKeyboard() {
        let matches = [
            ActionMatch(toolId: "a", toolName: "Alpha", actionId: "run", label: "Alpha Run", key: "run", kind: .action, score: 80),
        ]
        let ghost = GhostCompletion.suggest(query: "Al", history: ["Alpha Run yesterday"], matches: matches)
        XCTAssertEqual(ghost?.kind, .history)
        XCTAssertEqual(SpotlightKeyboard.moveSelection(current: 0, delta: 1, count: 3), 1)
        XCTAssertEqual(SpotlightKeyboard.moveSelection(current: 0, delta: -1, count: 3), 2)
        XCTAssertEqual(SpotlightKeyboard.clampSelection(9, count: 3), 2)
    }

    func testPromptDraftAndGroupCollapse() {
        let store = MemoryKeyValueStore()
        PromptDraftStore.save("做一个天气工具", into: store)
        XCTAssertEqual(PromptDraftStore.load(from: store), "做一个天气工具")

        let groups = GroupCollapseStore(store: store)
        groups.setCollapsed("AI", true)
        XCTAssertTrue(groups.isCollapsed("AI"))
        groups.toggle("AI")
        XCTAssertFalse(groups.isCollapsed("AI"))

        let expand = ToolExpandStore(store: store)
        expand.setExpanded("splash", true)
        XCTAssertTrue(expand.isExpanded("splash"))
    }

    func testDebouncedSearchGeneration() {
        let debouncer = DebouncedSearch()
        let exp = expectation(description: "debounce")
        var seen: UInt64 = 0
        let g1 = debouncer.schedule(delay: 0.05) { gen in
            seen = gen
            exp.fulfill()
        }
        let g2 = debouncer.cancel()
        XCTAssertNotEqual(g1, g2)
        // cancelled schedule should not fire; schedule a fresh one
        let g3 = debouncer.schedule(delay: 0.05) { gen in
            seen = gen
            exp.fulfill()
        }
        wait(for: [exp], timeout: 1)
        XCTAssertEqual(seen, g3)
        XCTAssertTrue(debouncer.isCurrent(g3))
    }

    func testContentFitHeight() {
        let h = ContentFitHeight.listHeight(
            rowCount: 3,
            rowHeight: 44,
            chrome: 110,
            visibleHeight: 1000
        )
        XCTAssertEqual(h, 110 + 3 * 44)
        XCTAssertFalse(ContentFitHeight.needsScroll(
            rowCount: 2,
            rowHeight: 44,
            chrome: 110,
            visibleHeight: 1000
        ))
        XCTAssertTrue(ContentFitHeight.needsScroll(
            rowCount: 40,
            rowHeight: 44,
            chrome: 110,
            visibleHeight: 800
        ))
    }

    func testAutomationHeightGrowsWithRowsWithoutNestedCap() {
        let one = SpotlightHeight.automationHeight(rowCount: 1, visibleHeight: 2000)
        let three = SpotlightHeight.automationHeight(rowCount: 3, visibleHeight: 2000)
        let delta = three - one
        XCTAssertEqual(
            delta,
            SpotlightHeight.automationRowHeight * 2,
            accuracy: 0.5
        )
        // No hard 420pt list cap: more rows keep increasing height (until screen clamp).
        let many = SpotlightHeight.automationHeight(rowCount: 8, visibleHeight: 2000)
        XCTAssertGreaterThan(many, three + SpotlightHeight.automationRowHeight * 4 - 1)
        let withConfirm = SpotlightHeight.automationHeight(
            rowCount: 1,
            hasDraftConfirm: true,
            visibleHeight: 2000
        )
        XCTAssertGreaterThan(
            withConfirm,
            one + SpotlightHeight.automationConfirmHeight - 1
        )
        let withHint = SpotlightHeight.automationHeight(
            rowCount: 1,
            hasChatHint: true,
            visibleHeight: 2000
        )
        XCTAssertGreaterThan(withHint, one + SpotlightHeight.automationHintHeight - 1)
    }

    func testChatHeightGrowsWithMessagesAndRespectsScreenCap() {
        let visible: CGFloat = 1000
        let empty = SpotlightHeight.chatHeight(messageCount: 0, visibleHeight: visible)
        let one = SpotlightHeight.chatHeight(messageCount: 1, visibleHeight: visible)
        let many = SpotlightHeight.chatHeight(messageCount: 8, visibleHeight: visible)
        let capped = SpotlightHeight.chatHeight(messageCount: 40, visibleHeight: visible)

        XCTAssertGreaterThan(one, empty - 1)
        XCTAssertGreaterThan(many, one + 40)
        // Multi-turn should clearly exceed the old ~360 transcript ceiling.
        let top = SpotlightLayout.topChromeHeight(for: .full)
        let bottom = SpotlightLayout.bottomChromeHeight(for: .full)
        let tabChrome = SpotlightLayout.bodyTabChrome(for: .full)
        let pad = SpotlightLayout.bodyPadding * 2
        let fixed = top + bottom + tabChrome + pad + SpotlightHeight.chatChrome
        XCTAssertGreaterThan(many - fixed, 360)

        let maxAllowed = min(visible * 0.70, SpotlightGeometry.maxHeightCap)
        XCTAssertLessThanOrEqual(capped, maxAllowed + 0.5)
        XCTAssertEqual(capped, maxAllowed, accuracy: 1.0)

        let smallScreen = SpotlightHeight.chatHeight(messageCount: 20, visibleHeight: 600)
        XCTAssertLessThanOrEqual(smallScreen, min(600 * 0.70, SpotlightGeometry.maxHeightCap) + 0.5)
    }

    func testSubmitRoutesToChatWhenNoToolMatch() {
        XCTAssertTrue(
            SpotlightHeight.submitRoutesToChat(
                tabIsTools: false,
                toolsMode: "full",
                searchHitCount: 0,
                selectedIndex: 0
            )
        )
        XCTAssertTrue(
            SpotlightHeight.submitRoutesToChat(
                tabIsTools: true,
                toolsMode: "results",
                searchHitCount: 0,
                selectedIndex: 0
            )
        )
        XCTAssertTrue(
            SpotlightHeight.submitRoutesToChat(
                tabIsTools: true,
                toolsMode: "results",
                searchHitCount: 3,
                selectedIndex: -1
            )
        )
        XCTAssertFalse(
            SpotlightHeight.submitRoutesToChat(
                tabIsTools: true,
                toolsMode: "results",
                searchHitCount: 3,
                selectedIndex: 1
            )
        )
        XCTAssertFalse(
            SpotlightHeight.submitRoutesToChat(
                tabIsTools: true,
                toolsMode: "full",
                searchHitCount: 5,
                selectedIndex: 0
            )
        )
    }

    func testCreatorChatMapping() throws {
        let events: [CreatorEvent] = [
            .status(message: "启动 pi provider=splash prompt=hi"),
            .log(stream: "assistant", line: "正在设计"),
            .log(stream: "assistant", line: "工具"),
            .toolCall(name: "write", detail: "tool.yaml"),
            .fileWritten(path: "tool.yaml"),
            .validation(ok: true, errors: [], warnings: []),
            .done(summary: "完成"),
        ]
        let lines = CreatorChat.eventsToChatLines(events)
        XCTAssertTrue(lines.contains(where: { $0.role == .system && $0.text.contains("开始生成") }))
        XCTAssertTrue(lines.contains(where: { $0.role == .assistant && $0.text.contains("正在设计工具") }))
        XCTAssertTrue(lines.contains(where: { $0.text.contains("已写入") }))
        XCTAssertEqual(CreatorChat.uiPhase(for: nil), .input)
    }

    func testCLIInstallerTargetsUserLocalBin() {
        let target = CLIInstaller.targetURL()
        XCTAssertEqual(target.lastPathComponent, "quickbar")
        XCTAssertEqual(target.deletingLastPathComponent().lastPathComponent, "bin")
        XCTAssertEqual(target.deletingLastPathComponent().deletingLastPathComponent().lastPathComponent, ".local")
    }

    func testIconDisplayBansRawFilenames() {
        let banned = IconDisplay.presentation(iconUrl: "icon.svg", iconGlyph: nil, fallbackIcon: "splash.svg")
        XCTAssertEqual(banned, .placeholder)
        XCTAssertEqual(
            IconDisplay.presentation(iconUrl: nil, iconGlyph: "clock", fallbackIcon: nil),
            .placeholder
        )
        let glyph = IconDisplay.presentation(iconUrl: nil, iconGlyph: "⚡️", fallbackIcon: "icon.svg")
        XCTAssertEqual(glyph, .glyph("⚡️"))
        let data = IconDisplay.presentation(iconUrl: "data:image/png;base64,aaa", iconGlyph: nil, fallbackIcon: nil)
        if case .url = data {} else { XCTFail("expected url") }
    }

    func testHistoryAndCreatorDecoding() throws {
        let auditJSON = """
        {"ts_start":1,"ts_end":2,"duration_ms":10,"source":"panel","tool_id":"splash","action_id":"stop","outcome":"ok","requires_confirm":false,"confirmed":false}
        """.data(using: .utf8)!
        let audit = try JSONDecoder().decode(AuditRecord.self, from: auditJSON)
        XCTAssertEqual(audit.toolId, "splash")
        XCTAssertTrue(audit.ok)

        let histJSON = """
        {"items":[{"toolId":"splash","actionId":"stop","source":"panel","outcome":"ok","ok":true,"tsStart":1,"tsEnd":2,"durationMs":3,"score":0.9,"matchKind":"semantic","occurrences":2}],"provider":"ollama","degraded":false,"totalIndexed":10}
        """.data(using: .utf8)!
        let hist = try JSONDecoder().decode(HistorySearchResult.self, from: histJSON)
        XCTAssertEqual(hist.items.first?.matchKind, "semantic")
        XCTAssertEqual(hist.items.first?.occurrences, 2)

        let eventJSON = """
        {"kind":"tool_call","name":"write","detail":"x"}
        """.data(using: .utf8)!
        let event = try JSONDecoder().decode(CreatorEvent.self, from: eventJSON)
        if case .toolCall(let name, _) = event {
            XCTAssertEqual(name, "write")
        } else {
            XCTFail("expected tool_call")
        }

        let draftJSON = """
        {"id":"d1","provider":"pi","prompt":"hi","phase":"ready","events":[],"files":["tool.yaml"],"draftDir":"/tmp/d","createdAt":1,"updatedAt":2,"relatedTools":[]}
        """.data(using: .utf8)!
        let draft = try JSONDecoder().decode(CreatorDraftView.self, from: draftJSON)
        XCTAssertEqual(draft.phase, .ready)
        XCTAssertEqual(CreatorChat.uiPhase(for: draft), .result)
    }

    func testSuggestionValidator() throws {
        let tool = try sampleTool()
        let ok = ActionMatch(toolId: "splash", toolName: "Splash", actionId: "stop", label: "停止", key: "stop", kind: .action, score: 1, source: .aiSuggest)
        let bad = ActionMatch(toolId: "missing", toolName: "X", actionId: "x", label: "x", key: "x", kind: .action, score: 1, source: .aiSuggest)
        let create = ActionMatch(toolId: "", toolName: "AI", actionId: "ai_create", label: "create", key: "ai_create", kind: .aiCreate, score: 1, source: .aiCreate)
        let validated = SuggestionValidator.validated([ok, bad, create], tools: [tool])
        XCTAssertEqual(validated.count, 2)
        XCTAssertTrue(validated.contains(where: { $0.toolId == "splash" }))
        XCTAssertTrue(validated.contains(where: { $0.kind == .aiCreate }))
    }

    func testToolListSelectionPreservedAcrossGroupCollapse() throws {
        let a1 = try sampleTool(id: "a1", name: "A1")
        let a2 = try sampleTool(id: "a2", name: "A2")
        let b1 = try sampleTool(id: "b1", name: "B1")
        let expanded: [SpotlightRowKind] = [
            .groupHeader(name: "A", collapsed: false, count: 2),
            .toolHeader(tool: a1, expanded: false),
            .toolHeader(tool: a2, expanded: false),
            .groupHeader(name: "B", collapsed: false, count: 1),
            .toolHeader(tool: b1, expanded: false),
        ]
        let collapsed: [SpotlightRowKind] = [
            .groupHeader(name: "A", collapsed: true, count: 2),
            .groupHeader(name: "B", collapsed: false, count: 1),
            .toolHeader(tool: b1, expanded: false),
        ]

        // Selected group header stays on that header after collapse.
        XCTAssertEqual(
            ToolListSelectionPreservation.selectionAfterGroupToggle(
                beforeRows: expanded,
                afterRows: collapsed,
                selectedIndex: 0,
                toggledGroup: "A"
            ),
            0
        )

        // Selected inside collapsed group → group header.
        XCTAssertEqual(
            ToolListSelectionPreservation.selectionAfterGroupToggle(
                beforeRows: expanded,
                afterRows: collapsed,
                selectedIndex: 2,
                toggledGroup: "A"
            ),
            0
        )

        // Selected after the group → same tool identity (not clamped upward wrongly).
        let afterIdx = ToolListSelectionPreservation.selectionAfterGroupToggle(
            beforeRows: expanded,
            afterRows: collapsed,
            selectedIndex: 4,
            toggledGroup: "A"
        )
        XCTAssertEqual(afterIdx, 2)
        if case .toolHeader(let tool, _) = collapsed[afterIdx] {
            XCTAssertEqual(tool.id, "b1")
        } else {
            XCTFail("expected tool b1")
        }

        // Expanding again while group header selected keeps the header.
        XCTAssertEqual(
            ToolListSelectionPreservation.selectionAfterGroupToggle(
                beforeRows: collapsed,
                afterRows: expanded,
                selectedIndex: 0,
                toggledGroup: "A"
            ),
            0
        )
    }

    func testToolListSelectionPreservedAcrossToolCollapse() throws {
        let tool = try sampleTool(id: "splash", name: "Splash")
        let other = try sampleTool(id: "other", name: "Other")
        let stop = ActionMatch(
            toolId: "splash",
            toolName: "Splash",
            actionId: "stop",
            label: "停止",
            key: "stop",
            kind: .action,
            score: 1
        )
        let expanded: [SpotlightRowKind] = [
            .groupHeader(name: "AI", collapsed: false, count: 2),
            .toolHeader(tool: tool, expanded: true),
            .action(match: stop),
            .toolHeader(tool: other, expanded: false),
        ]
        let collapsed: [SpotlightRowKind] = [
            .groupHeader(name: "AI", collapsed: false, count: 2),
            .toolHeader(tool: tool, expanded: false),
            .toolHeader(tool: other, expanded: false),
        ]

        // Tool header stays selected.
        XCTAssertEqual(
            ToolListSelectionPreservation.selectionAfterToolToggle(
                beforeRows: expanded,
                afterRows: collapsed,
                selectedIndex: 1,
                toggledToolId: "splash"
            ),
            1
        )

        // Action inside collapsed tool → tool header.
        XCTAssertEqual(
            ToolListSelectionPreservation.selectionAfterToolToggle(
                beforeRows: expanded,
                afterRows: collapsed,
                selectedIndex: 2,
                toggledToolId: "splash"
            ),
            1
        )

        // Item after the tool keeps identity.
        let afterIdx = ToolListSelectionPreservation.selectionAfterToolToggle(
            beforeRows: expanded,
            afterRows: collapsed,
            selectedIndex: 3,
            toggledToolId: "splash"
        )
        XCTAssertEqual(afterIdx, 2)
        if case .toolHeader(let t, _) = collapsed[afterIdx] {
            XCTAssertEqual(t.id, "other")
        } else {
            XCTFail("expected other tool")
        }
    }

    private func sampleTool(id: String = "splash", name: String = "Splash 本地 AI") throws -> ToolView {
        var obj = try JSONSerialization.jsonObject(with: fixture("tool_view")) as! [String: Any]
        obj["id"] = id
        obj["name"] = name
        if var status = obj["status"] as? [String: Any] {
            status["tool_id"] = id
            obj["status"] = status
        }
        let data = try JSONSerialization.data(withJSONObject: obj)
        return try JSONDecoder().decode(ToolView.self, from: data)
    }

    private func fixture(_ name: String) throws -> Data {
        let url = Bundle.module.url(forResource: name, withExtension: "json", subdirectory: "Fixtures")
            ?? Bundle.module.url(forResource: name, withExtension: "json")
        guard let url else {
            throw NSError(domain: "fixture", code: 1, userInfo: [NSLocalizedDescriptionKey: name])
        }
        return try Data(contentsOf: url)
    }
}

// SearchHit needs a memberwise init for tests — add via extension using decode.
private extension SearchHit {
    init(toolId: String, toolName: String, actionId: String, modelId: String?, label: String, score: Double, matchKind: MatchKind) {
        var dict: [String: Any] = [
            "toolId": toolId,
            "toolName": toolName,
            "actionId": actionId,
            "label": label,
            "score": score,
            "matchKind": matchKind.rawValue,
        ]
        if let modelId { dict["modelId"] = modelId }
        let data = try! JSONSerialization.data(withJSONObject: dict)
        self = try! JSONDecoder().decode(SearchHit.self, from: data)
    }
}
