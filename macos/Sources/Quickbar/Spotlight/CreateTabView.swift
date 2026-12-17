import AppKit
import QuickbarKit

@MainActor
final class CreateTabView: NSView {
    private let promptField = NSTextView()
    private let promptBox = NSView()
    private let promptScroll = NSScrollView()
    private let providerLabel = NSTextField(labelWithString: "")
    private let chatScroll = NSScrollView()
    private let chatStack = NSStackView()
    private let relatedStack = NSStackView()
    private let errorLabel = NSTextField(labelWithString: "")
    private let previewLabel = NSTextField(wrappingLabelWithString: "")
    private let buttonRow = NSStackView()

    private let startButton = NSButton(title: "生成", target: nil, action: nil)
    private let cancelButton = NSButton(title: "取消", target: nil, action: nil)
    private let retryButton = NSButton(title: "重试", target: nil, action: nil)
    private let testButton = NSButton(title: "测试", target: nil, action: nil)
    private let installButton = NSButton(title: "安装", target: nil, action: nil)
    private let discardButton = NSButton(title: "丢弃", target: nil, action: nil)

    var onPromptChange: ((String) -> Void)?
    var onSubmit: (() -> Void)?
    var onCancel: (() -> Void)?
    var onRetry: (() -> Void)?
    var onTest: (() -> Void)?
    var onInstall: (() -> Void)?
    var onDiscard: (() -> Void)?
    var onJumpTool: ((String) -> Void)?
    var onEscape: (() -> Void)?

    private var relatedTools: [RelatedToolContext] = []

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        setup()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func render(prompt: String, providers: [ProviderStatus], providerId: String,
                draft: CreatorDraftView?, lines: [CreatorChatLine],
                error: String?, busy: Bool) {
        if promptField.string != prompt {
            promptField.string = prompt
        }
        let provider = providers.first(where: { $0.id == providerId })
        providerLabel.stringValue = provider?.pillText ?? "Pi"
        errorLabel.stringValue = error ?? draft?.error ?? ""
        errorLabel.isHidden = errorLabel.stringValue.isEmpty

        chatStack.arrangedSubviews.forEach { $0.removeFromSuperview() }
        for line in lines.suffix(40) {
            let label = NSTextField(wrappingLabelWithString: line.text)
            label.font = NSFont.systemFont(ofSize: 12)
            switch line.role {
            case .assistant: label.textColor = .labelColor
            case .system: label.textColor = .secondaryLabelColor
            case .error: label.textColor = .systemRed
            }
            chatStack.addArrangedSubview(label)
        }

        relatedTools = draft?.relatedTools ?? []
        relatedStack.arrangedSubviews.forEach { $0.removeFromSuperview() }
        for tool in relatedTools {
            let btn = NSButton(title: tool.name, target: self, action: #selector(relatedClicked(_:)))
            btn.bezelStyle = .inline
            btn.identifier = NSUserInterfaceItemIdentifier(tool.toolId)
            relatedStack.addArrangedSubview(btn)
        }
        relatedStack.isHidden = relatedTools.isEmpty

        if let preview = draft?.preview {
            var parts = ["\(preview.name) (\(preview.id))"]
            if let validate = draft?.validate {
                parts.append(validate.ok ? "校验通过" : "校验失败")
            }
            if let test = draft?.test {
                parts.append(test.ok ? "测试通过" : "测试失败: \(test.message)")
            }
            if let install = draft?.install, install.ok {
                parts.append("已安装到 \(install.path)")
            }
            previewLabel.stringValue = parts.joined(separator: " · ")
            previewLabel.isHidden = false
        } else {
            previewLabel.isHidden = true
        }

        let phase = CreatorChat.uiPhase(for: draft)
        promptScroll.isHidden = phase == .running
        startButton.isHidden = busy || phase == .running
        cancelButton.isHidden = !busy
        retryButton.isHidden = phase != .result || draft?.phase != .failed
        testButton.isHidden = phase != .result || draft?.phase != .ready
        installButton.isHidden = phase != .result || draft?.phase != .ready
        discardButton.isHidden = draft == nil || phase == .input
        startButton.isEnabled = !busy && !prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    private func setup() {
        providerLabel.font = NSFont.systemFont(ofSize: 11)
        providerLabel.textColor = .secondaryLabelColor
        providerLabel.translatesAutoresizingMaskIntoConstraints = false

        promptField.font = NSFont.systemFont(ofSize: 14)
        promptField.isRichText = false
        promptField.allowsUndo = true
        promptField.delegate = self
        promptScroll.documentView = promptField
        promptScroll.hasVerticalScroller = true
        promptScroll.autohidesScrollers = true
        promptBox.wantsLayer = true
        promptBox.layer?.cornerRadius = 10
        promptBox.layer?.borderWidth = 1
        promptBox.layer?.borderColor = NSColor.separatorColor.withAlphaComponent(0.35).cgColor
        promptBox.layer?.backgroundColor = NSColor.labelColor.withAlphaComponent(0.04).cgColor
        promptBox.translatesAutoresizingMaskIntoConstraints = false
        promptScroll.borderType = .noBorder
        promptScroll.drawsBackground = false
        promptField.drawsBackground = false
        promptField.backgroundColor = .clear
        promptField.textContainerInset = NSSize(width: 8, height: 6)
        promptScroll.translatesAutoresizingMaskIntoConstraints = false
        promptField.minSize = NSSize(width: 0, height: 0)
        promptField.maxSize = NSSize(width: 10_000, height: 10_000)
        promptField.isVerticallyResizable = true
        promptField.isHorizontallyResizable = false
        promptField.autoresizingMask = [.width]

        chatStack.orientation = .vertical
        chatStack.alignment = .leading
        chatStack.spacing = 4
        chatStack.translatesAutoresizingMaskIntoConstraints = false
        chatScroll.documentView = chatStack
        chatScroll.hasVerticalScroller = true
        chatScroll.autohidesScrollers = true
        chatScroll.drawsBackground = false
        chatScroll.borderType = .noBorder
        chatScroll.translatesAutoresizingMaskIntoConstraints = false

        relatedStack.orientation = .horizontal
        relatedStack.spacing = 6
        relatedStack.translatesAutoresizingMaskIntoConstraints = false

        errorLabel.textColor = .systemRed
        errorLabel.font = NSFont.systemFont(ofSize: 12)
        errorLabel.translatesAutoresizingMaskIntoConstraints = false

        previewLabel.font = NSFont.systemFont(ofSize: 12)
        previewLabel.textColor = .secondaryLabelColor
        previewLabel.translatesAutoresizingMaskIntoConstraints = false

        buttonRow.orientation = .horizontal
        buttonRow.spacing = 8
        buttonRow.translatesAutoresizingMaskIntoConstraints = false
        for btn in [startButton, cancelButton, retryButton, testButton, installButton, discardButton] {
            btn.bezelStyle = .rounded
            buttonRow.addArrangedSubview(btn)
        }
        startButton.target = self; startButton.action = #selector(startClicked)
        cancelButton.target = self; cancelButton.action = #selector(cancelClicked)
        retryButton.target = self; retryButton.action = #selector(retryClicked)
        testButton.target = self; testButton.action = #selector(testClicked)
        installButton.target = self; installButton.action = #selector(installClicked)
        discardButton.target = self; discardButton.action = #selector(discardClicked)

        addSubview(providerLabel)
        addSubview(promptBox)
        addSubview(promptScroll)
        addSubview(chatScroll)
        addSubview(relatedStack)
        addSubview(errorLabel)
        addSubview(previewLabel)
        addSubview(buttonRow)

        NSLayoutConstraint.activate([
            providerLabel.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 16),
            providerLabel.topAnchor.constraint(equalTo: topAnchor, constant: 4),

            promptScroll.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 18),
            promptScroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -18),
            promptScroll.topAnchor.constraint(equalTo: providerLabel.bottomAnchor, constant: 10),
            promptScroll.heightAnchor.constraint(equalToConstant: 72),

            promptBox.leadingAnchor.constraint(equalTo: promptScroll.leadingAnchor, constant: -6),
            promptBox.trailingAnchor.constraint(equalTo: promptScroll.trailingAnchor, constant: 6),
            promptBox.topAnchor.constraint(equalTo: promptScroll.topAnchor, constant: -6),
            promptBox.bottomAnchor.constraint(equalTo: promptScroll.bottomAnchor, constant: 6),

            chatScroll.leadingAnchor.constraint(equalTo: promptScroll.leadingAnchor),
            chatScroll.trailingAnchor.constraint(equalTo: promptScroll.trailingAnchor),
            chatScroll.topAnchor.constraint(equalTo: promptScroll.bottomAnchor, constant: 6),
            chatScroll.heightAnchor.constraint(greaterThanOrEqualToConstant: 40),

            relatedStack.leadingAnchor.constraint(equalTo: promptScroll.leadingAnchor),
            relatedStack.topAnchor.constraint(equalTo: chatScroll.bottomAnchor, constant: 6),

            errorLabel.leadingAnchor.constraint(equalTo: promptScroll.leadingAnchor),
            errorLabel.trailingAnchor.constraint(equalTo: promptScroll.trailingAnchor),
            errorLabel.topAnchor.constraint(equalTo: relatedStack.bottomAnchor, constant: 4),

            previewLabel.leadingAnchor.constraint(equalTo: promptScroll.leadingAnchor),
            previewLabel.trailingAnchor.constraint(equalTo: promptScroll.trailingAnchor),
            previewLabel.topAnchor.constraint(equalTo: errorLabel.bottomAnchor, constant: 4),

            buttonRow.trailingAnchor.constraint(equalTo: promptScroll.trailingAnchor),
            buttonRow.topAnchor.constraint(equalTo: previewLabel.bottomAnchor, constant: 8),
            buttonRow.bottomAnchor.constraint(lessThanOrEqualTo: bottomAnchor, constant: -8),
        ])
    }

    @objc private func startClicked() { onSubmit?() }
    @objc private func cancelClicked() { onCancel?() }
    @objc private func retryClicked() { onRetry?() }
    @objc private func testClicked() { onTest?() }
    @objc private func installClicked() { onInstall?() }
    @objc private func discardClicked() { onDiscard?() }

    @objc private func relatedClicked(_ sender: NSButton) {
        onJumpTool?(sender.identifier?.rawValue ?? "")
    }

    func focusPrompt() {
        window?.makeFirstResponder(promptField)
    }
}

extension CreateTabView: NSTextViewDelegate {
    func textDidChange(_ notification: Notification) {
        onPromptChange?(promptField.string)
    }

    func textView(_ textView: NSTextView, doCommandBy commandSelector: Selector) -> Bool {
        if commandSelector == #selector(NSResponder.insertNewline(_:)) {
            let flags = NSApp.currentEvent?.modifierFlags ?? []
            if flags.contains(.shift) {
                textView.insertText("\n", replacementRange: textView.selectedRange())
                return true
            }
            onSubmit?()
            return true
        }
        if commandSelector == #selector(NSResponder.cancelOperation(_:)) {
            onEscape?()
            return true
        }
        return false
    }
}
