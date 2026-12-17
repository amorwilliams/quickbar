import AppKit

@MainActor
protocol SearchFieldDelegate: AnyObject {
    func searchFieldQueryDidChange(_ query: String)
    func searchFieldDidSubmit()
    func searchFieldDidCancel()
    func searchFieldMoveSelection(delta: Int)
    func searchFieldAcceptGhostOrExpand()
    func searchFieldSelectTab(_ index: Int)
}

final class SearchField: NSTextField {
    weak var searchDelegate: SearchFieldDelegate?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        isBordered = false
        isBezeled = false
        drawsBackground = false
        focusRingType = .none
        font = NSFont.systemFont(ofSize: 18, weight: .medium)
        placeholderString = "搜索工具与动作…"
        cell?.wraps = false
        cell?.isScrollable = true
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    var hasMarkedText: Bool {
        (currentEditor() as? NSTextView)?.hasMarkedText() == true
    }

    override func textDidChange(_ notification: Notification) {
        super.textDidChange(notification)
        if hasMarkedText { return }
        searchDelegate?.searchFieldQueryDidChange(stringValue)
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if hasMarkedText { return super.performKeyEquivalent(with: event) }
        if event.modifierFlags.contains(.command),
           let chars = event.charactersIgnoringModifiers {
            switch chars {
            case "1": searchDelegate?.searchFieldSelectTab(0); return true
            case "2": searchDelegate?.searchFieldSelectTab(1); return true
            case "3": searchDelegate?.searchFieldSelectTab(2); return true
            default: break
            }
        }
        return super.performKeyEquivalent(with: event)
    }

    override func keyDown(with event: NSEvent) {
        if hasMarkedText {
            super.keyDown(with: event)
            return
        }
        switch event.keyCode {
        case 53: // Escape
            searchDelegate?.searchFieldDidCancel()
        case 36, 76: // Return / keypad enter
            searchDelegate?.searchFieldDidSubmit()
        case 125: // Down
            searchDelegate?.searchFieldMoveSelection(delta: 1)
        case 126: // Up
            searchDelegate?.searchFieldMoveSelection(delta: -1)
        case 48: // Tab
            searchDelegate?.searchFieldAcceptGhostOrExpand()
        default:
            super.keyDown(with: event)
        }
    }
}
