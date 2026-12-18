import AppKit
import QuickbarKit

/// Automation list with an optional inline draft strip at the top of the list.
/// Natural-language input stays in the Spotlight search field.
@MainActor
final class AutomationTabView: NSView {
    static let rowHeight: CGFloat = SpotlightHeight.automationRowHeight
    static let chromeHeight: CGFloat = SpotlightHeight.automationChrome
    /// Matches SpotlightHeight.automationConfirmHeight — inline draft editor height.
    static let draftHeight: CGFloat = SpotlightHeight.automationConfirmHeight
    /// Matches SpotlightHeight.automationHintHeight.
    static let hintHeight: CGFloat = SpotlightHeight.automationHintHeight

    private let refreshButton = NSButton(title: "刷新", target: nil, action: nil)
    private let metaLabel = NSTextField(labelWithString: "")
    private let emptyLabel = NSTextField(labelWithString: "在上方用自然语言描述，Enter 后在此确认草稿再加入列表。")

    /// Inline draft editor pinned above the automation rows (not a modal/card overlay).
    private let draftStrip = NSView()
    private let draftDivider = NSView()
    private let draftTitle = NSTextField(labelWithString: "新草稿")
    private let sourceLabel = NSTextField(labelWithString: "")
    private let nameCaption = NSTextField(labelWithString: "名称")
    private let nameField = NSTextField()
    private let cronCaption = NSTextField(labelWithString: "Cron")
    private let cronField = NSTextField()
    private let tzCaption = NSTextField(labelWithString: "时区")
    private let tzField = NSTextField()
    private let modelCaption = NSTextField(labelWithString: "模型")
    private let modelField = NSTextField()
    private let capsCaption = NSTextField(labelWithString: "能力")
    private let capsField = NSTextField()
    private let resultsCaption = NSTextField(labelWithString: "结果")
    private let resultsPopup = NSPopUpButton(frame: .zero, pullsDown: false)
    private let schedulePreviewLabel = NSTextField(labelWithString: "")
    private let validationLabel = NSTextField(labelWithString: "")
    private let promptScroll = NSScrollView()
    private let promptView = NSTextView()
    private let confirmButton = NSButton(title: "确认添加", target: nil, action: nil)
    private let cancelButton = NSButton(title: "取消", target: nil, action: nil)

    /// In-tab hint when Enter did not produce an automation draft (no auto jump to chat).
    private let hintStrip = NSView()
    private let hintLabel = NSTextField(labelWithString: "")
    private let goChatButton = NSButton(title: "去聊天", target: nil, action: nil)

    /// Run details overlay.
    private let detailsPanel = AutomationRunsPanelView()

    private var items: [AutomationView] = []
    private var latestRuns: [String: AutomationLatestRunSummary] = [:]
    private var selected = 0
    private var hoveredRow: Int?
    private var rowViews: [AutomationRowView] = []
    private var busy = false
    private var showingDraft = false
    private var showingHint = false
    private var draftEdit = AutomationDraftEdit()
    private var editingAutomationId: String?

    var onRefresh: (() -> Void)?
    var onRun: ((String) -> Void)?
    var onToggle: ((String, Bool) -> Void)?
    var onDelete: ((String) -> Void)?
    var onEdit: ((String) -> Void)?
    var onShowRuns: ((String) -> Void)?
    var onSelect: ((Int) -> Void)?
    var onConfirmDraft: ((AutomationDraftEdit) -> Void)?
    var onCancelDraft: (() -> Void)?
    var onGoToChat: (() -> Void)?
    var onEscape: (() -> Void)?
    var onRerun: ((String) -> Void)?
    var onCancelRun: ((String) -> Void)?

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
        draftPayload: [String: Any]? = nil,
        editingId: String? = nil,
        latestRuns: [String: AutomationLatestRunSummary] = [:],
        runsDetail: [AutomationRunView] = [],
        runsDetailAutomationId: String? = nil,
        status: String?,
        busy: Bool,
        chatHint: String? = nil
    ) {
        let changed = items != self.items || latestRuns != self.latestRuns
        self.items = items
        self.selected = selected
        self.busy = busy
        self.latestRuns = latestRuns
        self.editingAutomationId = editingId
        showingDraft = draft != nil
        showingHint = chatHint != nil && draft == nil
        draftStrip.isHidden = draft == nil
        draftDivider.isHidden = draft == nil
        hintStrip.isHidden = !showingHint

        let base = status ?? "\(items.count) 条自动化"
        if busy, draft == nil {
            // Immediate Enter feedback: keep the drafting message prominent.
            let thinking = status?.contains("正在") == true
                ? (status ?? AutomationDraftSummary.draftingBusyMessage)
                : AutomationDraftSummary.draftingBusyMessage
            metaLabel.stringValue = "\(thinking) · 处理中…"
        } else if busy {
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
            let edit = AutomationDraftEdit.from(summary: draft, payload: draftPayload)
            // Preserve in-progress edits while fields are focused.
            let editingName = nameField.currentEditor() != nil
            let editingCron = cronField.currentEditor() != nil
            let editingTz = tzField.currentEditor() != nil
            let editingModel = modelField.currentEditor() != nil
            let editingCaps = capsField.currentEditor() != nil
            let editingPrompt = window?.firstResponder === promptView
            if !editingName { nameField.stringValue = edit.name }
            if !editingCron { cronField.stringValue = edit.cron }
            if !editingTz { tzField.stringValue = edit.timezone }
            if !editingModel {
                modelField.stringValue = edit.model.isEmpty ? "" : edit.model
                modelField.placeholderString = "跟随默认"
            }
            if !editingCaps {
                capsField.stringValue = edit.allowedCapabilities.joined(separator: ", ")
            }
            if !editingPrompt { promptView.string = edit.prompt }
            resultsPopup.selectItem(withTitle: edit.resultsTo)
            sourceLabel.stringValue = edit.sourceLabel
            draftTitle.stringValue = editingId == nil ? "新草稿" : "编辑自动化"
            confirmButton.title = editingId == nil ? "确认添加" : "保存"
            updateDraftValidationPreview(fromFields: false, seed: edit)
            confirmButton.isEnabled = !busy
            cancelButton.isEnabled = !busy
            draftEdit = edit
        }

        if let detailId = runsDetailAutomationId {
            detailsPanel.isHidden = false
            let name = items.first(where: { $0.id == detailId })?.name ?? detailId
            detailsPanel.render(automationId: detailId, name: name, runs: runsDetail, busy: busy)
        } else {
            detailsPanel.isHidden = true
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
        addSubview(detailsPanel)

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

        for v in [
            draftTitle, sourceLabel, nameCaption, nameField, cronCaption, cronField,
            tzCaption, tzField, modelCaption, modelField, capsCaption, capsField,
            resultsCaption, resultsPopup, schedulePreviewLabel, validationLabel,
            promptScroll, confirmButton, cancelButton,
        ] {
            draftStrip.addSubview(v)
        }
        draftStrip.isHidden = true
        draftDivider.isHidden = true
        draftDivider.wantsLayer = true
        draftDivider.layer?.backgroundColor = SpotlightTokens.muted.withAlphaComponent(0.22).cgColor

        draftTitle.font = .systemFont(ofSize: 12, weight: .semibold)
        draftTitle.textColor = SpotlightTokens.text
        sourceLabel.font = .systemFont(ofSize: 10)
        sourceLabel.textColor = SpotlightTokens.muted

        for caption in [nameCaption, cronCaption, tzCaption, modelCaption, capsCaption, resultsCaption] {
            caption.font = .systemFont(ofSize: 10)
            caption.textColor = SpotlightTokens.muted
        }
        for field in [nameField, cronField, tzField, modelField, capsField] {
            styleDraftField(field)
            field.target = self
            field.action = #selector(draftFieldChanged)
        }
        nameField.placeholderString = "自动化名称"
        cronField.placeholderString = "分 时 日 月 周（空=手动）"
        tzField.placeholderString = "Asia/Shanghai"
        modelField.placeholderString = "跟随默认"
        capsField.placeholderString = "notify, model-status, …"

        resultsPopup.removeAllItems()
        resultsPopup.addItems(withTitles: AutomationDraftEdit.resultsToOptions)
        resultsPopup.font = .systemFont(ofSize: 11)
        resultsPopup.target = self
        resultsPopup.action = #selector(draftFieldChanged)

        schedulePreviewLabel.font = .systemFont(ofSize: 10)
        schedulePreviewLabel.textColor = SpotlightTokens.muted
        schedulePreviewLabel.lineBreakMode = .byTruncatingTail
        schedulePreviewLabel.maximumNumberOfLines = 2
        validationLabel.font = .systemFont(ofSize: 10)
        validationLabel.textColor = NSColor.systemOrange
        validationLabel.lineBreakMode = .byTruncatingTail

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

        detailsPanel.isHidden = true
        detailsPanel.onClose = { [weak self] in
            self?.detailsPanel.isHidden = true
            self?.needsLayout = true
        }
        detailsPanel.onRerun = { [weak self] automationId in
            self?.onRerun?(automationId)
        }
        detailsPanel.onCancelRun = { [weak self] runId in
            self?.onCancelRun?(runId)
        }

        let menu = NSMenu()
        let runItem = NSMenuItem(title: "立即运行", action: #selector(runSelected), keyEquivalent: "\r")
        runItem.keyEquivalentModifierMask = [.command]
        menu.addItem(runItem)
        menu.addItem(withTitle: "启用/暂停", action: #selector(toggleSelected), keyEquivalent: "")
        menu.addItem(withTitle: "运行详情", action: #selector(showRunsSelected), keyEquivalent: "")
        menu.addItem(withTitle: "编辑", action: #selector(editSelected), keyEquivalent: "")
        menu.addItem(withTitle: "删除", action: #selector(deleteSelected), keyEquivalent: "")
        for item in menu.items { item.target = self }
        self.menu = menu

        let tracking = NSTrackingArea(
            rect: .zero,
            options: [.activeInKeyWindow, .mouseMoved, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        addTrackingArea(tracking)
    }

    private func styleDraftField(_ field: NSTextField) {
        field.isBordered = false
        field.isBezeled = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.font = .systemFont(ofSize: 12, weight: .medium)
        field.textColor = SpotlightTokens.text
        field.alignment = .left
    }

    override var acceptsFirstResponder: Bool { true }

    @discardableResult
    func runSelectedNow() -> Bool {
        guard !busy, !showingDraft, !items.isEmpty, selected >= 0, selected < items.count else {
            return false
        }
        let id = items[selected].id
        if AutomationLatestRuns.isRunDisabled(latest: latestRuns[id], globalBusy: busy) {
            return false
        }
        onRun?(id)
        return true
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if Self.isCommandReturn(event), runSelectedNow() { return true }
        return super.performKeyEquivalent(with: event)
    }

    override func keyDown(with event: NSEvent) {
        if Self.isCommandReturn(event), runSelectedNow() { return }
        if event.keyCode == 53 {
            if !detailsPanel.isHidden {
                detailsPanel.isHidden = true
                needsLayout = true
                return
            }
            if showingDraft {
                cancelDraft()
                return
            }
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
            row.configure(
                item: item,
                selected: idx == selected,
                hovered: idx == hoveredRow,
                latest: latestRuns[item.id],
                busy: busy
            )
            row.onActivate = { [weak self] in self?.selectRow(idx) }
            row.onRun = { [weak self] in self?.onRun?(item.id) }
            row.onToggle = { [weak self] in self?.onToggle?(item.id, !item.enabled) }
            row.onDetails = { [weak self] in self?.onShowRuns?(item.id) }
            row.onEdit = { [weak self] in self?.onEdit?(item.id) }
            row.onDelete = { [weak self] in self?.confirmDelete(item) }
            addSubview(row, positioned: .below, relativeTo: detailsPanel)
            rowViews.append(row)
        }
    }

    private func refreshSelection() {
        for (idx, row) in rowViews.enumerated() {
            if idx < items.count {
                row.configure(
                    item: items[idx],
                    selected: idx == selected,
                    hovered: idx == hoveredRow,
                    latest: latestRuns[items[idx].id],
                    busy: busy
                )
            }
        }
    }

    private func selectRow(_ index: Int) {
        selected = index
        refreshSelection()
        onSelect?(index)
    }

    override func mouseMoved(with event: NSEvent) {
        let loc = convert(event.locationInWindow, from: nil)
        var hit: Int?
        for (idx, row) in rowViews.enumerated() {
            if row.frame.contains(loc) { hit = idx; break }
        }
        if hit != hoveredRow {
            hoveredRow = hit
            refreshSelection()
        }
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

        if !detailsPanel.isHidden {
            let panelW = min(420, bounds.width - pad * 2)
            let panelH = min(300, max(180, bounds.height - 40))
            detailsPanel.frame = NSRect(
                x: (bounds.width - panelW) / 2,
                y: (bounds.height - panelH) / 2,
                width: panelW,
                height: panelH
            )
        }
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
        draftTitle.frame = NSRect(x: 4, y: h - 18, width: w * 0.45, height: 14)
        sourceLabel.frame = NSRect(x: w * 0.45, y: h - 18, width: w * 0.55 - 4, height: 14)

        nameCaption.frame = NSRect(x: 4, y: h - 36, width: 36, height: 14)
        nameField.frame = NSRect(x: 40, y: h - 38, width: w - 44, height: 18)

        let col = (w - 12) / 2
        cronCaption.frame = NSRect(x: 4, y: h - 56, width: 36, height: 14)
        cronField.frame = NSRect(x: 40, y: h - 58, width: col - 44, height: 18)
        tzCaption.frame = NSRect(x: col + 8, y: h - 56, width: 36, height: 14)
        tzField.frame = NSRect(x: col + 44, y: h - 58, width: col - 48, height: 18)

        modelCaption.frame = NSRect(x: 4, y: h - 76, width: 36, height: 14)
        modelField.frame = NSRect(x: 40, y: h - 78, width: col - 44, height: 18)
        resultsCaption.frame = NSRect(x: col + 8, y: h - 76, width: 36, height: 14)
        resultsPopup.frame = NSRect(x: col + 44, y: h - 80, width: col - 48, height: 22)

        capsCaption.frame = NSRect(x: 4, y: h - 96, width: 36, height: 14)
        capsField.frame = NSRect(x: 40, y: h - 98, width: w - 44, height: 18)

        schedulePreviewLabel.frame = NSRect(x: 4, y: h - 118, width: w - 8, height: 28)
        validationLabel.frame = NSRect(x: 4, y: h - 136, width: w - 8, height: 14)

        let promptTop = validationLabel.frame.minY - 4
        promptScroll.frame = NSRect(x: 0, y: 34, width: w, height: max(40, promptTop - 34))
        promptView.frame = NSRect(origin: .zero, size: promptScroll.contentSize)
        cancelButton.frame = NSRect(x: w - 116, y: 4, width: 48, height: 24)
        confirmButton.frame = NSRect(x: w - 64, y: 4, width: 60, height: 24)
    }

    private func currentEditFromFields() -> AutomationDraftEdit {
        var edit = draftEdit
        edit.name = nameField.stringValue
        edit.prompt = promptView.string
        edit.cron = cronField.stringValue
        edit.timezone = tzField.stringValue
        edit.model = modelField.stringValue
        edit.resultsTo = resultsPopup.titleOfSelectedItem ?? "notification"
        edit.allowedCapabilities = capsField.stringValue
            .split(separator: ",")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        return edit
    }

    private func updateDraftValidationPreview(fromFields: Bool, seed: AutomationDraftEdit? = nil) {
        let edit = fromFields ? currentEditFromFields() : (seed ?? draftEdit)
        draftEdit = edit
        let errors = edit.validationErrors()
        validationLabel.stringValue = errors.first ?? ""
        validationLabel.isHidden = errors.isEmpty
        confirmButton.isEnabled = errors.isEmpty && !busy

        var previewParts: [String] = []
        if !edit.scheduleSummary.isEmpty {
            previewParts.append(edit.scheduleSummary)
        } else {
            previewParts.append(
                AutomationDraftSummary.describeSchedule(
                    kind: edit.scheduleKind.isEmpty ? nil : edit.scheduleKind,
                    cron: edit.cron.isEmpty ? nil : edit.cron,
                    timezone: edit.timezone.isEmpty ? nil : edit.timezone,
                    at: edit.atMs,
                    nextRunAt: edit.atMs
                )
            )
        }
        if !edit.nextRunsPreview.isEmpty {
            previewParts.append("预览：\(edit.nextRunsPreview.prefix(3).joined(separator: "，"))")
        }
        schedulePreviewLabel.stringValue = previewParts.joined(separator: " · ")
    }

    @objc private func draftFieldChanged() {
        updateDraftValidationPreview(fromFields: true)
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
        confirmDelete(items[selected])
    }

    @objc private func showRunsSelected() {
        guard selected >= 0, selected < items.count else { return }
        onShowRuns?(items[selected].id)
    }

    @objc private func editSelected() {
        guard selected >= 0, selected < items.count else { return }
        onEdit?(items[selected].id)
    }

    private func confirmDelete(_ item: AutomationView) {
        let alert = NSAlert()
        alert.messageText = "删除自动化？"
        alert.informativeText = "将删除「\(item.name)」。"
        alert.alertStyle = .warning
        alert.addButton(withTitle: "删除")
        alert.addButton(withTitle: "取消")
        if alert.runModal() == .alertFirstButtonReturn {
            onDelete?(item.id)
        }
    }

    @objc private func confirmDraft() {
        updateDraftValidationPreview(fromFields: true)
        let edit = currentEditFromFields()
        guard edit.isValid else { return }
        onConfirmDraft?(edit)
    }

    @objc private func cancelDraft() {
        onCancelDraft?()
    }

    @objc private func goToChat() {
        onGoToChat?()
    }

    func dismissDetails() {
        detailsPanel.isHidden = true
        needsLayout = true
    }
}

// MARK: - Row

@MainActor
private final class AutomationRowView: NSView {
    private let flagLabel = NSTextField(labelWithString: "")
    private let failDot = NSView()
    private let titleLabel = NSTextField(labelWithString: "")
    private let subtitleLabel = NSTextField(labelWithString: "")
    private let statusLabel = NSTextField(labelWithString: "")
    private let actions = NSStackView()
    private let runButton = NSButton(title: "▶", target: nil, action: nil)
    private let toggleButton = NSButton(title: "⏸", target: nil, action: nil)
    private let detailsButton = NSButton(title: "日志", target: nil, action: nil)
    private let editButton = NSButton(title: "编辑", target: nil, action: nil)
    private let deleteButton = NSButton(title: "删除", target: nil, action: nil)

    var onActivate: (() -> Void)?
    var onRun: (() -> Void)?
    var onToggle: (() -> Void)?
    var onDetails: (() -> Void)?
    var onEdit: (() -> Void)?
    var onDelete: (() -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 8

        failDot.wantsLayer = true
        failDot.layer?.cornerRadius = 3
        failDot.layer?.backgroundColor = NSColor.systemRed.cgColor
        failDot.isHidden = true

        for label in [flagLabel, titleLabel, subtitleLabel, statusLabel] {
            label.drawsBackground = false
            label.isBordered = false
            label.lineBreakMode = .byTruncatingTail
            addSubview(label)
        }
        addSubview(failDot)
        addSubview(actions)

        flagLabel.font = .systemFont(ofSize: 14)
        titleLabel.font = .systemFont(ofSize: 13, weight: .medium)
        titleLabel.textColor = SpotlightTokens.text
        subtitleLabel.font = .systemFont(ofSize: 11)
        subtitleLabel.textColor = SpotlightTokens.muted
        statusLabel.font = .systemFont(ofSize: 10, weight: .medium)
        statusLabel.textColor = SpotlightTokens.muted

        actions.orientation = .horizontal
        actions.spacing = 2
        actions.alignment = .centerY
        for (btn, action) in [
            (runButton, #selector(runTapped)),
            (toggleButton, #selector(toggleTapped)),
            (detailsButton, #selector(detailsTapped)),
            (editButton, #selector(editTapped)),
            (deleteButton, #selector(deleteTapped)),
        ] as [(NSButton, Selector)] {
            btn.target = self
            btn.action = action
            btn.isBordered = false
            btn.font = .systemFont(ofSize: 10, weight: .medium)
            btn.contentTintColor = SpotlightTokens.accent
            actions.addArrangedSubview(btn)
        }
        actions.isHidden = true
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func configure(
        item: AutomationView,
        selected: Bool,
        hovered: Bool,
        latest: AutomationLatestRunSummary?,
        busy: Bool
    ) {
        let next: String = {
            let kind = (item.trigger?.kind ?? "").lowercased()
            if kind == "once" {
                if let at = item.trigger?.at ?? item.trigger?.nextRunAt, at > 0 {
                    return TimeDisplay.formatOnceAt(at)
                }
                return item.enabled ? "一次性" : "一次性 · 已完成"
            }
            if let nextRunAt = item.trigger?.nextRunAt, nextRunAt > 0 {
                return TimeDisplay.formatNextRunAt(nextRunAt)
            }
            return "手动"
        }()
        flagLabel.stringValue = item.enabled ? "●" : "○"
        flagLabel.textColor = item.enabled ? SpotlightTokens.accent : SpotlightTokens.muted
        titleLabel.stringValue = item.name
        subtitleLabel.stringValue = next

        if let latest {
            statusLabel.stringValue = latest.rowSubtitle()
            statusLabel.textColor = latest.kind.showsFailureDot
                ? NSColor.systemRed
                : (latest.kind.isBusy ? SpotlightTokens.accent : SpotlightTokens.muted)
            failDot.isHidden = !latest.kind.showsFailureDot
        } else {
            statusLabel.stringValue = "尚无运行记录"
            statusLabel.textColor = SpotlightTokens.muted
            failDot.isHidden = true
        }

        toggleButton.title = item.enabled ? "⏸" : "▶︎启"
        let runDisabled = AutomationLatestRuns.isRunDisabled(latest: latest, globalBusy: busy)
        runButton.isEnabled = !runDisabled
        runButton.title = latest?.kind.isBusy == true ? "…" : "▶"
        toggleButton.isEnabled = !busy
        detailsButton.isEnabled = !busy
        editButton.isEnabled = !busy
        deleteButton.isEnabled = !busy

        actions.isHidden = !(selected || hovered)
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
        flagLabel.frame = NSRect(x: 8, y: 22, width: 18, height: 20)
        failDot.frame = NSRect(x: 26, y: 40, width: 6, height: 6)
        let actionsW: CGFloat = actions.isHidden ? 0 : 168
        let textW = max(40, bounds.width - 40 - actionsW)
        titleLabel.frame = NSRect(x: 34, y: 36, width: textW, height: 18)
        subtitleLabel.frame = NSRect(x: 34, y: 20, width: textW, height: 14)
        statusLabel.frame = NSRect(x: 34, y: 4, width: textW, height: 14)
        actions.frame = NSRect(x: bounds.width - actionsW - 4, y: 16, width: actionsW, height: 28)
    }

    override func mouseDown(with event: NSEvent) {
        onActivate?()
    }

    @objc private func runTapped() { onRun?() }
    @objc private func toggleTapped() { onToggle?() }
    @objc private func detailsTapped() { onDetails?() }
    @objc private func editTapped() { onEdit?() }
    @objc private func deleteTapped() { onDelete?() }
}

// MARK: - Runs panel

@MainActor
private final class AutomationRunsPanelView: NSView {
    private let titleLabel = NSTextField(labelWithString: "")
    private let closeButton = NSButton(title: "关闭", target: nil, action: nil)
    private let scroll = NSScrollView()
    private let text = NSTextView()
    private let rerunButton = NSButton(title: "重跑", target: nil, action: nil)
    private let cancelRunButton = NSButton(title: "取消运行", target: nil, action: nil)

    private var automationId: String = ""
    private var activeRunId: String?

    var onClose: (() -> Void)?
    var onRerun: ((String) -> Void)?
    var onCancelRun: ((String) -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 10
        layer?.backgroundColor = SpotlightTokens.surfaceElevated(opacityPercent: 96).cgColor
        layer?.borderWidth = 1
        layer?.borderColor = SpotlightTokens.lineStrong.cgColor

        for v in [titleLabel, closeButton, scroll, rerunButton, cancelRunButton] {
            addSubview(v)
        }
        titleLabel.font = .systemFont(ofSize: 12, weight: .semibold)
        titleLabel.textColor = SpotlightTokens.text

        closeButton.target = self
        closeButton.action = #selector(close)
        closeButton.isBordered = false
        closeButton.font = .systemFont(ofSize: 11)

        scroll.documentView = text
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        scroll.borderType = .noBorder
        text.isEditable = false
        text.isRichText = false
        text.font = .systemFont(ofSize: 11)
        text.textColor = SpotlightTokens.text
        text.drawsBackground = false
        text.textContainerInset = NSSize(width: 8, height: 8)

        rerunButton.target = self
        rerunButton.action = #selector(rerun)
        rerunButton.isBordered = false
        rerunButton.font = .systemFont(ofSize: 11, weight: .semibold)
        rerunButton.contentTintColor = SpotlightTokens.accent

        cancelRunButton.target = self
        cancelRunButton.action = #selector(cancelActive)
        cancelRunButton.isBordered = false
        cancelRunButton.font = .systemFont(ofSize: 11, weight: .medium)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func render(automationId: String, name: String, runs: [AutomationRunView], busy: Bool) {
        self.automationId = automationId
        titleLabel.stringValue = "运行详情 · \(name)"
        activeRunId = runs.first(where: {
            AutomationRunStatusKind.from(status: $0.status).isBusy
        })?.runId

        var lines: [String] = []
        if runs.isEmpty {
            lines.append("暂无运行记录")
        } else {
            for run in runs.prefix(20) {
                let kind = AutomationRunStatusKind.from(status: run.status)
                let when = run.triggeredAt.map { TimeDisplay.formatRelativePast($0) } ?? "—"
                let dur = AutomationRunDetailFormatting.durationLabel(
                    startedAt: run.startedAt,
                    endedAt: run.endedAt
                )
                let trigger = AutomationRunDetailFormatting.triggerLabel(manual: run.manual)
                lines.append("• \(kind.label) · \(when) · \(dur) · \(trigger)")
                if let summary = run.outputSummary, !summary.isEmpty {
                    lines.append("  输出：\(summary)")
                }
                if let err = run.error, !err.isEmpty {
                    lines.append("  错误：\(err)")
                }
                let trail = AutomationRunDetailFormatting.capabilityTrail(run.capabilityCalls)
                if trail != "无能力调用" {
                    lines.append("  轨迹：\(trail)")
                }
                lines.append("")
            }
        }
        text.string = lines.joined(separator: "\n")
        rerunButton.isEnabled = !busy
        cancelRunButton.isEnabled = !busy && activeRunId != nil
        cancelRunButton.isHidden = activeRunId == nil
        needsLayout = true
    }

    override func layout() {
        super.layout()
        let pad: CGFloat = 8
        closeButton.frame = NSRect(x: bounds.width - pad - 40, y: bounds.height - 28, width: 40, height: 20)
        titleLabel.frame = NSRect(x: pad, y: bounds.height - 28, width: bounds.width - 60, height: 18)
        rerunButton.frame = NSRect(x: pad, y: 6, width: 48, height: 22)
        cancelRunButton.frame = NSRect(x: pad + 56, y: 6, width: 72, height: 22)
        scroll.frame = NSRect(
            x: pad,
            y: 32,
            width: bounds.width - pad * 2,
            height: max(40, bounds.height - 64)
        )
        text.frame = NSRect(origin: .zero, size: scroll.contentSize)
    }

    @objc private func close() { onClose?() }
    @objc private func rerun() { onRerun?(automationId) }
    @objc private func cancelActive() {
        if let activeRunId { onCancelRun?(activeRunId) }
    }
}
