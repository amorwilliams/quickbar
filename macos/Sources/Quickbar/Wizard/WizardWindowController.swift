import AppKit
import QuickbarKit
import SwiftUI

final class WizardWindowController: NSWindowController, NSWindowDelegate {
    private let model: WizardViewModel

    init(client: IPCClient) {
        self.model = WizardViewModel(client: client)
        let hosting = NSHostingController(rootView: WizardRootView(model: model))
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 760, height: 560),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        window.title = "Quickbar 安装向导"
        window.contentViewController = hosting
        window.minSize = NSSize(width: 640, height: 480)
        window.isReleasedWhenClosed = false
        window.center()
        super.init(window: window)
        window.delegate = self
        model.onFinished = { [weak self] in
            self?.window?.close()
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    var viewModel: WizardViewModel { model }

    func showWizard() {
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
        showWindow(nil)
        window?.makeKeyAndOrderFront(nil)
        Task { await model.boot() }
    }

    func windowWillClose(_ notification: Notification) {
        if !(NSApp.windows.contains { $0 !== window && $0.isVisible && $0.canBecomeKey }) {
            NSApp.setActivationPolicy(.accessory)
        }
    }
}
