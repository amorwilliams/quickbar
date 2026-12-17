import AppKit
import Carbon
import SwiftUI

/// Captures the next key-down into a Tauri-style accelerator string.
struct ShortcutRecorderView: NSViewRepresentable {
    var onCapture: (String) -> Void
    var onCancel: () -> Void

    func makeNSView(context: Context) -> RecorderNSView {
        let view = RecorderNSView()
        view.onCapture = onCapture
        view.onCancel = onCancel
        DispatchQueue.main.async {
            view.window?.makeFirstResponder(view)
        }
        return view
    }

    func updateNSView(_ nsView: RecorderNSView, context: Context) {
        nsView.onCapture = onCapture
        nsView.onCancel = onCancel
    }

    final class RecorderNSView: NSView {
        var onCapture: ((String) -> Void)?
        var onCancel: (() -> Void)?

        override var acceptsFirstResponder: Bool { true }

        override func keyDown(with event: NSEvent) {
            if event.keyCode == UInt16(kVK_Escape) {
                onCancel?()
                return
            }
            // Ignore pure modifier presses.
            let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
            if event.keyCode == UInt16(kVK_Shift)
                || event.keyCode == UInt16(kVK_Control)
                || event.keyCode == UInt16(kVK_Option)
                || event.keyCode == UInt16(kVK_Command)
            {
                return
            }
            guard let accel = Self.accelerator(from: event, flags: flags) else {
                onCancel?()
                return
            }
            onCapture?(accel)
        }

        private static func accelerator(from event: NSEvent, flags: NSEvent.ModifierFlags) -> String? {
            var parts: [String] = []
            if flags.contains(.command) { parts.append("CommandOrControl") }
            if flags.contains(.control) && !flags.contains(.command) { parts.append("Control") }
            if flags.contains(.option) { parts.append("Alt") }
            if flags.contains(.shift) { parts.append("Shift") }
            guard let key = keyName(for: event) else { return nil }
            parts.append(key)
            return parts.joined(separator: "+")
        }

        private static func keyName(for event: NSEvent) -> String? {
            switch Int(event.keyCode) {
            case kVK_Space: return "Space"
            case kVK_Return: return "Enter"
            case kVK_Tab: return "Tab"
            case kVK_Delete: return "Backspace"
            case kVK_ForwardDelete: return "Delete"
            case kVK_Escape: return "Esc"
            case kVK_LeftArrow: return "Left"
            case kVK_RightArrow: return "Right"
            case kVK_UpArrow: return "Up"
            case kVK_DownArrow: return "Down"
            case kVK_F1: return "F1"
            case kVK_F2: return "F2"
            case kVK_F3: return "F3"
            case kVK_F4: return "F4"
            case kVK_F5: return "F5"
            case kVK_F6: return "F6"
            case kVK_F7: return "F7"
            case kVK_F8: return "F8"
            case kVK_F9: return "F9"
            case kVK_F10: return "F10"
            case kVK_F11: return "F11"
            case kVK_F12: return "F12"
            default:
                guard let chars = event.charactersIgnoringModifiers?.uppercased(),
                      let ch = chars.first,
                      ch.isLetter || ch.isNumber
                else { return nil }
                return String(ch)
            }
        }
    }
}
