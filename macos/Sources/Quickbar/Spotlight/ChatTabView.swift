import AppKit
import QuickbarKit

/// Chat transcript + controls. Input is the Spotlight search field (Enter to send).
@MainActor
final class ChatTabView: NSView {
    private let header = NSView()
    private let modelButton = NSPopUpButton(frame: .zero, pullsDown: false)
    private let localityLabel = NSTextField(labelWithString: "")
    private let providerStatusLabel = NSTextField(labelWithString: "")
    private let newButton = NSButton(title: "新聊天", target: nil, action: nil)
    private let sessionsButton = NSButton(title: "会话", target: nil, action: nil)
    private let stopButton = NSButton(title: "停止", target: nil, action: nil)
    private let retryButton = NSButton(title: "重试", target: nil, action: nil)
    private let scroll = NSScrollView()
    private let doc = NSTextView()
    private let statusLabel = NSTextField(labelWithString: "")
    private let emptyLabel = NSTextField(labelWithString: "在上方输入，按 Enter 发送")

    /// Inline actionable error strip inside the chat body (item 14).
    private let errorStrip = NSView()
    private let errorTitle = NSTextField(labelWithString: "")
    private let errorDetail = NSTextField(labelWithString: "")
    private let errorActions = NSStackView()

    private var messages: [ChatMessageView] = []
    private var streaming = false
    private var lastFocusToken: UInt64 = 0
    private var currentActions: [ChatRecoveryAction] = []

    var onStop: (() -> Void)?
    var onNewChat: (() -> Void)?
    var onShowSessions: (() -> Void)?
    var onModelChange: ((String) -> Void)?
    var onRetry: (() -> Void)?
    var onRecoveryAction: ((ChatRecoveryAction) -> Void)?
    var onEscape: (() -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        setup()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func render(
        title: String,
        model: String,
        locality: String,
        providerStatus: String,
        messages: [ChatMessageView],
        streaming: Bool,
        status: String?,
        models: [String],
        error: ChatErrorPresentation?,
        recoveryBusy: Bool,
        focusModelPickerToken: UInt64
    ) {
        self.streaming = streaming
        self.messages = messages
        // Prefer live provider/model status over the static "本地" locality label.
        localityLabel.isHidden = true
        providerStatusLabel.stringValue = providerStatus.isEmpty ? locality : providerStatus
        statusLabel.stringValue = status ?? title
        stopButton.isHidden = !streaming
        let hasUser = messages.last(where: { $0.role == "user" }) != nil
        retryButton.isHidden = streaming || (!hasUser && error == nil)
        emptyLabel.isHidden = !messages.isEmpty || error != nil

        modelButton.removeAllItems()
        let usable = ChatErrorMapper.usableModels(models)
        for m in usable {
            modelButton.addItem(withTitle: m)
        }
        if !model.isEmpty, !ChatClient.isPlaceholderModel(model) {
            if modelButton.item(withTitle: model) == nil {
                modelButton.addItem(withTitle: model)
            }
            modelButton.selectItem(withTitle: model)
        }

        renderError(error, busy: recoveryBusy)
        rebuildTranscript()

        if focusModelPickerToken != lastFocusToken {
            lastFocusToken = focusModelPickerToken
            window?.makeFirstResponder(modelButton)
            modelButton.performClick(nil)
        }
        needsLayout = true
    }

    private func renderError(_ error: ChatErrorPresentation?, busy: Bool) {
        let show = error != nil
        errorStrip.isHidden = !show
        guard let error else {
            currentActions = []
            return
        }
        errorTitle.stringValue = error.title
        errorDetail.stringValue = error.detail ?? ""
        errorDetail.isHidden = (error.detail ?? "").isEmpty
        currentActions = error.actions
        for view in errorActions.arrangedSubviews {
            errorActions.removeArrangedSubview(view)
            view.removeFromSuperview()
        }
        for action in error.actions {
            let btn = NSButton(title: action.title, target: self, action: #selector(recoveryTapped(_:)))
            btn.tag = currentActions.firstIndex(of: action) ?? 0
            btn.isBordered = false
            btn.font = .systemFont(ofSize: 11, weight: .semibold)
            btn.contentTintColor = SpotlightTokens.accent
            btn.isEnabled = !busy
            errorActions.addArrangedSubview(btn)
        }
    }

    private func setup() {
        for v in [header, scroll, errorStrip, statusLabel, emptyLabel] {
            addSubview(v)
        }
        header.addSubview(modelButton)
        header.addSubview(localityLabel)
        header.addSubview(providerStatusLabel)
        header.addSubview(newButton)
        header.addSubview(sessionsButton)
        header.addSubview(stopButton)
        header.addSubview(retryButton)

        modelButton.target = self
        modelButton.action = #selector(modelChanged)
        modelButton.font = .systemFont(ofSize: 11)

        localityLabel.font = .systemFont(ofSize: 10, weight: .medium)
        localityLabel.textColor = SpotlightTokens.muted
        providerStatusLabel.font = .systemFont(ofSize: 10, weight: .medium)
        providerStatusLabel.textColor = SpotlightTokens.muted
        providerStatusLabel.lineBreakMode = .byTruncatingTail

        styleButton(newButton, action: #selector(newChat))
        styleButton(sessionsButton, action: #selector(showSessions))
        styleButton(stopButton, action: #selector(stop))
        styleButton(retryButton, action: #selector(retry))
        stopButton.isHidden = true
        retryButton.isHidden = true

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

        emptyLabel.font = .systemFont(ofSize: 12)
        emptyLabel.textColor = SpotlightTokens.muted
        emptyLabel.alignment = .center

        statusLabel.font = .systemFont(ofSize: 10)
        statusLabel.textColor = SpotlightTokens.muted

        errorStrip.wantsLayer = true
        errorStrip.layer?.cornerRadius = 8
        errorStrip.layer?.backgroundColor = SpotlightTokens.accent.withAlphaComponent(0.10).cgColor
        errorStrip.addSubview(errorTitle)
        errorStrip.addSubview(errorDetail)
        errorStrip.addSubview(errorActions)
        errorStrip.isHidden = true
        errorTitle.font = .systemFont(ofSize: 12, weight: .semibold)
        errorTitle.textColor = SpotlightTokens.text
        errorDetail.font = .systemFont(ofSize: 11)
        errorDetail.textColor = SpotlightTokens.muted
        errorDetail.maximumNumberOfLines = 3
        errorDetail.lineBreakMode = .byWordWrapping
        errorActions.orientation = .horizontal
        errorActions.spacing = 10
        errorActions.alignment = .centerY
        errorActions.distribution = .gravityAreas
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
        modelButton.frame = NSRect(x: 0, y: 0, width: min(160, header.bounds.width * 0.34), height: 24)
        let providerX = modelButton.frame.maxX + 8
        let trailingReserve: CGFloat = 200
        providerStatusLabel.frame = NSRect(
            x: providerX,
            y: 4,
            width: max(60, header.bounds.width - providerX - trailingReserve),
            height: 16
        )

        var trailingX = header.bounds.width
        sessionsButton.frame = NSRect(x: trailingX - 48, y: 0, width: 48, height: 24)
        trailingX = sessionsButton.frame.minX
        newButton.frame = NSRect(x: trailingX - 56, y: 0, width: 52, height: 24)
        trailingX = newButton.frame.minX
        stopButton.frame = NSRect(x: trailingX - 48, y: 0, width: 44, height: 24)
        retryButton.frame = NSRect(x: trailingX - 48, y: 0, width: 44, height: 24)

        statusLabel.frame = NSRect(x: pad, y: pad, width: bounds.width - pad * 2, height: 14)

        var contentBottom = statusLabel.frame.maxY + 4
        if !errorStrip.isHidden {
            let detailH: CGFloat = errorDetail.isHidden ? 0 : 28
            let stripH: CGFloat = 28 + detailH + 28
            errorStrip.frame = NSRect(
                x: pad,
                y: contentBottom,
                width: bounds.width - pad * 2,
                height: stripH
            )
            layoutErrorStrip()
            contentBottom = errorStrip.frame.maxY + 4
        } else {
            errorStrip.frame = .zero
        }

        let top = header.frame.minY - 6
        scroll.frame = NSRect(x: pad, y: contentBottom, width: bounds.width - pad * 2, height: max(40, top - contentBottom))
        doc.frame = NSRect(origin: .zero, size: scroll.contentSize)
        emptyLabel.frame = scroll.frame.insetBy(dx: 24, dy: 40)
    }

    private func layoutErrorStrip() {
        let w = errorStrip.bounds.width
        let h = errorStrip.bounds.height
        errorTitle.frame = NSRect(x: 10, y: h - 22, width: w - 20, height: 16)
        if errorDetail.isHidden {
            errorDetail.frame = .zero
            errorActions.frame = NSRect(x: 8, y: 6, width: w - 16, height: 22)
        } else {
            errorDetail.frame = NSRect(x: 10, y: 30, width: w - 20, height: 28)
            errorActions.frame = NSRect(x: 8, y: 4, width: w - 16, height: 22)
        }
    }

    private func rebuildTranscript() {
        let out = NSMutableAttributedString()
        let userColor = SpotlightTokens.text
        let asstColor = SpotlightTokens.muted
        for msg in messages {
            let isUser = msg.role == "user"
            let isError = msg.content.hasPrefix("⚠️")
            let prefix = isUser ? "你  " : (isError ? "系统  " : "AI  ")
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

    @objc private func stop() { onStop?() }
    @objc private func retry() {
        if currentActions.contains(.retry) {
            onRecoveryAction?(.retry)
        } else {
            onRetry?()
        }
    }
    @objc private func newChat() { onNewChat?() }
    @objc private func showSessions() { onShowSessions?() }
    @objc private func modelChanged() {
        if let title = modelButton.titleOfSelectedItem {
            onModelChange?(title)
        }
    }

    @objc private func recoveryTapped(_ sender: NSButton) {
        guard sender.tag >= 0, sender.tag < currentActions.count else { return }
        onRecoveryAction?(currentActions[sender.tag])
    }
}
