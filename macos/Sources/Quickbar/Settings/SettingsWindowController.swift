import AppKit
import QuickbarKit
import SwiftUI

final class SettingsWindowController: NSWindowController, NSWindowDelegate {
    private let model: SettingsViewModel
    private var saveWork: DispatchWorkItem?

    init(client: IPCClient) {
        self.model = SettingsViewModel(client: client)
        let root = SettingsRootView(model: model)
        let hosting = NSHostingController(rootView: root)
        // Low horizontal resistance so SwiftUI content can shrink with the window;
        // sidebar width is fixed inside SettingsRootView.
        hosting.view.translatesAutoresizingMaskIntoConstraints = true
        hosting.view.autoresizingMask = [.width, .height]
        hosting.view.setContentHuggingPriority(.defaultLow, for: .horizontal)
        hosting.view.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: WindowGeometryStore.defaultWidth, height: WindowGeometryStore.defaultHeight),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.title = "Quickbar 设置"
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.backgroundColor = SettingsTheme.windowBackground
        window.appearance = NSApp.appearance
        window.contentViewController = hosting
        window.minSize = NSSize(width: WindowGeometryStore.minWidth, height: WindowGeometryStore.minHeight)
        window.contentMinSize = NSSize(width: WindowGeometryStore.minWidth, height: WindowGeometryStore.minHeight)
        window.isReleasedWhenClosed = false
        window.center()
        super.init(window: window)
        window.delegate = self
        restoreGeometry()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

    var viewModel: SettingsViewModel { model }

    func applyTheme(_ theme: ThemeStatus) {
        window?.appearance = SpotlightChrome.appearance(for: theme)
        window?.backgroundColor = SettingsTheme.windowBackground
        window?.contentView?.needsDisplay = true
    }

    func showSettings() {
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
        showWindow(nil)
        window?.makeKeyAndOrderFront(nil)
        if let raw = ProcessInfo.processInfo.environment["QUICKBAR_SETTINGS_TAB"],
           let tab = SettingsTabId(rawValue: raw) {
            model.tab = tab
        }
        model.resetScrollPosition()
        Task { await model.boot() }
    }

    func handleEvent(_ frame: EventFrame) {
        model.handleEvent(frame)
    }

    func windowWillClose(_ notification: Notification) {
        persistGeometry(force: true)
        model.resetScrollPosition()
        // Stay accessory when no other regular windows need focus.
        if !(NSApp.windows.contains { $0 !== window && $0.isVisible && $0.canBecomeKey }) {
            NSApp.setActivationPolicy(.accessory)
        }
    }

    func windowDidResize(_ notification: Notification) {
        schedulePersist()
    }

    func windowDidMove(_ notification: Notification) {
        schedulePersist()
    }

    private func schedulePersist() {
        saveWork?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.persistGeometry(force: false) }
        saveWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25, execute: work)
    }

    private func restoreGeometry() {
        guard let window else { return }
        let screen = window.screen ?? NSScreen.main
        let frame = screen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let loaded = WindowGeometryStore.load().settings
        let geo: WindowGeometry
        if let loaded {
            // window_state.json uses top-left Cocoa-ish coords from previous Tauri; clamp in screen space.
            geo = WindowGeometryStore.clamp(
                loaded,
                monX: frame.minX,
                monY: frame.minY,
                monW: frame.width,
                monH: frame.height
            )
        } else {
            geo = WindowGeometryStore.defaultCentered(
                monX: frame.minX,
                monY: frame.minY,
                monW: frame.width,
                monH: frame.height
            )
        }
        // Convert top-origin storage (y from bottom in AppKit already if we store AppKit frames).
        window.setFrame(NSRect(x: geo.x, y: geo.y, width: geo.width, height: geo.height), display: false)
    }

    private func persistGeometry(force: Bool) {
        guard let window else { return }
        let f = window.frame
        let geo = WindowGeometry(x: f.origin.x, y: f.origin.y, width: f.size.width, height: f.size.height)
        try? WindowGeometryStore.saveSettings(geo)
        _ = force
    }
}
