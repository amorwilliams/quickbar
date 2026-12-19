import AppKit
import QuickbarKit

/// Rounded translucent surface used for the search capsule and body card.
final class SpotlightSurfaceView: NSView {
    private let effectView = NSVisualEffectView()
    private let tintView = NSView()
    private let borderLayer = CALayer()
    private var corner: CGFloat = 16
    private var opacityPercent: UInt8 = 93
    private var solidFallback = false

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.masksToBounds = true

        effectView.material = .hudWindow
        effectView.blendingMode = .behindWindow
        effectView.state = .active
        effectView.autoresizingMask = [.width, .height]
        addSubview(effectView)

        tintView.wantsLayer = true
        tintView.autoresizingMask = [.width, .height]
        addSubview(tintView)

        borderLayer.borderWidth = 1
        layer?.addSublayer(borderLayer)
        applyAppearance()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layout() {
        super.layout()
        effectView.frame = bounds
        tintView.frame = bounds
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer?.cornerRadius = corner
        effectView.layer?.cornerRadius = corner
        effectView.layer?.masksToBounds = true
        tintView.layer?.cornerRadius = corner
        tintView.layer?.masksToBounds = true
        borderLayer.frame = bounds
        borderLayer.cornerRadius = corner
        CATransaction.commit()
    }

    func configure(cornerRadius: CGFloat, opacityPercent: UInt8, solid: Bool) {
        if corner == cornerRadius, self.opacityPercent == opacityPercent, solidFallback == solid {
            return
        }
        corner = cornerRadius
        self.opacityPercent = opacityPercent
        solidFallback = solid
        applyAppearance()
        needsLayout = true
    }

    func applyAppearance() {
        if solidFallback {
            effectView.material = .windowBackground
            effectView.blendingMode = .withinWindow
            effectView.alphaValue = 1
            tintView.layer?.backgroundColor = SpotlightTokens.cg(SettingsTheme.windowBackground, in: self)
            tintView.alphaValue = 1
        } else {
            effectView.material = .hudWindow
            effectView.blendingMode = .behindWindow
            effectView.alphaValue = 1
            tintView.layer?.backgroundColor = SpotlightTokens.cg(
                SpotlightTokens.surfaceFill(opacityPercent: opacityPercent),
                in: self
            )
            tintView.alphaValue = 1
        }
        borderLayer.borderColor = SpotlightTokens.cg(SpotlightTokens.line.withAlphaComponent(0.65), in: self)
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        applyAppearance()
    }
}
