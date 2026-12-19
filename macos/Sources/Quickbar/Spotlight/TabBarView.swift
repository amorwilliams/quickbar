import AppKit
import QuickbarKit

@MainActor
protocol TabBarViewDelegate: AnyObject {
    func tabBarDidSelect(_ index: Int)
}

/// Custom pill tabs (工具 / 聊天 / 自动化 / 创建 / 历史) — not NSSegmentedControl.
final class TabBarView: NSView {
    weak var delegate: TabBarViewDelegate?

    private let titles = ["工具", "聊天", "自动化", "创建", "历史"]
    private let shortcuts = ["⌘1", "⌘2", "⌘3", "⌘4", "⌘5"]
    private var buttons: [NSButton] = []
    private var selectedIndex = 0
    /// False while the run-detail overlay is open so a click on the tab band
    /// cannot switch tabs.
    private var interactionEnabled = true

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 10
        layer?.masksToBounds = true
        for (i, _) in titles.enumerated() {
            let btn = NSButton(title: "", target: self, action: #selector(tap(_:)))
            btn.tag = i
            btn.isBordered = false
            btn.bezelStyle = .inline
            btn.wantsLayer = true
            btn.layer?.cornerRadius = 8
            btn.focusRingType = .none
            buttons.append(btn)
            addSubview(btn)
        }
        refreshStyle()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layout() {
        super.layout()
        let count = CGFloat(buttons.count)
        let spacing: CGFloat = 4
        let totalSpacing = spacing * (count - 1)
        let width = max(56, (bounds.width - totalSpacing) / count)
        let height = min(28, bounds.height)
        let y = (bounds.height - height) / 2
        var x = (bounds.width - (width * count + totalSpacing)) / 2
        for btn in buttons {
            btn.frame = NSRect(x: x, y: y, width: width, height: height)
            x += width + spacing
        }
    }

    /// Freeze/unfreeze tab switching (used while a modal panel covers the body,
    /// so a stray click can never land on a tab behind it).
    func setInteractionEnabled(_ enabled: Bool) {
        interactionEnabled = enabled
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard !isHidden, alphaValue > 0.01 else { return nil }
        if !interactionEnabled {
            let local: NSPoint
            if let superview {
                local = convert(point, from: superview)
            } else {
                local = point
            }
            return bounds.contains(local) ? self : nil
        }
        return super.hitTest(point)
    }

    override func mouseDown(with event: NSEvent) {
        guard interactionEnabled else { return }
        super.mouseDown(with: event)
    }

    func select(_ index: Int) {
        selectedIndex = max(0, min(index, buttons.count - 1))
        refreshStyle()
    }

    func refreshStyle() {
        layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.tabTrack, in: self)
        for (i, btn) in buttons.enumerated() {
            let active = i == selectedIndex
            let title = NSMutableAttributedString()
            let main = NSAttributedString(
                string: titles[i],
                attributes: [
                    .font: NSFont.systemFont(ofSize: SpotlightLayout.tabFontSize, weight: .medium),
                    .foregroundColor: active ? SpotlightTokens.text : SpotlightTokens.muted,
                ]
            )
            title.append(main)
            title.append(NSAttributedString(string: "  "))
            title.append(NSAttributedString(
                string: shortcuts[i],
                attributes: [
                    .font: NSFont.systemFont(ofSize: 10, weight: .regular),
                    .foregroundColor: SpotlightTokens.muted,
                ]
            ))
            btn.attributedTitle = title
            btn.layer?.backgroundColor = SpotlightTokens.cg(active ? SpotlightTokens.tabSelected : NSColor.clear, in: self)
            btn.layer?.borderWidth = 0
            btn.layer?.borderColor = nil
        }
    }

    override func updateLayer() {
        super.updateLayer()
        refreshStyle()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refreshStyle()
    }

    @objc private func tap(_ sender: NSButton) {
        guard interactionEnabled else { return }
        select(sender.tag)
        delegate?.tabBarDidSelect(sender.tag)
    }

    override func mouseEntered(with event: NSEvent) {
        // Hover handled per-button via tracking if needed; keep subtle.
    }
}
