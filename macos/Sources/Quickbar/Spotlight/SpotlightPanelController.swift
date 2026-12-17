import AppKit
import QuartzCore
import QuickbarKit

@MainActor
final class SpotlightPanelController: NSObject, SearchFieldDelegate {
    private let panel = SpotlightPanel()
    private let searchField = SearchField()
    private let results = ResultsTableView()
    private let createTab = CreateTabView()
    private let historyTab = HistoryTabView()
    private let toast = ToastView()
    private let loadingIndicator = NSProgressIndicator()
    private let viewModel: SpotlightViewModel

    private var generation: UInt64 = 0
    private var heightAnimGen: UInt64 = 0
    private var previousApp: NSRunningApplication?
    private var resignWorkItem: DispatchWorkItem?
    private var opacityPercent: UInt8 = 93

    init(viewModel: SpotlightViewModel) {
        self.viewModel = viewModel
        super.init()
        setupUI()
        wireCallbacks()
        viewModel.onChange = { [weak self] in
            self?.render()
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

    func show(tab: SpotlightTab) {
        generation &+= 1
        let gen = generation
        viewModel.selectTab(tab)
        previousApp = NSWorkspace.shared.frontmostApplication

        let screen = screenForMouse()
        viewModel.setVisibleHeight(screen.visibleFrame.height)
        let frame = SpotlightGeometry.initialFrame(visibleFrame: screen.visibleFrame)
        panel.setFrame(frame, display: false)
        panel.alphaValue = 0
        panel.setSurfaceOpacity(opacityPercent)
        panel.setSolidFallback(SpotlightChrome.reduceTransparency())
        render()
        panel.layoutIfNeeded()
        panel.displayIfNeeded()

        panel.orderFrontRegardless()
        panel.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        focusActiveTab()

        guard gen == generation else { return }
        animateShow()
    }

    func hide() {
        generation &+= 1
        heightAnimGen &+= 1
        resignWorkItem?.cancel()
        // Persist create draft on hide.
        PromptDraftStore.save(viewModel.creatorPrompt, into: UserDefaults.standard)
        let reduce = SpotlightChrome.reduceMotion()
        let finish = { [weak self] in
            guard let self else { return }
            self.panel.orderOut(nil)
            self.panel.alphaValue = 0
            let screen = self.screenForMouse()
            let collapsed = SpotlightGeometry.initialFrame(visibleFrame: screen.visibleFrame)
            self.panel.setFrame(collapsed, display: false)
            self.searchField.stringValue = ""
            self.viewModel.setQuery("")
            self.previousApp?.activate(options: [])
            self.previousApp = nil
        }
        if reduce {
            finish()
        } else {
            NSAnimationContext.runAnimationGroup({ ctx in
                ctx.duration = 0.12
                panel.animator().alphaValue = 0
            }, completionHandler: finish)
        }
    }

    func applyTheme(_ theme: ThemeStatus) {
        panel.appearance = SpotlightChrome.appearance(for: theme)
    }

    func applyOpacity(percent: UInt8) {
        opacityPercent = percent
        panel.setSurfaceOpacity(percent)
    }

    // MARK: - SearchFieldDelegate

    func searchFieldQueryDidChange(_ query: String) {
        viewModel.setQuery(query)
    }

    func searchFieldDidSubmit() {
        Task {
            await viewModel.runSelected(confirmHandler: confirm)
        }
    }

    func searchFieldDidCancel() {
        switch viewModel.cancelEsc() {
        case .hide:
            hide()
        case .clear, .collapse:
            searchField.stringValue = viewModel.query
            render()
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

    func searchFieldAcceptGhostOrExpand() {
        viewModel.acceptGhost()
        searchField.stringValue = viewModel.query
        render()
        focusActiveTab()
    }

    func searchFieldSelectTab(_ index: Int) {
        viewModel.selectTab(index)
        render()
        focusActiveTab()
    }

    func searchFieldReload() {
        Task {
            if viewModel.tab == .history {
                await viewModel.refreshAuditTail()
            } else {
                try? await viewModel.reloadTools()
            }
        }
    }

    // MARK: - Window

    @objc private func handleResignKey(_ note: Notification) {
        resignWorkItem?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self else { return }
            if self.panel.isVisible && !self.panel.isKeyWindow {
                self.hide()
            }
        }
        resignWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.18, execute: work)
    }

    // MARK: - Private

    private func setupUI() {
        let root = panel.effectView
        searchField.searchDelegate = self
        searchField.translatesAutoresizingMaskIntoConstraints = false
        results.translatesAutoresizingMaskIntoConstraints = false
        createTab.translatesAutoresizingMaskIntoConstraints = false
        historyTab.translatesAutoresizingMaskIntoConstraints = false
        toast.translatesAutoresizingMaskIntoConstraints = false
        loadingIndicator.style = .spinning
        loadingIndicator.controlSize = .small
        loadingIndicator.isDisplayedWhenStopped = false
        loadingIndicator.translatesAutoresizingMaskIntoConstraints = false

        root.addSubview(searchField)
        root.addSubview(results)
        root.addSubview(createTab)
        root.addSubview(historyTab)
        root.addSubview(toast)
        root.addSubview(loadingIndicator)

        NSLayoutConstraint.activate([
            searchField.leadingAnchor.constraint(equalTo: root.leadingAnchor, constant: 20),
            searchField.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -20),
            searchField.topAnchor.constraint(equalTo: root.topAnchor, constant: 18),
            searchField.heightAnchor.constraint(equalToConstant: 60),

            results.leadingAnchor.constraint(equalTo: root.leadingAnchor, constant: 8),
            results.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -8),
            results.topAnchor.constraint(equalTo: searchField.bottomAnchor, constant: 8),
            results.bottomAnchor.constraint(equalTo: root.bottomAnchor, constant: -10),

            createTab.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            createTab.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            createTab.topAnchor.constraint(equalTo: searchField.bottomAnchor, constant: 4),
            createTab.bottomAnchor.constraint(equalTo: root.bottomAnchor, constant: -8),

            historyTab.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            historyTab.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            historyTab.topAnchor.constraint(equalTo: searchField.bottomAnchor, constant: 4),
            historyTab.bottomAnchor.constraint(equalTo: root.bottomAnchor, constant: -8),

            toast.centerXAnchor.constraint(equalTo: root.centerXAnchor),
            toast.bottomAnchor.constraint(equalTo: root.bottomAnchor, constant: -16),
            toast.widthAnchor.constraint(lessThanOrEqualTo: root.widthAnchor, constant: -40),

            loadingIndicator.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -18),
            loadingIndicator.topAnchor.constraint(equalTo: root.topAnchor, constant: 22),
        ])
    }

    private func wireCallbacks() {
        results.onActivate = { [weak self] row in
            guard let self else { return }
            if case .action(let match) = row.kind {
                Task { await self.viewModel.run(match: match, confirmHandler: self.confirm) }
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
            self?.focusActiveTab()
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
        createTab.onJumpTool = { [weak self] id in
            self?.viewModel.jumpToTool(id)
            self?.render()
        }
        createTab.onEscape = { [weak self] in
            self?.searchFieldDidCancel()
        }

        historyTab.onQueryChange = { [weak self] q in
            self?.viewModel.setHistoryQuery(q)
        }
        historyTab.onRefresh = { [weak self] in
            Task { await self?.viewModel.refreshAuditTail() }
        }
        historyTab.onActivate = { [weak self] in
            Task { await self?.viewModel.rerunSelectedHistory(confirmHandler: self?.confirm ?? { _ in false }) }
        }
        historyTab.onSelectionChange = { [weak self] idx in
            self?.viewModel.setHistorySelectedIndex(idx)
        }
    }

    private func render() {
        searchField.selectTab(viewModel.tab.rawValue)
        searchField.setGhost(viewModel.tab == .tools ? viewModel.ghost : nil)
        if viewModel.tab == .tools, searchField.stringValue != viewModel.query {
            searchField.stringValue = viewModel.query
        }

        results.isHidden = viewModel.tab != .tools || viewModel.mode == .collapsed
        createTab.isHidden = viewModel.tab != .create
        historyTab.isHidden = viewModel.tab != .history
        searchField.isHidden = false

        if viewModel.isRunning || viewModel.creatorBusy || viewModel.historyLoading {
            loadingIndicator.startAnimation(nil)
        } else {
            loadingIndicator.stopAnimation(nil)
        }

        switch viewModel.tab {
        case .tools:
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
        case .create:
            createTab.render(
                prompt: viewModel.creatorPrompt,
                providers: viewModel.creatorProviders,
                providerId: viewModel.creatorProviderId,
                draft: viewModel.creatorDraft,
                lines: viewModel.creatorChatLines,
                error: viewModel.creatorError,
                busy: viewModel.creatorBusy
            )
        case .history:
            historyTab.render(
                query: viewModel.historyQuery,
                items: viewModel.historyDisplayRows(),
                selected: viewModel.historySelectedIndex,
                provider: viewModel.historyProvider,
                degraded: viewModel.historyDegraded,
                error: viewModel.historyError,
                loading: viewModel.historyLoading
            )
        }

        if let toastMessage = viewModel.toastMessage {
            toast.show(toastMessage)
            viewModel.clearToast()
        }

        setContentHeight(viewModel.contentHeight())
    }

    private func focusActiveTab() {
        switch viewModel.tab {
        case .tools:
            searchField.focus()
        case .create:
            createTab.focusPrompt()
        case .history:
            historyTab.focusSearch()
        }
    }

    private func setContentHeight(_ height: CGFloat) {
        guard let screen = panel.screen ?? NSScreen.main else { return }
        let newFrame = SpotlightGeometry.resizeTopAnchored(
            current: panel.frame,
            newHeight: height,
            visibleFrame: screen.visibleFrame
        )
        heightAnimGen &+= 1
        let gen = heightAnimGen
        let reduce = SpotlightChrome.reduceMotion()
        if reduce || !panel.isVisible {
            panel.setFrame(newFrame, display: true)
            panel.updateCornerMask(height: newFrame.height, corner: newFrame.height <= 80 ? 28 : 18)
        } else {
            NSAnimationContext.runAnimationGroup { ctx in
                ctx.duration = 0.16
                ctx.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
                ctx.allowsImplicitAnimation = true
                panel.animator().setFrame(newFrame, display: true)
            } completionHandler: { [weak self] in
                guard let self, gen == self.heightAnimGen else { return }
                self.panel.updateCornerMask(height: newFrame.height, corner: newFrame.height <= 80 ? 28 : 18)
            }
        }
    }

    private func animateShow() {
        if SpotlightChrome.reduceMotion() {
            panel.alphaValue = 1
            return
        }
        panel.alphaValue = 0
        if let layer = panel.contentView?.layer {
            layer.anchorPoint = CGPoint(x: 0.5, y: 1)
            let frame = panel.frame
            layer.position = CGPoint(x: frame.midX, y: frame.maxY)
            layer.setAffineTransform(CGAffineTransform(scaleX: 0.96, y: 0.96))
        }
        NSAnimationContext.runAnimationGroup { ctx in
            ctx.duration = 0.22
            ctx.timingFunction = CAMediaTimingFunction(name: .easeOut)
            panel.animator().alphaValue = 1
        }
        if let layer = panel.contentView?.layer {
            let anim = CABasicAnimation(keyPath: "transform.scale")
            anim.fromValue = 0.96
            anim.toValue = 1.0
            anim.duration = 0.22
            layer.add(anim, forKey: "pop")
            layer.setAffineTransform(.identity)
        }
    }

    private func screenForMouse() -> NSScreen {
        let mouse = NSEvent.mouseLocation
        return NSScreen.screens.first(where: { $0.frame.contains(mouse) }) ?? NSScreen.main ?? NSScreen.screens[0]
    }

    private func confirm(_ message: String) -> Bool {
        let alert = NSAlert()
        alert.messageText = "确认执行"
        alert.informativeText = message
        alert.alertStyle = .warning
        alert.addButton(withTitle: "执行")
        alert.addButton(withTitle: "取消")
        return alert.runModal() == .alertFirstButtonReturn
    }
}
