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

final class SearchField: NSView, NSTextFieldDelegate {
    weak var searchDelegate: SearchFieldDelegate?

    private let field = NSTextField()
    private let ghostLabel = NSTextField(labelWithString: "")
    private let tabControl = NSSegmentedControl(labels: ["工具", "创建", "历史"], trackingMode: .selectOne, target: nil, action: nil)

    var stringValue: String {
        get { field.stringValue }
        set {
            field.stringValue = newValue
            layoutGhost()
        }
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        field.isBordered = false
        field.isBezeled = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.font = NSFont.systemFont(ofSize: 18, weight: .medium)
        field.placeholderString = "搜索工具与动作…"
        field.delegate = self
        field.translatesAutoresizingMaskIntoConstraints = false

        ghostLabel.font = field.font
        ghostLabel.textColor = NSColor.tertiaryLabelColor
        ghostLabel.isEditable = false
        ghostLabel.isBordered = false
        ghostLabel.drawsBackground = false
        ghostLabel.translatesAutoresizingMaskIntoConstraints = false

        tabControl.segmentStyle = .texturedRounded
        tabControl.target = self
        tabControl.action = #selector(tabChanged)
        tabControl.translatesAutoresizingMaskIntoConstraints = false
        tabControl.selectedSegment = 0

        addSubview(ghostLabel)
        addSubview(field)
        addSubview(tabControl)

        NSLayoutConstraint.activate([
            field.leadingAnchor.constraint(equalTo: leadingAnchor),
            field.trailingAnchor.constraint(equalTo: trailingAnchor),
            field.topAnchor.constraint(equalTo: topAnchor),
            field.heightAnchor.constraint(equalToConstant: 28),

            ghostLabel.leadingAnchor.constraint(equalTo: field.leadingAnchor),
            ghostLabel.centerYAnchor.constraint(equalTo: field.centerYAnchor),

            tabControl.leadingAnchor.constraint(equalTo: leadingAnchor),
            tabControl.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor),
            tabControl.topAnchor.constraint(equalTo: field.bottomAnchor, constant: 8),
            tabControl.bottomAnchor.constraint(equalTo: bottomAnchor),
            tabControl.heightAnchor.constraint(equalToConstant: 24),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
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

    func selectTab(_ index: Int) {
        tabControl.selectedSegment = index
    }

    func focus() {
        window?.makeFirstResponder(field)
    }

    private func layoutGhost() {
        // Ghost sits behind the text field visually; alpha keeps typed text readable.
        ghostLabel.alphaValue = field.stringValue.isEmpty ? 0 : 0.55
    }

    @objc private func tabChanged() {
        searchDelegate?.searchFieldSelectTab(tabControl.selectedSegment)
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
