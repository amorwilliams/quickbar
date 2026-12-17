import AppKit
import QuartzCore
import QuickbarKit

@MainActor
final class SpotlightPanelController: NSObject, SearchFieldDelegate {
    private let panel = SpotlightPanel()
    private let searchField = SearchField()
    private let results = ResultsTableView()
    private let emptyLabel = NSTextField(labelWithString: "")
    private let viewModel: SpotlightViewModel

    private var generation: UInt64 = 0
    private var previousApp: NSRunningApplication?
    private var resignWorkItem: DispatchWorkItem?
    private var opacityPercent: UInt8 = 93

    init(viewModel: SpotlightViewModel) {
        self.viewModel = viewModel
        super.init()
        setupUI()
        viewModel.onChange = { [weak self] in
            self?.render()
        }
        results.onActivate = { [weak self] row in
            guard let self else { return }
            Task { await self.viewModel.run(row: row, confirmHandler: self.confirm) }
        }
        results.onSelectionChange = { idx in
            _ = idx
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
        panel.makeFirstResponder(searchField)

        guard gen == generation else { return }
        animateShow()
    }

    func hide() {
        generation &+= 1
        resignWorkItem?.cancel()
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
            if viewModel.lastMessage != nil {
                // Keep panel open briefly for feedback; hide on success for non-confirm tools.
            }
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
        if viewModel.mode == .collapsed {
            viewModel.expandAllTools()
        } else {
            viewModel.moveSelection(delta: delta)
        }
        render()
    }

    func searchFieldAcceptGhostOrExpand() {
        viewModel.expandAllTools()
        render()
    }

    func searchFieldSelectTab(_ index: Int) {
        viewModel.selectTab(index)
        render()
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
        emptyLabel.translatesAutoresizingMaskIntoConstraints = false
        emptyLabel.font = NSFont.systemFont(ofSize: 13)
        emptyLabel.textColor = .secondaryLabelColor
        emptyLabel.alignment = .center
        emptyLabel.isHidden = true

        root.addSubview(searchField)
        root.addSubview(results)
        root.addSubview(emptyLabel)

        NSLayoutConstraint.activate([
            searchField.leadingAnchor.constraint(equalTo: root.leadingAnchor, constant: 20),
            searchField.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -20),
            searchField.topAnchor.constraint(equalTo: root.topAnchor, constant: 22),
            searchField.heightAnchor.constraint(equalToConstant: 28),

            results.leadingAnchor.constraint(equalTo: root.leadingAnchor, constant: 8),
            results.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -8),
            results.topAnchor.constraint(equalTo: searchField.bottomAnchor, constant: 12),
            results.bottomAnchor.constraint(equalTo: root.bottomAnchor, constant: -10),

            emptyLabel.centerXAnchor.constraint(equalTo: root.centerXAnchor),
            emptyLabel.topAnchor.constraint(equalTo: searchField.bottomAnchor, constant: 18),
        ])
    }

    private func render() {
        let rows = viewModel.currentRows()
        results.setRows(rows, selected: viewModel.selectedIndex)
        let showEmpty = viewModel.mode != .collapsed && rows.isEmpty
        emptyLabel.isHidden = !showEmpty
        emptyLabel.stringValue = viewModel.emptyPlaceholder
        results.isHidden = viewModel.mode == .collapsed
        setContentHeight(viewModel.contentHeight())
    }

    private func setContentHeight(_ height: CGFloat) {
        guard let screen = panel.screen ?? NSScreen.main else { return }
        let newFrame = SpotlightGeometry.resizeTopAnchored(
            current: panel.frame,
            newHeight: height,
            visibleFrame: screen.visibleFrame
        )
        let reduce = SpotlightChrome.reduceMotion()
        if reduce || !panel.isVisible {
            panel.setFrame(newFrame, display: true)
            panel.updateCornerMask(height: newFrame.height, corner: newFrame.height <= 80 ? 28 : 18)
        } else {
            NSAnimationContext.runAnimationGroup { ctx in
                ctx.duration = 0.16
                ctx.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
                panel.animator().setFrame(newFrame, display: true)
            }
            panel.updateCornerMask(height: newFrame.height, corner: newFrame.height <= 80 ? 28 : 18)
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
            // Keep visual position after anchor change.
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
