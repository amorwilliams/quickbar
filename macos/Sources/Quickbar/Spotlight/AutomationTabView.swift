import AppKit
import QuickbarKit

/// Automation list with an optional inline draft strip at the top of the list.
/// Natural-language input stays in the Spotlight search field.
@MainActor
final class AutomationTabView: NSView, NSTextFieldDelegate {
    static let rowHeight: CGFloat = SpotlightHeight.automationRowHeight
    static let chromeHeight: CGFloat = SpotlightHeight.automationChrome
    /// Matches SpotlightHeight.automationConfirmHeight — inline draft editor height.
    static let draftHeight: CGFloat = SpotlightHeight.automationConfirmHeight
    /// Matches SpotlightHeight.automationHintHeight.
    static let hintHeight: CGFloat = SpotlightHeight.automationHintHeight

    private let refreshButton = NSButton(title: "刷新", target: nil, action: nil)
    private let metaLabel = NSTextField(labelWithString: "")
    private let emptyLabel = NSTextField(labelWithString: AutomationEmptyStateLogic.hintCopy)
    private var exampleButtons: [NSButton] = []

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
    private let promptView = DraftPromptTextView()
    private let shortcutHintLabel = NSTextField(labelWithString: DraftConfirmationLogic.shortcutHintLine)
    private let confirmButton = NSButton(title: DraftConfirmationLogic.confirmButtonTitle(isEditing: false), target: nil, action: nil)
    private let cancelButton = NSButton(title: DraftConfirmationLogic.cancelButtonTitle(), target: nil, action: nil)

    /// In-tab hint when Enter did not produce an automation draft (no auto jump to chat).
    private let hintStrip = NSView()
    private let hintLabel = NSTextField(labelWithString: "")
    private let goChatButton = NSButton(title: "去聊天", target: nil, action: nil)
    private let dismissHintButton = NSButton(title: "关闭", target: nil, action: nil)

    /// Run details overlay. While visible it is modal: this tab's hitTest
    /// delivers events to the panel and swallows everything else.
    private let detailsScrim = NSView()
    private let detailsPanel = AutomationRunsPanelView()

    private var items: [AutomationView] = []
    private var latestRuns: [String: AutomationLatestRunSummary] = [:]
    private var cancelPhases: [String: AutomationCancelRunLogic.Phase] = [:]
    private var selected = 0
    private var hoveredRow: Int?
    private var rowViews: [AutomationRowView] = []
    private var busy = false
    private var showingDraft = false
    private var showingHint = false
    private var draftEdit = AutomationDraftEdit()
    private var editingAutomationId: String?
    private var highlightedAutomationId: String?

    var onRefresh: (() -> Void)?
    var onRun: ((String) -> Void)?
    var onToggle: ((String, Bool) -> Void)?
    var onDelete: ((String) -> Void)?
    /// Host presents the confirm alert with resign-key suppression so Spotlight stays open.
    var presentDeleteConfirm: ((String) -> Bool)?
    var onEdit: ((String) -> Void)?
    var onClone: ((String) -> Void)?
    var onShowRuns: ((String) -> Void)?
    var onSelect: ((Int) -> Void)?
    var onConfirmDraft: ((AutomationDraftEdit) -> Void)?
    var onCancelDraft: (() -> Void)?
    var onGoToChat: (() -> Void)?
    var onDismissHint: (() -> Void)?
    var onDismissRunsDetail: (() -> Void)?
    var onEscape: (() -> Void)?
    var onPickExample: ((String) -> Void)?
    var onRerun: ((String) -> Void)?
    var onCancelRun: ((String) -> Void)?
    /// Per-run stop state (`idle` / `stopping`).
    var cancelPhaseForRun: ((String) -> AutomationCancelRunLogic.Phase)?
    /// List-row 确认: open the pending-confirm panel (does not execute yet).
    var onConfirmRun: ((String) -> Void)?
    /// Panel 确认执行: `(automationId, runId, capabilityId)`.
    var onConfirmPending: ((String, String, String) -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        setup()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    var preferredContentHeight: CGFloat {
        let list: CGFloat = items.isEmpty && !showingDraft
            ? SpotlightHeight.automationEmptyHeight
            : CGFloat(items.count) * Self.rowHeight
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
        runsDetailFocusRunId: String? = nil,
        toolNames: [String: String] = [:],
        actionNames: [String: String] = [:],
        status: String?,
        busy: Bool,
        chatHint: String? = nil,
        confirmingCapabilityId: String? = nil,
        confirmError: String? = nil,
        confirmShowRerun: Bool = false,
        highlightedId: String? = nil,
        cancelPhases: [String: AutomationCancelRunLogic.Phase] = [:]
    ) {
        let changed = items != self.items
            || latestRuns != self.latestRuns
            || highlightedId != self.highlightedAutomationId
            || cancelPhases != self.cancelPhases
        self.items = items
        self.selected = selected
        self.busy = busy
        self.latestRuns = latestRuns
        self.cancelPhases = cancelPhases
        self.editingAutomationId = editingId
        self.highlightedAutomationId = highlightedId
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
            metaLabel.stringValue = "\(base) · ⌘⏎ 确认 · Esc 取消"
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
                let caps = edit.allowedCapabilities.joined(separator: ", ")
                capsField.stringValue = caps
                capsField.toolTip = caps.isEmpty ? nil : caps
            }
            if !editingPrompt { promptView.string = edit.prompt }
            resultsPopup.selectItem(withTitle: edit.resultsTo)
            applyTruncatingLabel(sourceLabel, full: edit.sourceLabel)
            draftTitle.stringValue = editingId == nil ? "新草稿" : "编辑自动化"
            draftTitle.toolTip = draftTitle.stringValue
            confirmButton.title = DraftConfirmationLogic.confirmButtonTitle(isEditing: editingId != nil)
            updateDraftValidationPreview(fromFields: false, seed: edit)
            cancelButton.isEnabled = !busy
            draftEdit = edit
        }

        let detailsOpen = runsDetailAutomationId != nil
        rowViews.forEach { $0.interactionsEnabled = !detailsOpen }
        if let detailId = runsDetailAutomationId {
            detailsScrim.isHidden = false
            detailsPanel.isHidden = false
            addSubview(detailsScrim, positioned: .above, relativeTo: nil)
            addSubview(detailsPanel, positioned: .above, relativeTo: detailsScrim)
            let name = items.first(where: { $0.id == detailId })?.name ?? detailId
            detailsPanel.render(
                automationId: detailId,
                name: name,
                runs: runsDetail,
                busy: busy,
                toolNames: toolNames,
                actionNames: actionNames,
                resultsTo: items.first(where: { $0.id == detailId })?.resultsTo,
                confirmingCapabilityId: confirmingCapabilityId,
                confirmError: confirmError,
                confirmShowRerun: confirmShowRerun,
                focusRunId: runsDetailFocusRunId,
                cancelPhases: cancelPhases
            )
        } else {
            detailsScrim.isHidden = true
            detailsPanel.isHidden = true
            detailsPanel.stopCountdown()
        }

        if changed {
            rebuildRows()
        } else {
            refreshSelection()
        }
        let showEmpty = AutomationEmptyStateLogic.shouldShow(
            listCount: items.count,
            showingDraft: showingDraft,
            showingHint: showingHint
        )
        emptyLabel.isHidden = !showEmpty
        for button in exampleButtons {
            button.isHidden = !showEmpty
        }
        needsLayout = true
    }

    private func setup() {
        addSubview(refreshButton)
        addSubview(metaLabel)
        addSubview(emptyLabel)
        for (index, text) in AutomationEmptyStateLogic.examples.enumerated() {
            let button = NSButton(title: text, target: self, action: #selector(pickExample(_:)))
            button.tag = index
            button.isBordered = false
            button.font = .systemFont(ofSize: 12, weight: .medium)
            button.contentTintColor = SpotlightTokens.accent
            button.refusesFirstResponder = true
            button.isHidden = true
            button.toolTip = "填入搜索框作为草稿"
            addSubview(button)
            exampleButtons.append(button)
        }
        addSubview(hintStrip)
        addSubview(draftStrip)
        addSubview(draftDivider)
        detailsScrim.wantsLayer = true
        detailsScrim.isHidden = true
        addSubview(detailsScrim)
        addSubview(detailsPanel)

        hintStrip.addSubview(hintLabel)
        hintStrip.addSubview(goChatButton)
        hintStrip.addSubview(dismissHintButton)
        hintStrip.isHidden = true
        hintStrip.wantsLayer = true
        hintStrip.layer?.cornerRadius = 8
        hintStrip.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.accent.withAlphaComponent(0.08), in: hintStrip)
        hintLabel.font = .systemFont(ofSize: 11)
        hintLabel.textColor = SpotlightTokens.text
        hintLabel.maximumNumberOfLines = 2
        hintLabel.lineBreakMode = .byWordWrapping
        goChatButton.target = self
        goChatButton.action = #selector(goToChat)
        goChatButton.isBordered = false
        goChatButton.font = .systemFont(ofSize: 11, weight: .semibold)
        goChatButton.contentTintColor = SpotlightTokens.accent
        dismissHintButton.target = self
        dismissHintButton.action = #selector(dismissHint)
        dismissHintButton.isBordered = false
        dismissHintButton.font = .systemFont(ofSize: 11, weight: .medium)
        dismissHintButton.contentTintColor = SpotlightTokens.muted
        dismissHintButton.toolTip = "关闭此提示（切换 Tab 后仍保持关闭）"

        for v in [
            draftTitle, sourceLabel, nameCaption, nameField, cronCaption, cronField,
            tzCaption, tzField, modelCaption, modelField, capsCaption, capsField,
            resultsCaption, resultsPopup, schedulePreviewLabel, validationLabel,
            promptScroll, shortcutHintLabel, confirmButton, cancelButton,
        ] {
            draftStrip.addSubview(v)
        }
        draftStrip.isHidden = true
        draftDivider.isHidden = true
        draftDivider.wantsLayer = true
        draftDivider.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.muted.withAlphaComponent(0.22), in: draftDivider)

        draftTitle.font = .systemFont(ofSize: 12, weight: .semibold)
        draftTitle.textColor = SpotlightTokens.text
        draftTitle.lineBreakMode = .byTruncatingTail
        draftTitle.maximumNumberOfLines = 1
        sourceLabel.font = .systemFont(ofSize: 10)
        sourceLabel.textColor = SpotlightTokens.muted
        sourceLabel.lineBreakMode = .byTruncatingMiddle
        sourceLabel.maximumNumberOfLines = 1

        for caption in [nameCaption, cronCaption, tzCaption, modelCaption, capsCaption, resultsCaption] {
            caption.font = .systemFont(ofSize: 10)
            caption.textColor = SpotlightTokens.muted
        }
        for field in [nameField, cronField, tzField, modelField, capsField] {
            styleDraftField(field)
            field.target = self
            field.action = #selector(draftFieldChanged)
            field.delegate = self
        }
        nameField.placeholderString = "自动化名称"
        nameField.lineBreakMode = .byTruncatingTail
        cronField.placeholderString = "分 时 日 月 周（空=手动）"
        cronField.lineBreakMode = .byTruncatingTail
        tzField.placeholderString = "Asia/Shanghai"
        tzField.lineBreakMode = .byTruncatingMiddle
        modelField.placeholderString = "跟随默认"
        modelField.lineBreakMode = .byTruncatingMiddle
        capsField.placeholderString = "notify, model-status, …"
        capsField.lineBreakMode = .byTruncatingMiddle
        capsField.cell?.truncatesLastVisibleLine = true

        resultsPopup.removeAllItems()
        resultsPopup.addItems(withTitles: AutomationDraftEdit.resultsToOptions)
        resultsPopup.font = .systemFont(ofSize: 11)
        resultsPopup.target = self
        resultsPopup.action = #selector(draftFieldChanged)

        schedulePreviewLabel.font = .systemFont(ofSize: 10)
        schedulePreviewLabel.textColor = SpotlightTokens.muted
        schedulePreviewLabel.lineBreakMode = .byWordWrapping
        schedulePreviewLabel.maximumNumberOfLines = 0
        schedulePreviewLabel.usesSingleLineMode = false
        schedulePreviewLabel.cell?.wraps = true
        validationLabel.font = .systemFont(ofSize: 10)
        validationLabel.textColor = SpotlightTokens.statusWarning
        validationLabel.lineBreakMode = .byWordWrapping
        validationLabel.maximumNumberOfLines = 2
        validationLabel.usesSingleLineMode = false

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
        promptView.onCommandReturn = { [weak self] in
            _ = self?.handleCommandReturn()
        }
        promptView.onEscape = { [weak self] in
            self?.cancelDraft()
        }

        shortcutHintLabel.font = .systemFont(ofSize: 10)
        shortcutHintLabel.textColor = SpotlightTokens.muted
        shortcutHintLabel.lineBreakMode = .byTruncatingTail

        confirmButton.target = self
        confirmButton.action = #selector(confirmDraft)
        confirmButton.isBordered = false
        confirmButton.font = .systemFont(ofSize: 11, weight: .semibold)
        confirmButton.contentTintColor = SpotlightTokens.accent
        confirmButton.toolTip = "⌘⏎"

        cancelButton.target = self
        cancelButton.action = #selector(cancelDraft)
        cancelButton.isBordered = false
        cancelButton.font = .systemFont(ofSize: 11, weight: .medium)
        cancelButton.toolTip = "Esc"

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
        emptyLabel.isSelectable = false
        emptyLabel.refusesFirstResponder = true

        detailsScrim.isHidden = true
        detailsPanel.isHidden = true
        detailsPanel.onClose = { [weak self] in
            self?.dismissDetails()
        }
        detailsPanel.onRerun = { [weak self] automationId in
            self?.onRerun?(automationId)
        }
        detailsPanel.onCancelRun = { [weak self] runId in
            self?.onCancelRun?(runId)
        }
        detailsPanel.onConfirmPending = { [weak self] automationId, runId, capabilityId in
            self?.onConfirmPending?(automationId, runId, capabilityId)
        }

        let menu = NSMenu()
        let runItem = NSMenuItem(title: "立即运行", action: #selector(runSelected), keyEquivalent: "\r")
        runItem.keyEquivalentModifierMask = [.command]
        menu.addItem(runItem)
        menu.addItem(withTitle: "启用/暂停", action: #selector(toggleSelected), keyEquivalent: "")
        menu.addItem(withTitle: "运行详情", action: #selector(showRunsSelected), keyEquivalent: "")
        menu.addItem(withTitle: "编辑", action: #selector(editSelected), keyEquivalent: "")
        menu.addItem(withTitle: AutomationCloneLogic.menuTitle, action: #selector(cloneSelected), keyEquivalent: "")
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
        let hasSelection = !items.isEmpty && selected >= 0 && selected < items.count
        guard DraftConfirmationLogic.canRunSelected(
            hasDraft: showingDraft,
            isBusy: busy,
            hasSelection: hasSelection
        ) else {
            return false
        }
        let id = items[selected].id
        if AutomationLatestRuns.isRunDisabled(latest: latestRuns[id], globalBusy: busy) {
            return false
        }
        onRun?(id)
        return true
    }

    /// ⌘Return from anywhere in the automation tab (search field, draft fields, prompt).
    /// When a draft is open, confirms if enabled; otherwise runs the selected automation.
    @discardableResult
    func handleCommandReturn() -> Bool {
        if showingDraft {
            updateDraftValidationPreview(fromFields: true)
            let canConfirm = DraftConfirmationLogic.canConfirmDraft(
                hasDraft: true,
                isValid: draftEdit.isValid,
                isBusy: busy
            )
            guard canConfirm else { return false }
            confirmDraft()
            return true
        }
        return runSelectedNow()
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if Self.isCommandReturn(event), handleCommandReturn() { return true }
        return super.performKeyEquivalent(with: event)
    }

    override func keyDown(with event: NSEvent) {
        if Self.isCommandReturn(event), handleCommandReturn() { return }
        if event.keyCode == 53 {
            if !detailsPanel.isHidden {
                dismissDetails()
                return
            }
            if showingHint {
                dismissHint()
                return
            }
            if showingDraft {
                cancelDraft()
                return
            }
            onEscape?()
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
            row.configure(
                item: item,
                selected: idx == selected,
                hovered: idx == hoveredRow,
                highlighted: item.id == highlightedAutomationId,
                latest: latestRuns[item.id],
                busy: busy,
                cancelPhase: cancelPhase(for: latestRuns[item.id])
            )
            row.onActivate = { [weak self] in self?.selectRow(idx) }
            row.onRun = { [weak self] in self?.onRun?(item.id) }
            row.onToggle = { [weak self] in self?.onToggle?(item.id, !item.enabled) }
            row.onDetails = { [weak self] in self?.onShowRuns?(item.id) }
            row.onConfirm = { [weak self] in self?.onConfirmRun?(item.id) }
            row.onStop = { [weak self] in
                guard let runId = self?.latestRuns[item.id]?.runId else { return }
                self?.onCancelRun?(runId)
            }
            row.onEdit = { [weak self] in self?.onEdit?(item.id) }
            row.onClone = { [weak self] in self?.onClone?(item.id) }
            row.onDelete = { [weak self] in self?.confirmDelete(item) }
            row.interactionsEnabled = detailsPanel.isHidden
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
                    highlighted: items[idx].id == highlightedAutomationId,
                    latest: latestRuns[items[idx].id],
                    busy: busy,
                    cancelPhase: cancelPhase(for: latestRuns[items[idx].id])
                )
            }
        }
    }

    private func cancelPhase(for latest: AutomationLatestRunSummary?) -> AutomationCancelRunLogic.Phase {
        guard let runId = latest?.runId else { return .idle }
        return cancelPhases[runId] ?? cancelPhaseForRun?(runId) ?? .idle
    }

    private func selectRow(_ index: Int) {
        selected = index
        refreshSelection()
        onSelect?(index)
    }

    override func mouseMoved(with event: NSEvent) {
        guard detailsPanel.isHidden else { return }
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

    /// Modal hit routing. `point` is in the superview's coordinates.
    /// The panel (and its 关闭 / 重跑 buttons) wins; every other click in this
    /// tab is claimed here so it cannot reach a row underneath.
    override func hitTest(_ point: NSPoint) -> NSView? {
        guard !isHidden, alphaValue > 0.01 else { return nil }
        let local: NSPoint
        if let superview {
            local = convert(point, from: superview)
        } else {
            local = point
        }
        guard bounds.contains(local) else { return nil }
        if !detailsPanel.isHidden {
            if let hit = detailsPanel.hitTest(local) {
                return hit
            }
            return self
        }
        return super.hitTest(point)
    }

    override func mouseDown(with event: NSEvent) {
        if !detailsPanel.isHidden { return }
        super.mouseDown(with: event)
    }

    override func mouseUp(with event: NSEvent) {
        if !detailsPanel.isHidden {
            let loc = convert(event.locationInWindow, from: nil)
            if AutomationRunDetailModal.clickOutsidePanelShouldDismiss(
                panelFrame: detailsPanel.frame,
                point: loc
            ) {
                dismissDetails()
            }
            return
        }
        super.mouseUp(with: event)
    }

    override func rightMouseDown(with event: NSEvent) {
        if !detailsPanel.isHidden { return }
        super.rightMouseDown(with: event)
    }

    override func scrollWheel(with event: NSEvent) {
        if !detailsPanel.isHidden {
            let loc = convert(event.locationInWindow, from: nil)
            if detailsPanel.frame.contains(loc) {
                detailsPanel.scrollWheel(with: event)
            }
            return
        }
        super.scrollWheel(with: event)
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
            y: listTop - 40,
            width: bounds.width - pad * 2 - 40,
            height: 32
        )
        var exampleY = emptyLabel.frame.minY - 4
        for button in exampleButtons {
            exampleY -= 22
            button.frame = NSRect(
                x: pad + 24,
                y: exampleY,
                width: bounds.width - pad * 2 - 48,
                height: 20
            )
        }

        if !detailsPanel.isHidden {
            detailsScrim.frame = bounds
            detailsScrim.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.modalScrim, in: detailsScrim)
            var frame = AutomationRunDetailLayout.panelFrame(in: bounds, padding: pad)
            if detailsPanel.hasPendingConfirmations {
                frame.size.height = min(bounds.height - pad * 2, max(frame.height, 340))
                frame.origin.y = bounds.minY + (bounds.height - frame.height) / 2
            }
            detailsPanel.frame = frame
        }
    }

    func refreshTheme() {
        hintStrip.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.accent.withAlphaComponent(0.08), in: hintStrip)
        hintLabel.textColor = SpotlightTokens.text
        goChatButton.contentTintColor = SpotlightTokens.accent
        dismissHintButton.contentTintColor = SpotlightTokens.muted
        draftDivider.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.muted.withAlphaComponent(0.22), in: draftDivider)
        draftTitle.textColor = SpotlightTokens.text
        sourceLabel.textColor = SpotlightTokens.muted
        for caption in [nameCaption, cronCaption, tzCaption, modelCaption, capsCaption, resultsCaption] {
            caption.textColor = SpotlightTokens.muted
        }
        schedulePreviewLabel.textColor = SpotlightTokens.muted
        validationLabel.textColor = SpotlightTokens.statusWarning
        promptView.textColor = SpotlightTokens.text
        shortcutHintLabel.textColor = SpotlightTokens.muted
        confirmButton.contentTintColor = SpotlightTokens.accent
        metaLabel.textColor = SpotlightTokens.muted
        emptyLabel.textColor = SpotlightTokens.muted
        for button in exampleButtons {
            button.contentTintColor = SpotlightTokens.accent
        }
        for field in [nameField, cronField, tzField, modelField, capsField] {
            field.textColor = SpotlightTokens.text
        }
        detailsScrim.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.modalScrim, in: detailsScrim)
        detailsPanel.refreshTheme()
        refreshSelection()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refreshTheme()
    }

    private func layoutHintStrip() {
        let w = hintStrip.bounds.width
        let h = hintStrip.bounds.height
        dismissHintButton.sizeToFit()
        goChatButton.sizeToFit()
        let dismissW = max(40, dismissHintButton.frame.width + 8)
        let chatW = max(48, goChatButton.frame.width + 8)
        dismissHintButton.frame = NSRect(x: w - dismissW - 8, y: (h - 24) / 2, width: dismissW, height: 24)
        goChatButton.frame = NSRect(
            x: dismissHintButton.frame.minX - chatW - 4,
            y: (h - 24) / 2,
            width: chatW,
            height: 24
        )
        hintLabel.frame = NSRect(x: 10, y: 6, width: max(0, goChatButton.frame.minX - 16), height: h - 12)
    }

    /// Sequential top-down rows — no shared Y band, no side-by-side field overlap.
    private func layoutDraftStrip() {
        let w = max(0, draftStrip.bounds.width)
        let h = draftStrip.bounds.height
        let inset: CGFloat = 4
        let captionW: CGFloat = 36
        let fieldX = inset + captionW
        let fieldW = max(40, w - fieldX - inset)
        let rowGap: CGFloat = 4
        let fieldH: CGFloat = 18
        let captionH: CGFloat = 14
        let actionH: CGFloat = 24
        let hintH: CGFloat = 14
        let bottomReserve = actionH + hintH + 10

        var y = h - inset

        // Title on its own line, source on the next — avoids long Chinese titles colliding.
        y -= 16
        draftTitle.frame = NSRect(x: inset, y: y, width: max(40, w - inset * 2), height: 16)
        y -= rowGap + 14
        sourceLabel.frame = NSRect(x: inset, y: y, width: max(40, w - inset * 2), height: 14)

        func placeLabeledField(caption: NSTextField, field: NSView, height: CGFloat = fieldH) {
            y -= rowGap + max(captionH, height)
            caption.frame = NSRect(x: inset, y: y + (height - captionH) / 2, width: captionW, height: captionH)
            field.frame = NSRect(x: fieldX, y: y, width: fieldW, height: height)
        }

        placeLabeledField(caption: nameCaption, field: nameField)
        placeLabeledField(caption: cronCaption, field: cronField)
        placeLabeledField(caption: tzCaption, field: tzField)
        placeLabeledField(caption: modelCaption, field: modelField)
        placeLabeledField(caption: resultsCaption, field: resultsPopup, height: 22)
        placeLabeledField(caption: capsCaption, field: capsField)
        capsField.toolTip = capsField.stringValue.isEmpty ? nil : capsField.stringValue
        tzField.toolTip = tzField.stringValue.isEmpty ? nil : tzField.stringValue
        modelField.toolTip = modelField.stringValue.isEmpty ? nil : modelField.stringValue
        cronField.toolTip = cronField.stringValue.isEmpty ? nil : cronField.stringValue
        nameField.toolTip = nameField.stringValue.isEmpty ? nil : nameField.stringValue

        let previewText = schedulePreviewLabel.stringValue
        let previewWidth = max(40, w - inset * 2)
        schedulePreviewLabel.preferredMaxLayoutWidth = previewWidth
        let previewFit = schedulePreviewLabel.sizeThatFits(
            NSSize(width: previewWidth, height: 120)
        )
        let previewH = max(14, min(56, ceil(previewFit.height)))
        y -= rowGap + previewH
        schedulePreviewLabel.frame = NSRect(x: inset, y: y, width: previewWidth, height: previewH)
        schedulePreviewLabel.toolTip = previewText.isEmpty ? nil : previewText

        if validationLabel.isHidden || validationLabel.stringValue.isEmpty {
            validationLabel.frame = .zero
        } else {
            validationLabel.preferredMaxLayoutWidth = previewWidth
            let fit = validationLabel.sizeThatFits(NSSize(width: previewWidth, height: 40))
            let vh = max(14, min(32, ceil(fit.height)))
            y -= rowGap + vh
            validationLabel.frame = NSRect(x: inset, y: y, width: previewWidth, height: vh)
            validationLabel.toolTip = validationLabel.stringValue
        }

        let promptTop = y - rowGap
        let promptBottom = bottomReserve
        promptScroll.frame = NSRect(
            x: 0,
            y: promptBottom,
            width: w,
            height: max(48, promptTop - promptBottom)
        )
        if let container = promptView.textContainer {
            container.widthTracksTextView = true
            container.containerSize = NSSize(
                width: max(1, promptScroll.contentSize.width),
                height: CGFloat.greatestFiniteMagnitude
            )
        }
        promptView.frame = NSRect(origin: .zero, size: promptScroll.contentSize)

        confirmButton.sizeToFit()
        cancelButton.sizeToFit()
        let confirmW = max(72, confirmButton.frame.width + 8)
        let cancelW = max(64, cancelButton.frame.width + 8)
        confirmButton.frame = NSRect(x: w - inset - confirmW, y: 4, width: confirmW, height: actionH)
        cancelButton.frame = NSRect(
            x: confirmButton.frame.minX - 8 - cancelW,
            y: 4,
            width: cancelW,
            height: actionH
        )
        shortcutHintLabel.frame = NSRect(
            x: inset,
            y: 8,
            width: max(40, cancelButton.frame.minX - inset - 8),
            height: hintH
        )
    }

    private func applyTruncatingLabel(_ label: NSTextField, full: String) {
        label.stringValue = full
        label.toolTip = full.isEmpty ? nil : full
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
        confirmButton.isEnabled = DraftConfirmationLogic.canConfirmDraft(
            hasDraft: showingDraft,
            isValid: errors.isEmpty,
            isBusy: busy
        )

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
        if !edit.allowedCapabilities.isEmpty {
            previewParts.append("能力：\(edit.allowedCapabilities.joined(separator: ", "))")
        }
        let preview = previewParts.joined(separator: " · ")
        schedulePreviewLabel.stringValue = preview
        schedulePreviewLabel.toolTip = preview.isEmpty ? nil : preview
        needsLayout = true
    }

    @objc private func draftFieldChanged() {
        updateDraftValidationPreview(fromFields: true)
    }

    @objc private func pickExample(_ sender: NSButton) {
        guard let text = AutomationEmptyStateLogic.draftQuery(forExampleAt: sender.tag) else { return }
        onPickExample?(text)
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

    @objc private func cloneSelected() {
        guard selected >= 0, selected < items.count else { return }
        onClone?(items[selected].id)
    }

    private func confirmDelete(_ item: AutomationView) {
        let confirmed: Bool
        if let presentDeleteConfirm {
            confirmed = presentDeleteConfirm(item.name)
        } else {
            // Fallback for previews/tests without a panel host.
            let alert = NSAlert()
            alert.messageText = "删除自动化？"
            alert.informativeText = "将删除「\(item.name)」。"
            alert.alertStyle = .warning
            alert.addButton(withTitle: "删除")
            alert.addButton(withTitle: "取消")
            confirmed = alert.runModal() == .alertFirstButtonReturn
        }
        if confirmed {
            onDelete?(item.id)
        }
    }

    @objc private func confirmDraft() {
        updateDraftValidationPreview(fromFields: true)
        let edit = currentEditFromFields()
        guard DraftConfirmationLogic.canConfirmDraft(
            hasDraft: showingDraft,
            isValid: edit.isValid,
            isBusy: busy
        ) else { return }
        onConfirmDraft?(edit)
    }

    @objc private func cancelDraft() {
        onCancelDraft?()
    }

    @objc private func goToChat() {
        onGoToChat?()
    }

    @objc private func dismissHint() {
        onDismissHint?()
    }

    func dismissDetails() {
        detailsScrim.isHidden = true
        detailsPanel.isHidden = true
        detailsPanel.stopCountdown()
        rowViews.forEach { $0.interactionsEnabled = true }
        needsLayout = true
        onDismissRunsDetail?()
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy commandSelector: Selector) -> Bool {
        if commandSelector == #selector(NSResponder.cancelOperation(_:)) {
            if showingDraft {
                cancelDraft()
                return true
            }
        }
        return false
    }

    func controlTextDidChange(_ obj: Notification) {
        draftFieldChanged()
    }
}

// MARK: - Draft prompt (⌘Return confirms, Escape discards, Return inserts newline)

@MainActor
private final class DraftPromptTextView: NSTextView {
    var onCommandReturn: (() -> Void)?
    var onEscape: (() -> Void)?

    override func keyDown(with event: NSEvent) {
        if event.modifierFlags.contains(.command), event.keyCode == 36 || event.keyCode == 76 {
            onCommandReturn?()
            return
        }
        if event.keyCode == 53 {
            onEscape?()
            return
        }
        super.keyDown(with: event)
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
    private let confirmButton = NSButton(title: AutomationPendingConfirmLogic.listConfirmTitle, target: nil, action: nil)
    private let stopButton = NSButton(title: AutomationCancelRunLogic.stopTitle, target: nil, action: nil)
    private var copyableResult: String?
    private var needsConfirmation = false
    private var showsStop = false

    var onActivate: (() -> Void)?
    var onRun: (() -> Void)?
    var onToggle: (() -> Void)?
    var onDetails: (() -> Void)?
    var onConfirm: (() -> Void)?
    var onStop: (() -> Void)?
    var onEdit: (() -> Void)?
    var onClone: (() -> Void)?
    var onDelete: (() -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 8

        failDot.wantsLayer = true
        failDot.layer?.cornerRadius = 3
        failDot.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.statusFailure, in: failDot)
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
            (confirmButton, #selector(confirmTapped)),
            (stopButton, #selector(stopTapped)),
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
        confirmButton.isHidden = true
        confirmButton.contentTintColor = SpotlightTokens.statusWarning
        stopButton.isHidden = true
        stopButton.isBordered = false
        stopButton.contentTintColor = SpotlightTokens.statusFailure
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func configure(
        item: AutomationView,
        selected: Bool,
        hovered: Bool,
        highlighted: Bool = false,
        latest: AutomationLatestRunSummary?,
        busy: Bool,
        cancelPhase: AutomationCancelRunLogic.Phase = .idle
    ) {
        self.highlighted = highlighted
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

        detailsButton.title = AutomationPanelResultLogic.detailsButtonTitle(resultsTo: item.resultsTo)
        detailsButton.toolTip = AutomationPanelResultLogic.isPanelDestination(item.resultsTo)
            ? "查看面板内结果"
            : "查看运行日志"

        if let latest {
            if AutomationPanelResultLogic.isPanelDestination(item.resultsTo) {
                statusLabel.stringValue = AutomationPanelResultLogic.panelRowLine(latest: latest)
                statusLabel.toolTip = AutomationPanelResultLogic.panelRowTooltip(latest: latest)
                copyableResult = AutomationPanelResultLogic.fullResultText(latest)
            } else {
                statusLabel.stringValue = latest.rowSubtitle()
                statusLabel.toolTip = latest.rowTooltip()
                copyableResult = latest.capabilityResultText ?? latest.reasonSummary
            }
            if latest.kind == .needsConfirmation {
                let rest = latest.rowSubtitle()
                statusLabel.stringValue = rest.contains(AutomationPendingConfirmLogic.listStatusLabel)
                    ? rest
                    : "\(AutomationPendingConfirmLogic.listStatusLabel) · \(rest)"
                statusLabel.font = .systemFont(ofSize: 10, weight: .semibold)
                statusLabel.textColor = SpotlightTokens.statusWarning
            } else {
                statusLabel.font = .systemFont(ofSize: 10, weight: .medium)
                statusLabel.textColor = Self.statusColor(for: latest.kind)
            }
            failDot.isHidden = !latest.kind.showsAttentionDot
            failDot.layer?.backgroundColor = SpotlightTokens.cg(
                latest.kind == .needsConfirmation
                    ? SpotlightTokens.statusWarning
                    : SpotlightTokens.statusFailure,
                in: failDot
            )
        } else {
            statusLabel.stringValue = "尚无运行记录"
            statusLabel.toolTip = nil
            statusLabel.font = .systemFont(ofSize: 10, weight: .medium)
            statusLabel.textColor = SpotlightTokens.muted
            failDot.isHidden = true
            copyableResult = nil
        }

        let runBusy = latest?.kind.isBusy == true
        let runDisabled = AutomationLatestRuns.isRunDisabled(latest: latest, globalBusy: busy)
        runButton.isEnabled = !runDisabled
        runButton.title = runBusy ? "…" : "▶"
        runButton.toolTip = runBusy ? "运行中" : "立即运行"
        runButton.setAccessibilityLabel(runBusy ? "运行中" : "立即运行")

        let onceKind = (item.trigger?.kind ?? "").lowercased() == "once"
        let onceCompletedDisabled = onceKind && !item.enabled
        let toggleTitle: String
        if item.enabled {
            toggleTitle = "停用"
        } else if onceCompletedDisabled {
            // Prefer 「重新启用」 only when it still fits the fixed actions strip.
            toggleTitle = Self.toggleTitleFittingFixedActions(
                candidate: "重新启用",
                fallback: "启用",
                runTitle: runButton.title,
                detailsTitle: detailsButton.title
            )
        } else {
            toggleTitle = "启用"
        }
        toggleButton.title = toggleTitle
        toggleButton.toolTip = item.enabled ? "停用此自动化" : "启用此自动化"
        toggleButton.setAccessibilityLabel(item.enabled ? "停用" : "启用")
        toggleButton.isEnabled = !busy
        detailsButton.isEnabled = !busy
        editButton.isEnabled = !busy
        deleteButton.isEnabled = !busy

        needsConfirmation = latest?.kind == .needsConfirmation
        confirmButton.isHidden = !needsConfirmation
        confirmButton.isEnabled = !busy && needsConfirmation
        confirmButton.toolTip = "查看待确认操作"
        confirmButton.setAccessibilityLabel("确认")

        showsStop = latest.map { AutomationCancelRunLogic.shouldShowStop(kind: $0.kind) } ?? false
        stopButton.isHidden = !showsStop
        stopButton.title = AutomationCancelRunLogic.buttonTitle(phase: cancelPhase)
        stopButton.isEnabled = latest.map {
            AutomationCancelRunLogic.buttonEnabled(phase: cancelPhase, status: $0.status)
        } ?? false
        stopButton.contentTintColor = SpotlightTokens.statusFailure
        stopButton.toolTip = stopButton.title
        stopButton.setAccessibilityLabel(stopButton.title)

        actions.isHidden = !(selected || hovered || needsConfirmation || showsStop)
        setSelected(selected, highlighted: highlighted)
        needsLayout = true
    }

    /// Measures whether `candidate` keeps the action strip within `actionsW` (168).
    private static func toggleTitleFittingFixedActions(
        candidate: String,
        fallback: String,
        runTitle: String,
        detailsTitle: String
    ) -> String {
        func buttonWidth(_ title: String) -> CGFloat {
            let btn = NSButton(title: title, target: nil, action: nil)
            btn.isBordered = false
            btn.font = .systemFont(ofSize: 10, weight: .medium)
            btn.sizeToFit()
            return ceil(btn.bounds.width)
        }
        let spacing: CGFloat = 2
        let total =
            buttonWidth(runTitle)
            + buttonWidth(candidate)
            + buttonWidth(detailsTitle)
            + buttonWidth("编辑")
            + buttonWidth("删除")
            + spacing * 4
        return total <= SpotlightLayout.listActionsColumnWidth ? candidate : fallback
    }

    private var highlighted = false

    func setSelected(_ value: Bool, highlighted: Bool = false) {
        if highlighted {
            layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.accent.withAlphaComponent(0.28), in: self)
        } else if value {
            layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.accent.withAlphaComponent(0.12), in: self)
        } else {
            layer?.backgroundColor = NSColor.clear.cgColor
        }
    }

    override func layout() {
        super.layout()
        // Flag sits in the icon column; title / subtitle / status share one text leading edge.
        let iconX = SpotlightLayout.listRowHorizontalPadding
        let textX = SpotlightLayout.listTextLeadingInset(hasChevron: false, hasIcon: true)
        let actionsW: CGFloat = {
            if actions.isHidden { return 0 }
            var width = SpotlightLayout.listActionsColumnWidth
            if needsConfirmation { width += 36 }
            if showsStop { width += stopButton.title == AutomationCancelRunLogic.stoppingTitle ? 72 : 36 }
            return width
        }()
        let trailingPad = SpotlightLayout.listTrailingPadding
        let textW = max(40, bounds.width - textX - (actionsW > 0 ? actionsW + 8 : trailingPad))
        flagLabel.frame = NSRect(x: iconX, y: 22, width: SpotlightLayout.listIconColumnWidth, height: 20)
        failDot.frame = NSRect(x: iconX + SpotlightLayout.listIconColumnWidth - 2, y: 40, width: 6, height: 6)
        titleLabel.frame = NSRect(x: textX, y: 36, width: textW, height: 18)
        subtitleLabel.frame = NSRect(x: textX, y: 20, width: textW, height: 14)
        statusLabel.frame = NSRect(x: textX, y: 4, width: textW, height: 14)
        actions.frame = NSRect(
            x: bounds.width - actionsW - 4,
            y: 16,
            width: actionsW,
            height: 28
        )
    }

    /// False while the run-detail panel is open: its click shield may miss by a
    /// pixel, and a stray press must never activate a row behind it.
    var interactionsEnabled = true

    override func mouseDown(with event: NSEvent) {
        guard interactionsEnabled else { return }
        onActivate?()
    }

    override func rightMouseDown(with event: NSEvent) {
        guard interactionsEnabled else { return }
        let menu = NSMenu()
        if let copyableResult, !copyableResult.isEmpty {
            let copy = NSMenuItem(title: "复制结果", action: #selector(copyResult), keyEquivalent: "")
            copy.target = self
            menu.addItem(copy)
        }
        let details = NSMenuItem(title: detailsButton.title, action: #selector(detailsTapped), keyEquivalent: "")
        details.target = self
        menu.addItem(details)
        let clone = NSMenuItem(title: AutomationCloneLogic.menuTitle, action: #selector(cloneTapped), keyEquivalent: "")
        clone.target = self
        menu.addItem(clone)
        let edit = NSMenuItem(title: "编辑", action: #selector(editTapped), keyEquivalent: "")
        edit.target = self
        menu.addItem(edit)
        NSMenu.popUpContextMenu(menu, with: event, for: self)
    }

    @objc private func copyResult() {
        guard let copyableResult, !copyableResult.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(copyableResult, forType: .string)
    }

    @objc private func runTapped() { guard interactionsEnabled else { return }; onRun?() }
    @objc private func toggleTapped() { guard interactionsEnabled else { return }; onToggle?() }
    @objc private func detailsTapped() { guard interactionsEnabled else { return }; onDetails?() }
    @objc private func confirmTapped() { guard interactionsEnabled else { return }; onConfirm?() }
    @objc private func stopTapped() { guard interactionsEnabled else { return }; onStop?() }

    static func statusColor(for kind: AutomationRunStatusKind) -> NSColor {
        switch AutomationRunHistoryLogic.colorRole(for: kind) {
        case .success: return SpotlightTokens.statusSuccess
        case .failure: return SpotlightTokens.statusFailure
        case .warning: return SpotlightTokens.statusWarning
        case .accent: return SpotlightTokens.accent
        case .muted: return SpotlightTokens.muted
        }
    }
    @objc private func editTapped() { guard interactionsEnabled else { return }; onEdit?() }
    @objc private func cloneTapped() { guard interactionsEnabled else { return }; onClone?() }
    @objc private func deleteTapped() { guard interactionsEnabled else { return }; onDelete?() }
}

// MARK: - Runs panel

@MainActor
private final class AutomationRunsPanelView: NSView {
    private let titleLabel = NSTextField(labelWithString: "")
    private let closeButton = NSButton(title: "关闭", target: nil, action: nil)
    private let resultStatusLabel = NSTextField(labelWithString: "")
    private let resultBodyLabel = NSTextField(labelWithString: "")
    private let copyResultButton = NSButton(title: "复制", target: nil, action: nil)
    private let scroll = NSScrollView()
    private let text = NSTextView()
    private let rerunButton = NSButton(title: "重跑", target: nil, action: nil)
    private let cancelRunButton = NSButton(title: AutomationCancelRunLogic.stopTitle, target: nil, action: nil)
    private let historyFilterPopup = NSPopUpButton(frame: .zero, pullsDown: false)
    private let historyCountLabel = NSTextField(labelWithString: "")
    private let pendingTitleLabel = NSTextField(labelWithString: "待确认操作")
    private let pendingBodyLabel = NSTextField(labelWithString: "")
    private let confirmErrorLabel = NSTextField(labelWithString: "")
    private let confirmSpinner = NSProgressIndicator()
    private var pendingConfirmButtons: [NSButton] = []

    private var automationId: String = ""
    private var activeRunId: String?
    private var copyableResult: String?
    private var needsConfirmation = false
    private var pendingRows: [AutomationPendingConfirmRow] = []
    private var confirmingCapabilityId: String?
    private var lastRuns: [AutomationRunView] = []
    private var lastToolNames: [String: String] = [:]
    private var lastActionNames: [String: String] = [:]
    private var countdownTimer: Timer?
    private var historyFilter: AutomationRunHistoryLogic.Filter = .all
    private var cancelPhases: [String: AutomationCancelRunLogic.Phase] = [:]

    var onClose: (() -> Void)?
    var onRerun: ((String) -> Void)?
    var onCancelRun: ((String) -> Void)?
    var onConfirmPending: ((String, String, String) -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = AutomationRunDetailLayout.cornerRadius
        layer?.masksToBounds = true
        layer?.cornerCurve = .continuous
        refreshTheme()

        for v in [titleLabel, resultStatusLabel, resultBodyLabel, copyResultButton, scroll, rerunButton, cancelRunButton, closeButton, pendingTitleLabel, pendingBodyLabel, confirmErrorLabel, confirmSpinner, historyFilterPopup, historyCountLabel] {
            addSubview(v)
        }
        historyFilterPopup.removeAllItems()
        for filter in AutomationRunHistoryLogic.Filter.allCases {
            historyFilterPopup.addItem(withTitle: filter.title)
        }
        historyFilterPopup.target = self
        historyFilterPopup.action = #selector(historyFilterChanged)
        historyFilterPopup.font = .systemFont(ofSize: 11)
        historyCountLabel.font = .systemFont(ofSize: 10.5)
        historyCountLabel.textColor = SpotlightTokens.muted
        pendingTitleLabel.font = .systemFont(ofSize: 11, weight: .semibold)
        pendingTitleLabel.textColor = SpotlightTokens.statusWarning
        pendingTitleLabel.isHidden = true
        pendingBodyLabel.font = .systemFont(ofSize: 10.5)
        pendingBodyLabel.textColor = SpotlightTokens.text
        pendingBodyLabel.maximumNumberOfLines = 6
        pendingBodyLabel.lineBreakMode = .byWordWrapping
        pendingBodyLabel.usesSingleLineMode = false
        pendingBodyLabel.cell?.wraps = true
        pendingBodyLabel.isHidden = true
        confirmErrorLabel.font = .systemFont(ofSize: 10.5, weight: .medium)
        confirmErrorLabel.textColor = SpotlightTokens.statusFailure
        confirmErrorLabel.maximumNumberOfLines = 2
        confirmErrorLabel.lineBreakMode = .byWordWrapping
        confirmErrorLabel.isHidden = true
        confirmSpinner.style = .spinning
        confirmSpinner.controlSize = .small
        confirmSpinner.isDisplayedWhenStopped = false
        confirmSpinner.isHidden = true
        titleLabel.font = .systemFont(ofSize: 12, weight: .semibold)
        titleLabel.textColor = SpotlightTokens.text
        resultStatusLabel.font = .systemFont(ofSize: 11, weight: .semibold)
        resultBodyLabel.font = .systemFont(ofSize: 11)
        resultBodyLabel.lineBreakMode = .byTruncatingTail
        resultBodyLabel.maximumNumberOfLines = 2
        copyResultButton.target = self
        copyResultButton.action = #selector(copyLatestResult)
        copyResultButton.isBordered = false
        copyResultButton.font = .systemFont(ofSize: 11, weight: .medium)

        closeButton.target = self
        closeButton.action = #selector(close)
        closeButton.isBordered = false
        closeButton.font = .systemFont(ofSize: 11)

        scroll.documentView = text
        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = false
        scroll.autohidesScrollers = false
        scroll.scrollerStyle = .legacy
        scroll.drawsBackground = false
        scroll.borderType = .noBorder
        scroll.wantsLayer = true
        scroll.layer?.cornerRadius = 6
        scroll.layer?.masksToBounds = true
        scroll.verticalScrollElasticity = .allowed
        text.isEditable = false
        text.isSelectable = true
        text.isRichText = true
        text.isVerticallyResizable = true
        text.isHorizontallyResizable = false
        text.minSize = .zero
        text.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        text.autoresizingMask = [.width]
        text.textContainer?.widthTracksTextView = true
        text.textContainer?.heightTracksTextView = false
        text.textContainer?.lineBreakMode = .byCharWrapping
        text.textContainer?.lineFragmentPadding = 4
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

    func refreshTheme() {
        layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.surfaceElevated(opacityPercent: 96), in: self)
        layer?.borderWidth = 1
        layer?.borderColor = SpotlightTokens.cg(SpotlightTokens.lineStrong, in: self)
        titleLabel.textColor = SpotlightTokens.text
        resultBodyLabel.textColor = SpotlightTokens.text
        copyResultButton.contentTintColor = SpotlightTokens.accent
        text.textColor = SpotlightTokens.text
        rerunButton.contentTintColor = SpotlightTokens.accent
        cancelRunButton.contentTintColor = SpotlightTokens.statusFailure
        historyCountLabel.textColor = SpotlightTokens.muted
        pendingTitleLabel.textColor = SpotlightTokens.statusWarning
        pendingBodyLabel.textColor = SpotlightTokens.text
        confirmErrorLabel.textColor = SpotlightTokens.statusFailure
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refreshTheme()
    }

    func render(
        automationId: String,
        name: String,
        runs: [AutomationRunView],
        busy: Bool,
        toolNames: [String: String] = [:],
        actionNames: [String: String] = [:],
        resultsTo: String? = nil,
        confirmingCapabilityId: String? = nil,
        confirmError: String? = nil,
        confirmShowRerun: Bool = false,
        focusRunId: String? = nil,
        cancelPhases: [String: AutomationCancelRunLogic.Phase] = [:]
    ) {
        self.automationId = automationId
        self.confirmingCapabilityId = confirmingCapabilityId
        self.cancelPhases = cancelPhases
        lastRuns = runs
        lastToolNames = toolNames
        lastActionNames = actionNames
        titleLabel.stringValue = "运行详情 · \(name)"
        activeRunId = (focusRunId.flatMap { id in runs.first(where: { $0.runId == id }) }
            ?? runs.first(where: { AutomationCancelRunLogic.shouldShowStop(status: $0.status) }))
            .flatMap { AutomationCancelRunLogic.shouldShowStop(status: $0.status) ? $0.runId : nil }
            ?? runs.first(where: { AutomationCancelRunLogic.shouldShowStop(status: $0.status) })?.runId
        let focusedRun = focusRunId.flatMap { id in runs.first(where: { $0.runId == id }) }
        let latestRun = focusedRun ?? runs.max(by: { ($0.triggeredAt ?? 0) < ($1.triggeredAt ?? 0) })
        let latestSummary = latestRun.map { AutomationLatestRunSummary(run: $0) }
        if let header = AutomationPanelResultLogic.detailHeader(latest: latestSummary) {
            resultStatusLabel.stringValue = focusedRun == nil
                ? "最近结果 · \(header.status)"
                : "此次运行 · \(header.status)"
            resultStatusLabel.textColor = AutomationRowView.statusColor(
                for: latestSummary?.kind ?? .unknown
            )
            resultBodyLabel.stringValue = header.body
            resultBodyLabel.toolTip = header.full
            copyableResult = header.full
            copyResultButton.isHidden = header.full.isEmpty
            resultStatusLabel.isHidden = false
            resultBodyLabel.isHidden = false
        } else {
            resultStatusLabel.stringValue = AutomationPanelResultLogic.isPanelDestination(resultsTo)
                ? "最近结果 · 尚无运行"
                : ""
            resultBodyLabel.stringValue = ""
            resultBodyLabel.toolTip = nil
            copyableResult = nil
            copyResultButton.isHidden = true
            resultStatusLabel.isHidden = resultStatusLabel.stringValue.isEmpty
            resultBodyLabel.isHidden = true
        }
        let orderedRuns: [AutomationRunView]
        if let focusRunId, let focused = runs.first(where: { $0.runId == focusRunId }) {
            orderedRuns = [focused] + runs.filter { $0.runId != focusRunId }
        } else {
            orderedRuns = runs
        }
        let filteredRuns = AutomationRunHistoryLogic.apply(orderedRuns, filter: historyFilter)
        historyCountLabel.stringValue = AutomationRunHistoryLogic.countCopy(
            runs: runs,
            filter: historyFilter
        )
        text.textStorage?.setAttributedString(
            Self.attributedRuns(filteredRuns, toolNames: toolNames, actionNames: actionNames)
        )
        if focusRunId != nil {
            text.scrollRangeToVisible(NSRange(location: 0, length: 0))
        }
        needsConfirmation = latestRun.map {
            AutomationRunStatusKind.from(status: $0.status) == .needsConfirmation
                || !$0.pendingConfirmations.isEmpty
        } ?? false
        rebuildPendingRows(
            latestRun: latestRun,
            toolNames: toolNames,
            actionNames: actionNames,
            confirming: confirmingCapabilityId != nil
        )
        closeButton.title = needsConfirmation
            ? (pendingRows.first?.cancelTitle ?? AutomationPendingConfirmLogic.panelCancelTitle)
            : "关闭"
        closeButton.setAccessibilityLabel(closeButton.title)
        if let confirmError, !confirmError.isEmpty {
            confirmErrorLabel.stringValue = confirmError
            confirmErrorLabel.isHidden = false
        } else {
            confirmErrorLabel.stringValue = ""
            confirmErrorLabel.isHidden = true
        }
        if confirmingCapabilityId != nil {
            confirmSpinner.isHidden = false
            confirmSpinner.startAnimation(nil)
        } else {
            confirmSpinner.stopAnimation(nil)
            confirmSpinner.isHidden = true
        }
        let rerunTitle = confirmShowRerun
            ? AutomationPendingConfirmLogic.rerunTitle
            : "重跑"
        rerunButton.title = rerunTitle
        rerunButton.isEnabled = !busy && confirmingCapabilityId == nil
        let stopPhase = activeRunId.flatMap { cancelPhases[$0] } ?? .idle
        let stopStatus = activeRunId.flatMap { id in runs.first(where: { $0.runId == id })?.status } ?? ""
        cancelRunButton.title = AutomationCancelRunLogic.buttonTitle(phase: stopPhase)
        cancelRunButton.setAccessibilityLabel(cancelRunButton.title)
        cancelRunButton.isEnabled = AutomationCancelRunLogic.buttonEnabled(phase: stopPhase, status: stopStatus)
            && confirmingCapabilityId == nil
        cancelRunButton.isHidden = activeRunId == nil
        syncCountdownTimer()
        needsLayout = true
    }

    private func rebuildPendingRows(
        latestRun: AutomationRunView?,
        toolNames: [String: String],
        actionNames: [String: String],
        confirming: Bool
    ) {
        pendingConfirmButtons.forEach { $0.removeFromSuperview() }
        pendingConfirmButtons.removeAll()
        guard let latestRun, !latestRun.pendingConfirmations.isEmpty else {
            pendingRows = []
            pendingTitleLabel.stringValue = ""
            pendingBodyLabel.stringValue = ""
            pendingTitleLabel.isHidden = true
            pendingBodyLabel.isHidden = true
            return
        }
        pendingRows = AutomationPendingConfirmLogic.rows(
            from: latestRun,
            toolNames: toolNames,
            actionNames: actionNames,
            confirmingCapabilityId: confirmingCapabilityId
        )
        pendingTitleLabel.isHidden = false
        pendingBodyLabel.isHidden = false
        pendingTitleLabel.stringValue = confirming
            ? AutomationPendingConfirmLogic.confirmingTitle
            : (pendingRows.first?.dangerTitle ?? "待确认操作")
        pendingBodyLabel.stringValue = pendingRows.map { row in
            var parts = [row.dangerBody, row.capabilityLabel]
            if let args = row.argsSummary { parts.append(args) }
            parts.append(row.issuedLabel)
            parts.append(row.expiresLabel)
            parts.append(row.countdownLabel)
            return parts.joined(separator: " · ")
        }.joined(separator: "\n")
        for (index, row) in pendingRows.enumerated() {
            let button = NSButton(
                title: confirming && confirmingCapabilityId == row.capabilityId
                    ? AutomationPendingConfirmLogic.confirmingTitle
                    : row.confirmTitle,
                target: self,
                action: #selector(confirmPendingRow(_:))
            )
            button.isBordered = false
            button.font = .systemFont(ofSize: 11, weight: .semibold)
            button.contentTintColor = SpotlightTokens.statusWarning
            button.tag = index
            button.isEnabled = row.confirmEnabled
            button.setAccessibilityLabel(row.confirmTitle)
            addSubview(button)
            pendingConfirmButtons.append(button)
        }
    }

    var hasPendingConfirmations: Bool { !pendingRows.isEmpty }

    func stopCountdown() {
        countdownTimer?.invalidate()
        countdownTimer = nil
    }

    private func syncCountdownTimer() {
        if pendingRows.isEmpty {
            countdownTimer?.invalidate()
            countdownTimer = nil
            return
        }
        guard countdownTimer == nil else { return }
        countdownTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            Task { @MainActor in
                self?.refreshCountdown()
            }
        }
    }

    private func refreshCountdown() {
        let latestRun = lastRuns.max(by: { ($0.triggeredAt ?? 0) < ($1.triggeredAt ?? 0) })
        rebuildPendingRows(
            latestRun: latestRun,
            toolNames: lastToolNames,
            actionNames: lastActionNames,
            confirming: confirmingCapabilityId != nil
        )
        needsLayout = true
    }

    /// Structured run list: status/time/duration chips, the real output, and
    /// humanised capability calls — instead of a raw text dump.
    static func attributedRuns(
        _ runs: [AutomationRunView],
        toolNames: [String: String] = [:],
        actionNames: [String: String] = [:]
    ) -> NSAttributedString {
        let out = NSMutableAttributedString()
        let body = NSFont.systemFont(ofSize: 11.5)
        let small = NSFont.systemFont(ofSize: 10.5)
        let mono = NSFont.monospacedSystemFont(ofSize: 11, weight: .regular)

        let wrap = NSMutableParagraphStyle()
        wrap.lineBreakMode = .byCharWrapping
        wrap.lineSpacing = 1

        func append(_ string: String, font: NSFont, color: NSColor) {
            out.append(NSAttributedString(
                string: string,
                attributes: [
                    .font: font,
                    .foregroundColor: color,
                    .paragraphStyle: wrap,
                ]
            ))
        }

        if runs.isEmpty {
            append("暂无运行记录\n还没有跑过这个自动化。", font: body, color: SpotlightTokens.muted)
            return out
        }

        for (index, run) in runs.prefix(AutomationRunDetailLayout.displayedRunLimit).enumerated() {
            if index > 0 {
                append("\n", font: small, color: SpotlightTokens.muted)
            }
            let kind = AutomationRunStatusKind.from(status: run.status)
            let statusColor = AutomationRowView.statusColor(for: kind)
            append("\(kind.label)", font: .systemFont(ofSize: 11.5, weight: .semibold), color: statusColor)

            var meta: [String] = []
            if let at = run.triggeredAt {
                meta.append(TimeDisplay.formatRelativePast(at))
            }
            meta.append(AutomationRunDetailFormatting.durationLabel(
                startedAt: run.startedAt,
                endedAt: run.endedAt
            ))
            meta.append(AutomationRunDetailFormatting.triggerLabel(manual: run.manual))
            append("   " + meta.joined(separator: " · ") + "\n", font: small, color: SpotlightTokens.muted)

            if let outText = AutomationRunDetailFormatting.outputLine(
                calls: run.capabilityCalls,
                outputSummary: run.outputSummary
            ) {
                append(outText + "\n", font: body, color: SpotlightTokens.text)
            }
            if let err = AutomationRunHistoryLogic.detailErrorLine(status: run.status, error: run.error) {
                let errColor: NSColor = {
                    switch AutomationRunHistoryLogic.errorColorRole(for: run.status) {
                    case .failure: return SpotlightTokens.statusFailure
                    case .muted: return SpotlightTokens.muted
                    default: return AutomationRowView.statusColor(for: kind)
                    }
                }()
                append(err + "\n", font: mono, color: errColor)
            }
            let calls = AutomationRunDetailFormatting.capabilityLines(
                run.capabilityCalls,
                toolNames: toolNames,
                actionNames: actionNames
            )
            if !calls.isEmpty {
                append("调用 " + calls.joined(separator: " · ") + "\n", font: small, color: SpotlightTokens.muted)
            }
        }
        if runs.count > AutomationRunDetailLayout.displayedRunLimit {
            append(
                "\n仅显示最近 \(AutomationRunDetailLayout.displayedRunLimit) 次运行",
                font: small,
                color: SpotlightTokens.muted
            )
        }
        return out
    }

    override func layout() {
        super.layout()
        let pad: CGFloat = 10
        closeButton.sizeToFit()
        let closeW = max(44, closeButton.frame.width + 8)
        closeButton.frame = NSRect(x: bounds.width - pad - closeW, y: bounds.height - 30, width: closeW, height: 22)
        titleLabel.frame = NSRect(x: pad, y: bounds.height - 28, width: bounds.width - 68, height: 18)
        var cursorY = bounds.height - 36
        let pendingHeight: CGFloat
        if pendingRows.isEmpty {
            pendingHeight = 0
            pendingTitleLabel.frame = .zero
            pendingBodyLabel.frame = .zero
            confirmSpinner.frame = .zero
            pendingConfirmButtons.forEach { $0.frame = .zero }
        } else {
            pendingHeight = 18 + CGFloat(max(1, pendingRows.count)) * 36 + (confirmErrorLabel.isHidden ? 0 : 28)
            pendingTitleLabel.frame = NSRect(x: pad, y: cursorY - 16, width: bounds.width - pad * 2 - 24, height: 16)
            confirmSpinner.frame = NSRect(x: bounds.width - pad - 18, y: cursorY - 16, width: 16, height: 16)
            cursorY -= 18
            let bodyH = CGFloat(max(1, pendingRows.count)) * 32
            pendingBodyLabel.frame = NSRect(
                x: pad,
                y: cursorY - bodyH,
                width: bounds.width - pad * 2,
                height: bodyH
            )
            cursorY -= bodyH + 4
            for (index, button) in pendingConfirmButtons.enumerated() {
                button.sizeToFit()
                let buttonW = max(72, button.frame.width + 8)
                button.frame = NSRect(
                    x: pad,
                    y: cursorY - 20,
                    width: buttonW,
                    height: 20
                )
                _ = index
                cursorY -= 22
            }
            if !confirmErrorLabel.isHidden {
                confirmErrorLabel.frame = NSRect(
                    x: pad,
                    y: cursorY - 26,
                    width: bounds.width - pad * 2,
                    height: 26
                )
                cursorY -= 28
            } else {
                confirmErrorLabel.frame = .zero
            }
        }
        let headerVisible = !resultStatusLabel.isHidden
        let headerHeight: CGFloat = headerVisible ? 44 : 0
        copyResultButton.frame = NSRect(
            x: bounds.width - pad - 40,
            y: cursorY - 16,
            width: 40,
            height: 18
        )
        resultStatusLabel.frame = NSRect(
            x: pad,
            y: cursorY - 16,
            width: bounds.width - pad * 2 - 44,
            height: 16
        )
        resultBodyLabel.frame = NSRect(
            x: pad,
            y: cursorY - 16 - 28,
            width: bounds.width - pad * 2,
            height: 28
        )
        rerunButton.sizeToFit()
        let rerunW = max(48, rerunButton.frame.width + 8)
        rerunButton.frame = NSRect(x: pad, y: 10, width: rerunW, height: 22)
        let nextX = pad + rerunW + 8
        cancelRunButton.sizeToFit()
        let stopW = max(72, cancelRunButton.frame.width + 8)
        cancelRunButton.frame = NSRect(x: nextX, y: 10, width: stopW, height: 22)
        historyFilterPopup.frame = NSRect(x: bounds.width - pad - 88, y: 10, width: 88, height: 22)
        historyCountLabel.frame = NSRect(
            x: nextX + stopW + 8,
            y: 12,
            width: max(40, bounds.width - pad - 96 - (nextX + stopW + 8)),
            height: 16
        )
        let topUsed = (bounds.height - cursorY) + headerHeight + 8
        scroll.frame = NSRect(
            x: pad,
            y: 38,
            width: bounds.width - pad * 2,
            height: max(40, bounds.height - 38 - topUsed)
        )
        _ = pendingHeight
        layoutDocument()
        addSubview(closeButton, positioned: .above, relativeTo: nil)
    }

    /// Size the document view from the laid-out text so a long run list scrolls
    /// and wrapped lines are not clipped.
    private func layoutDocument() {
        let visible = scroll.contentSize
        guard visible.width > 1, visible.height > 1 else { return }
        if let container = text.textContainer {
            container.widthTracksTextView = true
            container.containerSize = NSSize(
                width: max(1, visible.width - text.textContainerInset.width * 2),
                height: CGFloat.greatestFiniteMagnitude
            )
        }
        let needed = Self.textHeight(text, width: visible.width)
        let height = AutomationRunDetailLayout.documentHeight(
            contentHeight: needed,
            visibleHeight: visible.height
        )
        let origin = scroll.contentView.bounds.origin
        text.frame = NSRect(x: 0, y: 0, width: visible.width, height: height)
        let needsScroller = AutomationRunDetailLayout.needsVerticalScroller(
            contentHeight: needed,
            visibleHeight: visible.height
        )
        if scroll.hasVerticalScroller != needsScroller {
            scroll.hasVerticalScroller = needsScroller
        }
        if needsScroller {
            scroll.autohidesScrollers = false
            scroll.flashScrollers()
        }
        let maxY = max(0, height - visible.height)
        scroll.contentView.scroll(to: NSPoint(x: 0, y: min(origin.y, maxY)))
        scroll.reflectScrolledClipView(scroll.contentView)
    }

    override func scrollWheel(with event: NSEvent) {
        scroll.scrollWheel(with: event)
    }

    /// Laid-out height of the current run list at `width` (document view sizing).
    static func textHeight(_ textView: NSTextView, width: CGFloat) -> CGFloat {
        guard let container = textView.textContainer,
              let layout = textView.layoutManager
        else { return 0 }
        let inset = textView.textContainerInset
        let usable = max(1, width - inset.width * 2)
        container.containerSize = NSSize(width: usable, height: .greatestFiniteMagnitude)
        container.widthTracksTextView = true
        layout.ensureLayout(for: container)
        return layout.usedRect(for: container).height + inset.height * 2
    }

    @objc private func close() { onClose?() }
    @objc private func rerun() { onRerun?(automationId) }
    @objc private func confirmPendingRow(_ sender: NSButton) {
        guard sender.tag >= 0, sender.tag < pendingRows.count else { return }
        let row = pendingRows[sender.tag]
        onConfirmPending?(automationId, row.runId, row.capabilityId)
    }
    @objc private func cancelActive() {
        if let activeRunId { onCancelRun?(activeRunId) }
    }

    @objc private func historyFilterChanged() {
        let idx = historyFilterPopup.indexOfSelectedItem
        let cases = AutomationRunHistoryLogic.Filter.allCases
        if idx >= 0, idx < cases.count {
            historyFilter = cases[idx]
        }
        let filtered = AutomationRunHistoryLogic.apply(lastRuns, filter: historyFilter)
        historyCountLabel.stringValue = AutomationRunHistoryLogic.countCopy(
            runs: lastRuns,
            filter: historyFilter
        )
        text.textStorage?.setAttributedString(
            Self.attributedRuns(filtered, toolNames: lastToolNames, actionNames: lastActionNames)
        )
        needsLayout = true
    }

    @objc private func copyLatestResult() {
        guard let copyableResult, !copyableResult.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(copyableResult, forType: .string)
    }

    override func rightMouseDown(with event: NSEvent) {
        let menu = NSMenu()
        if let copyableResult, !copyableResult.isEmpty {
            let copy = NSMenuItem(title: "复制结果", action: #selector(copyLatestResult), keyEquivalent: "")
            copy.target = self
            menu.addItem(copy)
        }
        if menu.items.isEmpty {
            super.rightMouseDown(with: event)
            return
        }
        NSMenu.popUpContextMenu(menu, with: event, for: self)
    }
}

