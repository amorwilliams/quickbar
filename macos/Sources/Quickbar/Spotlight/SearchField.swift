import AppKit
import QuickbarKit

@MainActor
protocol SearchFieldDelegate: AnyObject {
    func searchFieldQueryDidChange(_ query: String)
    func searchFieldDidSubmit()
    func searchFieldDidCancel()
    func searchFieldMoveSelection(delta: Int)
    func searchFieldAcceptGhostOrExpand()
    func searchFieldSelectTab(_ index: Int)
    func searchFieldReload()
}

/// Spotlight-style search capsule: icon + vertically centered field.
final class SearchField: NSView, NSTextFieldDelegate {
    weak var searchDelegate: SearchFieldDelegate?

    private let surface = SpotlightSurfaceView()
    private let iconView = NSImageView()
    private let field = NSTextField()
    private let ghostLabel = NSTextField(labelWithString: "")
    private var opacityPercent: UInt8 = 93
    private var solidFallback = false
    private var compact = false

    var stringValue: String {
        get { field.stringValue }
        set {
            field.stringValue = newValue
            layoutGhost()
        }
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true

        surface.translatesAutoresizingMaskIntoConstraints = true
        addSubview(surface)

        let symbol = NSImage(
            systemSymbolName: "magnifyingglass",
            accessibilityDescription: "Search"
        )
        iconView.image = symbol
        iconView.contentTintColor = SpotlightTokens.muted.withAlphaComponent(0.75)
        iconView.imageScaling = .scaleProportionallyDown
        addSubview(iconView)

        field.isBordered = false
        field.isBezeled = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.font = NSFont.systemFont(ofSize: SpotlightLayout.searchFontSize, weight: .medium)
        field.textColor = SpotlightTokens.text
        field.placeholderString = "搜索工具 / 动作… 输入需求可创建工具"
        field.delegate = self
        if let cell = field.cell as? NSTextFieldCell {
            cell.placeholderAttributedString = NSAttributedString(
                string: "搜索工具 / 动作… 输入需求可创建工具",
                attributes: [
                    .foregroundColor: SpotlightTokens.placeholder,
                    .font: field.font as Any,
                ]
            )
        }
        addSubview(field)

        ghostLabel.font = field.font
        ghostLabel.textColor = SpotlightTokens.muted.withAlphaComponent(0.78)
        ghostLabel.isEditable = false
        ghostLabel.isBordered = false
        ghostLabel.drawsBackground = false
        addSubview(ghostLabel)

        surface.configure(
            cornerRadius: SpotlightLayout.capsuleCornerRadius,
            opacityPercent: opacityPercent,
            solid: solidFallback
        )
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layout() {
        super.layout()
        surface.frame = bounds
        let frames = SpotlightLayout.searchFieldFrames(in: bounds)
        iconView.frame = frames.icon
        field.frame = frames.field
        ghostLabel.frame = frames.field
        layoutGhost()
    }

    var hasMarkedText: Bool {
        (field.currentEditor() as? NSTextView)?.hasMarkedText() == true
    }

    func setGhost(_ ghost: GhostSuggestion?) {
        if let ghost {
            ghostLabel.stringValue = field.stringValue + ghost.suffix
            ghostLabel.isHidden = false
        } else {
            ghostLabel.stringValue = ""
            ghostLabel.isHidden = true
        }
        layoutGhost()
    }

    func applyChrome(opacityPercent: UInt8, solid: Bool, compact: Bool) {
        self.opacityPercent = opacityPercent
        self.solidFallback = solid
        self.compact = compact
        _ = compact
        surface.configure(
            cornerRadius: SpotlightLayout.capsuleCornerRadius,
            opacityPercent: opacityPercent,
            solid: solid
        )
        field.font = NSFont.systemFont(
            ofSize: compact ? 15 : SpotlightLayout.searchFontSize,
            weight: .medium
        )
        ghostLabel.font = field.font
        refreshColors()
        needsLayout = true
    }

    func refreshColors() {
        field.textColor = SpotlightTokens.text
        iconView.contentTintColor = SpotlightTokens.muted.withAlphaComponent(0.75)
        if let cell = field.cell as? NSTextFieldCell {
            cell.placeholderAttributedString = NSAttributedString(
                string: "搜索工具 / 动作… 输入需求可创建工具",
                attributes: [
                    .foregroundColor: SpotlightTokens.placeholder,
                    .font: field.font as Any,
                ]
            )
        }
        surface.applyAppearance()
    }

    func focus() {
        window?.makeFirstResponder(field)
    }

    private func layoutGhost() {
        ghostLabel.alphaValue = field.stringValue.isEmpty ? 0 : 0.55
    }

    func controlTextDidChange(_ obj: Notification) {
        if hasMarkedText { return }
        layoutGhost()
        searchDelegate?.searchFieldQueryDidChange(field.stringValue)
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy commandSelector: Selector) -> Bool {
        if hasMarkedText { return false }
        if commandSelector == #selector(NSResponder.cancelOperation(_:)) {
            searchDelegate?.searchFieldDidCancel()
            return true
        }
        if commandSelector == #selector(NSResponder.insertNewline(_:)) {
            searchDelegate?.searchFieldDidSubmit()
            return true
        }
        if commandSelector == #selector(NSResponder.moveDown(_:)) {
            searchDelegate?.searchFieldMoveSelection(delta: 1)
            return true
        }
        if commandSelector == #selector(NSResponder.moveUp(_:)) {
            searchDelegate?.searchFieldMoveSelection(delta: -1)
            return true
        }
        if commandSelector == #selector(NSResponder.insertTab(_:)) {
            searchDelegate?.searchFieldAcceptGhostOrExpand()
            return true
        }
        return false
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if hasMarkedText { return super.performKeyEquivalent(with: event) }
        if event.modifierFlags.contains(.command),
           let chars = event.charactersIgnoringModifiers {
            switch chars {
            case "1": searchDelegate?.searchFieldSelectTab(0); return true
            case "2": searchDelegate?.searchFieldSelectTab(1); return true
            case "3": searchDelegate?.searchFieldSelectTab(2); return true
            case "r", "R": searchDelegate?.searchFieldReload(); return true
            default: break
            }
        }
        return super.performKeyEquivalent(with: event)
    }
}
