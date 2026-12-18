import AppKit
import QuickbarKit
import SwiftUI

/// Forces AppKit overlay (floating) scrollers so scrollbar show/hide does not
/// change the content width and shove right-aligned controls sideways.
struct SettingsOverlayScrollConfigurator: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView {
        let view = NSView(frame: .zero)
        view.isHidden = true
        DispatchQueue.main.async { Self.apply(from: view) }
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {
        DispatchQueue.main.async { Self.apply(from: nsView) }
    }

    private static func apply(from view: NSView) {
        var current: NSView? = view
        while let node = current {
            if let scroll = node as? NSScrollView {
                scroll.scrollerStyle = .overlay
                scroll.autohidesScrollers = true
                scroll.scrollerKnobStyle = .light
                return
            }
            current = node.superview
        }
    }
}

struct SettingsIconTile: View {
    let systemName: String
    var style: SettingsIconStyle = .blue
    var size: CGFloat = 28
    var symbolSize: CGFloat = 13

    var body: some View {
        Image(systemName: systemName)
            .font(.system(size: symbolSize, weight: .semibold))
            .foregroundStyle(.white)
            .frame(width: size, height: size)
            .background(style.gradient)
            .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerIcon, style: .continuous))
    }
}

struct SettingsCard<Content: View>: View {
    @Environment(\.colorScheme) private var colorScheme
    @ViewBuilder var content: () -> Content

    var body: some View {
        VStack(spacing: 0) {
            content()
        }
        .background(SettingsTheme.cardBackground(for: colorScheme))
        .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerCard, style: .continuous))
    }
}

struct SettingsRowDivider: View {
    var body: some View {
        Rectangle()
            .fill(SettingsTheme.divider)
            .frame(height: 1)
            .padding(.leading, 44)
    }
}

struct SettingsSection<Content: View>: View {
    let title: String
    var footnote: String? = nil
    @ViewBuilder var content: () -> Content

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
                if let footnote, !footnote.isEmpty {
                    Text(footnote)
                        .font(.system(size: 11))
                        .foregroundStyle(SettingsTheme.secondaryLabel.opacity(0.85))
                }
            }
            .padding(.horizontal, 4)
            SettingsCard(content: content)
        }
    }
}

struct SettingsRow<Trailing: View>: View {
    let icon: String
    var style: SettingsIconStyle = .blue
    let title: String
    var subtitle: String? = nil
    var showDivider: Bool = true
    @ViewBuilder var trailing: () -> Trailing

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .center, spacing: 12) {
                SettingsIconTile(systemName: icon, style: style)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: 13, weight: .medium))
                    if let subtitle, !subtitle.isEmpty {
                        Text(subtitle)
                            .font(.system(size: 11))
                            .foregroundStyle(SettingsTheme.secondaryLabel)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 8)
                trailing()
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 8)
            .frame(minHeight: SettingsTheme.rowMinHeight)
            if showDivider {
                SettingsRowDivider()
            }
        }
    }
}

struct SettingsToggleRow: View {
    let icon: String
    var style: SettingsIconStyle = .blue
    let title: String
    var subtitle: String? = nil
    @Binding var isOn: Bool
    var showDivider: Bool = true

    var body: some View {
        SettingsRow(icon: icon, style: style, title: title, subtitle: subtitle, showDivider: showDivider) {
            Toggle("", isOn: $isOn)
                .toggleStyle(.switch)
                .labelsHidden()
                .tint(SettingsTheme.switchTint)
        }
    }
}

struct SettingsActionRow: View {
    let icon: String
    var style: SettingsIconStyle = .blue
    let title: String
    var subtitle: String? = nil
    let actionTitle: String
    var actionDisabled: Bool = false
    var destructive: Bool = false
    var showDivider: Bool = true
    var action: () -> Void

    var body: some View {
        SettingsRow(icon: icon, style: style, title: title, subtitle: subtitle, showDivider: showDivider) {
            Button(actionTitle, action: action)
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(actionDisabled)
                .foregroundStyle(destructive ? Color.red : Color.primary)
        }
    }
}

struct SettingsValueRow: View {
    let icon: String
    var style: SettingsIconStyle = .blue
    let title: String
    var subtitle: String? = nil
    let value: String
    var showChevron: Bool = false
    var showDivider: Bool = true

    var body: some View {
        SettingsRow(icon: icon, style: style, title: title, subtitle: subtitle, showDivider: showDivider) {
            HStack(spacing: 4) {
                Text(value)
                    .font(.system(size: 13))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
                if showChevron {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(SettingsTheme.secondaryLabel.opacity(0.7))
                }
            }
        }
    }
}

struct SettingsPathRow: View {
    let icon: String
    var style: SettingsIconStyle = .teal
    let title: String
    var source: String? = nil
    let path: String
    var pickTitle: String = "选择…"
    var clearTitle: String = "清除"
    var showClear: Bool = true
    var openTitle: String? = nil
    var showDivider: Bool = true
    var onPick: (() -> Void)? = nil
    var onClear: (() -> Void)? = nil
    var onOpen: (() -> Void)? = nil

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .center, spacing: 12) {
                SettingsIconTile(systemName: icon, style: style)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: 13, weight: .medium))
                    if let source, !source.isEmpty {
                        Text(source)
                            .font(.system(size: 11))
                            .foregroundStyle(SettingsTheme.secondaryLabel)
                    }
                    Text(path)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                Spacer(minLength: 8)
                HStack(spacing: 6) {
                    if let onOpen, let openTitle {
                        Button(openTitle, action: onOpen)
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                    }
                    if let onPick {
                        Button(pickTitle, action: onPick)
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                    }
                    if showClear, let onClear {
                        Button(clearTitle, action: onClear)
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .frame(minHeight: SettingsTheme.rowMinHeight)
            if showDivider {
                SettingsRowDivider()
            }
        }
    }
}

struct SettingsKeycap: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.system(size: 12, weight: .medium, design: .monospaced))
            .padding(.horizontal, 8)
            .padding(.vertical, 4)
            .background(Color.primary.opacity(0.08))
            .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .strokeBorder(Color.primary.opacity(0.12), lineWidth: 1)
            )
    }
}

struct SettingsSecondaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 12, weight: .medium))
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(Color.primary.opacity(configuration.isPressed ? 0.12 : 0.08))
            .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerButton, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: SettingsTheme.cornerButton, style: .continuous)
                    .strokeBorder(Color.primary.opacity(0.12), lineWidth: 1)
            )
    }
}

struct SettingsPrimaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 12, weight: .semibold))
            .foregroundStyle(.white)
            .padding(.horizontal, 14)
            .padding(.vertical, 7)
            .background(Color.accentColor.opacity(configuration.isPressed ? 0.85 : 1))
            .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerButton, style: .continuous))
    }
}

struct SettingsTextField: View {
    let title: String
    @Binding var text: String
    var placeholder: String = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(SettingsTheme.secondaryLabel)
            TextField(placeholder.isEmpty ? title : placeholder, text: $text)
                .textFieldStyle(.plain)
                .font(.system(size: 13))
                .padding(.horizontal, 10)
                .padding(.vertical, 8)
                .background(Color.primary.opacity(0.06))
                .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerInput, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: SettingsTheme.cornerInput, style: .continuous)
                        .strokeBorder(Color.primary.opacity(0.12), lineWidth: 1)
                )
        }
    }
}

struct SettingsPullProgressRow: View {
    let progress: SettingsLogic.PullProgressSnapshot

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(progress.statusLabel)
                .font(.system(size: 12))
                .foregroundStyle(SettingsTheme.secondaryLabel)
                .lineLimit(1)
            if let fraction = progress.fraction {
                ProgressView(value: fraction)
                    .progressViewStyle(.linear)
            } else {
                ProgressView()
                    .progressViewStyle(.linear)
            }
        }
    }
}

struct SettingsMonoBlock: View {
    let text: String
    var maxHeight: CGFloat = 140
    var isError: Bool = false
    /// When true, show only a capped tail so huge pull logs cannot freeze SwiftUI.
    var compactLog: Bool = false

    private var displayText: String {
        if text.isEmpty { return "—" }
        if compactLog {
            return SettingsLogic.displayPullLog(text)
        }
        return text
    }

    var body: some View {
        ScrollView {
            // Full textSelection on huge pull logs stalls AppKit layout; disable for compact logs.
            if compactLog {
                Text(displayText)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(isError ? Color.red : SettingsTheme.secondaryLabel)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .textSelection(.disabled)
            } else {
                Text(displayText)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(isError ? Color.red : SettingsTheme.secondaryLabel)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .textSelection(.enabled)
            }
        }
        .frame(maxHeight: maxHeight)
        .padding(10)
        .background(Color.primary.opacity(0.05))
        .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerInput, style: .continuous))
    }
}

struct SettingsStatusDot: View {
    let ok: Bool

    var body: some View {
        Image(systemName: ok ? "checkmark.circle.fill" : "xmark.circle.fill")
            .foregroundStyle(ok ? Color.green : Color.secondary)
            .font(.system(size: 16))
    }
}
