import Foundation

/// Settings copy and visibility for a denied notification authorization.
public enum NotificationPermissionLogic {
    public static let deniedHint = "通知未授权，自动化完成通知不会出现"
    public static let openSettingsTitle = "打开系统设置"
    public static let settingsURLString =
        "x-apple.systempreferences:com.apple.preference.notifications"

    /// Hint is visible only while authorization is denied.
    public static func hintVisible(denied: Bool) -> Bool {
        denied
    }

    /// `UNAuthorizationStatus.denied` is the only state that should keep the hint.
    public static func isDenied(statusRawValue: Int) -> Bool {
        // UNAuthorizationStatus.denied == 1
        statusRawValue == 1
    }

    public static func hintVisible(statusRawValue: Int) -> Bool {
        hintVisible(denied: isDenied(statusRawValue: statusRawValue))
    }
}
