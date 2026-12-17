import AppKit
import QuickbarKit

@MainActor
final class AutomationTabView: NSView, NSTextFieldDelegate {
    static let rowHeight: CGFloat = 56
    static let chromeHeight: CGFloat = 66

    private let draftCard = CardView(cornerRadius: 10, fillAlpha: 0.04, borderAlpha: 0.08)
    private let draftField = NSTextField()
    private let draftButton = NSButton(title: "生成草稿", target: nil, action: nil)
    private let refreshButton = NSButton(title: "刷新", target: nil, action: nil)
    private let metaLabel = NSTextField(labelWithString: "")
    private let emptyLabel = NSTextField(labelWithString: "还没有自动化。用自然语言描述，生成草稿后确认启用。")

    private var items: [AutomationView] = []
    private var selected = 0
    private var rowViews: [AutomationRowView] = []
    private var busy = false

    var onDraft: ((String) -> Void)?
    var onRefresh: (() -> Void)?
    var onRun: ((String) -> Void)?
    var onToggle: ((String, Bool) -> Void)?
    var onDelete: ((String) -> Void)?
    var onSelect: ((Int) -> Void)?
    var onConfirmDraft: (() -> Void)?
    var onEscape: (() -> Void)?

    private var draftPreview: String?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        setup()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func focusDraft() {
        window?.makeFirstResponder(draftField)
    }

    /// Intrinsic body height for panel sizing (no nested scroll).
    var preferredContentHeight: CGFloat {
        let list: CGFloat
        if items.isEmpty {
            list = draftPreview == nil ? 72 : 0
        } else {
            list = CGFloat(items.count) * Self.rowHeight
        }
        return Self.chromeHeight + list
    }

    func render(
        items: [AutomationView],
        selected: Int,
        draftPreview: String?,
        status: String?,
        busy: Bool
    ) {
        self.draftPreview = draftPreview
        let changed = items != self.items
        self.items = items
        self.selected = selected
        self.busy = busy
        let base = status ?? "\(items.count) 条自动化"
        if items.isEmpty {
            metaLabel.stringValue = base
        } else if busy {
            metaLabel.stringValue = "\(base) · 运行中…"
        } else {
            metaLabel.stringValue = "\(base) · ⌘↩ 立即运行"
        }
        draftButton.isEnabled = !busy
        if changed {
            rebuildRows()
        } else {
            refreshSelection()
        }
        emptyLabel.isHidden = !items.isEmpty || draftPreview != nil
        needsLayout = true
    }

    private func setup() {
        addSubview(draftCard)
        draftCard.addSubview(draftField)
        draftCard.addSubview(draftButton)
        addSubview(refreshButton)
        addSubview(metaLabel)
        addSubview(emptyLabel)

        draftField.placeholderString = "例如：工作日早上 9 点检查 Splash 并通知我"
        draftField.isBordered = false
        draftField.isBezeled = false
        draftField.focusRingType = .none
        draftField.drawsBackground = false
        draftField.backgroundColor = .clear
        draftField.font = .systemFont(ofSize: 13)
        draftField.textColor = SpotlightTokens.text
        draftField.installCenteredCell()
        if let cell = draftField.cell as? NSTextFieldCell {
            cell.placeholderAttributedString = NSAttributedString(
                string: draftField.placeholderString ?? "",
                attributes: [
                    .foregroundColor: SpotlightTokens.placeholder,
                    .font: draftField.font as Any,
                ]
            )
        }
        draftField.delegate = self
        draftField.target = self
        draftField.action = #selector(makeDraft)

        draftButton.target = self
        draftButton.action = #selector(makeDraft)
        draftButton.isBordered = false
        draftButton.font = .systemFont(ofSize: 11, weight: .semibold)

        refreshButton.target = self
        refreshButton.action = #selector(refresh)
        refreshButton.isBordered = false
        refreshButton.font = .systemFont(ofSize: 11)

        metaLabel.font = .systemFont(ofSize: 10)
        metaLabel.textColor = SpotlightTokens.muted

        emptyLabel.font = .systemFont(ofSize: 12)
        emptyLabel.textColor = SpotlightTokens.muted
        emptyLabel.alignment = .center
        emptyLabel.maximumNumberOfLines = 3

        let menu = NSMenu()
        let runItem = NSMenuItem(title: "立即运行", action: #selector(runSelected), keyEquivalent: "\r")
        runItem.keyEquivalentModifierMask = [.command]
        menu.addItem(runItem)
        menu.addItem(withTitle: "启用/暂停", action: #selector(toggleSelected), keyEquivalent: "")
        menu.addItem(withTitle: "删除", action: #selector(deleteSelected), keyEquivalent: "")
        menu.addItem(withTitle: "确认草稿并启用", action: #selector(confirmDraft), keyEquivalent: "")
        for item in menu.items { item.target = self }
        self.menu = menu
    }

    override var acceptsFirstResponder: Bool { true }

    /// ⌘↩ runs the selected automation immediately (manual run, not schedule).
    @discardableResult
    func runSelectedNow() -> Bool {
        guard !busy, !items.isEmpty, selected >= 0, selected < items.count else { return false }
        onRun?(items[selected].id)
        return true
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if Self.isCommandReturn(event), runSelectedNow() {
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    override func keyDown(with event: NSEvent) {
        if Self.isCommandReturn(event), runSelectedNow() {
            return
        }
        super.keyDown(with: event)
    }

    private static func isCommandReturn(_ event: NSEvent) -> Bool {
        event.modifierFlags.contains(.command)
            && (event.keyCode == 36 || event.keyCode == 76)
    }

    private func rebuildRows() {
        for v in rowViews { v.removeFromSuperview() }
        rowViews.removeAll()
        for (idx, item) in items.enumerated() {
            let row = AutomationRowView()
            row.configure(item: item, selected: idx == selected)
            row.onActivate = { [weak self] in
                self?.selectRow(idx)
            }
            addSubview(row)
            rowViews.append(row)
        }
    }

    private func refreshSelection() {
        for (idx, row) in rowViews.enumerated() {
            row.setSelected(idx == selected)
            if idx < items.count {
                row.configure(item: items[idx], selected: idx == selected)
            }
        }
    }

    private func selectRow(_ index: Int) {
        selected = index
        refreshSelection()
        onSelect?(index)
    }

    override func layout() {
        super.layout()
        let pad: CGFloat = 8
        let cardH: CGFloat = 36
        let fieldH: CGFloat = 22
        let buttonH: CGFloat = 28
        draftCard.frame = NSRect(x: pad, y: bounds.height - 44, width: bounds.width - pad * 2, height: cardH)
        draftButton.frame = NSRect(
            x: draftCard.bounds.width - 72,
            y: (cardH - buttonH) / 2,
            width: 64,
            height: buttonH
        )
        draftField.frame = NSRect(
            x: 12,
            y: (cardH - fieldH) / 2,
            width: draftButton.frame.minX - 20,
            height: fieldH
        )
        refreshButton.frame = NSRect(x: bounds.width - pad - 40, y: draftCard.frame.minY - 22, width: 40, height: 18)
        metaLabel.frame = NSRect(x: pad, y: draftCard.frame.minY - 22, width: bounds.width - 60, height: 16)

        // Rows sit under meta, stacked top→bottom (AppKit y-up: first row highest).
        var y = metaLabel.frame.minY - 4
        let rowW = bounds.width - pad * 2
        for row in rowViews {
            y -= Self.rowHeight
            row.frame = NSRect(x: pad, y: y, width: rowW, height: Self.rowHeight)
        }

        emptyLabel.frame = NSRect(
            x: pad + 20,
            y: metaLabel.frame.minY - 76,
            width: bounds.width - pad * 2 - 40,
            height: 64
        )
    }

    @objc private func makeDraft() {
        let q = draftField.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return }
        onDraft?(q)
    }

    @objc private func refresh() { onRefresh?() }

    @objc private func runSelected() {
        _ = runSelectedNow()
    }

    @objc private func toggleSelected() {
        guard selected >= 0, selected < items.count else { return }
        let a = items[selected]
        onToggle?(a.id, !a.enabled)
    }

    @objc private func deleteSelected() {
        guard selected >= 0, selected < items.count else { return }
        onDelete?(items[selected].id)
    }

    @objc private func confirmDraft() { onConfirmDraft?() }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy commandSelector: Selector) -> Bool {
        if commandSelector == #selector(NSResponder.insertNewline(_:)) {
            let flags = NSApp.currentEvent?.modifierFlags ?? []
            if flags.contains(.command) {
                // Consume ⌘↩ even when empty/busy so it never creates a draft.
                _ = runSelectedNow()
                return true
            }
            makeDraft()
            return true
        }
        if commandSelector == #selector(NSResponder.cancelOperation(_:)) {
            onEscape?()
            return true
        }
        return false
    }
}

// MARK: - Row

@MainActor
private final class AutomationRowView: NSView {
    private let flagLabel = NSTextField(labelWithString: "")
    private let titleLabel = NSTextField(labelWithString: "")
    private let subtitleLabel = NSTextField(labelWithString: "")

    var onActivate: (() -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 8

        for label in [flagLabel, titleLabel, subtitleLabel] {
            label.drawsBackground = false
            label.isBordered = false
            label.lineBreakMode = .byTruncatingTail
            addSubview(label)
        }
        flagLabel.font = .systemFont(ofSize: 14)
        titleLabel.font = .systemFont(ofSize: 13, weight: .medium)
        titleLabel.textColor = SpotlightTokens.text
        subtitleLabel.font = .systemFont(ofSize: 11)
        subtitleLabel.textColor = SpotlightTokens.muted
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func configure(item: AutomationView, selected: Bool) {
        let next = item.trigger?.nextRunAt.map { TimeDisplay.formatNextRunAt($0) } ?? "手动"
        flagLabel.stringValue = item.enabled ? "●" : "○"
        flagLabel.textColor = item.enabled ? SpotlightTokens.accent : SpotlightTokens.muted
        titleLabel.stringValue = item.name
        subtitleLabel.stringValue = "\(item.id) · \(next)"
        setSelected(selected)
        needsLayout = true
    }

    func setSelected(_ value: Bool) {
        layer?.backgroundColor = value
            ? SpotlightTokens.accent.withAlphaComponent(0.12).cgColor
            : NSColor.clear.cgColor
    }

    override func layout() {
        super.layout()
        flagLabel.frame = NSRect(x: 8, y: 18, width: 18, height: 20)
        titleLabel.frame = NSRect(x: 30, y: 28, width: max(0, bounds.width - 40), height: 18)
        subtitleLabel.frame = NSRect(x: 30, y: 8, width: max(0, bounds.width - 40), height: 16)
    }

    override func mouseDown(with event: NSEvent) {
        onActivate?()
    }
}
