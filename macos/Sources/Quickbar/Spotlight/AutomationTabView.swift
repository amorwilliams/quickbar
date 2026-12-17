import AppKit
import QuickbarKit

/// Automation list + draft confirm card. Input is the Spotlight search field.
@MainActor
final class AutomationTabView: NSView {
    static let rowHeight: CGFloat = 56
    static let chromeHeight: CGFloat = 28
    static let confirmHeight: CGFloat = 210

    private let refreshButton = NSButton(title: "刷新", target: nil, action: nil)
    private let metaLabel = NSTextField(labelWithString: "")
    private let emptyLabel = NSTextField(labelWithString: "在上方用自然语言描述，Enter 生成草稿并确认后加入列表。")

    private let confirmCard = CardView(cornerRadius: 10, fillAlpha: 0.06, borderAlpha: 0.12)
    private let confirmTitle = NSTextField(labelWithString: "确认创建自动化")
    private let nameCaption = NSTextField(labelWithString: "名称")
    private let nameField = NSTextField()
    private let scheduleLabel = NSTextField(labelWithString: "")
    private let capsLabel = NSTextField(labelWithString: "")
    private let promptScroll = NSScrollView()
    private let promptView = NSTextView()
    private let confirmButton = NSButton(title: "确认启用", target: nil, action: nil)
    private let cancelButton = NSButton(title: "取消", target: nil, action: nil)

    private var items: [AutomationView] = []
    private var selected = 0
    private var rowViews: [AutomationRowView] = []
    private var busy = false
    private var showingConfirm = false

    var onRefresh: (() -> Void)?
    var onRun: ((String) -> Void)?
    var onToggle: ((String, Bool) -> Void)?
    var onDelete: ((String) -> Void)?
    var onSelect: ((Int) -> Void)?
    var onConfirmDraft: ((_ name: String, _ prompt: String) -> Void)?
    var onCancelDraft: (() -> Void)?
    var onEscape: (() -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        setup()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    var preferredContentHeight: CGFloat {
        let list: CGFloat = items.isEmpty && !showingConfirm ? 72 : CGFloat(items.count) * Self.rowHeight
        let confirm: CGFloat = showingConfirm ? Self.confirmHeight + 8 : 0
        return Self.chromeHeight + confirm + list
    }

    func render(
        items: [AutomationView],
        selected: Int,
        draft: AutomationDraftSummary?,
        status: String?,
        busy: Bool
    ) {
        let changed = items != self.items
        self.items = items
        self.selected = selected
        self.busy = busy
        showingConfirm = draft != nil
        confirmCard.isHidden = draft == nil

        let base = status ?? "\(items.count) 条自动化"
        if busy {
            metaLabel.stringValue = "\(base) · 处理中…"
        } else if draft != nil {
            metaLabel.stringValue = "\(base) · 请确认草稿"
        } else if items.isEmpty {
            metaLabel.stringValue = base
        } else {
            metaLabel.stringValue = "\(base) · ⌘↩ 立即运行"
        }

        if let draft {
            if nameField.stringValue != draft.name, nameField.currentEditor() == nil {
                nameField.stringValue = draft.name
            }
            scheduleLabel.stringValue = "调度：\(draft.scheduleDescription)"
            let caps = draft.allowedCapabilities.isEmpty
                ? "能力：默认"
                : "能力：\(draft.allowedCapabilities.prefix(6).joined(separator: ", "))"
            capsLabel.stringValue = caps
            if promptView.string != draft.prompt, window?.firstResponder !== promptView {
                promptView.string = draft.prompt
            }
            confirmButton.isEnabled = !busy
            cancelButton.isEnabled = !busy
        }

        if changed {
            rebuildRows()
        } else {
            refreshSelection()
        }
        emptyLabel.isHidden = !items.isEmpty || showingConfirm
        needsLayout = true
    }

    private func setup() {
        addSubview(refreshButton)
        addSubview(metaLabel)
        addSubview(emptyLabel)
        addSubview(confirmCard)

        confirmCard.addSubview(confirmTitle)
        confirmCard.addSubview(nameCaption)
        confirmCard.addSubview(nameField)
        confirmCard.addSubview(scheduleLabel)
        confirmCard.addSubview(capsLabel)
        confirmCard.addSubview(promptScroll)
        confirmCard.addSubview(confirmButton)
        confirmCard.addSubview(cancelButton)
        confirmCard.isHidden = true

        confirmTitle.font = .systemFont(ofSize: 12, weight: .semibold)
        confirmTitle.textColor = SpotlightTokens.text
        nameCaption.font = .systemFont(ofSize: 10)
        nameCaption.textColor = SpotlightTokens.muted
        nameField.isBordered = false
        nameField.isBezeled = false
        nameField.drawsBackground = false
        nameField.focusRingType = .none
        nameField.font = .systemFont(ofSize: 12, weight: .medium)
        nameField.textColor = SpotlightTokens.text
        nameField.placeholderString = "自动化名称"
        nameField.installCenteredCell()
        for label in [scheduleLabel, capsLabel] {
            label.font = .systemFont(ofSize: 11)
            label.textColor = SpotlightTokens.muted
            label.lineBreakMode = .byTruncatingTail
        }

        promptScroll.drawsBackground = false
        promptScroll.hasVerticalScroller = true
        promptScroll.borderType = .noBorder
        promptScroll.documentView = promptView
        promptView.isRichText = false
        promptView.font = .systemFont(ofSize: 12)
        promptView.textColor = SpotlightTokens.text
        promptView.drawsBackground = false
        promptView.isEditable = true
        promptView.textContainerInset = NSSize(width: 4, height: 4)

        confirmButton.target = self
        confirmButton.action = #selector(confirmDraft)
        confirmButton.isBordered = false
        confirmButton.font = .systemFont(ofSize: 11, weight: .semibold)
        confirmButton.contentTintColor = SpotlightTokens.accent

        cancelButton.target = self
        cancelButton.action = #selector(cancelDraft)
        cancelButton.isBordered = false
        cancelButton.font = .systemFont(ofSize: 11, weight: .medium)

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
        for item in menu.items { item.target = self }
        self.menu = menu
    }

    override var acceptsFirstResponder: Bool { true }

    @discardableResult
    func runSelectedNow() -> Bool {
        guard !busy, !showingConfirm, !items.isEmpty, selected >= 0, selected < items.count else {
            return false
        }
        onRun?(items[selected].id)
        return true
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if Self.isCommandReturn(event), runSelectedNow() { return true }
        return super.performKeyEquivalent(with: event)
    }

    override func keyDown(with event: NSEvent) {
        if Self.isCommandReturn(event), runSelectedNow() { return }
        if event.keyCode == 53, showingConfirm {
            cancelDraft()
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
        refreshButton.frame = NSRect(x: bounds.width - pad - 40, y: bounds.height - 24, width: 40, height: 18)
        metaLabel.frame = NSRect(x: pad, y: bounds.height - 24, width: bounds.width - 60, height: 16)

        var listTop = metaLabel.frame.minY - 4
        if showingConfirm {
            let cardH = Self.confirmHeight
            confirmCard.frame = NSRect(
                x: pad,
                y: listTop - cardH,
                width: bounds.width - pad * 2,
                height: cardH
            )
            layoutConfirmCard()
            listTop = confirmCard.frame.minY - 8
        } else {
            confirmCard.frame = .zero
        }

        var y = listTop
        let rowW = bounds.width - pad * 2
        for row in rowViews {
            y -= Self.rowHeight
            row.frame = NSRect(x: pad, y: y, width: rowW, height: Self.rowHeight)
        }

        emptyLabel.frame = NSRect(
            x: pad + 20,
            y: listTop - 76,
            width: bounds.width - pad * 2 - 40,
            height: 64
        )
    }

    private func layoutConfirmCard() {
        let w = confirmCard.bounds.width
        let h = confirmCard.bounds.height
        confirmTitle.frame = NSRect(x: 12, y: h - 22, width: w - 24, height: 16)
        nameCaption.frame = NSRect(x: 12, y: h - 40, width: 36, height: 14)
        nameField.frame = NSRect(x: 48, y: h - 42, width: w - 60, height: 18)
        scheduleLabel.frame = NSRect(x: 12, y: h - 58, width: w - 24, height: 14)
        capsLabel.frame = NSRect(x: 12, y: h - 74, width: w - 24, height: 14)
        let promptH: CGFloat = 78
        promptScroll.frame = NSRect(x: 10, y: 36, width: w - 20, height: promptH)
        promptView.frame = NSRect(origin: .zero, size: promptScroll.contentSize)
        cancelButton.frame = NSRect(x: w - 120, y: 6, width: 48, height: 24)
        confirmButton.frame = NSRect(x: w - 68, y: 6, width: 56, height: 24)
    }

    @objc private func refresh() { onRefresh?() }
    @objc private func runSelected() { _ = runSelectedNow() }

    @objc private func toggleSelected() {
        guard selected >= 0, selected < items.count else { return }
        let a = items[selected]
        onToggle?(a.id, !a.enabled)
    }

    @objc private func deleteSelected() {
        guard selected >= 0, selected < items.count else { return }
        onDelete?(items[selected].id)
    }

    @objc private func confirmDraft() {
        onConfirmDraft?(nameField.stringValue, promptView.string)
    }

    @objc private func cancelDraft() {
        onCancelDraft?()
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
