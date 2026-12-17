import AppKit

final class StatusItemController {
    private let item: NSStatusItem
    private let onOpen: () -> Void
    private let onSettings: () -> Void
    private let onCheckUpdates: () -> Void
    private let onFullQuit: () -> Void
    private let onQuit: () -> Void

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
            if let img = loadTrayImage() {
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

    @objc private func statusClicked(_ sender: NSStatusBarButton) {
        guard let event = NSApp.currentEvent else {
            onOpen()
            return
        }
        if event.type == .rightMouseUp {
            showMenu()
        } else {
            onOpen()
        }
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

    private func loadTrayImage() -> NSImage? {
        if let url = Bundle.module.url(forResource: "tray-template", withExtension: "png") {
            let img = NSImage(contentsOf: url)
            img?.isTemplate = true
            return img
        }
        return nil
    }
}
