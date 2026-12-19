import XCTest
@testable import QuickbarKit

final class ToolGroupCollapseTests: XCTestCase {
    private func tool(_ id: String) -> ToolView {
        let json = """
        {"id":"\(id)","name":"\(id)","type":"bash","actions":[],"models":[],
         "status":{"tool_id":"\(id)","kind":"unknown","label":""},
         "busy":false,"pinned":false,"usageScore":0,"permissions":[],
         "dangerousPermissions":false,"permissionsAcked":false,"source":"user",
         "keywords":[],"aliases":[],"editable":true}
        """
        return try! JSONDecoder().decode(ToolView.self, from: Data(json.utf8))
    }

    private func rows() -> [SpotlightRowKind] {
        [
            .groupHeader(name: "系统", collapsed: false, count: 2),   // 0
            .toolHeader(tool: tool("a"), expanded: true),              // 1
            .action(match: ActionMatch(
                toolId: "a", toolName: "a", actionId: "run", label: "a/run", key: "a:run",
                kind: .action, score: 1, source: .local
            )),                                                        // 2
            .toolHeader(tool: tool("b"), expanded: false),             // 3
            .groupHeader(name: "常用", collapsed: false, count: 1),   // 4
            .toolHeader(tool: tool("c"), expanded: false),             // 5
        ]
    }

    func testActionRowCollapsesToItsGroup() {
        XCTAssertEqual(
            ToolGroupCollapse.parentGroupIndex(rows: rows(), selectedIndex: 2),
            0
        )
    }

    func testToolHeaderInsideGroupFindsParent() {
        XCTAssertEqual(
            ToolGroupCollapse.parentGroupIndex(rows: rows(), selectedIndex: 3),
            0
        )
        XCTAssertEqual(
            ToolGroupCollapse.parentGroupIndex(rows: rows(), selectedIndex: 5),
            4
        )
    }

    func testGroupHeaderIsNotItsOwnParent() {
        XCTAssertNil(ToolGroupCollapse.parentGroupIndex(rows: rows(), selectedIndex: 0))
        XCTAssertNil(ToolGroupCollapse.parentGroupIndex(rows: rows(), selectedIndex: 4))
    }

    func testOutOfRangeAndEmptyRows() {
        XCTAssertNil(ToolGroupCollapse.parentGroupIndex(rows: [], selectedIndex: 0))
        XCTAssertNil(ToolGroupCollapse.parentGroupIndex(rows: rows(), selectedIndex: 99))
        XCTAssertNil(ToolGroupCollapse.parentGroupIndex(rows: rows(), selectedIndex: -1))
    }

    func testActionRowCollapsesItsToolOneLevelAtATime() {
        // ← from an action must close the tool it belongs to, not the whole group.
        XCTAssertEqual(
            ToolGroupCollapse.parentToolIndex(rows: rows(), selectedIndex: 2),
            1
        )
        // Rows that are not actions have no parent tool.
        XCTAssertNil(ToolGroupCollapse.parentToolIndex(rows: rows(), selectedIndex: 1))
        XCTAssertNil(ToolGroupCollapse.parentToolIndex(rows: rows(), selectedIndex: 0))
        XCTAssertNil(ToolGroupCollapse.parentToolIndex(rows: [], selectedIndex: 0))
    }
}
