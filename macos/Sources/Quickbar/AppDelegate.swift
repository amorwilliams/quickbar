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
            onToggle: { [weak self] in self?.spotlight.toggle() },
            onSettings: { [weak self] in self?.openSettings() },
            onWizard: { [weak self] in self?.openWizard() },
            onReload: { [weak self] in Task { try? await self?.viewModel.reloadTools() } },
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
            } catch {
                statusItem.setTooltip("Daemon: \(error.localizedDescription)")
            }
        }
    }

    func applicationWillTerminate(_ notification: Notification) {
        events?.stop()
        hotKeys?.unregisterAll()
        Task {
            await daemon?.stop()
        }
    }

    @objc func openSettingsMenu(_ sender: Any?) {
        openSettings()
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
            // Keep defaults.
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
        appMenu.addItem(withTitle: "设置…", action: #selector(openSettingsMenu(_:)), keyEquivalent: ",")
        appMenu.addItem(NSMenuItem.separator())
        appMenu.addItem(withTitle: "退出 Quickbar", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        return menu
    }

    private func quit() {
        events?.stop()
        hotKeys?.unregisterAll()
        Task {
            await daemon.stop()
            await MainActor.run {
                NSApp.terminate(nil)
            }
        }
    }
}
