import AppKit
import QuickbarKit

final class StatusItemController {
    private let item: NSStatusItem
    private let onOpen: () -> Void
    private let onSettings: () -> Void
    private let onCheckUpdates: () -> Void
    private let onFullQuit: () -> Void
    private let onQuit: () -> Void
    private var onRetryDaemon: (() -> Void)?
    private var onOpenPrivacySettings: (() -> Void)?
    private var guidance: DaemonStartupGuidance.Message?

    /// Menu layout (mirrors the host app's menu naming/order).
    static let menuTitles: [String?] = [
        "打开 Quickbar",
        nil,
        "设置",
        "检查更新…",
        nil,
        "完全退出…",
        "退出",
    ]

    init(
        onOpen: @escaping () -> Void,
        onSettings: @escaping () -> Void,
        onCheckUpdates: @escaping () -> Void,
        onFullQuit: @escaping () -> Void,
        onQuit: @escaping () -> Void
    ) {
        self.onOpen = onOpen
        self.onSettings = onSettings
        self.onCheckUpdates = onCheckUpdates
        self.onFullQuit = onFullQuit
        self.onQuit = onQuit
        item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        if let button = item.button {
            if let img = AppResources.trayImage() {
                button.image = img
            } else {
                button.image = NSImage(systemSymbolName: "magnifyingglass", accessibilityDescription: "Quickbar")
            }
            button.image?.isTemplate = true
            button.action = #selector(statusClicked(_:))
            button.target = self
            button.sendAction(on: [.leftMouseUp, .rightMouseUp])
        }
        item.menu = nil
    }

    func setTooltip(_ text: String) {
        item.button?.toolTip = text
    }

    func setStartupGuidance(
        _ message: DaemonStartupGuidance.Message?,
        onRetryDaemon: (() -> Void)? = nil,
        onOpenPrivacySettings: (() -> Void)? = nil
    ) {
        guidance = message
        self.onRetryDaemon = onRetryDaemon
        self.onOpenPrivacySettings = onOpenPrivacySettings
        if let message {
            item.button?.toolTip = "\(message.title)\n\(message.body)"
        }
    }

    func clearStartupGuidance() {
        guidance = nil
        onRetryDaemon = nil
        onOpenPrivacySettings = nil
    }

    @objc private func statusClicked(_ sender: NSStatusBarButton) {
        // Left and right click both open the status menu; Spotlight opens from
        // the menu item or the global hotkey.
        showMenu()
    }

    private func showMenu() {
        let menu = NSMenu()
        let open = menu.addItem(withTitle: "打开 Quickbar", action: #selector(openAction), keyEquivalent: "")
        open.target = self
        menu.addItem(.separator())
        let settings = NSMenuItem(title: "设置", action: #selector(settingsAction), keyEquivalent: ",")
        settings.keyEquivalentModifierMask = [.command]
        settings.target = self
        menu.addItem(settings)
        let updates = menu.addItem(withTitle: "检查更新…", action: #selector(checkUpdatesAction), keyEquivalent: "")
        updates.target = self

        if let guidance {
            menu.addItem(.separator())
            if guidance.showOpenSettings {
                let privacy = menu.addItem(
                    withTitle: "打开可移除卷权限设置…",
                    action: #selector(openPrivacyAction),
                    keyEquivalent: ""
                )
                privacy.target = self
            }
            if guidance.showRetryDaemon {
                let retry = menu.addItem(
                    withTitle: "重试启动 daemon",
                    action: #selector(retryDaemonAction),
                    keyEquivalent: ""
                )
                retry.target = self
            }
        }

        menu.addItem(.separator())
        let fullQuit = menu.addItem(withTitle: "完全退出…", action: #selector(fullQuitAction), keyEquivalent: "")
        fullQuit.target = self
        let quit = menu.addItem(withTitle: "退出", action: #selector(quitAction), keyEquivalent: "q")
        quit.target = self
        self.item.menu = menu
        item.button?.performClick(nil)
        DispatchQueue.main.async { [weak self] in
            self?.item.menu = nil
        }
    }

    @objc private func openAction() { onOpen() }
    @objc private func settingsAction() { onSettings() }
    @objc private func checkUpdatesAction() { onCheckUpdates() }
    @objc private func fullQuitAction() { onFullQuit() }
    @objc private func quitAction() { onQuit() }
    @objc private func retryDaemonAction() { onRetryDaemon?() }
    @objc private func openPrivacyAction() { onOpenPrivacySettings?() }
}
