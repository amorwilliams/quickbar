import AppKit
import QuartzCore
import QuickbarKit

final class SpotlightPanel: NSPanel {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }

    let rootView = NSView()
    /// Transparent overlay hosting the actual UI controls.
    let overlayView = NSView()
    /// Invoked when Escape is pressed while focus is outside the text editors.
    var onEscapeKey: (() -> Void)?

    init() {
        super.init(
            contentRect: NSRect(x: 0, y: 0, width: SpotlightGeometry.panelWidth, height: SpotlightGeometry.collapsedHeight),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        isFloatingPanel = true
        level = .floating
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        isOpaque = false
        backgroundColor = .clear
        hasShadow = true
        hidesOnDeactivate = false
        isMovableByWindowBackground = false
        becomesKeyOnlyIfNeeded = false
        titleVisibility = .hidden
        titlebarAppearsTransparent = true

        rootView.wantsLayer = true
        rootView.layer?.masksToBounds = false
        rootView.layer?.backgroundColor = NSColor.clear.cgColor
        contentView = rootView

        overlayView.wantsLayer = true
        overlayView.layer?.backgroundColor = NSColor.clear.cgColor
        overlayView.translatesAutoresizingMaskIntoConstraints = false
        rootView.addSubview(overlayView)

        NSLayoutConstraint.activate([
            overlayView.leadingAnchor.constraint(equalTo: rootView.leadingAnchor),
            overlayView.trailingAnchor.constraint(equalTo: rootView.trailingAnchor),
            overlayView.topAnchor.constraint(equalTo: rootView.topAnchor),
            overlayView.bottomAnchor.constraint(equalTo: rootView.bottomAnchor),
        ])
    }

    override func keyDown(with event: NSEvent) {
        if event.keyCode == 53 {
            onEscapeKey?()
            return
        }
        super.keyDown(with: event)
    }

    override func cancelOperation(_ sender: Any?) {
        onEscapeKey?()
    }

    func setSolidFallback(_ solid: Bool) {
        _ = solid
        // Surfaces are configured by the controller per-view.
    }

    func setSurfaceOpacity(_ percent: UInt8) {
        _ = percent
    }

    func updateCornerMask(height: CGFloat, corner: CGFloat) {
        _ = height
        _ = corner
        // Window chrome is transparent; capsule/body own their radii.
    }
}
