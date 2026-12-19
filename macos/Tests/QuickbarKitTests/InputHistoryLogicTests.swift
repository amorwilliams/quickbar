import XCTest
@testable import QuickbarKit

final class InputHistoryLogicTests: XCTestCase {
    func testPushDedupesAndKeepsLatest() {
        var history = InputHistoryLogic()
        history.push("alpha")
        history.push("beta")
        history.push("alpha")
        XCTAssertEqual(history.entries, ["beta", "alpha"])
        XCTAssertEqual(history.count, 2)
    }

    func testPushIgnoresEmptyAndCapsAtFifty() {
        var history = InputHistoryLogic()
        history.push("   ")
        history.push("")
        XCTAssertEqual(history.count, 0)

        for i in 1...55 {
            history.push("item-\(i)")
        }
        XCTAssertEqual(history.count, 50)
        XCTAssertEqual(history.entries.first, "item-6")
        XCTAssertEqual(history.entries.last, "item-55")
        XCTAssertFalse(history.entries.contains("item-1"))
    }

    func testUpDownSequenceRestoresDraft() {
        var history = InputHistoryLogic()
        history.push("one")
        history.push("two")
        history.push("three")

        XCTAssertEqual(history.up(savingDraftIfNeeded: "draft-now"), "three")
        XCTAssertEqual(history.up(savingDraftIfNeeded: "ignored"), "two")
        XCTAssertEqual(history.up(savingDraftIfNeeded: "ignored"), "one")
        XCTAssertEqual(history.up(savingDraftIfNeeded: "ignored"), "one")
        XCTAssertTrue(history.isBrowsing)
        XCTAssertEqual(history.draft, "draft-now")

        XCTAssertEqual(history.down(), "two")
        XCTAssertEqual(history.down(), "three")
        XCTAssertEqual(history.down(), "draft-now")
        XCTAssertFalse(history.isBrowsing)
        XCTAssertNil(history.down())
    }

    func testNoteEditedLeavesBrowseMode() {
        var history = InputHistoryLogic()
        history.push("sent")
        XCTAssertEqual(history.up(savingDraftIfNeeded: "wip"), "sent")
        history.noteEdited()
        XCTAssertFalse(history.isBrowsing)
        XCTAssertEqual(history.up(savingDraftIfNeeded: "wip-edited"), "sent")
        XCTAssertEqual(history.draft, "wip-edited")
    }

    func testSelectedListItemKeepsArrowNavigation() {
        XCTAssertEqual(
            InputHistoryNavLogic.decide(
                direction: .up,
                hasSelectedListItem: true,
                hasTextSelection: false,
                caretOnFirstLine: true,
                isBrowsingHistory: false,
                historyCount: 3
            ),
            .listNavigation
        )
        XCTAssertEqual(
            InputHistoryNavLogic.decide(
                direction: .down,
                hasSelectedListItem: true,
                hasTextSelection: false,
                caretOnFirstLine: true,
                isBrowsingHistory: true,
                historyCount: 3
            ),
            .listNavigation
        )
    }

    func testNoSelectionBrowsesHistoryWhenCaretAllows() {
        XCTAssertEqual(
            InputHistoryNavLogic.decide(
                direction: .up,
                hasSelectedListItem: false,
                hasTextSelection: false,
                caretOnFirstLine: true,
                isBrowsingHistory: false,
                historyCount: 2
            ),
            .historyUp
        )
        XCTAssertEqual(
            InputHistoryNavLogic.decide(
                direction: .up,
                hasSelectedListItem: false,
                hasTextSelection: true,
                caretOnFirstLine: true,
                isBrowsingHistory: false,
                historyCount: 2
            ),
            .passThrough
        )
        XCTAssertEqual(
            InputHistoryNavLogic.decide(
                direction: .up,
                hasSelectedListItem: false,
                hasTextSelection: false,
                caretOnFirstLine: false,
                isBrowsingHistory: false,
                historyCount: 2
            ),
            .passThrough
        )
        XCTAssertEqual(
            InputHistoryNavLogic.decide(
                direction: .down,
                hasSelectedListItem: false,
                hasTextSelection: false,
                caretOnFirstLine: true,
                isBrowsingHistory: false,
                historyCount: 2
            ),
            .passThrough
        )
        XCTAssertEqual(
            InputHistoryNavLogic.decide(
                direction: .down,
                hasSelectedListItem: false,
                hasTextSelection: true,
                caretOnFirstLine: true,
                isBrowsingHistory: true,
                historyCount: 2
            ),
            .historyDown
        )
        XCTAssertFalse(
            InputHistoryNavLogic.isCaretOnFirstLine(text: "a\nb", selectedLocation: 3)
        )
        XCTAssertTrue(
            InputHistoryNavLogic.isCaretOnFirstLine(text: "ab", selectedLocation: 2)
        )
    }

    func testSimulatedSequenceLog() throws {
        var history = InputHistoryLogic()
        var field = ""
        var lines: [String] = []

        func snapshot(_ action: String) {
            let mode = history.isBrowsing ? "browse" : "draft"
            lines.append(
                "\(action) field=\(field.debugDescription) mode=\(mode) entries=\(history.entries)"
            )
        }

        history.push("first prompt")
        snapshot("push first prompt")
        history.push("second prompt")
        snapshot("push second prompt")
        history.push("third prompt")
        snapshot("push third prompt")

        field = "editing draft"
        snapshot("draft ready")

        if let text = history.up(savingDraftIfNeeded: field) { field = text }
        snapshot("up")
        if let text = history.up(savingDraftIfNeeded: field) { field = text }
        snapshot("up")
        if let text = history.up(savingDraftIfNeeded: field) { field = text }
        snapshot("up")
        if let text = history.down() { field = text }
        snapshot("down")
        if let text = history.down() { field = text }
        snapshot("down")
        if let text = history.down() { field = text }
        snapshot("down restore draft")

        XCTAssertEqual(field, "editing draft")
        XCTAssertFalse(history.isBrowsing)

        let dir = URL(fileURLWithPath: "/tmp/quickbar-input-history", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let log = lines.joined(separator: "\n") + "\n"
        try log.write(to: dir.appendingPathComponent("sequence.log"), atomically: true, encoding: .utf8)
    }
}
