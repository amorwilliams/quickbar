import AppKit
import QuartzCore
import QuickbarKit

@MainActor
final class SpotlightPanelController: NSObject, SearchFieldDelegate, TabBarViewDelegate {
    private let panel = SpotlightPanel()
    private let searchField = SearchField()
    private let tabBar = TabBarView()
    private let chromeSurface = SpotlightSurfaceView()
    private let divider = NSView()
    private let bodyView = NSView()
    private let results = ResultsTableView()
    private let selectionHintLabel = NSTextField(labelWithString: SpotlightHeight.toolsSelectionHint)
    private let chatTab = ChatTabView()
    private let automationTab = AutomationTabView()
    private let createTab = CreateTabView()
    private let historyTab = HistoryTabView()
    private let toast = ToastView()
    private let connectionHintLabel = NSTextField(labelWithString: "")
    private let loadingIndicator = NSProgressIndicator()
    private let contentHost = NSView()
    private let viewModel: SpotlightViewModel

    private var generation: UInt64 = 0
    private var heightAnimGen: UInt64 = 0
    private var heightAnimTimer: Timer?
    private var animationTargetTop: CGFloat?
    private var previousApp: NSRunningApplication?
    private var resignWorkItem: DispatchWorkItem?
    /// Nested count: NSAlert / sheet modals resign key on Spotlight; while > 0,
    /// `handleResignKey` must not hide the panel (delete / confirm stay in-panel).
    private var suppressResignDismissalCount = 0
    private var dismissingWithoutRestore = false
    private var opacityPercent: UInt8 = 93
    private var solidFallback = false
    private var lastRenderedChrome: SpotlightLayout.ChromeMode?
    private var lastRenderedTab: SpotlightTab?
    private var collapsingToCapsule = false
    /// When true, `setContentHeight` snaps with no tween (reveal / prepare frame).
    private var suppressHeightAnimation = false
    private var panelOpenPerf = PanelOpenPerfMachine()
    private var panelOpenPerfOverheadMs: Double = 0
    /// Token of the show whose key/IME activation already ran.
    private var revealFocusToken: UInt64 = 0
    /// Global in-memory prompt history for this app run.
    private var inputHistory = InputHistoryLogic()
    /// Ignore text-change callbacks while history writes the field.
    private var applyingInputHistory = false

    init(viewModel: SpotlightViewModel) {
        self.viewModel = viewModel
        super.init()
        setupUI()
        wireCallbacks()
        viewModel.onChange = { [weak self] in
            self?.render()
        }
        viewModel.onActionWillRun = { [weak self] in
            // Dismiss without re-activating the previously frontmost app so a
            // launched app (e.g. Activity Monitor) keeps focus.
            self?.dismiss(restorePreviousApp: false)
        }
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleResignKey(_:)),
            name: NSWindow.didResignKeyNotification,
            object: panel
        )
    }

    func toggle() {
        if panel.isVisible {
            hide()
        } else {
            show(tab: .tools)
        }
    }

    func openAutomationRun(automationId: String, runId: String) {
        show(tab: .automation)
        Task { @MainActor in
            await viewModel.focusAutomationRun(automationId: automationId, runId: runId)
            render()
            focusActiveTab()
        }
    }

    func show(tab: SpotlightTab) {
        let startedAt = CACurrentMediaTime()
        panelOpenPerfOverheadMs = 0
        generation &+= 1
        heightAnimGen &+= 1
        heightAnimTimer?.invalidate()
        heightAnimTimer = nil
        animationTargetTop = nil
        collapsingToCapsule = false
        bodyView.alphaValue = 1
        let gen = generation
        measurePanelOpenPerfOverhead {
            beginPanelOpenPerf(token: gen, tab: tab, startedAt: startedAt)
        }
        // Snap height while preparing; keep pop opacity/scale animation after reveal.
        suppressHeightAnimation = true
        previousApp = NSWorkspace.shared.frontmostApplication

        // Drop chrome-transition memory so the reveal frame is not treated as a collapse.
        lastRenderedChrome = nil
        lastRenderedTab = nil
        bodyView.isHidden = true
        divider.isHidden = true
        results.isHidden = true

        let screen = screenForMouse()
        viewModel.setVisibleHeight(screen.visibleFrame.height)
        // Reset query/mode before first paint so empty show never uses a stale list height.
        viewModel.prepareForShow(tab: tab)
        if searchField.stringValue != viewModel.query {
            searchField.stringValue = viewModel.query
        }

        let queryEmpty = viewModel.query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let settledHeight: CGFloat
        if tab == .tools {
            settledHeight = SpotlightPanelLogic.firstShowHeight(
                queryIsEmpty: queryEmpty,
                resultRowCount: queryEmpty ? 0 : viewModel.mergedHits.count,
                visibleHeight: screen.visibleFrame.height
            )
        } else {
            settledHeight = viewModel.contentHeight()
        }
        let frame = SpotlightGeometry.initialFrame(
            visibleFrame: screen.visibleFrame,
            height: settledHeight
        )
        panel.setFrame(frame, display: false)
        panel.alphaValue = 0
        panel.setSurfaceOpacity(opacityPercent)
        solidFallback = SpotlightChrome.reduceTransparency()
        panel.setSolidFallback(solidFallback)
        render()
        panel.layoutIfNeeded()
        panel.displayIfNeeded()

        // Make the panel key before returning so an immediate keystroke is not
        // delivered to the previous app. App activation and IME focus still wait
        // until the first visible frame.
        panel.orderFrontRegardless()
        if SpotlightPanelLogic.makesKeyDuringShow {
            panel.makeKeyAndOrderFront(nil)
        }
        animateShow()
        suppressHeightAnimation = false

        guard gen == generation else {
            cancelPanelOpenPerfIfPending(token: gen)
            return
        }
        if !SpotlightPanelLogic.activatesAppAndFocusAfterFirstFrame {
            applyRevealFocus(token: gen)
        }
        measurePanelOpenPerfOverhead {
            schedulePanelOpenFirstFrame(token: gen)
        }
    }

    /// Activate the app and focus the active tab. Safe to call more than once per show.
    private func applyRevealFocus(token: UInt64) {
        guard generation == token, panel.isVisible else { return }
        guard revealFocusToken != token else { return }
        revealFocusToken = token
        if !panel.isKeyWindow {
            panel.makeKeyAndOrderFront(nil)
        }
        NSApp.activate(ignoringOtherApps: true)
        focusActiveTab()
    }

    func hide() {
        dismiss(restorePreviousApp: true)
    }

    /// Hide the Spotlight panel. When `restorePreviousApp` is false (e.g. opening
    /// Settings/Wizard), do not steal focus back from our own key window.
    func dismiss(restorePreviousApp: Bool = true) {
        panelOpenPerf.cancel()
        generation &+= 1
        heightAnimGen &+= 1
        heightAnimTimer?.invalidate()
        heightAnimTimer = nil
        animationTargetTop = nil
        resignWorkItem?.cancel()
        resignWorkItem = nil
        if !restorePreviousApp {
            dismissingWithoutRestore = true
            previousApp = nil
        }
        PromptDraftStore.save(viewModel.creatorPrompt, into: UserDefaults.standard)
        contentHost.layer?.removeAnimation(forKey: "pop")
        // Reset tools session immediately (not only after fade) so a rapid re-show
        // never paints a stale results list, then shrinks.
        searchField.stringValue = ""
        viewModel.resetToolsSessionForShow()
        let dismissGen = generation
        let shouldRestore = restorePreviousApp
        let reduce = SpotlightChrome.reduceMotion()
        let finish = { [weak self] in
            guard let self else { return }
            guard self.generation == dismissGen else { return }
            self.collapsingToCapsule = false
            self.bodyView.isHidden = true
            self.divider.isHidden = true
            self.bodyView.alphaValue = 1
            self.panel.orderOut(nil)
            self.panel.alphaValue = 0
            let screen = self.screenForMouse()
            let collapsed = SpotlightGeometry.initialFrame(visibleFrame: screen.visibleFrame)
            self.panel.setFrame(collapsed, display: false)
            self.searchField.stringValue = ""
            self.viewModel.resetToolsSessionForShow()
            if shouldRestore {
                self.previousApp?.activate(options: [])
            }
            self.previousApp = nil
            self.dismissingWithoutRestore = false
        }
        if reduce || !panel.isVisible {
            finish()
        } else {
            NSAnimationContext.runAnimationGroup({ ctx in
                ctx.duration = 0.12
                panel.animator().alphaValue = 0
            }, completionHandler: finish)
        }
    }

    /// Collapse Spotlight before showing Settings/Wizard so resign-key cannot
    /// re-activate the prior frontmost app and steal focus from that window.
    func dismissForInternalWindow() {
        resignWorkItem?.cancel()
        resignWorkItem = nil
        dismissingWithoutRestore = true
        previousApp = nil
        guard panel.isVisible || panel.isKeyWindow else {
            dismissingWithoutRestore = false
            return
        }
        dismiss(restorePreviousApp: false)
    }

    func applyTheme(_ theme: ThemeStatus) {
        panel.appearance = SpotlightChrome.appearance(for: theme)
        chromeSurface.applyAppearance()
        searchField.refreshColors(force: true)
        tabBar.refreshStyle()
        divider.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.line, in: divider)
        selectionHintLabel.textColor = SpotlightTokens.muted
        toast.refreshTheme()
        results.reloadDataForTheme()
        chatTab.refreshTheme()
        automationTab.refreshTheme()
        createTab.refreshTheme()
        historyTab.refreshTheme()
        render()
    }

    func applyOpacity(percent: UInt8) {
        opacityPercent = percent
        panel.setSurfaceOpacity(percent)
        render()
    }

    // MARK: - SearchFieldDelegate

    func searchFieldQueryDidChange(_ query: String) {
        if !applyingInputHistory {
            inputHistory.noteEdited()
        }
        if viewModel.isChatHistorySearchActive() {
            viewModel.setChatHistoryQuery(query)
            return
        }
        viewModel.setQuery(query)
    }

    func searchFieldDidSubmit() {
        Task { @MainActor in
            if viewModel.isChatHistorySearchActive() {
                await viewModel.openSelectedChatHistory()
                render()
                focusActiveTab()
                return
            }
            let text = viewModel.query.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !text.isEmpty else { return }
            if viewModel.chatStreaming || viewModel.automationBusy { return }

            // Tool row selected → keep existing run/expand behavior.
            if !viewModel.submitRoutesToChat() {
                await viewModel.runSelected(confirmHandler: confirm)
                if viewModel.tab == .create || viewModel.tab == .chat || viewModel.tab == .automation,
                   panel.isVisible {
                    render()
                    focusActiveTab()
                }
                return
            }

            inputHistory.push(text)

            // Instant feedback: clear Spotlight input before any await (intent / model / daemon).
            if ChatOptimisticSend.clearsInputBeforeModel {
                viewModel.clearSpotlightQuery()
                searchField.stringValue = ""
                render()
            }

            // No tool selection: intent → chat / automation draft / create…
            await viewModel.handleSpotlightNaturalLanguage(text)
            render()
            searchField.focus()
        }
    }

    func searchFieldCommandReturn() {
        if viewModel.tab == .automation {
            // With a draft open, ⌘Return confirms/creates; otherwise run selected.
            _ = automationTab.handleCommandReturn()
            return
        }
        if viewModel.tab == .create {
            Task { await viewModel.creatorStart() }
        }
    }

    func searchFieldDidCancel() {
        switch viewModel.cancelEsc() {
        case .hide:
            hide()
        case .clear, .collapse:
            if viewModel.isChatHistorySearchActive() {
                searchField.stringValue = viewModel.chatHistoryQuery
            } else {
                searchField.stringValue = viewModel.query
            }
            render()
            if !(viewModel.tab == .create && viewModel.creatorBusy) {
                focusActiveTab()
            }
        }
    }

    func searchFieldMoveSelection(delta: Int) {
        if viewModel.tab == .tools, viewModel.mode == .collapsed {
            viewModel.expandAllTools()
        } else {
            viewModel.moveSelection(delta: delta)
        }
        render()
    }

    func searchFieldHandleHistoryArrow(
        delta: Int,
        hasTextSelection: Bool,
        caretOnFirstLine: Bool
    ) -> Bool {
        let direction: InputHistoryArrowDirection = delta < 0 ? .up : .down
        let decision = InputHistoryNavLogic.decide(
            direction: direction,
            hasSelectedListItem: viewModel.hasSelectedListItemForArrows(),
            hasTextSelection: hasTextSelection,
            caretOnFirstLine: caretOnFirstLine,
            isBrowsingHistory: inputHistory.isBrowsing,
            historyCount: inputHistory.count,
            historyBrowseEnabled: viewModel.allowsInputHistoryBrowse()
        )
        switch decision {
        case .listNavigation, .passThrough:
            return false
        case .historyUp:
            guard let text = inputHistory.up(savingDraftIfNeeded: searchField.stringValue) else {
                return false
            }
            applyInputHistoryText(text)
            return true
        case .historyDown:
            guard let text = inputHistory.down() else {
                return false
            }
            applyInputHistoryText(text)
            return true
        }
    }

    private func applyInputHistoryText(_ text: String) {
        applyingInputHistory = true
        searchField.setTextKeepingCaretAtEnd(text)
        if viewModel.isChatHistorySearchActive() {
            viewModel.setChatHistoryQuery(text)
        } else {
            viewModel.setQuery(text)
        }
        render()
        searchField.setTextKeepingCaretAtEnd(text)
        applyingInputHistory = false
    }

    func searchFieldMoveHorizontal(delta: Int) -> Bool {
        guard viewModel.tab == .tools, viewModel.mode == .allTools else { return false }
        viewModel.adjustSelectedToolExpansion(delta: delta)
        render()
        return true
    }

    func searchFieldAcceptGhostOrExpand() {
        viewModel.acceptGhost()
        searchField.stringValue = viewModel.query
        render()
        focusActiveTab()
    }

    func searchFieldSelectTab(_ index: Int) {
        viewModel.selectTab(index)
        if viewModel.tab == .tools, viewModel.mode != .allTools {
            viewModel.expandAllTools()
        }
        render()
        focusActiveTab()
    }

    func searchFieldReload() {
        Task {
            if viewModel.tab == .history {
                if viewModel.historySegment == .chats {
                    await viewModel.reloadChatHistoryPane()
                } else {
                    await viewModel.refreshAuditTail()
                }
            } else {
                try? await viewModel.reloadTools()
            }
        }
    }

    // MARK: - TabBarViewDelegate

    func tabBarDidSelect(_ index: Int) {
        searchFieldSelectTab(index)
    }

    // MARK: - Window

    @objc private func handleResignKey(_ note: Notification) {
        guard suppressResignDismissalCount == 0 else {
            resignWorkItem?.cancel()
            resignWorkItem = nil
            return
        }
        resignWorkItem?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self else { return }
            guard self.suppressResignDismissalCount == 0 else { return }
            guard self.panel.isVisible, !self.panel.isKeyWindow else { return }
            if self.dismissingWithoutRestore || self.shouldDeferToInternalWindow() {
                self.dismiss(restorePreviousApp: false)
                return
            }
            self.dismiss(restorePreviousApp: true)
        }
        resignWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.18, execute: work)
    }

    /// Run a modal (NSAlert) without Spotlight treating resign-key as “hide panel”.
    @discardableResult
    func performWithResignSuppressed<T>(_ work: () -> T) -> T {
        suppressResignDismissalCount += 1
        resignWorkItem?.cancel()
        resignWorkItem = nil
        defer {
            suppressResignDismissalCount = max(0, suppressResignDismissalCount - 1)
            if suppressResignDismissalCount == 0, panel.isVisible, !panel.isKeyWindow {
                panel.makeKeyAndOrderFront(nil)
                NSApp.activate(ignoringOtherApps: true)
                focusActiveTab()
            }
        }
        return work()
    }

    private func presentConfirmAlert(title: String, message: String, confirmTitle: String = "删除") -> Bool {
        performWithResignSuppressed {
            let alert = NSAlert()
            alert.messageText = title
            alert.informativeText = message
            alert.alertStyle = .warning
            alert.addButton(withTitle: confirmTitle)
            alert.addButton(withTitle: "取消")
            return alert.runModal() == .alertFirstButtonReturn
        }
    }

    @objc private func dismissToolsSelectionHint() {
        viewModel.dismissToolsSelectionHint()
        render()
    }

    /// True when focus moved to another Quickbar window (Settings/Wizard) rather
    /// than leaving the app entirely — do not restore the previous frontmost app.
    private func shouldDeferToInternalWindow() -> Bool {
        guard NSApp.isActive else { return false }
        guard let key = NSApp.keyWindow else { return false }
        return key !== panel
    }

    // MARK: - Panel open sampling

    private func beginPanelOpenPerf(token: UInt64, tab: SpotlightTab, startedAt: TimeInterval) {
        let tabName = Self.perfTabName(tab)
        panelOpenPerf.start(
            token: token,
            startedAt: startedAt,
            detail: PanelOpenPerfLogic.detail(tabName: tabName, capsule: tab == .tools)
        )
    }

    private func refreshPanelOpenPerfDetail(token: UInt64) {
        guard panelOpenPerf.isPending(token: token) else { return }
        let tabName = Self.perfTabName(viewModel.tab)
        let toolsMode: String
        switch viewModel.mode {
        case .collapsed: toolsMode = "collapsed"
        case .searchResults: toolsMode = "searchResults"
        case .allTools: toolsMode = "allTools"
        }
        let detail = PanelOpenPerfLogic.detail(
            tabName: tabName,
            capsule: PanelOpenPerfLogic.isCapsuleOpen(tabName: tabName, toolsMode: toolsMode)
        )
        panelOpenPerf.start(
            token: token,
            startedAt: panelOpenPerf.startedAt,
            detail: detail
        )
    }

    private func schedulePanelOpenFirstFrame(token: UInt64) {
        refreshPanelOpenPerfDetail(token: token)
        CATransaction.begin()
        CATransaction.setCompletionBlock { [weak self] in
            self?.probePanelOpenFirstFrame(token: token, failIfHidden: false)
        }
        CATransaction.commit()
        DispatchQueue.main.async { [weak self] in
            self?.probePanelOpenFirstFrame(token: token, failIfHidden: true)
        }
    }

    private func probePanelOpenFirstFrame(token: UInt64, failIfHidden: Bool) {
        guard panelOpenPerf.isPending(token: token) else { return }
        guard generation == token else {
            panelOpenPerf.cancel()
            return
        }
        var sample: PanelOpenPerfSample?
        measurePanelOpenPerfOverhead {
            sample = panelOpenPerf.completeFirstFrame(
                token: token,
                windowVisible: panel.isVisible,
                now: CACurrentMediaTime()
            )
        }
        if let sample {
            sendPanelOpenPerf(sample)
            if SpotlightPanelLogic.activatesAppAndFocusAfterFirstFrame {
                applyRevealFocus(token: token)
            }
            return
        }
        if failIfHidden, !panel.isVisible {
            panelOpenPerf.fail()
            if SpotlightPanelLogic.activatesAppAndFocusAfterFirstFrame {
                applyRevealFocus(token: token)
            }
            return
        }
        if failIfHidden, SpotlightPanelLogic.activatesAppAndFocusAfterFirstFrame {
            applyRevealFocus(token: token)
        }
    }

    private func cancelPanelOpenPerfIfPending(token: UInt64) {
        guard panelOpenPerf.isPending(token: token) else { return }
        panelOpenPerf.cancel()
    }

    private func sendPanelOpenPerf(_ sample: PanelOpenPerfSample) {
        let client = viewModel.client
        let kind = PanelOpenPerfLogic.kind
        let durationMs = sample.durationMs
        let detail = sample.detail
        Task.detached {
            try? await client.perfRecord(kind: kind, durationMs: durationMs, detail: detail)
        }
        if ProcessInfo.processInfo.environment["QUICKBAR_PERF_TRACE"] == "1" {
            let line = String(
                format: "panel_open recorded durationMs=%d detail=%@ overheadMs=%.4f\n",
                durationMs,
                detail,
                panelOpenPerfOverheadMs
            )
            if let data = line.data(using: .utf8) {
                FileHandle.standardError.write(data)
            }
            panelOpenPerfOverheadMs = 0
        }
    }

    /// Adds only the sampling work itself; skipped entirely unless tracing.
    private func measurePanelOpenPerfOverhead(_ body: () -> Void) {
        guard ProcessInfo.processInfo.environment["QUICKBAR_PERF_TRACE"] == "1" else {
            body()
            return
        }
        let t0 = CACurrentMediaTime()
        body()
        panelOpenPerfOverheadMs += (CACurrentMediaTime() - t0) * 1000.0
    }

    private static func perfTabName(_ tab: SpotlightTab) -> String {
        switch tab {
        case .tools: return "tools"
        case .chat: return "chat"
        case .automation: return "automation"
        case .create: return "create"
        case .history: return "history"
        }
    }

    // MARK: - Private

    private func setupUI() {
        panel.onEscapeKey = { [weak self] in
            self?.searchFieldDidCancel()
        }
        panel.onTabShortcut = { [weak self] index in
            guard let self, self.panel.isVisible else { return false }
            self.searchFieldSelectTab(index)
            return true
        }
        // Host all content in a layer-backed container anchored at its center
        // so the show animation can spring-scale around the panel midpoint.
        contentHost.translatesAutoresizingMaskIntoConstraints = true
        contentHost.autoresizingMask = [.width, .height]
        contentHost.wantsLayer = true
        contentHost.layer?.backgroundColor = NSColor.clear.cgColor
        contentHost.layer?.masksToBounds = false
        panel.overlayView.addSubview(contentHost)
        contentHost.frame = panel.overlayView.bounds
        let root = contentHost
        searchField.searchDelegate = self
        tabBar.delegate = self
        searchField.translatesAutoresizingMaskIntoConstraints = true
        tabBar.translatesAutoresizingMaskIntoConstraints = true
        chromeSurface.translatesAutoresizingMaskIntoConstraints = true
        divider.translatesAutoresizingMaskIntoConstraints = true
        bodyView.translatesAutoresizingMaskIntoConstraints = true
        results.translatesAutoresizingMaskIntoConstraints = true
        selectionHintLabel.translatesAutoresizingMaskIntoConstraints = true
        chatTab.translatesAutoresizingMaskIntoConstraints = true
        automationTab.translatesAutoresizingMaskIntoConstraints = true
        createTab.translatesAutoresizingMaskIntoConstraints = true
        historyTab.translatesAutoresizingMaskIntoConstraints = true
        searchField.autoresizingMask = []
        tabBar.autoresizingMask = []
        chromeSurface.autoresizingMask = []
        divider.autoresizingMask = []
        bodyView.autoresizingMask = []
        results.autoresizingMask = []
        selectionHintLabel.autoresizingMask = []
        chatTab.autoresizingMask = []
        automationTab.autoresizingMask = []
        createTab.autoresizingMask = []
        historyTab.autoresizingMask = []
        bodyView.wantsLayer = true
        bodyView.layer?.backgroundColor = NSColor.clear.cgColor
        divider.wantsLayer = true
        divider.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.line, in: divider)
        selectionHintLabel.font = .systemFont(ofSize: 11, weight: .regular)
        selectionHintLabel.textColor = SpotlightTokens.muted
        selectionHintLabel.alignment = .center
        selectionHintLabel.isHidden = true
        selectionHintLabel.toolTip = "点击关闭此提示（当前搜索下切换 Tab 仍保持关闭）"
        let hintClick = NSClickGestureRecognizer(target: self, action: #selector(dismissToolsSelectionHint))
        selectionHintLabel.addGestureRecognizer(hintClick)
        toast.translatesAutoresizingMaskIntoConstraints = false
        connectionHintLabel.translatesAutoresizingMaskIntoConstraints = true
        connectionHintLabel.autoresizingMask = []
        connectionHintLabel.font = .systemFont(ofSize: 11, weight: .medium)
        connectionHintLabel.textColor = SpotlightTokens.muted
        connectionHintLabel.alignment = .center
        connectionHintLabel.isHidden = true
        connectionHintLabel.lineBreakMode = .byTruncatingTail
        loadingIndicator.style = .spinning
        loadingIndicator.controlSize = .small
        loadingIndicator.isDisplayedWhenStopped = false
        loadingIndicator.translatesAutoresizingMaskIntoConstraints = false

        root.addSubview(chromeSurface)
        root.addSubview(searchField)
        root.addSubview(divider)
        root.addSubview(bodyView)
        bodyView.addSubview(tabBar)
        bodyView.addSubview(results)
        bodyView.addSubview(selectionHintLabel)
        bodyView.addSubview(chatTab)
        bodyView.addSubview(automationTab)
        bodyView.addSubview(createTab)
        bodyView.addSubview(historyTab)
        root.addSubview(toast)
        root.addSubview(connectionHintLabel)
        root.addSubview(loadingIndicator)

        NSLayoutConstraint.activate([
            toast.centerXAnchor.constraint(equalTo: root.centerXAnchor),
            toast.bottomAnchor.constraint(equalTo: root.bottomAnchor, constant: -16),
            toast.widthAnchor.constraint(lessThanOrEqualTo: root.widthAnchor, constant: -40),

            loadingIndicator.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -26),
            loadingIndicator.centerYAnchor.constraint(equalTo: root.topAnchor, constant: 36),
        ])
    }

    private func wireCallbacks() {
        results.onActivate = { [weak self] row in
            guard let self else { return }
            if case .action(let match) = row.kind {
                Task { @MainActor in
                    await self.viewModel.run(match: match, confirmHandler: self.confirm)
                    if self.viewModel.tab == .create, self.panel.isVisible {
                        self.render()
                        self.focusActiveTab()
                    }
                }
            }
        }
        results.onToggleGroup = { [weak self] name in
            self?.viewModel.toggleGroup(name)
        }
        results.onToggleTool = { [weak self] id in
            self?.viewModel.toggleToolExpand(id)
        }
        results.onSelectionChange = { [weak self] idx in
            self?.viewModel.setSelectedIndex(idx)
        }
        results.onCreateEmpty = { [weak self] in
            self?.viewModel.selectTab(.create)
            self?.viewModel.expandAllTools()
            self?.focusActiveTab()
        }

        chatTab.onSuggestedAction = { [weak self] action in
            guard let self else { return }
            Task { @MainActor in
                switch action.kind {
                case .runTool:
                    guard let toolId = action.toolId, let actionId = action.actionId else { return }
                    await self.viewModel.runSuggestedTool(
                        toolId: toolId,
                        actionId: actionId,
                        label: action.label,
                        confirmHandler: self.confirm
                    )
                case .createAutomation:
                    let prompt = action.prompt ?? action.label
                    await self.viewModel.openAutomationDraft(from: prompt)
                    if self.panel.isVisible {
                        self.render()
                        self.focusActiveTab()
                    }
                }
            }
        }

        createTab.onPromptChange = { [weak self] text in
            self?.viewModel.setCreatorPrompt(text)
        }
        createTab.onSubmit = { [weak self] in
            Task { await self?.viewModel.creatorStart() }
        }
        createTab.onCancel = { [weak self] in
            Task { await self?.viewModel.creatorCancel() }
        }
        createTab.onRetry = { [weak self] in
            Task { await self?.viewModel.creatorRetry() }
        }
        createTab.onTest = { [weak self] in
            Task { await self?.viewModel.creatorTest() }
        }
        createTab.onInstall = { [weak self] in
            Task { await self?.viewModel.creatorInstall() }
        }
        createTab.onDiscard = { [weak self] in
            Task { await self?.viewModel.creatorDiscard() }
        }
        createTab.onFinish = { [weak self] in
            Task { await self?.viewModel.finishCreator() }
        }
        createTab.onJumpTool = { [weak self] id in
            self?.viewModel.jumpToTool(id)
            self?.render()
        }
        createTab.onTrialToggle = { [weak self] enabled in
            self?.viewModel.setCreatorTrialEnabled(enabled)
            self?.render()
        }
        createTab.onViewFullOutput = { [weak self] in
            self?.viewModel.toggleCreatorTrialFullOutput()
            self?.render()
        }
        createTab.onFixRetry = { [weak self] in
            Task { await self?.viewModel.creatorFixRetry() }
        }
        createTab.onConfirmTrial = { [weak self] in
            guard let self else { return }
            Task { await self.viewModel.confirmAndTrialCreator(confirmHandler: self.confirm) }
        }
        createTab.onOpenTool = { [weak self] in
            let id = self?.viewModel.creatorDraft?.install?.id
                ?? self?.viewModel.creatorDraft?.preview?.id
                ?? ""
            guard !id.isEmpty else { return }
            self?.viewModel.jumpToTool(id)
            self?.render()
        }
        createTab.onCreateAnother = { [weak self] in
            Task { await self?.viewModel.createAnotherTool() }
        }
        createTab.onToggleDetails = { [weak self] in
            self?.viewModel.toggleCreatorDetails()
        }
        createTab.onEscape = { [weak self] in
            self?.searchFieldDidCancel()
        }
        createTab.onDismissError = { [weak self] in
            self?.viewModel.dismissCreateErrorBanner()
            self?.render()
        }

        historyTab.onQueryChange = { [weak self] q in
            self?.viewModel.setHistoryQuery(q)
        }
        historyTab.onRefresh = { [weak self] in
            Task { await self?.viewModel.refreshAuditTail() }
        }
        historyTab.onActivate = { [weak self] in
            guard let self else { return }
            if self.viewModel.historySegment == .chats {
                Task {
                    await self.viewModel.openSelectedChatHistory()
                    self.render()
                    self.focusActiveTab()
                }
            } else {
                Task { await self.viewModel.rerunSelectedHistory(confirmHandler: self.confirm) }
            }
        }
        historyTab.onSelectionChange = { [weak self] idx in
            self?.viewModel.setHistorySelectedIndex(idx)
        }
        historyTab.onEscape = { [weak self] in
            self?.searchFieldDidCancel()
        }
        historyTab.onSegmentChange = { [weak self] segment in
            guard let self else { return }
            self.viewModel.setHistorySegment(segment)
            self.render()
            self.focusActiveTab()
        }
        historyTab.onStatusFilter = { [weak self] status in
            self?.viewModel.setHistoryStatusFilter(status)
            self?.render()
        }
        historyTab.onTimeFilter = { [weak self] range in
            self?.viewModel.setHistoryTimeFilter(range)
            self?.render()
        }
        historyTab.onToolFilter = { [weak self] toolId in
            self?.viewModel.setHistoryToolFilter(toolId)
            self?.render()
        }

        chatTab.onStop = { [weak self] in
            self?.viewModel.stopChat()
        }
        chatTab.onRetry = { [weak self] in
            Task { await self?.viewModel.retryLastChat() }
        }
        chatTab.onRegenerate = { [weak self] index in
            Task { await self?.viewModel.regenerateAssistant(at: index) }
        }
        chatTab.onNewChat = { [weak self] in
            Task { await self?.viewModel.newChat() }
        }
        chatTab.onModelChange = { [weak self] model in
            self?.viewModel.setChatModel(model)
        }
        chatTab.onEffortChange = { [weak self] effort in
            guard let self else { return }
            Task { @MainActor in
                await self.viewModel.setChatEffort(effort)
                self.render()
            }
        }
        chatTab.onRecoveryAction = { [weak self] action in
            Task {
                await self?.viewModel.handleChatRecovery(action)
                self?.render()
            }
        }
        chatTab.onEscape = { [weak self] in
            self?.searchFieldDidCancel()
        }
        chatTab.onDismissError = { [weak self] in
            self?.viewModel.dismissChatErrorBanner()
            self?.render()
        }
        chatTab.onDismissSuggestions = { [weak self] messageId in
            self?.viewModel.dismissChatSuggestions(messageId: messageId)
            self?.render()
        }

        automationTab.onRefresh = { [weak self] in
            Task { await self?.viewModel.refreshAutomations() }
        }
        automationTab.onRun = { [weak self] id in
            Task {
                await self?.viewModel.runAutomation(id: id)
                self?.render()
            }
        }
        automationTab.onToggle = { [weak self] id, enabled in
            Task { await self?.viewModel.toggleAutomation(id: id, enabled: enabled) }
        }
        automationTab.presentDeleteConfirm = { [weak self] name in
            self?.presentConfirmAlert(
                title: "删除自动化？",
                message: "将删除「\(name)」。",
                confirmTitle: "删除"
            ) ?? false
        }
        automationTab.onDelete = { [weak self] id in
            Task {
                await self?.viewModel.deleteAutomation(id: id)
                self?.render()
            }
        }
        automationTab.onEdit = { [weak self] id in
            self?.viewModel.beginEditAutomation(id: id)
            self?.render()
        }
        automationTab.onClone = { [weak self] id in
            Task {
                await self?.viewModel.cloneAutomation(id: id)
                self?.render()
            }
        }
        automationTab.onShowRuns = { [weak self] id in
            Task {
                await self?.viewModel.loadAutomationRuns(id: id)
                self?.render()
            }
        }
        automationTab.onSelect = { [weak self] idx in
            self?.viewModel.setAutomationSelectedIndex(idx)
        }
        automationTab.onConfirmDraft = { [weak self] edit in
            Task {
                await self?.viewModel.confirmAutomationDraft(edit)
                self?.render()
            }
        }
        automationTab.onCancelDraft = { [weak self] in
            self?.viewModel.discardAutomationDraft()
            self?.render()
        }
        automationTab.onRerun = { [weak self] id in
            Task {
                await self?.viewModel.runAutomation(id: id)
                self?.render()
            }
        }
        automationTab.onConfirmRun = { [weak self] id in
            Task {
                await self?.viewModel.openAutomationPendingConfirm(id: id)
                self?.render()
            }
        }
        automationTab.onConfirmPending = { [weak self] automationId, runId, capabilityId in
            Task {
                await self?.viewModel.confirmAutomationPending(
                    automationId: automationId,
                    runId: runId,
                    capabilityId: capabilityId
                )
                self?.render()
            }
        }
        automationTab.onCancelRun = { [weak self] runId in
            Task {
                await self?.viewModel.cancelAutomationRun(runId: runId)
                self?.render()
            }
        }
        automationTab.onGoToChat = { [weak self] in
            guard let self else { return }
            self.viewModel.goToChatFromAutomationHint()
            self.render()
            self.focusActiveTab()
        }
        automationTab.onDismissHint = { [weak self] in
            self?.viewModel.dismissAutomationChatHint()
            self?.render()
        }
        automationTab.onDismissRunsDetail = { [weak self] in
            self?.viewModel.dismissAutomationRunsDetail()
            self?.render()
        }
        automationTab.onEscape = { [weak self] in
            self?.searchFieldDidCancel()
        }
        automationTab.onPickExample = { [weak self] text in
            guard let self else { return }
            self.viewModel.applyDraftQuery(text)
            self.searchField.stringValue = text
            self.render()
            self.searchField.focus()
        }
    }

    private func currentChrome() -> SpotlightLayout.ChromeMode {
        let toolsMode = viewModel.effectiveToolsModeKey()
        return SpotlightLayout.chromeMode(tabIsTools: viewModel.tab == .tools, toolsMode: toolsMode)
    }

    private func render() {
        let chrome = currentChrome()
        tabBar.select(viewModel.tab.rawValue)
        tabBar.isHidden = !SpotlightLayout.showsTabs(chrome)
        searchField.setGhost(viewModel.tab == .tools ? viewModel.ghost : nil)
        switch viewModel.tab {
        case .chat:
            searchField.setPlaceholder(SearchField.chatPlaceholder)
        case .automation:
            searchField.setPlaceholder(SearchField.automationPlaceholder)
        case .history where viewModel.historySegment == .chats:
            searchField.setPlaceholder(SearchField.chatHistoryPlaceholder)
        default:
            searchField.setPlaceholder(SearchField.toolsPlaceholder)
        }
        let fieldQuery = viewModel.isChatHistorySearchActive()
            ? viewModel.chatHistoryQuery
            : viewModel.query
        if searchField.stringValue != fieldQuery {
            searchField.stringValue = fieldQuery
        }

        let showBody = SpotlightLayout.showsBody(chrome)
        let previousChrome = lastRenderedChrome
        let previousTab = lastRenderedTab
        let reduceMotion = SpotlightChrome.reduceMotion()
        let shouldCollapseAnimated = !showBody
            && previousChrome != nil && previousChrome != .collapsed
            && panel.isVisible && !reduceMotion
        let wasCollapsing = collapsingToCapsule
        if showBody {
            collapsingToCapsule = false
            bodyView.alphaValue = 1
        } else if shouldCollapseAnimated || wasCollapsing {
            collapsingToCapsule = true
        } else {
            collapsingToCapsule = false
        }
        let keepBodyVisible = showBody || collapsingToCapsule
        bodyView.isHidden = !keepBodyVisible
        divider.isHidden = !keepBodyVisible
        results.isHidden = !keepBodyVisible || viewModel.tab != .tools
        chatTab.isHidden = !keepBodyVisible || viewModel.tab != .chat
        automationTab.isHidden = !keepBodyVisible || viewModel.tab != .automation
        createTab.isHidden = !keepBodyVisible || viewModel.tab != .create
        historyTab.isHidden = !keepBodyVisible || viewModel.tab != .history
        let keepTabs = SpotlightLayout.showsTabs(chrome) || (collapsingToCapsule && previousChrome == .full)
        tabBar.isHidden = !keepTabs
        searchField.isHidden = false

        let corner = chrome == .collapsed
            ? SpotlightLayout.capsuleCornerRadius
            : SpotlightLayout.expandedCornerRadius
        chromeSurface.configure(
            cornerRadius: corner,
            opacityPercent: opacityPercent,
            solid: solidFallback
        )
        divider.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.line, in: divider)
        tabBar.refreshStyle()
        animateBodyTransitionIfNeeded(
            chrome: chrome,
            showBody: showBody,
            previousChrome: previousChrome,
            previousTab: previousTab,
            shouldCollapseAnimated: shouldCollapseAnimated
        )

        if viewModel.isRunning || viewModel.creatorBusy || viewModel.historyLoading
            || viewModel.chatHistoryLoading
            || viewModel.chatStreaming || viewModel.automationBusy || viewModel.chatRecoveryBusy {
            loadingIndicator.startAnimation(nil)
        } else {
            loadingIndicator.stopAnimation(nil)
        }

        switch viewModel.tab {
        case .tools:
            tabBar.setInteractionEnabled(true)
            // While collapsing, keep the previous result rows visible so they
            // fade and clip out with the panel instead of vanishing instantly.
            if collapsingToCapsule && !showBody {
                break
            }
            let display = viewModel.toolDisplayRows().map { kind -> ResultsTableView.DisplayRow in
                switch kind {
                case .groupHeader(let name, let collapsed, let count):
                    return .init(kind: .group(name: name, collapsed: collapsed, count: count))
                case .toolHeader(let tool, let expanded):
                    return .init(kind: .tool(tool, expanded: expanded))
                case .action(let match):
                    return .init(kind: .action(match))
                case .empty(let message, let showCreate):
                    return .init(kind: .empty(message: message, showCreate: showCreate))
                default:
                    return .init(kind: .empty(message: "", showCreate: false))
                }
            }
            results.setRows(display, selectedSelectableIndex: viewModel.selectedIndex)
            selectionHintLabel.stringValue = SpotlightHeight.toolsSelectionHint
            selectionHintLabel.isHidden = !viewModel.shouldShowToolsSelectionHint()
            selectionHintLabel.textColor = SpotlightTokens.muted
        case .chat:
            selectionHintLabel.isHidden = true
            tabBar.setInteractionEnabled(true)
            chatTab.render(
                title: viewModel.chatTitle,
                model: viewModel.chatModel,
                locality: viewModel.chatLocality,
                providerStatus: viewModel.chatProviderHeaderStatus,
                messages: viewModel.chatMessages,
                items: viewModel.chatItems,
                streaming: viewModel.chatStreaming,
                status: viewModel.chatStatus,
                models: viewModel.chatModels,
                effort: viewModel.chatEffort,
                error: viewModel.visibleChatError,
                recoveryBusy: viewModel.chatRecoveryBusy,
                focusModelPickerToken: viewModel.chatFocusModelPickerToken,
                suggestionVisibility: { [weak self] messageId in
                    self?.viewModel.shouldShowChatSuggestions(for: messageId) ?? true
                }
            )
        case .automation:
            selectionHintLabel.isHidden = true
            automationTab.render(
                items: viewModel.automations,
                selected: viewModel.automationSelectedIndex,
                draft: viewModel.visibleAutomationDraftSummary,
                draftPayload: viewModel.automationDraftPayload,
                editingId: viewModel.automationEditingId,
                latestRuns: viewModel.automationLatestRuns,
                runsDetail: viewModel.automationRunsDetail,
                runsDetailAutomationId: viewModel.visibleAutomationRunsDetailId,
                runsDetailFocusRunId: viewModel.automationRunsFocusRunId,
                toolNames: Dictionary(
                    uniqueKeysWithValues: viewModel.tools.map { ($0.id, $0.name) }
                ),
                actionNames: Dictionary(
                    uniqueKeysWithValues: viewModel.tools.flatMap { tool in
                        tool.actions.map { ("\(tool.id)/\($0.id)", $0.label) }
                    }
                ),
                status: viewModel.automationStatus,
                busy: viewModel.automationBusy,
                chatHint: viewModel.visibleAutomationChatHint,
                confirmingCapabilityId: viewModel.automationConfirmingCapabilityId,
                confirmError: viewModel.automationConfirmError,
                confirmShowRerun: viewModel.automationConfirmShowRerun,
                highlightedId: viewModel.automationHighlightedId,
                cancelPhases: viewModel.automationCancelMachines.mapValues(\.phase)
            )
            tabBar.setInteractionEnabled(viewModel.visibleAutomationRunsDetailId == nil)
        case .create:
            selectionHintLabel.isHidden = true
            tabBar.setInteractionEnabled(true)
            createTab.render(
                prompt: viewModel.creatorPrompt,
                providers: viewModel.creatorProviders,
                providerId: viewModel.creatorProviderId,
                draft: viewModel.creatorDraft,
                lines: viewModel.creatorChatLines,
                error: viewModel.visibleCreatorError,
                busy: viewModel.creatorBusy,
                detailsExpanded: viewModel.creatorDetailsExpanded,
                generatingStatus: viewModel.creatorGeneratingStatusText(),
                trialEnabled: viewModel.creatorTrialEnabled,
                trialOutcome: viewModel.creatorTrialOutcome,
                trialSkipHint: viewModel.creatorTrialSkipHint,
                trialNeedsConfirm: viewModel.creatorTrialNeedsConfirm,
                trialFullOutputVisible: viewModel.creatorTrialFullOutputVisible,
                fixRetryHint: viewModel.creatorFixRetryHint
            )
        case .history:
            selectionHintLabel.isHidden = true
            tabBar.setInteractionEnabled(true)
            if viewModel.historySegment == .chats {
                historyTab.render(
                    query: viewModel.chatHistoryQuery,
                    items: [],
                    selected: viewModel.chatHistorySelectedIndex,
                    provider: viewModel.historyProvider,
                    degraded: false,
                    error: viewModel.chatHistoryError,
                    loading: viewModel.chatHistoryLoading,
                    segment: .chats,
                    chatRows: viewModel.chatHistoryRows(),
                    chatEmptyCopy: viewModel.chatHistoryEmptyCopy()
                )
            } else {
                historyTab.render(
                    query: viewModel.historyQuery,
                    items: viewModel.historyDisplayRows(),
                    selected: viewModel.historySelectedIndex,
                    provider: viewModel.historyProvider,
                    degraded: viewModel.historyDegraded,
                    error: viewModel.historyError,
                    loading: viewModel.historyLoading,
                    segment: .operations,
                    filters: viewModel.historyFilters,
                    toolChips: viewModel.historyToolChips(),
                    fetchedCount: viewModel.historyFetchedRows().count
                )
            }
        }

        if let toastMessage = viewModel.toastMessage {
            toast.show(toastMessage)
            viewModel.clearToast()
        }

        if let banner = viewModel.eventStreamBanner, !banner.isEmpty {
            connectionHintLabel.stringValue = banner
            connectionHintLabel.isHidden = false
        } else {
            connectionHintLabel.stringValue = ""
            connectionHintLabel.isHidden = true
        }

        setContentHeight(viewModel.contentHeight())
        panel.layoutIfNeeded()
        layoutPanes()
    }

    private func effectiveLayoutChrome() -> SpotlightLayout.ChromeMode {
        let chrome = currentChrome()
        if collapsingToCapsule, chrome == .collapsed {
            return lastRenderedChrome == .full ? .full : .results
        }
        return chrome
    }

    private func layoutPanes() {
        let hostBounds = panel.overlayView.bounds
        if contentHost.frame.size != hostBounds.size || contentHost.frame.origin != .zero {
            contentHost.frame = hostBounds
        }
        if let layer = contentHost.layer {
            layer.anchorPoint = CGPoint(x: 0.5, y: 0.5)
            layer.position = CGPoint(x: hostBounds.midX, y: hostBounds.midY)
        }
        let chrome = effectiveLayoutChrome()
        let layout = SpotlightLayout.paneLayout(bounds: panel.rootView.bounds, chrome: chrome)
        chromeSurface.frame = layout.surface
        searchField.frame = layout.capsule
        divider.frame = layout.divider
        bodyView.frame = layout.body
        layoutConnectionHint(layout: layout)
        // Tabs and content are already in body-local coordinates.
        tabBar.frame = layout.tabs
        let showHint = !selectionHintLabel.isHidden
        let hintH = showHint ? SpotlightHeight.toolsSelectionHintHeight : 0
        var content = layout.content
        if showHint, content.height > hintH + 8 {
            selectionHintLabel.frame = NSRect(
                x: content.minX + 8,
                y: content.minY + 2,
                width: max(0, content.width - 16),
                height: hintH
            )
            content = NSRect(
                x: content.minX,
                y: content.minY + hintH + 2,
                width: content.width,
                height: content.height - hintH - 2
            )
        } else {
            selectionHintLabel.frame = .zero
        }
        results.frame = content
        chatTab.frame = layout.content
        automationTab.frame = layout.content
        createTab.frame = layout.content
        historyTab.frame = layout.content
    }

    /// One-line hint on the search row / status area; does not change panel height.
    private func layoutConnectionHint(layout: SpotlightLayout.PaneLayout) {
        guard !connectionHintLabel.isHidden else {
            connectionHintLabel.frame = .zero
            return
        }
        let capsule = layout.capsule
        let hintH: CGFloat = 14
        let trailingReserve: CGFloat = 36
        connectionHintLabel.frame = NSRect(
            x: capsule.minX + 18,
            y: capsule.minY + 3,
            width: max(0, capsule.width - 36 - trailingReserve),
            height: hintH
        )
    }

    /// Fade the body content in when the panel expands or the active tab changes,
    /// and fade it out while the panel collapses back into the capsule.
    private func animateBodyTransitionIfNeeded(
        chrome: SpotlightLayout.ChromeMode,
        showBody: Bool,
        previousChrome: SpotlightLayout.ChromeMode?,
        previousTab: SpotlightTab?,
        shouldCollapseAnimated: Bool
    ) {
        lastRenderedChrome = chrome
        lastRenderedTab = viewModel.tab
        if shouldCollapseAnimated {
            bodyView.alphaValue = 1
            NSAnimationContext.runAnimationGroup({ ctx in
                ctx.duration = 0.16
                ctx.timingFunction = CAMediaTimingFunction(name: .easeIn)
                bodyView.animator().alphaValue = 0
            })
            return
        }
        if !showBody {
            if !collapsingToCapsule { bodyView.alphaValue = 1 }
            return
        }
        let changed = previousChrome != nil
            && (previousChrome != chrome || previousTab != viewModel.tab)
        guard changed, panel.isVisible, !SpotlightChrome.reduceMotion() else {
            bodyView.alphaValue = 1
            return
        }
        bodyView.alphaValue = 0
        NSAnimationContext.runAnimationGroup { ctx in
            ctx.duration = 0.14
            ctx.timingFunction = CAMediaTimingFunction(name: .easeOut)
            bodyView.animator().alphaValue = 1
        } completionHandler: { [weak self] in
            self?.bodyView.alphaValue = 1
        }
    }

    /// After the shrink animation reaches the capsule height, swap to collapsed chrome.
    private func finishCollapseIfNeeded() {
        guard collapsingToCapsule, currentChrome() == .collapsed else { return }
        collapsingToCapsule = false
        bodyView.isHidden = true
        divider.isHidden = true
        bodyView.alphaValue = 1
        let corner = SpotlightLayout.capsuleCornerRadius
        chromeSurface.configure(
            cornerRadius: corner,
            opacityPercent: opacityPercent,
            solid: solidFallback
        )
        layoutPanes()
    }

    private func focusActiveTab() {
        switch viewModel.tab {
        case .tools:
            searchField.focus()
        case .chat:
            searchField.focus()
        case .automation:
            searchField.focus()
        case .create:
            createTab.focusPrompt()
        case .history:
            if viewModel.historySegment == .chats {
                searchField.focus()
            } else {
                historyTab.focusSearch()
            }
        }
    }

    private func setContentHeight(_ height: CGFloat) {
        guard let screen = panel.screen ?? NSScreen.main else { return }
        let startFrame = panel.frame
        let targetTop = animationTargetTop ?? startFrame.maxY
        let anchoredStart = CGRect(
            x: startFrame.origin.x,
            y: targetTop - startFrame.height,
            width: startFrame.width,
            height: startFrame.height
        )
        let newFrame = SpotlightGeometry.resizeTopAnchored(
            current: anchoredStart,
            newHeight: height,
            visibleFrame: screen.visibleFrame
        )

        // Skip no-op resizes so typing that keeps the same height never animates.
        if SpotlightGeometry.heightsApproximatelyEqual(startFrame.height, newFrame.height) {
            if heightAnimTimer != nil {
                // A pending animation was heading to a different height; settle here.
                heightAnimGen &+= 1
                heightAnimTimer?.invalidate()
                heightAnimTimer = nil
                animationTargetTop = nil
                panel.setFrame(newFrame, display: true)
                panel.layoutIfNeeded()
                layoutPanes()
            }
            finishCollapseIfNeeded()
            return
        }

        heightAnimGen &+= 1
        let gen = heightAnimGen
        heightAnimTimer?.invalidate()
        heightAnimTimer = nil
        animationTargetTop = newFrame.maxY

        let applyFrame: (CGRect) -> Void = { [weak self] frame in
            guard let self else { return }
            self.panel.setFrame(frame, display: true)
            self.panel.layoutIfNeeded()
            self.layoutPanes()
        }

        let reduce = SpotlightChrome.reduceMotion()
        let snap = reduce
            || !panel.isVisible
            || !SpotlightPanelLogic.shouldAnimateHeightDuringReveal(suppressHeightAnimation)
        if snap {
            applyFrame(newFrame)
            animationTargetTop = nil
            finishCollapseIfNeeded()
            return
        }

        let duration: CFTimeInterval = 0.16
        let startTime = CACurrentMediaTime()
        let visible = screen.visibleFrame
        let endHeight = newFrame.height
        let finalFrame = newFrame
        let timer = Timer(timeInterval: 1.0 / 60.0, repeats: true) { [weak self] timer in
            DispatchQueue.main.async {
                guard let self else {
                    timer.invalidate()
                    return
                }
                self.tickHeightAnimation(
                    timer: timer,
                    gen: gen,
                    startTime: startTime,
                    duration: duration,
                    startFrame: anchoredStart,
                    endHeight: endHeight,
                    finalFrame: finalFrame,
                    visibleFrame: visible
                )
            }
        }
        heightAnimTimer = timer
        RunLoop.main.add(timer, forMode: .common)
    }

    private func tickHeightAnimation(
        timer: Timer,
        gen: UInt64,
        startTime: CFTimeInterval,
        duration: CFTimeInterval,
        startFrame: CGRect,
        endHeight: CGFloat,
        finalFrame: CGRect,
        visibleFrame: CGRect
    ) {
        guard gen == heightAnimGen else {
            timer.invalidate()
            return
        }
        let elapsed = CACurrentMediaTime() - startTime
        let raw = min(1.0, elapsed / duration)
        let eased = SpotlightGeometry.easeInEaseOut(raw)
        let frame = SpotlightGeometry.interpolatedFrame(
            from: startFrame,
            toHeight: endHeight,
            progress: eased,
            visibleFrame: visibleFrame
        )
        panel.setFrame(frame, display: true)
        panel.layoutIfNeeded()
        layoutPanes()
        if raw >= 1.0 {
            timer.invalidate()
            heightAnimTimer = nil
            panel.setFrame(finalFrame, display: true)
            panel.layoutIfNeeded()
            layoutPanes()
            animationTargetTop = nil
            finishCollapseIfNeeded()
        }
    }

    private func animateShow() {
        contentHost.layer?.removeAnimation(forKey: "pop")
        if SpotlightChrome.reduceMotion() {
            panel.alphaValue = 1
            return
        }
        panel.alphaValue = 0
        NSAnimationContext.runAnimationGroup { ctx in
            ctx.duration = 0.12
            ctx.timingFunction = CAMediaTimingFunction(name: .easeOut)
            panel.animator().alphaValue = 1
        }
        if let hostLayer = contentHost.layer {
            // Snappy macOS Spotlight-style pop: quick scale-in with a slight
            // spring overshoot, anchored at the panel center.
            let anim = CASpringAnimation(keyPath: "transform.scale")
            anim.fromValue = 0.90
            anim.toValue = 1.0
            anim.mass = 1
            anim.stiffness = 520
            anim.damping = 24
            anim.initialVelocity = 0
            anim.duration = anim.settlingDuration
            hostLayer.add(anim, forKey: "pop")
        }
    }

    private func screenForMouse() -> NSScreen {
        let mouse = NSEvent.mouseLocation
        return NSScreen.screens.first(where: { $0.frame.contains(mouse) }) ?? NSScreen.main ?? NSScreen.screens[0]
    }

    private func confirm(_ request: DangerCopy.Request) -> Bool {
        performWithResignSuppressed {
            let alert = NSAlert()
            alert.messageText = request.entry.title
            alert.informativeText = request.informativeText
            alert.alertStyle = .warning
            alert.addButton(withTitle: request.entry.confirmTitle)
            alert.addButton(withTitle: request.entry.cancelTitle)
            return alert.runModal() == .alertFirstButtonReturn
        }
    }
}
