import AppKit
import QuickbarKit

final class StatusItemController {
    private let item: NSStatusItem
    private let onOpen: () -> Void
    private let onSettings: () -> Void
    private let onCheckUpdates: () -> Void
    private let onFullQuit: () -> Void
    private let onQuit: () -> Void

    /// Menu layout (mirrors the host app's menu naming/order).
    /// Startup diagnostics live in Settings → 维护, not the menu bar.
    static let menuTitles: [String?] = MenuBarLayout.titles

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

    /// Keep a concise tray tooltip when startup guidance is active; actions live in Settings.
    func setStartupGuidance(_ message: DaemonStartupGuidance.Message?) {
        if let message {
            item.button?.toolTip = "\(message.title)\n\(message.body)"
        }
    }

    func clearStartupGuidance() {
        // Tooltip cleared by caller when daemon is healthy.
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
}
