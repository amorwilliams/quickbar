import AppKit
import QuickbarKit

@MainActor
protocol SearchFieldDelegate: AnyObject {
    func searchFieldQueryDidChange(_ query: String)
    func searchFieldDidSubmit()
    func searchFieldDidCancel()
    func searchFieldMoveSelection(delta: Int)
    /// `true` when history browsing consumed the arrow.
    func searchFieldHandleHistoryArrow(
        delta: Int,
        hasTextSelection: Bool,
        caretOnFirstLine: Bool
    ) -> Bool
    func searchFieldMoveHorizontal(delta: Int) -> Bool
    func searchFieldAcceptGhostOrExpand()
    func searchFieldSelectTab(_ index: Int)
    func searchFieldReload()
    /// ⌘↩ — Automation: confirm draft or run selected; Create: generate.
    func searchFieldCommandReturn()
}

/// Spotlight search row content (icon + field + ghost). The glass surface is
/// owned by `SpotlightPanelController` so collapsed pill and expanded panel
/// share one continuous material.
final class SearchField: NSView, NSTextFieldDelegate {
    weak var searchDelegate: SearchFieldDelegate?

    private let iconView = NSImageView()
    private let field = NSTextField()
    private let ghostLabel = NSTextField(labelWithString: "")
    private var placeholder = "搜索工具 / 动作… 输入需求可创建工具"
    private var appliedPlaceholder: String?
    private var appliedAppearance: String?

    static let toolsPlaceholder = "搜索工具 / 动作… 输入需求可创建工具"
    static let chatPlaceholder = "问点什么… Enter 发送"
    static let automationPlaceholder = "描述自动化，Enter 生成草稿…"
    static let chatHistoryPlaceholder = "搜索聊天记录…"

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

        let symbol = (NSImage(
            systemSymbolName: "magnifyingglass",
            accessibilityDescription: "Search"
        ))?.withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 24, weight: .regular))
        iconView.image = symbol
        iconView.contentTintColor = SpotlightTokens.muted
        iconView.imageScaling = .scaleProportionallyDown
        addSubview(iconView)

        field.isBordered = false
        field.isBezeled = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.isAutomaticTextCompletionEnabled = false
        field.font = NSFont.systemFont(ofSize: SpotlightLayout.searchFontSize, weight: .regular)
        field.textColor = SpotlightTokens.text
        field.placeholderString = placeholder
        field.installCenteredCell()
        field.delegate = self
        addSubview(field)

        ghostLabel.font = field.font
        ghostLabel.textColor = SpotlightTokens.muted
        ghostLabel.isEditable = false
        ghostLabel.isBordered = false
        ghostLabel.drawsBackground = false
        addSubview(ghostLabel)

        refreshColors()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layout() {
        super.layout()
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

    func setPlaceholder(_ text: String) {
        guard SearchFieldChromeLogic.shouldApplyPlaceholder(
            currentPlaceholder: placeholder,
            nextPlaceholder: text
        ) else { return }
        placeholder = text
        field.placeholderString = text
        refreshColors()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refreshColors(force: true)
    }

    func refreshColors(force: Bool = false) {
        let appearance = effectiveAppearance.name.rawValue
        guard SearchFieldChromeLogic.shouldRefreshChrome(
            appliedPlaceholder: appliedPlaceholder,
            placeholder: placeholder,
            appliedAppearance: appliedAppearance,
            appearance: appearance,
            force: force
        ) else { return }
        field.textColor = SpotlightTokens.text
        iconView.contentTintColor = SpotlightTokens.muted
        if let cell = field.cell as? NSTextFieldCell {
            cell.placeholderAttributedString = NSAttributedString(
                string: placeholder,
                attributes: [
                    .foregroundColor: SpotlightTokens.placeholder,
                    .font: field.font as Any,
                ]
            )
        }
        ghostLabel.textColor = SpotlightTokens.muted
        appliedPlaceholder = placeholder
        appliedAppearance = appearance
        needsLayout = true
    }

    func focus() {
        window?.makeFirstResponder(field)
    }

    /// Replace the field text and leave the caret at the end (no select-all).
    func setTextKeepingCaretAtEnd(_ text: String) {
        field.stringValue = text
        layoutGhost()
        let length = (text as NSString).length
        if let editor = field.currentEditor() as? NSTextView {
            editor.string = text
            editor.setSelectedRange(NSRange(location: length, length: 0))
        }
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
            if handleHistoryArrow(delta: 1, textView: textView) { return true }
            searchDelegate?.searchFieldMoveSelection(delta: 1)
            return true
        }
        if commandSelector == #selector(NSResponder.moveUp(_:)) {
            if handleHistoryArrow(delta: -1, textView: textView) { return true }
            searchDelegate?.searchFieldMoveSelection(delta: -1)
            return true
        }
        if commandSelector == #selector(NSResponder.moveLeft(_:)) {
            if searchDelegate?.searchFieldMoveHorizontal(delta: -1) == true { return true }
            return false
        }
        if commandSelector == #selector(NSResponder.moveRight(_:)) {
            if searchDelegate?.searchFieldMoveHorizontal(delta: 1) == true { return true }
            return false
        }
        if commandSelector == #selector(NSResponder.insertTab(_:)) {
            searchDelegate?.searchFieldAcceptGhostOrExpand()
            return true
        }
        return false
    }

    private func handleHistoryArrow(delta: Int, textView: NSTextView) -> Bool {
        let range = textView.selectedRange()
        let hasTextSelection = range.length > 0
        let caretOnFirstLine = InputHistoryNavLogic.isCaretOnFirstLine(
            text: textView.string,
            selectedLocation: range.location
        )
        return searchDelegate?.searchFieldHandleHistoryArrow(
            delta: delta,
            hasTextSelection: hasTextSelection,
            caretOnFirstLine: caretOnFirstLine
        ) == true
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if hasMarkedText { return super.performKeyEquivalent(with: event) }
        if event.modifierFlags.contains(.command) {
            if event.keyCode == 36 || event.keyCode == 76 {
                searchDelegate?.searchFieldCommandReturn()
                return true
            }
            if let chars = event.charactersIgnoringModifiers {
                switch chars {
                case "1": searchDelegate?.searchFieldSelectTab(0); return true
                case "2": searchDelegate?.searchFieldSelectTab(1); return true
                case "3": searchDelegate?.searchFieldSelectTab(2); return true
                case "4": searchDelegate?.searchFieldSelectTab(3); return true
                case "5": searchDelegate?.searchFieldSelectTab(4); return true
                case "r", "R": searchDelegate?.searchFieldReload(); return true
                default: break
                }
            }
        }
        return super.performKeyEquivalent(with: event)
    }
}
