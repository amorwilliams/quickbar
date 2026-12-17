import AppKit
import QuickbarKit

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var statusItem: StatusItemController!
    private var hotKeys: HotKeyManager!
    private var daemon: DaemonController!
    private var events: EventStream!
    private var spotlight: SpotlightPanelController!
    private var viewModel: SpotlightViewModel!

    func applicationDidFinishLaunching(_ notification: Notification) {
        signal(SIGPIPE, SIG_IGN)

        let dataDir = ProcessInfo.processInfo.environment["QUICKBAR_DATA"]
        daemon = DaemonController(configuration: .init(dataDir: dataDir))
        viewModel = SpotlightViewModel(client: daemon.client)
        spotlight = SpotlightPanelController(viewModel: viewModel)
        statusItem = StatusItemController(
            onToggle: { [weak self] in self?.spotlight.toggle() },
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
            }
        }
        events.onReconnect { [weak self] in
            DispatchQueue.main.async {
                Task { await self?.viewModel.refreshAll() }
            }
        }

        Task { @MainActor in
            do {
                try await daemon.startIfNeeded()
                events.updateSocketPath(daemon.client.configuration.socketPath)
                events.start()
                await viewModel.bootstrap()
                await applyPreferences()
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
