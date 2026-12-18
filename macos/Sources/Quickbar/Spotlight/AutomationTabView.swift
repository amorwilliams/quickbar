import AppKit
import QuickbarKit

/// Automation list with an optional inline draft strip at the top of the list.
/// Natural-language input stays in the Spotlight search field.
@MainActor
final class AutomationTabView: NSView {
    static let rowHeight: CGFloat = 56
    static let chromeHeight: CGFloat = 28
    /// Matches SpotlightHeight.automationConfirmHeight — inline draft editor height.
    static let draftHeight: CGFloat = 210
    /// Matches SpotlightHeight.automationHintHeight.
    static let hintHeight: CGFloat = 48

    private let refreshButton = NSButton(title: "刷新", target: nil, action: nil)
    private let metaLabel = NSTextField(labelWithString: "")
    private let emptyLabel = NSTextField(labelWithString: "在上方用自然语言描述，Enter 后在此确认草稿再加入列表。")

    /// Inline draft editor pinned above the automation rows (not a modal/card overlay).
    private let draftStrip = NSView()
    private let draftDivider = NSView()
    private let draftTitle = NSTextField(labelWithString: "新草稿")
    private let nameCaption = NSTextField(labelWithString: "名称")
    private let nameField = NSTextField()
    private let scheduleLabel = NSTextField(labelWithString: "")
    private let capsLabel = NSTextField(labelWithString: "")
    private let promptScroll = NSScrollView()
    private let promptView = NSTextView()
    private let confirmButton = NSButton(title: "确认添加", target: nil, action: nil)
    private let cancelButton = NSButton(title: "取消", target: nil, action: nil)

    /// In-tab hint when Enter did not produce an automation draft (no auto jump to chat).
    private let hintStrip = NSView()
    private let hintLabel = NSTextField(labelWithString: "")
    private let goChatButton = NSButton(title: "去聊天", target: nil, action: nil)

    private var items: [AutomationView] = []
    private var selected = 0
    private var rowViews: [AutomationRowView] = []
    private var busy = false
    private var showingDraft = false
    private var showingHint = false

    var onRefresh: (() -> Void)?
    var onRun: ((String) -> Void)?
    var onToggle: ((String, Bool) -> Void)?
    var onDelete: ((String) -> Void)?
    var onSelect: ((Int) -> Void)?
    var onConfirmDraft: ((_ name: String, _ prompt: String) -> Void)?
    var onCancelDraft: (() -> Void)?
    var onGoToChat: (() -> Void)?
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
        let list: CGFloat = items.isEmpty && !showingDraft ? 72 : CGFloat(items.count) * Self.rowHeight
        let draft: CGFloat = showingDraft ? Self.draftHeight + 8 : 0
        let hint: CGFloat = showingHint && !showingDraft ? Self.hintHeight + 4 : 0
        return Self.chromeHeight + draft + hint + list
    }

    func render(
        items: [AutomationView],
        selected: Int,
        draft: AutomationDraftSummary?,
        status: String?,
        busy: Bool,
        chatHint: String? = nil
    ) {
        let changed = items != self.items
        self.items = items
        self.selected = selected
        self.busy = busy
        showingDraft = draft != nil
        showingHint = chatHint != nil && draft == nil
        draftStrip.isHidden = draft == nil
        draftDivider.isHidden = draft == nil
        hintStrip.isHidden = !showingHint

        let base = status ?? "\(items.count) 条自动化"
        if busy {
            metaLabel.stringValue = "\(base) · 处理中…"
        } else if draft != nil {
            metaLabel.stringValue = "\(base) · 确认草稿后添加"
        } else if showingHint {
            metaLabel.stringValue = "\(items.count) 条自动化"
        } else if items.isEmpty {
            metaLabel.stringValue = base
        } else {
            metaLabel.stringValue = "\(base) · ⌘↩ 立即运行"
        }

        if let chatHint {
            hintLabel.stringValue = chatHint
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
        emptyLabel.isHidden = !items.isEmpty || showingDraft || showingHint
        needsLayout = true
    }

    private func setup() {
        addSubview(refreshButton)
        addSubview(metaLabel)
        addSubview(emptyLabel)
        addSubview(hintStrip)
        addSubview(draftStrip)
        addSubview(draftDivider)

        hintStrip.addSubview(hintLabel)
        hintStrip.addSubview(goChatButton)
        hintStrip.isHidden = true
        hintStrip.wantsLayer = true
        hintStrip.layer?.cornerRadius = 8
        hintStrip.layer?.backgroundColor = SpotlightTokens.accent.withAlphaComponent(0.08).cgColor
        hintLabel.font = .systemFont(ofSize: 11)
        hintLabel.textColor = SpotlightTokens.text
        hintLabel.maximumNumberOfLines = 2
        hintLabel.lineBreakMode = .byWordWrapping
        goChatButton.target = self
        goChatButton.action = #selector(goToChat)
        goChatButton.isBordered = false
        goChatButton.font = .systemFont(ofSize: 11, weight: .semibold)
        goChatButton.contentTintColor = SpotlightTokens.accent

        draftStrip.addSubview(draftTitle)
        draftStrip.addSubview(nameCaption)
        draftStrip.addSubview(nameField)
        draftStrip.addSubview(scheduleLabel)
        draftStrip.addSubview(capsLabel)
        draftStrip.addSubview(promptScroll)
        draftStrip.addSubview(confirmButton)
        draftStrip.addSubview(cancelButton)
        draftStrip.isHidden = true
        draftDivider.isHidden = true
        draftDivider.wantsLayer = true
        draftDivider.layer?.backgroundColor = SpotlightTokens.muted.withAlphaComponent(0.22).cgColor

        draftTitle.font = .systemFont(ofSize: 12, weight: .semibold)
        draftTitle.textColor = SpotlightTokens.text
        nameCaption.font = .systemFont(ofSize: 10)
        nameCaption.textColor = SpotlightTokens.muted
        nameField.isBordered = false
        nameField.isBezeled = false
        nameField.drawsBackground = false
        nameField.focusRingType = .none
        nameField.font = .systemFont(ofSize: 12, weight: .medium)
        nameField.textColor = SpotlightTokens.text
        nameField.placeholderString = "自动化名称"
        nameField.alignment = .left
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
        guard !busy, !showingDraft, !items.isEmpty, selected >= 0, selected < items.count else {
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
        if event.keyCode == 53, showingDraft {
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
        if showingDraft {
            hintStrip.frame = .zero
            let draftH = Self.draftHeight
            draftStrip.frame = NSRect(
                x: pad,
                y: listTop - draftH,
                width: bounds.width - pad * 2,
                height: draftH
            )
            layoutDraftStrip()
            draftDivider.frame = NSRect(
                x: pad,
                y: draftStrip.frame.minY - 1,
                width: bounds.width - pad * 2,
                height: 1
            )
            listTop = draftDivider.frame.minY - 6
        } else if showingHint {
            draftStrip.frame = .zero
            draftDivider.frame = .zero
            let hintH = Self.hintHeight
            hintStrip.frame = NSRect(
                x: pad,
                y: listTop - hintH,
                width: bounds.width - pad * 2,
                height: hintH
            )
            layoutHintStrip()
            listTop = hintStrip.frame.minY - 4
        } else {
            draftStrip.frame = .zero
            draftDivider.frame = .zero
            hintStrip.frame = .zero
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

    private func layoutHintStrip() {
        let w = hintStrip.bounds.width
        let h = hintStrip.bounds.height
        goChatButton.frame = NSRect(x: w - 64, y: (h - 24) / 2, width: 56, height: 24)
        hintLabel.frame = NSRect(x: 10, y: 6, width: max(0, goChatButton.frame.minX - 16), height: h - 12)
    }

    private func layoutDraftStrip() {
        let w = draftStrip.bounds.width
        let h = draftStrip.bounds.height
        draftTitle.frame = NSRect(x: 4, y: h - 20, width: w - 8, height: 16)
        nameCaption.frame = NSRect(x: 4, y: h - 38, width: 36, height: 14)
        nameField.frame = NSRect(x: 40, y: h - 40, width: w - 44, height: 18)
        scheduleLabel.frame = NSRect(x: 4, y: h - 56, width: w - 8, height: 14)
        capsLabel.frame = NSRect(x: 4, y: h - 72, width: w - 8, height: 14)
        let promptH: CGFloat = 78
        promptScroll.frame = NSRect(x: 0, y: 34, width: w, height: promptH)
        promptView.frame = NSRect(origin: .zero, size: promptScroll.contentSize)
        cancelButton.frame = NSRect(x: w - 116, y: 4, width: 48, height: 24)
        confirmButton.frame = NSRect(x: w - 64, y: 4, width: 60, height: 24)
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

    @objc private func goToChat() {
        onGoToChat?()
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
