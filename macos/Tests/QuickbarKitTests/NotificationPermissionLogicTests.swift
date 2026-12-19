import XCTest
@testable import QuickbarKit

final class NotificationPermissionLogicTests: XCTestCase {
    func testDeniedHintIsVisible() {
        XCTAssertTrue(NotificationPermissionLogic.hintVisible(denied: true))
        XCTAssertTrue(NotificationPermissionLogic.hintVisible(statusRawValue: 1))
        XCTAssertEqual(
            NotificationPermissionLogic.deniedHint,
            "通知未授权，自动化完成通知不会出现"
        )
        XCTAssertEqual(NotificationPermissionLogic.openSettingsTitle, "打开系统设置")
        XCTAssertEqual(
            NotificationPermissionLogic.settingsURLString,
            "x-apple.systempreferences:com.apple.preference.notifications"
        )
    }

    func testHintHidesAfterAuthorizationRestored() {
        XCTAssertFalse(NotificationPermissionLogic.hintVisible(denied: false))
        // authorized = 2, notDetermined = 0, provisional = 3
        XCTAssertFalse(NotificationPermissionLogic.hintVisible(statusRawValue: 0))
        XCTAssertFalse(NotificationPermissionLogic.hintVisible(statusRawValue: 2))
        XCTAssertFalse(NotificationPermissionLogic.hintVisible(statusRawValue: 3))
    }
}
