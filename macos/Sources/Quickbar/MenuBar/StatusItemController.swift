import AppKit

final class StatusItemController {
    private let item: NSStatusItem
    private let onToggle: () -> Void
    private let onSettings: () -> Void
    private let onWizard: () -> Void
    private let onReload: () -> Void
    private let onQuit: () -> Void

    init(
        onToggle: @escaping () -> Void,
        onSettings: @escaping () -> Void,
        onWizard: @escaping () -> Void,
        onReload: @escaping () -> Void,
        onQuit: @escaping () -> Void
    ) {
        self.onToggle = onToggle
        self.onSettings = onSettings
        self.onWizard = onWizard
        self.onReload = onReload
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
            onToggle()
            return
        }
        if event.type == .rightMouseUp {
            showMenu()
        } else {
            onToggle()
        }
    }

    private func showMenu() {
        let menu = NSMenu()
        menu.addItem(withTitle: "打开 Quickbar", action: #selector(toggleAction), keyEquivalent: "")
        let settings = NSMenuItem(title: "设置…", action: #selector(settingsAction), keyEquivalent: ",")
        settings.keyEquivalentModifierMask = [.command]
        menu.addItem(settings)
        menu.addItem(withTitle: "安装向导", action: #selector(wizardAction), keyEquivalent: "")
        menu.addItem(withTitle: "重新加载工具", action: #selector(reloadAction), keyEquivalent: "")
        menu.addItem(.separator())
        menu.addItem(withTitle: "退出 Quickbar", action: #selector(quitAction), keyEquivalent: "q")
        for item in menu.items {
            item.target = self
        }
        self.item.menu = menu
        item.button?.performClick(nil)
        DispatchQueue.main.async { [weak self] in
            self?.item.menu = nil
        }
    }

    @objc private func toggleAction() { onToggle() }
    @objc private func settingsAction() { onSettings() }
    @objc private func wizardAction() { onWizard() }
    @objc private func reloadAction() { onReload() }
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
