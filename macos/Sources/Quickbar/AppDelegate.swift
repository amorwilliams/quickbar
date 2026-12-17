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

    func applicationDidFinishLaunching(_ notification: Notification) {
        signal(SIGPIPE, SIG_IGN)

        let dataDir = ProcessInfo.processInfo.environment["QUICKBAR_DATA"]
        daemon = DaemonController(configuration: .init(dataDir: dataDir))
        viewModel = SpotlightViewModel(client: daemon.client)
        spotlight = SpotlightPanelController(viewModel: viewModel)
        settings = SettingsWindowController(client: daemon.client)
        wizard = WizardWindowController(client: daemon.client)

        settings.viewModel.onOpenWizard = { [weak self] in self?.openWizard() }
        settings.viewModel.onPrefsApplied = { [weak self] theme, opacity, global, creator in
            guard let self else { return }
            if let theme { self.spotlight.applyTheme(theme) }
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
            onOpen: { [weak self] in self?.spotlight.toggle() },
            onSettings: { [weak self] in self?.openSettings() },
            onCheckUpdates: { [weak self] in self?.checkForUpdates() },
            onFullQuit: { [weak self] in self?.fullQuit() },
            onQuit: { [weak self] in self?.quit() }
        )
        hotKeys = HotKeyManager()
        hotKeys.onPanel = { [weak self] in self?.spotlight.toggle() }
        hotKeys.onCreator = { [weak self] in self?.spotlight.show(tab: .create) }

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
            do {
                try await daemon.startIfNeeded()
                events.updateSocketPath(daemon.client.configuration.socketPath)
                events.start()
                await viewModel.bootstrap()
                await applyPreferences()
                await maybeOpenWizard()
                if ProcessInfo.processInfo.environment["QUICKBAR_AUTO_SHOW"] == "1" {
                    spotlight.show(tab: .tools)
                }
            } catch {
                statusItem.setTooltip("Daemon: \(error.localizedDescription)")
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
        openSettings()
    }

    @objc func checkUpdatesMenu(_ sender: Any?) {
        checkForUpdates()
    }

    @objc func fullQuitMenu(_ sender: Any?) {
        fullQuit()
    }

    @objc func quitMenu(_ sender: Any?) {
        quit()
    }

    private func currentVersion() -> String {
        (Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String) ?? "0.5.0"
    }

    private static func compareVersions(_ a: String, _ b: String) -> ComparisonResult {
        let pa = a.split(separator: ".").map { Int($0) ?? 0 }
        let pb = b.split(separator: ".").map { Int($0) ?? 0 }
        let n = max(pa.count, pb.count)
        for i in 0..<n {
            let va = i < pa.count ? pa[i] : 0
            let vb = i < pb.count ? pb[i] : 0
            if va != vb { return va < vb ? .orderedAscending : .orderedDescending }
        }
        return .orderedSame
    }

    private func checkForUpdates() {
        let current = currentVersion()
        let url = URL(string: "https://github.com/amorwilliams/quickbar/releases/latest/download/latest.json")!
        let task = URLSession.shared.dataTask(with: url) { data, _, error in
            DispatchQueue.main.async {
                if let error {
                    let alert = NSAlert()
                    alert.messageText = "检查更新失败"
                    alert.informativeText = error.localizedDescription
                    alert.runModal()
                    return
                }
                guard let data,
                      let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                      let latest = obj["version"] as? String
                else {
                    let alert = NSAlert()
                    alert.messageText = "检查更新失败"
                    alert.informativeText = "无法解析更新信息"
                    alert.runModal()
                    return
                }
                let alert = NSAlert()
                alert.messageText = "检查更新"
                if Self.compareVersions(latest, current) == .orderedDescending {
                    alert.informativeText = "发现新版本 v\(latest)（当前 v\(current)）。"
                    alert.addButton(withTitle: "打开下载页")
                    alert.addButton(withTitle: "稍后")
                    if alert.runModal() == .alertFirstButtonReturn,
                       let page = URL(string: "https://github.com/amorwilliams/quickbar/releases/latest") {
                        NSWorkspace.shared.open(page)
                    }
                } else {
                    alert.informativeText = "当前已是最新版本 v\(current)。"
                    alert.runModal()
                }
            }
        }
        task.resume()
    }

    private func openSettings() {
        settings.showSettings()
    }

    private func openWizard() {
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
                spotlight.applyTheme(theme)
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
        return menu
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
