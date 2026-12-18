import XCTest
@testable import QuickbarKit

final class DraftConfirmationLogicTests: XCTestCase {
    func testCanConfirmRequiresDraftValidAndIdle() {
        XCTAssertTrue(
            DraftConfirmationLogic.canConfirmDraft(hasDraft: true, isValid: true, isBusy: false)
        )
        XCTAssertFalse(
            DraftConfirmationLogic.canConfirmDraft(hasDraft: false, isValid: true, isBusy: false)
        )
        XCTAssertFalse(
            DraftConfirmationLogic.canConfirmDraft(hasDraft: true, isValid: false, isBusy: false)
        )
        XCTAssertFalse(
            DraftConfirmationLogic.canConfirmDraft(hasDraft: true, isValid: true, isBusy: true)
        )
        XCTAssertFalse(
            DraftConfirmationLogic.canConfirmDraft(hasDraft: true, isValid: false, isBusy: true)
        )
    }

    func testCanRunSelectedOnlyWithoutDraft() {
        XCTAssertTrue(
            DraftConfirmationLogic.canRunSelected(hasDraft: false, isBusy: false, hasSelection: true)
        )
        XCTAssertFalse(
            DraftConfirmationLogic.canRunSelected(hasDraft: true, isBusy: false, hasSelection: true)
        )
        XCTAssertFalse(
            DraftConfirmationLogic.canRunSelected(hasDraft: false, isBusy: true, hasSelection: true)
        )
        XCTAssertFalse(
            DraftConfirmationLogic.canRunSelected(hasDraft: false, isBusy: false, hasSelection: false)
        )
    }

    func testConfirmButtonTitlesAndHint() {
        XCTAssertEqual(DraftConfirmationLogic.confirmButtonTitle(isEditing: false), "创建 (⌘⏎)")
        XCTAssertEqual(DraftConfirmationLogic.confirmButtonTitle(isEditing: true), "保存 (⌘⏎)")
        XCTAssertTrue(DraftConfirmationLogic.cancelButtonTitle().contains("Esc"))
        XCTAssertTrue(DraftConfirmationLogic.shortcutHintLine.contains("⌘⏎"))
        XCTAssertTrue(DraftConfirmationLogic.shortcutHintLine.contains("Esc"))
    }

    func testConfirmGateMatchesDraftEditValidity() {
        var edit = AutomationDraftEdit(name: "", prompt: "一分钟后告诉我纽约时间")
        XCTAssertFalse(
            DraftConfirmationLogic.canConfirmDraft(
                hasDraft: true,
                isValid: edit.isValid,
                isBusy: false
            )
        )
        edit.name = "纽约时间提醒"
        edit.timezone = "America/New_York"
        edit.allowedCapabilities = ["tool:us-time-notify:notify-ny"]
        XCTAssertTrue(edit.isValid)
        XCTAssertTrue(
            DraftConfirmationLogic.canConfirmDraft(
                hasDraft: true,
                isValid: edit.isValid,
                isBusy: false
            )
        )
        XCTAssertFalse(
            DraftConfirmationLogic.canConfirmDraft(
                hasDraft: true,
                isValid: edit.isValid,
                isBusy: true
            )
        )
    }
}
