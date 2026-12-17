import AppKit
import QuartzCore

final class SpotlightPanel: NSPanel {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }

    let effectView = NSVisualEffectView()
    let tintView = NSView()
    private var maskLayer = CAShapeLayer()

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
        hasShadow = false
        hidesOnDeactivate = false
        isMovableByWindowBackground = false
        becomesKeyOnlyIfNeeded = false
        titleVisibility = .hidden
        titlebarAppearsTransparent = true

        effectView.material = .hudWindow
        effectView.blendingMode = .behindWindow
        effectView.state = .active
        effectView.wantsLayer = true
        contentView = effectView

        tintView.wantsLayer = true
        tintView.layer?.backgroundColor = NSColor.black.withAlphaComponent(0.08).cgColor
        effectView.addSubview(tintView)

        effectView.layer?.mask = maskLayer
        updateCornerMask(height: 72, corner: 28)
    }

    override func layoutIfNeeded() {
        super.layoutIfNeeded()
        tintView.frame = effectView.bounds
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
        let alpha = CGFloat(p) / 100.0
        tintView.alphaValue = 1.0 - alpha + 0.05
        alphaValue = max(alpha, 0.55)
    }

    func updateCornerMask(height: CGFloat, corner: CGFloat) {
        let bounds = CGRect(x: 0, y: 0, width: frame.width, height: height)
        let path = CGPath(roundedRect: bounds, cornerWidth: corner, cornerHeight: corner, transform: nil)
        maskLayer.frame = bounds
        maskLayer.path = path
        effectView.layer?.mask = maskLayer
    }
}
