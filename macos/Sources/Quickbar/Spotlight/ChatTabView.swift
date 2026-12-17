import AppKit
import QuickbarKit

@MainActor
final class ChatTabView: NSView, NSTextFieldDelegate {
    private let header = NSView()
    private let modelButton = NSPopUpButton(frame: .zero, pullsDown: false)
    private let localityLabel = NSTextField(labelWithString: "")
    private let newButton = NSButton(title: "新聊天", target: nil, action: nil)
    private let sessionsButton = NSButton(title: "会话", target: nil, action: nil)
    private let scroll = NSScrollView()
    private let doc = NSTextView()
    private let inputCard = CardView(cornerRadius: 10, fillAlpha: 0.05, borderAlpha: 0.1)
    private let inputField = NSTextField()
    private let sendButton = NSButton(title: "发送", target: nil, action: nil)
    private let stopButton = NSButton(title: "停止", target: nil, action: nil)
    private let statusLabel = NSTextField(labelWithString: "")

    private var messages: [ChatMessageView] = []
    private var streaming = false

    var onSend: ((String) -> Void)?
    var onStop: (() -> Void)?
    var onNewChat: (() -> Void)?
    var onShowSessions: (() -> Void)?
    var onModelChange: ((String) -> Void)?
    var onRetry: (() -> Void)?
    var onEscape: (() -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        setup()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func focusInput() {
        window?.makeFirstResponder(inputField)
    }

    func render(
        title: String,
        model: String,
        locality: String,
        messages: [ChatMessageView],
        streaming: Bool,
        status: String?,
        models: [String]
    ) {
        self.streaming = streaming
        self.messages = messages
        localityLabel.stringValue = locality
        statusLabel.stringValue = status ?? title
        stopButton.isHidden = !streaming
        sendButton.isEnabled = !streaming
        inputField.isEditable = !streaming

        modelButton.removeAllItems()
        for m in models {
            modelButton.addItem(withTitle: m)
        }
        if !model.isEmpty {
            if modelButton.item(withTitle: model) == nil {
                modelButton.addItem(withTitle: model)
            }
            modelButton.selectItem(withTitle: model)
        }

        rebuildTranscript()
    }

    private func setup() {
        for v in [header, scroll, inputCard, statusLabel] {
            addSubview(v)
        }
        header.addSubview(modelButton)
        header.addSubview(localityLabel)
        header.addSubview(newButton)
        header.addSubview(sessionsButton)

        modelButton.target = self
        modelButton.action = #selector(modelChanged)
        modelButton.font = .systemFont(ofSize: 11)

        localityLabel.font = .systemFont(ofSize: 10, weight: .medium)
        localityLabel.textColor = SpotlightTokens.muted

        styleButton(newButton, action: #selector(newChat))
        styleButton(sessionsButton, action: #selector(showSessions))
        styleButton(sendButton, action: #selector(send))
        styleButton(stopButton, action: #selector(stop))
        stopButton.isHidden = true

        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.drawsBackground = false
        scroll.documentView = doc
        doc.isEditable = false
        doc.isRichText = true
        doc.drawsBackground = false
        doc.textContainerInset = NSSize(width: 8, height: 8)
        doc.font = .systemFont(ofSize: 13)

        inputCard.addSubview(inputField)
        inputCard.addSubview(sendButton)
        inputCard.addSubview(stopButton)
        inputField.placeholderString = "问点什么… Enter 发送 · Shift+Enter 换行"
        inputField.isBordered = false
        inputField.isBezeled = false
        inputField.focusRingType = .none
        inputField.drawsBackground = false
        inputField.font = .systemFont(ofSize: 14)
        inputField.textColor = SpotlightTokens.text
        inputField.backgroundColor = .clear
        inputField.installCenteredCell()
        if let cell = inputField.cell as? NSTextFieldCell {
            cell.placeholderAttributedString = NSAttributedString(
                string: inputField.placeholderString ?? "",
                attributes: [
                    .foregroundColor: SpotlightTokens.placeholder,
                    .font: inputField.font as Any,
                ]
            )
        }
        inputField.delegate = self
        inputField.target = self
        inputField.action = #selector(send)

        statusLabel.font = .systemFont(ofSize: 10)
        statusLabel.textColor = SpotlightTokens.muted
    }

    private func styleButton(_ btn: NSButton, action: Selector) {
        btn.target = self
        btn.action = action
        btn.isBordered = false
        btn.font = .systemFont(ofSize: 11, weight: .medium)
        btn.contentTintColor = SpotlightTokens.text
    }

    override func layout() {
        super.layout()
        let pad: CGFloat = 8
        header.frame = NSRect(x: pad, y: bounds.height - 34, width: bounds.width - pad * 2, height: 28)
        modelButton.frame = NSRect(x: 0, y: 0, width: min(180, header.bounds.width * 0.4), height: 24)
        localityLabel.sizeToFit()
        localityLabel.frame.origin = CGPoint(x: modelButton.frame.maxX + 8, y: 4)
        sessionsButton.frame = NSRect(x: header.bounds.width - 52, y: 0, width: 48, height: 24)
        newButton.frame = NSRect(x: sessionsButton.frame.minX - 56, y: 0, width: 52, height: 24)

        let inputH: CGFloat = 40
        let fieldH: CGFloat = 24
        let buttonH: CGFloat = 28
        inputCard.frame = NSRect(x: pad, y: pad + 16, width: bounds.width - pad * 2, height: inputH)
        sendButton.frame = NSRect(
            x: inputCard.bounds.width - 52,
            y: (inputH - buttonH) / 2,
            width: 44,
            height: buttonH
        )
        stopButton.frame = sendButton.frame
        inputField.frame = NSRect(
            x: 12,
            y: (inputH - fieldH) / 2,
            width: sendButton.frame.minX - 20,
            height: fieldH
        )

        statusLabel.frame = NSRect(x: pad, y: pad, width: bounds.width - pad * 2, height: 14)
        let top = header.frame.minY - 6
        let bottom = inputCard.frame.maxY + 6
        scroll.frame = NSRect(x: pad, y: bottom, width: bounds.width - pad * 2, height: max(40, top - bottom))
        doc.frame = NSRect(origin: .zero, size: scroll.contentSize)
    }

    private func rebuildTranscript() {
        let out = NSMutableAttributedString()
        let userColor = SpotlightTokens.text
        let asstColor = SpotlightTokens.muted
        for msg in messages {
            let isUser = msg.role == "user"
            let prefix = isUser ? "你  " : "AI  "
            let head = NSAttributedString(
                string: prefix,
                attributes: [
                    .font: NSFont.systemFont(ofSize: 11, weight: .semibold),
                    .foregroundColor: isUser ? userColor : SpotlightTokens.accent,
                ]
            )
            let body = NSAttributedString(
                string: msg.content + "\n\n",
                attributes: [
                    .font: NSFont.systemFont(ofSize: 13),
                    .foregroundColor: isUser ? userColor : asstColor,
                ]
            )
            out.append(head)
            out.append(body)
        }
        doc.textStorage?.setAttributedString(out)
        doc.scrollToEndOfDocument(nil)
    }

    @objc private func send() {
        let text = inputField.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        inputField.stringValue = ""
        onSend?(text)
    }

    @objc private func stop() { onStop?() }
    @objc private func newChat() { onNewChat?() }
    @objc private func showSessions() { onShowSessions?() }
    @objc private func modelChanged() {
        if let title = modelButton.titleOfSelectedItem {
            onModelChange?(title)
        }
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy commandSelector: Selector) -> Bool {
        if commandSelector == #selector(NSResponder.insertNewline(_:)) {
            let flags = NSApp.currentEvent?.modifierFlags ?? []
            if flags.contains(.shift) {
                textView.insertNewlineIgnoringFieldEditor(nil)
                return true
            }
            send()
            return true
        }
        if commandSelector == #selector(NSResponder.cancelOperation(_:)) {
            onEscape?()
            return true
        }
        return false
    }
}
