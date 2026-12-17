import AppKit
import Foundation
import QuickbarKit
import SwiftUI

@MainActor
final class WizardViewModel: ObservableObject {
    let client: IPCClient

    @Published var stepIndex = 0
    @Published var status: WizardStatus?
    @Published var busy = false
    @Published var busyLabel = ""
    @Published var note = ""
    @Published var noteError = false
    @Published var installOutput = ""
    @Published var cliStatus = CLIInstaller.status()
    @Published var cliBusy = false

    var onFinished: (() -> Void)?

    init(client: IPCClient) {
        self.client = client
    }

    var step: WizardStepId {
        WizardStepId.ordered[SettingsLogic.clampWizardStep(stepIndex)]
    }

    func setNote(_ msg: String, error: Bool = false) {
        note = msg
        noteError = error
    }

    func boot() async {
        await refresh()
    }

    func refresh() async {
        cliStatus = CLIInstaller.status()
        do {
            status = try await client.getWizardStatus()
            setNote("已刷新检测结果")
        } catch {
            setNote("检测失败：\(error.localizedDescription)", error: true)
        }
    }

    func go(_ delta: Int) {
        stepIndex = SettingsLogic.clampWizardStep(stepIndex + delta)
        installOutput = ""
        setNote("")
    }

    func goTo(_ id: WizardStepId) {
        stepIndex = SettingsLogic.wizardStepIndex(for: id)
        installOutput = ""
    }

    func install(_ package: String) async {
        guard !busy else { return }
        busy = true
        busyLabel = "正在安装 \(package)…"
        installOutput = ""
        setNote(busyLabel)
        defer {
            busy = false
            busyLabel = ""
        }
        do {
            let result = try await client.depsInstall(package: package)
            installOutput = result.outputTail
            await refresh()
            setNote(result.message.isEmpty ? (result.ok ? "安装成功" : "安装失败") : result.message, error: !result.ok)
        } catch {
            setNote("安装失败：\(error.localizedDescription)", error: true)
        }
    }

    func installCLI() async {
        guard !cliBusy else { return }
        cliBusy = true
        defer { cliBusy = false }
        setNote("正在安装命令行工具…")
        let result = CLIInstaller.install()
        cliStatus = result.status
        setNote(result.message, error: !result.ok)
    }

    func pickModels() async {
        guard let url = await pickDirectory(title: "选择 Splash 模型目录") else {
            setNote("已取消")
            return
        }
        do {
            _ = try await client.splashConfigSet(modelsRoot: url.path)
            await refresh()
            let count = status?.modelsCount ?? 0
            setNote("已保存模型目录，扫描到 \(count) 个模型")
        } catch {
            setNote("选择失败：\(error.localizedDescription)", error: true)
        }
    }

    func pickDraft() async {
        guard let url = await pickDirectory(title: "选择 Splash draft 目录") else {
            setNote("已取消")
            return
        }
        do {
            _ = try await client.splashConfigSet(draftRoot: url.path)
            await refresh()
            setNote("已保存 draft 目录")
        } catch {
            setNote("选择失败：\(error.localizedDescription)", error: true)
        }
    }

    func configurePi() async {
        guard !busy else { return }
        busy = true
        setNote("正在配置 Pi…")
        defer { busy = false }
        do {
            let result = try await client.configurePi()
            await refresh()
            setNote(result.message, error: !result.ok)
        } catch {
            setNote("配置失败：\(error.localizedDescription)", error: true)
        }
    }

    func finish(markCompleted: Bool = true) async {
        do {
            if markCompleted {
                status = try await client.setWizardCompleted(true)
            }
            onFinished?()
        } catch {
            setNote("关闭失败：\(error.localizedDescription)", error: true)
        }
    }

    private func pickDirectory(title: String) async -> URL? {
        await withCheckedContinuation { cont in
            let panel = NSOpenPanel()
            panel.canChooseFiles = false
            panel.canChooseDirectories = true
            panel.allowsMultipleSelection = false
            panel.message = title
            panel.prompt = "选择"
            cont.resume(returning: panel.runModal() == .OK ? panel.url : nil)
        }
    }
}
