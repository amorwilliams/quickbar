import XCTest
@testable import QuickbarKit

final class ShortcutConflictLogicTests: XCTestCase {
    private let panel = ShortcutConflictLogic.Action(
        id: "global",
        title: "打开 Quickbar 面板",
        accelerator: "CommandOrControl+Shift+Space"
    )

    func testDuplicateCombination() {
        let creator = ShortcutConflictLogic.Action(
            id: "creator",
            title: "用 AI 创建工具",
            accelerator: "CommandOrControl+Shift+Space"
        )
        let conflict = ShortcutConflictLogic.detect(
            accelerator: creator.accelerator,
            selfId: creator.id,
            others: [panel, creator]
        )
        XCTAssertEqual(
            conflict,
            .duplicate(otherId: "global", otherTitle: "打开 Quickbar 面板")
        )
        XCTAssertEqual(ShortcutConflictLogic.message(for: conflict), "与「打开 Quickbar 面板」冲突")
    }

    func testSystemReserved() {
        XCTAssertEqual(
            ShortcutConflictLogic.detect(
                accelerator: "Command+Q",
                selfId: "global",
                others: [panel]
            ),
            .reserved
        )
        XCTAssertEqual(
            ShortcutConflictLogic.detect(
                accelerator: "CommandOrControl+Space",
                selfId: "creator",
                others: []
            ),
            .reserved
        )
        XCTAssertEqual(ShortcutConflictLogic.message(for: .reserved), "系统保留")
        XCTAssertTrue(ShortcutConflictLogic.isReserved("⌘Space"))
        XCTAssertTrue(ShortcutConflictLogic.isReserved("cmd+shift+3"))
    }

    func testModifierOrderAndCaseAreEquivalent() {
        XCTAssertTrue(ShortcutConflictLogic.equivalent("⌘+⇧+K", "⇧⌘K"))
        XCTAssertTrue(ShortcutConflictLogic.equivalent("Command+Shift+K", "shift+cmd+k"))
        XCTAssertTrue(
            ShortcutConflictLogic.equivalent(
                "CommandOrControl+Shift+K",
                "⇧⌘K"
            )
        )
        XCTAssertEqual(
            ShortcutConflictLogic.canonicalize("⌘+⇧+K"),
            ShortcutConflictLogic.canonicalize("Shift+Command+K")
        )
    }

    func testDefaultPanelIsNotReserved() {
        XCTAssertFalse(ShortcutConflictLogic.isReserved("CommandOrControl+Shift+Space"))
        XCTAssertFalse(ShortcutConflictLogic.isReserved("CommandOrControl+Shift+K"))
        XCTAssertEqual(
            ShortcutConflictLogic.detect(
                accelerator: "CommandOrControl+Shift+K",
                selfId: "creator",
                others: [panel]
            ),
            .none
        )
    }

    func testEmptyAcceleratorIsNotAConflict() {
        XCTAssertEqual(
            ShortcutConflictLogic.detect(accelerator: "", selfId: "global", others: [panel]),
            .none
        )
    }

    func testConflictFixtureExport() throws {
        let creator = ShortcutConflictLogic.Action(
            id: "creator",
            title: "用 AI 创建工具",
            accelerator: "⇧⌘Space"
        )
        let panelDup = ShortcutConflictLogic.Action(
            id: "global",
            title: "打开 Quickbar 面板",
            accelerator: "CommandOrControl+Shift+Space"
        )
        let all = ShortcutConflictLogic.detectAll([panelDup, creator])
        var lines = [
            "reserved: \(ShortcutConflictLogic.reservedDisplay.joined(separator: ", "))",
            "equiv ⌘+⇧+K vs ⇧⌘K: \(ShortcutConflictLogic.equivalent("⌘+⇧+K", "⇧⌘K"))",
            "canon Command+Q: \(ShortcutConflictLogic.canonicalize("Command+Q") ?? "")",
        ]
        for action in [panelDup, creator] {
            let conflict = all[action.id] ?? .none
            let message = ShortcutConflictLogic.message(for: conflict) ?? "ok"
            lines.append("\(action.id) \(action.accelerator) → \(message)")
        }
        let reserved = ShortcutConflictLogic.detect(
            accelerator: "Command+Q",
            selfId: "global",
            others: []
        )
        lines.append("Command+Q → \(ShortcutConflictLogic.message(for: reserved) ?? "ok")")

        let dir = URL(fileURLWithPath: "/tmp/quickbar-stability", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try lines.joined(separator: "\n").write(
            to: dir.appendingPathComponent("shortcut-conflict.txt"),
            atomically: true,
            encoding: .utf8
        )
        XCTAssertEqual(ShortcutConflictLogic.message(for: all["creator"] ?? .none), "与「打开 Quickbar 面板」冲突")
    }
}
