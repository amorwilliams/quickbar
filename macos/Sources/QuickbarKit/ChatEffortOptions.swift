import Foundation

/// Effort levels offered in the chat header (mirrors the settings pickers).
public enum ChatEffortOptions {
    public static let all = ["default", "low", "medium", "high", "xhigh"]

    /// Map a Quickbar effort label to Pi's `--thinking` level.
    public static func piThinkingLevel(_ effort: String) -> String {
        switch effort.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "off", "none", "minimal": return "off"
        case "low": return "low"
        case "medium": return "medium"
        case "high", "xhigh", "max": return "high"
        default: return "off"
        }
    }
}
