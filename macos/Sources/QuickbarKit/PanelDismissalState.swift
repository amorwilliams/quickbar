import Foundation

/// Dismissible surfaces in the Spotlight window.
public enum SpotlightPanelKind: String, Hashable, CaseIterable, Sendable {
    case automationChatHint
    case automationDraft
    case automationRunsDetail
    case toolsSelectionHint
    case chatErrorBanner
    case createErrorBanner
    case chatSuggestedActions
}

/// Sticky dismissal for Spotlight panels/strips/banners.
///
/// Rule: after the user closes a surface, tab switching, window re-open,
/// `refresh()`, re-layout, or a background list refresh must not bring it
/// back. Only a genuinely new event (new event id) may show it again.
public struct PanelDismissalState: Equatable, Sendable {
    /// Kind → set of dismissed event ids.
    private var dismissedEvents: [SpotlightPanelKind: Set<String>] = [:]

    public init() {}

    public init(dismissedEvents: [SpotlightPanelKind: Set<String>]) {
        self.dismissedEvents = dismissedEvents
    }

    /// Record that the user closed this surface for the given event.
    public mutating func dismiss(_ kind: SpotlightPanelKind, eventId: String) {
        let id = Self.normalize(eventId)
        guard !id.isEmpty else { return }
        var set = dismissedEvents[kind] ?? []
        set.insert(id)
        dismissedEvents[kind] = set
    }

    /// Whether the surface should be shown for this event id.
    /// Returns `false` when there is no event (nothing to show) or the event was dismissed.
    public func isVisible(kind: SpotlightPanelKind, eventId: String?) -> Bool {
        guard let raw = eventId else { return false }
        let id = Self.normalize(raw)
        guard !id.isEmpty else { return false }
        return !(dismissedEvents[kind]?.contains(id) ?? false)
    }

    /// Whether this exact event was dismissed (and would stay hidden).
    public func isDismissed(kind: SpotlightPanelKind, eventId: String) -> Bool {
        let id = Self.normalize(eventId)
        guard !id.isEmpty else { return false }
        return dismissedEvents[kind]?.contains(id) ?? false
    }

    /// Drop sticky dismissal for a kind (e.g. error resolved, user re-opens runs).
    public mutating func clear(_ kind: SpotlightPanelKind) {
        dismissedEvents.removeValue(forKey: kind)
    }

    /// Drop one event while keeping others for the same kind.
    public mutating func clear(kind: SpotlightPanelKind, eventId: String) {
        let id = Self.normalize(eventId)
        guard var set = dismissedEvents[kind] else { return }
        set.remove(id)
        if set.isEmpty {
            dismissedEvents.removeValue(forKey: kind)
        } else {
            dismissedEvents[kind] = set
        }
    }

    /// Clear every surface (full session reset).
    public mutating func reset() {
        dismissedEvents.removeAll()
    }

    public var dismissedKinds: Set<SpotlightPanelKind> {
        Set(dismissedEvents.keys)
    }

    // MARK: - Event id helpers

    public static func automationHintEventId(generation: UInt64, message: String) -> String {
        "hint:\(generation):\(normalize(message))"
    }

    public static func automationDraftEventId(
        editingId: String?,
        name: String,
        prompt: String
    ) -> String {
        let id = editingId?.trimmingCharacters(in: .whitespacesAndNewlines) ?? "new"
        return "draft:\(id):\(normalize(name)):\(normalize(prompt).hashValue)"
    }

    public static func automationRunsEventId(_ automationId: String) -> String {
        "runs:\(normalize(automationId))"
    }

    /// Leaving the automation tab with the runs/log panel open should sticky-dismiss it
    /// so returning to automation does not revive the panel until the user opens 日志 again.
    public static func shouldStickyDismissRunsDetailOnTabChange(
        fromAutomation: Bool,
        toAutomation: Bool,
        openRunsDetailId: String?
    ) -> Bool {
        guard fromAutomation, !toAutomation else { return false }
        guard let id = openRunsDetailId?.trimmingCharacters(in: .whitespacesAndNewlines), !id.isEmpty else {
            return false
        }
        return true
    }

    /// Sticky-dismiss the open runs/log panel. Returns `nil` open id after dismiss.
    /// No-op (returns the same open id) when the policy says not to dismiss.
    public static func applyRunsDetailDismissOnTabChange(
        fromAutomation: Bool,
        toAutomation: Bool,
        openRunsDetailId: String?,
        state: inout PanelDismissalState
    ) -> String? {
        guard shouldStickyDismissRunsDetailOnTabChange(
            fromAutomation: fromAutomation,
            toAutomation: toAutomation,
            openRunsDetailId: openRunsDetailId
        ), let id = openRunsDetailId else {
            return openRunsDetailId
        }
        state.dismiss(.automationRunsDetail, eventId: automationRunsEventId(id))
        return nil
    }

    public static func toolsHintEventId(query: String, mode: String) -> String {
        "tools:\(normalize(query))|\(normalize(mode))"
    }

    public static func chatErrorEventId(title: String, detail: String?) -> String {
        "chat-error:\(normalize(title)):\(normalize(detail ?? ""))"
    }

    public static func createErrorEventId(_ message: String) -> String {
        "create-error:\(normalize(message))"
    }

    public static func chatSuggestionEventId(messageId: String) -> String {
        "suggest:\(normalize(messageId))"
    }

    private static func normalize(_ value: String) -> String {
        value.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
