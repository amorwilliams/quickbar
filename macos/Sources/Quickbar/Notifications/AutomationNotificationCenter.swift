import AppKit
import Foundation
import QuickbarKit
import UserNotifications

/// Posts clickable local notifications when a `resultsTo=notification` run finishes.
@MainActor
final class AutomationNotificationCenter: NSObject, UNUserNotificationCenterDelegate {
    private let client: IPCClient
    private let deduper = AutomationNotificationDeduper()
    private var authorizationDenied = false
    var onOpenRun: ((AutomationNotificationClickTarget) -> Void)?
    var onAuthorizationDenied: (() -> Void)?

    init(client: IPCClient) {
        self.client = client
        super.init()
        UNUserNotificationCenter.current().delegate = self
    }

    var isAuthorizationDenied: Bool { authorizationDenied }

    func refreshAuthorizationStatus() {
        UNUserNotificationCenter.current().getNotificationSettings { [weak self] settings in
            let denied = settings.authorizationStatus == .denied
            DispatchQueue.main.async {
                self?.authorizationDenied = denied
                if denied {
                    self?.onAuthorizationDenied?()
                }
            }
        }
    }

    func handleEvent(_ frame: EventFrame) {
        guard frame.event == AutomationNotificationLogic.eventName else { return }
        let payload = frame.payload?.value as? [String: Any]
        guard let parsed = AutomationNotificationLogic.parseFinishedEvent(payload: payload) else {
            return
        }
        Task { await considerFinishedRun(parsed) }
    }

    private func considerFinishedRun(
        _ parsed: (runId: String, automationId: String, status: String)
    ) async {
        if deduper.alreadyPosted(runId: parsed.runId) { return }
        let kind = AutomationRunStatusKind.from(status: parsed.status)
        guard kind == .succeeded || kind == .failed else { return }

        let automation: AutomationView
        do {
            automation = try await client.call(
                "automation_show",
                params: ["id": parsed.automationId],
                as: AutomationView.self
            )
        } catch {
            return
        }

        guard AutomationNotificationLogic.shouldPost(
            resultsTo: automation.resultsTo,
            status: parsed.status,
            alreadyPosted: false
        ) else { return }

        let run: AutomationRunView
        do {
            let runs: [AutomationRunView] = try await client.call(
                "automation_runs",
                params: ["id": parsed.automationId, "limit": 30],
                as: [AutomationRunView].self
            )
            guard let match = runs.first(where: { $0.runId == parsed.runId }) else { return }
            run = match
        } catch {
            return
        }

        guard deduper.record(runId: parsed.runId) else { return }
        let content = AutomationNotificationLogic.content(
            automationName: automation.name,
            run: run
        )
        dumpRequest(content, posted: false, denied: authorizationDenied, pending: true)
        await post(content)
    }

    private func post(_ content: AutomationNotificationContent) async {
        let allowed = await ensureAuthorization()
        dumpRequest(content, posted: allowed, denied: !allowed)
        guard allowed else { return }

        let notification = UNMutableNotificationContent()
        notification.title = content.title
        notification.body = content.body
        notification.sound = .default
        notification.userInfo = content.userInfo
        let request = UNNotificationRequest(
            identifier: AutomationNotificationLogic.notificationIdentifier(runId: content.runId),
            content: notification,
            trigger: nil
        )
        do {
            try await UNUserNotificationCenter.current().add(request)
        } catch {
            dumpRequest(content, posted: false, denied: authorizationDenied, error: error.localizedDescription)
        }
    }

    private func ensureAuthorization() async -> Bool {
        let center = UNUserNotificationCenter.current()
        let settings = await center.notificationSettings()
        switch settings.authorizationStatus {
        case .authorized, .provisional, .ephemeral:
            authorizationDenied = false
            return true
        case .denied:
            markDenied()
            return false
        case .notDetermined:
            do {
                let granted = try await center.requestAuthorization(options: [.alert, .sound, .badge])
                if granted {
                    authorizationDenied = false
                    return true
                }
                markDenied()
                return false
            } catch {
                markDenied()
                return false
            }
        @unknown default:
            return false
        }
    }

    private func markDenied() {
        authorizationDenied = true
        onAuthorizationDenied?()
    }

    private func dumpRequest(
        _ content: AutomationNotificationContent,
        posted: Bool,
        denied: Bool,
        pending: Bool = false,
        error: String? = nil
    ) {
        var object: [String: Any] = [
            "title": content.title,
            "body": content.body,
            "automationId": content.automationId,
            "runId": content.runId,
            "userInfo": content.userInfo,
            "identifier": AutomationNotificationLogic.notificationIdentifier(runId: content.runId),
            "posted": posted,
            "pendingAuthorization": pending,
            "authorizationDenied": denied,
        ]
        if let error { object["error"] = error }
        PolishEvidenceDump.writeJSON("last-notification.json", object: object)
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        completionHandler([.banner, .sound])
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        let info = response.notification.request.content.userInfo
        let target = AutomationNotificationLogic.clickTarget(userInfo: info)
        DispatchQueue.main.async { [weak self] in
            if let target {
                self?.onOpenRun?(target)
            }
            completionHandler()
        }
    }
}
