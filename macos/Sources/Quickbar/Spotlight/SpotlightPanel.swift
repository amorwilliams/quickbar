import AppKit
import QuartzCore

final class SpotlightPanel: NSPanel {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }

    let rootView = NSView()
    let effectView = NSVisualEffectView()
    let tintView = NSView()
    /// Transparent overlay hosting the actual UI controls above the vibrancy layer.
    let overlayView = NSView()

    init() {
        super.init(
            contentRect: NSRect(x: 0, y: 0, width: 680, height: 72),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        isFloatingPanel = true
        level = .statusBar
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
        rootView.layer?.masksToBounds = true
        rootView.layer?.backgroundColor = NSColor.clear.cgColor
        contentView = rootView

        effectView.material = .hudWindow
        effectView.blendingMode = .behindWindow
        effectView.state = .active
        effectView.translatesAutoresizingMaskIntoConstraints = false
        rootView.addSubview(effectView)

        tintView.wantsLayer = true
        tintView.layer?.backgroundColor = NSColor.black.withAlphaComponent(0.08).cgColor
        tintView.translatesAutoresizingMaskIntoConstraints = false
        rootView.addSubview(tintView)

        overlayView.wantsLayer = true
        overlayView.layer?.backgroundColor = NSColor.clear.cgColor
        overlayView.translatesAutoresizingMaskIntoConstraints = false
        rootView.addSubview(overlayView)

        NSLayoutConstraint.activate([
            effectView.leadingAnchor.constraint(equalTo: rootView.leadingAnchor),
            effectView.trailingAnchor.constraint(equalTo: rootView.trailingAnchor),
            effectView.topAnchor.constraint(equalTo: rootView.topAnchor),
            effectView.bottomAnchor.constraint(equalTo: rootView.bottomAnchor),
            tintView.leadingAnchor.constraint(equalTo: rootView.leadingAnchor),
            tintView.trailingAnchor.constraint(equalTo: rootView.trailingAnchor),
            tintView.topAnchor.constraint(equalTo: rootView.topAnchor),
            tintView.bottomAnchor.constraint(equalTo: rootView.bottomAnchor),
            overlayView.leadingAnchor.constraint(equalTo: rootView.leadingAnchor),
            overlayView.trailingAnchor.constraint(equalTo: rootView.trailingAnchor),
            overlayView.topAnchor.constraint(equalTo: rootView.topAnchor),
            overlayView.bottomAnchor.constraint(equalTo: rootView.bottomAnchor),
        ])

        updateCornerMask(height: 72, corner: 28)
    }

    override func layoutIfNeeded() {
        super.layoutIfNeeded()
        updateCornerMask(height: frame.height, corner: frame.height <= 80 ? 28 : 18)
    }

    func setSolidFallback(_ solid: Bool) {
        if solid {
            effectView.material = .windowBackground
            effectView.blendingMode = .withinWindow
            tintView.layer?.backgroundColor = NSColor.windowBackgroundColor.cgColor
            tintView.alphaValue = 1
        } else {
            effectView.material = .hudWindow
            effectView.blendingMode = .behindWindow
            tintView.layer?.backgroundColor = NSColor.black.withAlphaComponent(0.08).cgColor
        }
    }

    func setSurfaceOpacity(_ percent: UInt8) {
        let p = max(55, min(100, Int(percent)))
        effectView.alphaValue = CGFloat(p) / 100.0
        tintView.alphaValue = 1.0
    }

    func updateCornerMask(height: CGFloat, corner: CGFloat) {
        _ = height
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        rootView.layer?.cornerRadius = corner
        rootView.layer?.masksToBounds = true
        CATransaction.commit()
    }
}
