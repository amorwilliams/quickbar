import AppKit
import Foundation
import QuickbarKit

final class QuickbarUpdateController {
    typealias CleanupHandler = () async -> Int32?

    private let updater: QuickbarUpdater
    private weak var settings: SettingsViewModel?
    private var busy = false

    var prepareForInstall: CleanupHandler?

    init(
        updater: QuickbarUpdater = QuickbarUpdater(),
        settings: SettingsViewModel? = nil
    ) {
        self.updater = updater
        self.settings = settings
    }

    @MainActor
    func attach(settings: SettingsViewModel) {
        self.settings = settings
        settings.onCheckUpdates = { [weak self] in
            self?.checkForUpdates(interactive: true)
        }
    }

    func checkForUpdates(interactive: Bool) {
        Task { @MainActor in
            guard !self.busy else { return }
            self.busy = true
            self.publishStatus("正在检查更新…", error: false)
            self.settings?.updateBusy = true
            defer {
                self.busy = false
                self.settings?.updateBusy = false
            }
            do {
                let result = try await self.updater.check()
                switch result {
                case .upToDate(let current):
                    self.publishStatus("当前已是最新版本 v\(current)", error: false)
                    if interactive {
                        let alert = NSAlert()
                        alert.messageText = "检查更新"
                        alert.informativeText = "当前已是最新版本 v\(current)。"
                        alert.runModal()
                    }
                case .available(let info):
                    self.publishStatus("发现新版本 v\(info.version)", error: false)
                    guard interactive else { return }
                    let alert = NSAlert()
                    alert.messageText = "发现新版本 v\(info.version)"
                    let notes = info.notes?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                    alert.informativeText = notes.isEmpty
                        ? "当前 v\(info.currentVersion)。是否下载并安装？"
                        : "\(notes)\n\n当前 v\(info.currentVersion)。是否下载并安装？"
                    alert.addButton(withTitle: "立即安装")
                    alert.addButton(withTitle: "稍后")
                    guard alert.runModal() == .alertFirstButtonReturn else {
                        self.publishStatus("", error: false)
                        return
                    }
                    await self.downloadAndInstall(info)
                }
            } catch let error as QuickbarUpdateError {
                self.handleError(error, interactive: interactive)
            } catch {
                self.handleError(.network(error.localizedDescription), interactive: interactive)
            }
        }
    }

    @MainActor
    private func downloadAndInstall(_ info: UpdateInfo) async {
        publishStatus("正在下载 v\(info.version)…", error: false)
        settings?.updateBusy = true
        do {
            let prepared = try await updater.downloadAndPrepare(info)
            publishStatus("下载完成，准备安装…", error: false)

            let confirm = NSAlert()
            confirm.messageText = "确认安装 v\(info.version)？"
            confirm.informativeText = "Quickbar 将退出并替换当前应用，然后自动重启。同目录会保留一份隐藏备份；失败时自动回滚。"
            confirm.addButton(withTitle: "安装并重启")
            confirm.addButton(withTitle: "取消")
            guard confirm.runModal() == .alertFirstButtonReturn else {
                try? FileManager.default.removeItem(at: prepared.workDirectory)
                publishStatus("已取消安装", error: false)
                return
            }

            let appURL = Bundle.main.bundleURL
            _ = try UpdateInstaller.validateInstallTarget(appURL)

            let daemonPID = await prepareForInstall?()
            let logURL = UpdateInstaller.defaultLogURL()
            try UpdateInstaller.install(
                .init(
                    prepared: prepared,
                    currentAppURL: appURL,
                    appPID: ProcessInfo.processInfo.processIdentifier,
                    daemonPID: daemonPID,
                    logURL: logURL
                )
            )
            publishStatus("正在安装并重启…", error: false)
            NSApp.terminate(nil)
        } catch let error as QuickbarUpdateError {
            handleError(error, interactive: true)
        } catch {
            handleError(.helperFailed(error.localizedDescription), interactive: true)
        }
    }

    @MainActor
    private func handleError(_ error: QuickbarUpdateError, interactive: Bool) {
        let message = error.chineseMessage
        publishStatus(message, error: true)
        guard interactive else { return }
        let alert = NSAlert()
        alert.messageText = "更新失败"
        alert.informativeText = message
        switch error {
        case .unsupportedManifest, .permissionDenied, .translocated:
            alert.addButton(withTitle: "打开下载页")
            alert.addButton(withTitle: "关闭")
            if alert.runModal() == .alertFirstButtonReturn,
               let page = URL(string: "https://github.com/amorwilliams/quickbar/releases/latest") {
                NSWorkspace.shared.open(page)
            }
        default:
            alert.runModal()
        }
    }

    @MainActor
    private func publishStatus(_ text: String, error: Bool) {
        settings?.updateStatus = text
        settings?.updateStatusError = error
        settings?.setStatus(text, error: error)
    }
}
