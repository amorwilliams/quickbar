import AppKit
import QuickbarKit

/// Rounded translucent card used inside the Spotlight panels. Colours update
/// with the effective appearance.
final class CardView: NSView {
    private let radius: CGFloat
    private let fillAlpha: CGFloat
    private let borderAlpha: CGFloat

    init(cornerRadius: CGFloat = 12, fillAlpha: CGFloat = 0.055, borderAlpha: CGFloat = 0.09) {
        self.radius = cornerRadius
        self.fillAlpha = fillAlpha
        self.borderAlpha = borderAlpha
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = cornerRadius
        layer?.borderWidth = 1
        layer?.masksToBounds = true
        applyColors()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override var wantsUpdateLayer: Bool { true }

    override func updateLayer() {
        layer?.cornerRadius = radius
        layer?.borderWidth = 1
        applyColors()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        needsDisplay = true
    }

    private func applyColors() {
        layer?.backgroundColor = SpotlightTokens.cg(NSColor.labelColor.withAlphaComponent(fillAlpha), in: self)
        layer?.borderColor = SpotlightTokens.cg(NSColor.labelColor.withAlphaComponent(borderAlpha), in: self)
    }
}

/// Rounded gradient tile with a centred white SF Symbol.
final class GradientIconTile: NSView {
    init(symbol: String, size: CGFloat, start: NSColor, end: NSColor, symbolSize: CGFloat? = nil) {
        super.init(frame: NSRect(x: 0, y: 0, width: size, height: size))
        wantsLayer = true
        layer?.cornerRadius = size >= 30 ? 8 : 7
        layer?.masksToBounds = true
        let gradient = CAGradientLayer()
        gradient.colors = [start.cgColor, end.cgColor]
        gradient.startPoint = CGPoint(x: 0, y: 1)
        gradient.endPoint = CGPoint(x: 1, y: 0)
        gradient.frame = bounds
        layer?.addSublayer(gradient)

        let image = NSImageView()
        image.image = (NSImage(systemSymbolName: symbol, accessibilityDescription: nil))?
            .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: symbolSize ?? size * 0.5, weight: .semibold))
        image.contentTintColor = .white
        image.imageScaling = .scaleProportionallyDown
        image.translatesAutoresizingMaskIntoConstraints = false
        addSubview(image)
        NSLayoutConstraint.activate([
            image.centerXAnchor.constraint(equalTo: centerXAnchor),
            image.centerYAnchor.constraint(equalTo: centerYAnchor),
            widthAnchor.constraint(equalToConstant: size),
            heightAnchor.constraint(equalToConstant: size),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }
}
