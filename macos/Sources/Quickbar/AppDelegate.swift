import AppKit
import QuickbarKit

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var statusItem: StatusItemController!
    private var hotKeys: HotKeyManager!
    private var daemon: DaemonController!
    private var events: EventStream!
    private var spotlight: SpotlightPanelController!
    private var viewModel: SpotlightViewModel!
    private var settings: SettingsWindowController!
    private var wizard: WizardWindowController!
    private var updateController: QuickbarUpdateController!

    func applicationDidFinishLaunching(_ notification: Notification) {
        signal(SIGPIPE, SIG_IGN)

        let dataDir = ProcessInfo.processInfo.environment["QUICKBAR_DATA"]
        daemon = DaemonController(configuration: .init(dataDir: dataDir))
        viewModel = SpotlightViewModel(client: daemon.client)
        spotlight = SpotlightPanelController(viewModel: viewModel)
        settings = SettingsWindowController(client: daemon.client)
        wizard = WizardWindowController(client: daemon.client)

        updateController = QuickbarUpdateController()
        updateController.attach(settings: settings.viewModel)
        updateController.prepareForInstall = { [weak self] in
            await self?.prepareForUpdateInstall()
        }

        settings.viewModel.onOpenWizard = { [weak self] in self?.openWizard() }
        settings.viewModel.onRetryDaemon = { [weak self] in
            Task { @MainActor in await self?.retryDaemonStart() }
        }
        settings.viewModel.onOpenPrivacySettings = { preferred in
            _ = DaemonStartupGuidance.openPrivacySettings(preferred: preferred)
        }
        settings.viewModel.onPrefsApplied = { [weak self] theme, opacity, global, creator in
            guard let self else { return }
            if let theme { self.applyTheme(theme) }
            if let opacity { self.spotlight.applyOpacity(percent: opacity) }
            if global != nil || creator != nil {
                let panelAccel: String?
                let creatorAccel: String?
                if let global {
                    panelAccel = global.enabled ? global.accelerator : nil
                } else {
                    panelAccel = self.hotKeys.currentPanelAccelerator()
                }
                if let creator {
                    creatorAccel = creator.enabled ? creator.accelerator : nil
                } else {
                    creatorAccel = self.hotKeys.currentCreatorAccelerator()
                }
                self.hotKeys.apply(panel: panelAccel, creator: creatorAccel)
            }
        }

        statusItem = StatusItemController(
            onOpen: { [weak self] in
                Task { @MainActor in self?.spotlight.toggle() }
            },
            onSettings: { [weak self] in
                MainActor.assumeIsolated { self?.openSettings() }
            },
            onCheckUpdates: { [weak self] in self?.updateController.checkForUpdates(interactive: true) },
            onFullQuit: { [weak self] in self?.fullQuit() },
            onQuit: { [weak self] in self?.quit() }
        )
        hotKeys = HotKeyManager()
        hotKeys.onPanel = { [weak self] in
            Task { @MainActor in self?.spotlight.toggle() }
        }
        hotKeys.onCreator = { [weak self] in
            Task { @MainActor in self?.spotlight.show(tab: .create) }
        }

        events = EventStream(configuration: .init(socketPath: daemon.client.configuration.socketPath))
        events.onEvent { [weak self] frame in
            DispatchQueue.main.async {
                self?.viewModel.handleEvent(frame)
                self?.settings.handleEvent(frame)
            }
        }
        events.onReconnect { [weak self] in
            DispatchQueue.main.async {
                Task { await self?.viewModel.refreshAll() }
            }
        }

        NSApp.mainMenu = buildMainMenu()

        Task { @MainActor in
            await bootstrapDaemonAndUI()
        }
    }

    @MainActor
    private func bootstrapDaemonAndUI() async {
        do {
            try await daemon.startIfNeeded()
            statusItem.clearStartupGuidance()
            settings.viewModel.clearStartupGuidance()
            events.updateSocketPath(daemon.client.configuration.socketPath)
            events.start()
            await viewModel.bootstrap()
            await applyPreferences()
            await maybeOpenWizard()
            await maybeSurfaceModelsAccessHint()
            if ProcessInfo.processInfo.environment["QUICKBAR_AUTO_SHOW"] == "1" {
                spotlight.show(tab: .tools)
            }
            if ProcessInfo.processInfo.environment["QUICKBAR_AUTO_SETTINGS"] == "1" {
                openSettings()
            }
            if let dir = ProcessInfo.processInfo.environment["QUICKBAR_E2E_CMD_DIR"], !dir.isEmpty {
                startPendingConfirmE2ELoop(directory: dir)
            }
        } catch {
            presentDaemonStartupFailure(error: error)
        }
    }

    /// File-driven E2E used when the screen is locked: SHOW / REFRESH / DUMP /
    /// OPEN / CONFIRM exercise the same view-model confirm path as the panel.
    @MainActor
    private func startPendingConfirmE2ELoop(directory: String) {
        let dir = URL(fileURLWithPath: directory, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        Timer.scheduledTimer(withTimeInterval: 0.2, repeats: true) { [weak self] _ in
            Task { @MainActor in
                await self?.pollPendingConfirmE2E(directory: dir)
            }
        }
    }

    @MainActor
    private var e2eBusy = false

    @MainActor
    private func pollPendingConfirmE2E(directory: URL) async {
        guard !e2eBusy else { return }
        let cmdURL = directory.appendingPathComponent("cmd.txt")
        guard let raw = try? String(contentsOf: cmdURL, encoding: .utf8) else { return }
        e2eBusy = true
        defer { e2eBusy = false }
        try? FileManager.default.removeItem(at: cmdURL)
        let line = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let parts = line.split(separator: " ", maxSplits: 1).map(String.init)
        let op = parts.first?.uppercased() ?? ""
        let arg = parts.count > 1 ? parts[1] : ""
        var output = "ok \(op) \(arg)\n"
        switch op {
        case "SHOW":
            spotlight.e2eShowAutomation()
        case "REFRESH":
            await viewModel.refreshAutomations()
            spotlight.e2eShowAutomation()
        case "OPEN":
            await viewModel.openAutomationPendingConfirm(id: arg)
            spotlight.e2eShowAutomation()
        case "CONFIRM":
            let runs = viewModel.automationRunsDetail
            let run = runs.max(by: { ($0.triggeredAt ?? 0) < ($1.triggeredAt ?? 0) })
            if let run, let pending = run.pendingConfirmations.first {
                await viewModel.confirmAutomationPending(
                    automationId: arg.isEmpty ? run.automationId : arg,
                    runId: run.runId,
                    capabilityId: pending.capabilityId
                )
            } else {
                output = "error no pending confirmation\n"
            }
            spotlight.e2eShowAutomation()
        case "DUMP":
            break
        case "QUIT":
            NSApp.terminate(nil)
        default:
            output = "error unknown command \(line)\n"
        }
        output += spotlight.e2eDumpVisibleText()
        output += "\nconfirmError=\(viewModel.automationConfirmError ?? "")\n"
        output += "showRerun=\(viewModel.automationConfirmShowRerun)\n"
        let outURL = directory.appendingPathComponent("out.txt")
        try? output.write(to: outURL, atomically: true, encoding: .utf8)
        try? "done".write(to: directory.appendingPathComponent("done.txt"), atomically: true, encoding: .utf8)
    }

    @MainActor
    private func presentDaemonStartupFailure(error: Error) {
        let guidance = DaemonStartupGuidance.message(for: daemon.status, error: error)
            ?? DaemonStartupGuidance.message(error: error)
        if let guidance {
            applyStartupGuidance(guidance)
            showStartupAlert(guidance)
        } else {
            statusItem.setTooltip("Daemon: \(error.localizedDescription)")
        }
    }

    @MainActor
    private func applyStartupGuidance(_ guidance: DaemonStartupGuidance.Message) {
        statusItem.setStartupGuidance(guidance)
        settings.viewModel.setStartupGuidance(guidance)
    }

    @MainActor
    private func retryDaemonStart() async {
        statusItem.setTooltip("正在重试启动 daemon…")
        await bootstrapDaemonAndUI()
    }

    @MainActor
    private func showStartupAlert(_ guidance: DaemonStartupGuidance.Message) {
        let alert = NSAlert()
        alert.messageText = guidance.title
        alert.informativeText = guidance.body
        var actions: [String] = []
        if guidance.showOpenSettings {
            alert.addButton(withTitle: "打开隐私设置")
            actions.append("settings")
        }
        if guidance.showRetryDaemon {
            alert.addButton(withTitle: "重试启动")
            actions.append("retry")
        }
        alert.addButton(withTitle: "稍后")
        actions.append("later")
        let response = alert.runModal()
        let idx = response.rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
        guard idx >= 0, idx < actions.count else { return }
        switch actions[idx] {
        case "settings":
            _ = DaemonStartupGuidance.openPrivacySettings(
                preferred: guidance.settingsURLString
            )
        case "retry":
            Task { @MainActor in await retryDaemonStart() }
        default:
            break
        }
    }

    /// If Splash models IPC returns a removable-volume hint, surface Settings guidance
    /// without blocking the rest of the app.
    private func maybeSurfaceModelsAccessHint() async {
        do {
            let models = try await daemon.client.models(tool: "splash")
            if models.isEmpty {
                // Empty list with no throw — still try tools for models_hint.
            }
            let tools = try await daemon.client.listTools()
            if let splash = tools.first(where: { $0.id == "splash" }),
               let hint = splash.modelsHint,
               DaemonStartupGuidance.looksLikeRemovableVolumeIssue(hint),
               let guidance = DaemonStartupGuidance.message(modelsHint: hint)
            {
                await MainActor.run { applyStartupGuidance(guidance) }
            }
        } catch {
            let text = error.localizedDescription
            if DaemonStartupGuidance.looksLikeRemovableVolumeIssue(text),
               let guidance = DaemonStartupGuidance.message(modelsHint: text)
            {
                await MainActor.run { applyStartupGuidance(guidance) }
            }
        }
    }

    func applicationWillTerminate(_ notification: Notification) {
        events?.stop()
        hotKeys?.unregisterAll()
        // Plain 退出 leaves the daemon alive (CLI/agents keep working);
        // 完全退出… stops it explicitly before termination.
    }

    @objc func openQuickbarMenu(_ sender: Any?) {
        Task { @MainActor in self.spotlight.toggle() }
    }

    @objc func openSettingsMenu(_ sender: Any?) {
        // Menu actions run on the main thread; dismiss Spotlight synchronously
        // before Settings becomes key so resign-key cannot restore the prior app.
        MainActor.assumeIsolated { openSettings() }
    }

    @objc func checkUpdatesMenu(_ sender: Any?) {
        updateController.checkForUpdates(interactive: true)
    }

    @objc func fullQuitMenu(_ sender: Any?) {
        fullQuit()
    }

    @objc func quitMenu(_ sender: Any?) {
        quit()
    }

    @MainActor
    private func applyTheme(_ theme: ThemeStatus) {
        SpotlightChrome.apply(theme, windows: [settings.window, wizard.window])
        settings.applyTheme(theme)
        wizard.applyTheme(theme)
        spotlight.applyTheme(theme)
    }

    @MainActor
    private func openSettings() {
        spotlight.dismissForInternalWindow()
        settings.showSettings()
    }

    @MainActor
    private func openWizard() {
        spotlight.dismissForInternalWindow()
        wizard.showWizard()
    }

    private func maybeOpenWizard() async {
        do {
            let st = try await daemon.client.getWizardStatus()
            if SettingsLogic.shouldAutoOpenWizard(st) {
                await MainActor.run { openWizard() }
            }
        } catch {
            // ignore
        }
    }

    private func applyPreferences() async {
        do {
            let theme = try await daemon.client.themeGet()
            let opacity = try await daemon.client.spotlightOpacityGet()
            await MainActor.run {
                applyTheme(theme)
                spotlight.applyOpacity(percent: opacity)
            }
        } catch {
        }

        do {
            let global = try await daemon.client.getGlobalShortcut()
            let creator = try await daemon.client.getCreatorShortcut()
            await MainActor.run {
                hotKeys.apply(
                    panel: global.enabled ? global.accelerator : nil,
                    creator: creator.enabled ? creator.accelerator : nil
                )
            }
        } catch {
            await MainActor.run {
                hotKeys.apply(
                    panel: Accelerator.defaultPanel,
                    creator: Accelerator.defaultCreator
                )
            }
        }
    }

    private func buildMainMenu() -> NSMenu {
        let menu = NSMenu()
        let appMenuItem = NSMenuItem()
        menu.addItem(appMenuItem)
        let appMenu = NSMenu()
        appMenuItem.submenu = appMenu
        for title in StatusItemController.menuTitles {
            guard let title else {
                appMenu.addItem(NSMenuItem.separator())
                continue
            }
            let item: NSMenuItem
            switch title {
            case "设置":
                item = NSMenuItem(title: title, action: #selector(openSettingsMenu(_:)), keyEquivalent: ",")
                item.keyEquivalentModifierMask = [.command]
            case "检查更新…":
                item = NSMenuItem(title: title, action: #selector(checkUpdatesMenu(_:)), keyEquivalent: "")
            case "完全退出…":
                item = NSMenuItem(title: title, action: #selector(fullQuitMenu(_:)), keyEquivalent: "")
            case "退出":
                item = NSMenuItem(title: title, action: #selector(quitMenu(_:)), keyEquivalent: "q")
            case "打开 Quickbar":
                item = NSMenuItem(title: title, action: #selector(openQuickbarMenu(_:)), keyEquivalent: "")
            default:
                item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
            }
            item.target = self
            appMenu.addItem(item)
        }

        // Edit menu: key equivalents (⌘A/⌘C/⌘V/⌘X/⌘Z) are menu-driven in AppKit,
        // so without it the Spotlight field could not select all / copy.
        let editMenuItem = NSMenuItem()
        menu.addItem(editMenuItem)
        let editMenu = NSMenu(title: AppMenuLogic.editMenuTitle)
        editMenuItem.submenu = editMenu
        for spec in AppMenuLogic.editMenuItems {
            let item = NSMenuItem(
                title: spec.title,
                action: NSSelectorFromString(spec.selector),
                keyEquivalent: spec.key
            )
            item.keyEquivalentModifierMask = spec.shift ? [.command, .shift] : [.command]
            editMenu.addItem(item)
        }

        // File > Close (⌘W): Settings/Wizard are regular windows; accessory apps omit
        // this by default so the key equivalent never reaches performClose.
        let fileMenuItem = NSMenuItem()
        menu.addItem(fileMenuItem)
        let fileMenu = NSMenu(title: AppMenuLogic.fileMenuTitle)
        fileMenuItem.submenu = fileMenu
        let closeItem = NSMenuItem(
            title: AppMenuLogic.closeWindowTitle,
            action: #selector(closeKeyWindowMenu(_:)),
            keyEquivalent: AppMenuLogic.closeKeyEquivalent
        )
        closeItem.keyEquivalentModifierMask = [.command]
        closeItem.target = self
        fileMenu.addItem(closeItem)

        return menu
    }

    /// ⌘W / 文件 → 关闭窗口. Only titled closable document windows (Settings, Wizard).
    @objc func closeKeyWindowMenu(_ sender: Any?) {
        guard let window = NSApp.keyWindow else { return }
        let shouldClose = AppMenuLogic.shouldPerformCloseOnKeyWindow(
            isPanel: window is NSPanel,
            isVisible: window.isVisible,
            isClosable: window.styleMask.contains(.closable),
            isTitled: window.styleMask.contains(.titled)
        )
        guard shouldClose else { return }
        window.performClose(sender)
    }

    /// Cleanup before updater helper replaces the app. Returns daemon PID if known.
    private func prepareForUpdateInstall() async -> Int32? {
        var daemonPID: Int32?
        if case .running(let pid) = daemon?.status {
            daemonPID = pid
        }
        events?.stop()
        hotKeys?.unregisterAll()
        await daemon?.stop()
        return daemonPID
    }

    /// Plain 退出: leave the daemon running for CLI/other agents.
    private func quit() {
        events?.stop()
        hotKeys?.unregisterAll()
        NSApp.terminate(nil)
    }

    /// 完全退出…: confirm, stop daemon, then terminate.
    private func fullQuit() {
        let alert = NSAlert()
        alert.messageText = "完全退出 Quickbar？"
        alert.informativeText = "将退出 Quickbar 并停止后台 daemon（本地 Splash 服务不会自动停止）。"
        alert.addButton(withTitle: "完全退出")
        alert.addButton(withTitle: "取消")
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        events?.stop()
        hotKeys?.unregisterAll()
        Task { @MainActor in
            await daemon?.stop()
            NSApp.terminate(nil)
        }
    }
}
