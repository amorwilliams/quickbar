import AppKit
import QuickbarKit

/// Chat transcript + controls. Input is the Spotlight search field (Enter to send).
@MainActor
final class ChatTabView: NSView {
    private let header = NSView()
    private let modelButton = NSPopUpButton(frame: .zero, pullsDown: false)
    /// Chat reasoning effort (`default` / `low` / `medium` / `high` / `xhigh`).
    private let effortButton = NSPopUpButton(frame: .zero, pullsDown: false)
    private let localityLabel = NSTextField(labelWithString: "")
    private let providerStatusLabel = NSTextField(labelWithString: "")
    private let newButton = NSButton(title: "新聊天", target: nil, action: nil)
    private let sessionsButton = NSButton(title: "会话", target: nil, action: nil)
    private let copyLastButton = NSButton(title: "复制回复", target: nil, action: nil)
    private let stopButton = NSButton(title: "停止", target: nil, action: nil)
    private let retryButton = NSButton(title: "重试", target: nil, action: nil)
    private let scroll = NSScrollView()
    private let transcriptRoot = ChatTranscriptRootView()
    private var messageRows: [ChatMessageRowView] = []
    private let statusLabel = NSTextField(labelWithString: "")
    private let emptyLabel = NSTextField(labelWithString: "在上方输入，按 Enter 发送")
    private let jumpBottomButton = NSButton(title: "回到底部", target: nil, action: nil)

    /// Inline actionable error strip inside the chat body (item 14).
    private let errorStrip = NSView()
    private let errorTitle = NSTextField(labelWithString: "")
    private let errorDetail = NSTextField(labelWithString: "")
    private let errorActions = NSStackView()
    private let dismissErrorButton = NSButton(title: "关闭", target: nil, action: nil)

    /// Inline sessions panel (replaces NSAlert list).
    private let sessionsPanel = ChatSessionsPanelView()

    private var messages: [ChatMessageView] = []
    private var streaming = false
    private var lastFocusToken: UInt64 = 0
    private var currentActions: [ChatRecoveryAction] = []
    private var userScrolledAway = false
    private var observingScroll = false
    private var currentSessionId: String?
    private var sessions: [ChatSessionSummaryView] = []
    private var suggestionVisibility: ((String) -> Bool)?

    var onStop: (() -> Void)?
    var onNewChat: (() -> Void)?
    var onShowSessions: (() -> Void)?
    var onSelectSession: ((String) -> Void)?
    var onRenameSession: ((String, String) -> Void)?
    var onDeleteSession: ((String) -> Void)?
    var onModelChange: ((String) -> Void)?
    var onEffortChange: ((String) -> Void)?
    var onRetry: (() -> Void)?
    var onRecoveryAction: ((ChatRecoveryAction) -> Void)?
    var onEscape: (() -> Void)?
    var onCopyLastReply: (() -> Void)?
    var onSuggestedAction: ((ChatSuggestedActions.Action) -> Void)?
    var onDismissError: (() -> Void)?
    var onDismissSuggestions: ((String) -> Void)?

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
        effort: String = "default",
        error: ChatErrorPresentation?,
        recoveryBusy: Bool,
        focusModelPickerToken: UInt64,
        sessions: [ChatSessionSummaryView] = [],
        currentSessionId: String? = nil,
        suggestionVisibility: ((String) -> Bool)? = nil
    ) {
        let wasStreaming = self.streaming
        self.streaming = streaming
        self.messages = messages
        self.sessions = sessions
        self.currentSessionId = currentSessionId
        self.suggestionVisibility = suggestionVisibility
        localityLabel.isHidden = true
        providerStatusLabel.stringValue = providerStatus.isEmpty ? locality : providerStatus
        statusLabel.stringValue = status ?? title
        stopButton.isHidden = !streaming
        let hasUser = messages.last(where: { $0.role == "user" }) != nil
        retryButton.isHidden = streaming || (!hasUser && error == nil)
        copyLastButton.isHidden = ChatMessageActions.lastAssistantContent(in: messages) == nil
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

        effortButton.removeAllItems()
        for level in ChatEffortOptions.all {
            effortButton.addItem(withTitle: level)
        }
        let currentEffort = effort.isEmpty ? "default" : effort
        if effortButton.item(withTitle: currentEffort) == nil {
            effortButton.addItem(withTitle: currentEffort)
        }
        effortButton.selectItem(withTitle: currentEffort)

        renderError(error, busy: recoveryBusy)
        rebuildTranscript()

        if sessionsPanel.isHidden == false {
            sessionsPanel.render(
                sessions: sessions,
                currentSessionId: currentSessionId,
                busy: recoveryBusy || streaming
            )
        }

        // Reset stickiness when a fresh stream starts from the bottom.
        if streaming, !wasStreaming, !userScrolledAway {
            scrollToBottom(animated: false)
        } else if ChatScrollPolicy.shouldAutoFollow(userScrolledAway: userScrolledAway) {
            scrollToBottom(animated: false)
        }
        updateJumpButton()

        if focusModelPickerToken != lastFocusToken {
            lastFocusToken = focusModelPickerToken
            window?.makeFirstResponder(modelButton)
            modelButton.performClick(nil)
        }
        needsLayout = true
    }

    func refreshTheme() {
        localityLabel.textColor = SpotlightTokens.muted
        providerStatusLabel.textColor = SpotlightTokens.muted
        emptyLabel.textColor = SpotlightTokens.muted
        statusLabel.textColor = SpotlightTokens.muted
        errorTitle.textColor = SpotlightTokens.text
        errorDetail.textColor = SpotlightTokens.muted
        dismissErrorButton.contentTintColor = SpotlightTokens.muted
        jumpBottomButton.contentTintColor = SpotlightTokens.accent
        jumpBottomButton.layer?.backgroundColor = SpotlightTokens.cg(
            SpotlightTokens.surfaceElevated(opacityPercent: 96),
            in: jumpBottomButton
        )
        errorStrip.layer?.backgroundColor = SpotlightTokens.cg(
            SpotlightTokens.accent.withAlphaComponent(0.10),
            in: errorStrip
        )
        sessionsPanel.refreshTheme()
        rebuildTranscript()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refreshTheme()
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
        for v in [header, scroll, errorStrip, statusLabel, emptyLabel, jumpBottomButton, sessionsPanel] {
            addSubview(v)
        }
        header.addSubview(modelButton)
        header.addSubview(effortButton)
        header.addSubview(localityLabel)
        header.addSubview(providerStatusLabel)
        header.addSubview(newButton)
        header.addSubview(sessionsButton)
        header.addSubview(copyLastButton)
        header.addSubview(stopButton)
        header.addSubview(retryButton)

        modelButton.target = self
        modelButton.action = #selector(modelChanged)
        effortButton.target = self
        effortButton.action = #selector(effortChanged)
        effortButton.font = .systemFont(ofSize: 11)
        modelButton.font = .systemFont(ofSize: 11)

        localityLabel.font = .systemFont(ofSize: 10, weight: .medium)
        localityLabel.textColor = SpotlightTokens.muted
        providerStatusLabel.font = .systemFont(ofSize: 10, weight: .medium)
        providerStatusLabel.textColor = SpotlightTokens.muted
        providerStatusLabel.lineBreakMode = .byTruncatingTail

        styleButton(newButton, action: #selector(newChat))
        styleButton(sessionsButton, action: #selector(showSessions))
        styleButton(copyLastButton, action: #selector(copyLastReply))
        styleButton(stopButton, action: #selector(stop))
        styleButton(retryButton, action: #selector(retry))
        stopButton.isHidden = true
        retryButton.isHidden = true
        copyLastButton.isHidden = true

        jumpBottomButton.target = self
        jumpBottomButton.action = #selector(jumpToBottom)
        jumpBottomButton.isBordered = false
        jumpBottomButton.font = .systemFont(ofSize: 11, weight: .semibold)
        jumpBottomButton.contentTintColor = SpotlightTokens.accent
        jumpBottomButton.wantsLayer = true
        jumpBottomButton.layer?.cornerRadius = 10
        jumpBottomButton.layer?.backgroundColor = SpotlightTokens.cg(
            SpotlightTokens.surfaceElevated(opacityPercent: 96),
            in: jumpBottomButton
        )
        jumpBottomButton.isHidden = true

        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.drawsBackground = false
        scroll.documentView = transcriptRoot
        transcriptRoot.wantsLayer = true

        emptyLabel.font = .systemFont(ofSize: 12)
        emptyLabel.textColor = SpotlightTokens.muted
        emptyLabel.alignment = .center

        statusLabel.font = .systemFont(ofSize: 10)
        statusLabel.textColor = SpotlightTokens.muted

        errorStrip.wantsLayer = true
        errorStrip.layer?.cornerRadius = 8
        errorStrip.layer?.backgroundColor = SpotlightTokens.cg(
            SpotlightTokens.accent.withAlphaComponent(0.10),
            in: errorStrip
        )
        errorStrip.addSubview(errorTitle)
        errorStrip.addSubview(errorDetail)
        errorStrip.addSubview(errorActions)
        errorStrip.addSubview(dismissErrorButton)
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
        dismissErrorButton.target = self
        dismissErrorButton.action = #selector(dismissErrorTapped)
        dismissErrorButton.isBordered = false
        dismissErrorButton.font = .systemFont(ofSize: 11, weight: .medium)
        dismissErrorButton.contentTintColor = SpotlightTokens.muted
        dismissErrorButton.toolTip = "关闭错误提示"

        sessionsPanel.isHidden = true
        sessionsPanel.onSelect = { [weak self] id in
            self?.sessionsPanel.isHidden = true
            self?.onSelectSession?(id)
        }
        sessionsPanel.onRename = { [weak self] id, title in
            self?.onRenameSession?(id, title)
        }
        sessionsPanel.onDelete = { [weak self] id in
            self?.onDeleteSession?(id)
        }
        sessionsPanel.onNewChat = { [weak self] in
            self?.sessionsPanel.isHidden = true
            self?.onNewChat?()
        }
        sessionsPanel.onDismiss = { [weak self] in
            self?.sessionsPanel.isHidden = true
            self?.needsLayout = true
        }

        if !observingScroll {
            observingScroll = true
            scroll.contentView.postsBoundsChangedNotifications = true
            NotificationCenter.default.addObserver(
                self,
                selector: #selector(scrollBoundsChanged(_:)),
                name: NSView.boundsDidChangeNotification,
                object: scroll.contentView
            )
        }
    }

    deinit {
        NotificationCenter.default.removeObserver(self)
    }

    private func styleButton(_ btn: NSButton, action: Selector) {
        btn.target = self
        btn.action = action
        btn.isBordered = false
        btn.font = .systemFont(ofSize: 11, weight: .medium)
        btn.contentTintColor = SpotlightTokens.text
    }

    private func makeTranscriptMenu() -> NSMenu {
        let menu = NSMenu()
        for (title, action) in [
            ("复制选中", #selector(copyTranscriptSelection)),
            ("复制本条消息", #selector(copyNearestMessage)),
            ("复制代码块", #selector(copyNearestCodeBlock)),
            ("复制最后回复", #selector(copyLastReply)),
        ] as [(String, Selector)] {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
            item.target = self
            menu.addItem(item)
        }
        return menu
    }

    override func layout() {
        super.layout()
        let pad: CGFloat = 8
        header.frame = NSRect(x: pad, y: bounds.height - 34, width: bounds.width - pad * 2, height: 28)
        let modelW = min(150, header.bounds.width * 0.32)
        modelButton.frame = NSRect(x: 0, y: 0, width: modelW, height: 24)
        effortButton.frame = NSRect(
            x: modelButton.frame.maxX + 6,
            y: 0,
            width: 84,
            height: 24
        )
        let providerX = effortButton.frame.maxX + 8
        let trailingReserve: CGFloat = 260
        providerStatusLabel.frame = NSRect(
            x: providerX,
            y: 4,
            width: max(40, header.bounds.width - providerX - trailingReserve),
            height: 16
        )

        var trailingX = header.bounds.width
        sessionsButton.frame = NSRect(x: trailingX - 40, y: 0, width: 40, height: 24)
        trailingX = sessionsButton.frame.minX
        newButton.frame = NSRect(x: trailingX - 52, y: 0, width: 50, height: 24)
        trailingX = newButton.frame.minX
        copyLastButton.frame = NSRect(x: trailingX - 64, y: 0, width: 62, height: 24)
        trailingX = copyLastButton.isHidden ? trailingX : copyLastButton.frame.minX
        stopButton.frame = NSRect(x: trailingX - 44, y: 0, width: 42, height: 24)
        retryButton.frame = NSRect(x: trailingX - 44, y: 0, width: 42, height: 24)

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
        layoutTranscriptStack()
        emptyLabel.frame = scroll.frame.insetBy(dx: 24, dy: 40)

        jumpBottomButton.sizeToFit()
        let jumpW = max(72, jumpBottomButton.fittingSize.width + 16)
        jumpBottomButton.frame = NSRect(
            x: scroll.frame.midX - jumpW / 2,
            y: scroll.frame.minY + 8,
            width: jumpW,
            height: 24
        )

        if !sessionsPanel.isHidden {
            let panelW = min(320, bounds.width - pad * 2)
            let panelH = min(280, max(180, bounds.height - 48))
            sessionsPanel.frame = NSRect(
                x: bounds.width - pad - panelW,
                y: header.frame.minY - panelH - 4,
                width: panelW,
                height: panelH
            )
            sessionsPanel.layoutSubtreeIfNeeded()
        }
    }

    private func layoutErrorStrip() {
        let w = errorStrip.bounds.width
        let h = errorStrip.bounds.height
        dismissErrorButton.sizeToFit()
        let dismissW = max(40, dismissErrorButton.frame.width + 8)
        dismissErrorButton.frame = NSRect(x: w - dismissW - 6, y: h - 24, width: dismissW, height: 20)
        errorTitle.frame = NSRect(x: 10, y: h - 22, width: max(40, dismissErrorButton.frame.minX - 16), height: 16)
        if errorDetail.isHidden {
            errorDetail.frame = .zero
            errorActions.frame = NSRect(x: 8, y: 6, width: w - 16, height: 22)
        } else {
            errorDetail.frame = NSRect(x: 10, y: 30, width: w - 20, height: 28)
            errorActions.frame = NSRect(x: 8, y: 4, width: w - 16, height: 22)
        }
    }

    private func rebuildTranscript() {
        while messageRows.count > messages.count {
            let row = messageRows.removeLast()
            row.removeFromSuperview()
        }
        let menu = makeTranscriptMenu()
        for (index, msg) in messages.enumerated() {
            let side = ChatBubbleLayout.side(forRole: msg.role)
            let isLast = index == messages.count - 1
            let display = ChatSuggestedActions.displayText(
                for: msg,
                streaming: streaming,
                isLast: isLast
            )
            let actions: [ChatSuggestedActions.Action]
            let messageKey = msg.messageId ?? msg.id
            let suggestionsAllowed = suggestionVisibility?(messageKey) ?? true
            if msg.role == "assistant", !(streaming && isLast), suggestionsAllowed {
                actions = ChatSuggestedActions.actions(for: msg)
            } else {
                actions = []
            }
            let isThinking = msg.role == "assistant"
                && msg.content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                && streaming
                && isLast
            let isError = ChatBubbleLayout.isErrorContent(msg.content)
            if index < messageRows.count {
                messageRows[index].configure(
                    text: display,
                    side: side,
                    isError: isError,
                    isThinking: isThinking,
                    menu: menu,
                    actions: actions
                )
            } else {
                let row = ChatMessageRowView()
                row.configure(
                    text: display,
                    side: side,
                    isError: isError,
                    isThinking: isThinking,
                    menu: menu,
                    actions: actions
                )
                messageRows.append(row)
                transcriptRoot.addSubview(row)
            }
            messageRows[index].messageIndex = index
            messageRows[index].onAction = { [weak self] action in
                self?.onSuggestedAction?(action)
            }
            messageRows[index].onDismissActions = { [weak self] in
                self?.onDismissSuggestions?(messageKey)
            }
        }
        layoutTranscriptStack()
        if ChatScrollPolicy.shouldAutoFollow(userScrolledAway: userScrolledAway) {
            scrollToBottom(animated: false)
        }
    }

    private func layoutTranscriptStack() {
        let width = max(1, scroll.contentSize.width)
        let padTop: CGFloat = 8
        let padBottom: CGFloat = 8
        let spacing: CGFloat = 10
        var y = padTop
        for row in messageRows {
            let rowHeight = row.preferredHeight(forWidth: width)
            row.frame = NSRect(x: 0, y: y, width: width, height: rowHeight)
            row.needsLayout = true
            row.layoutSubtreeIfNeeded()
            // Prefer the post-layout height so documentView sizing matches wrapped text.
            let laidOut = max(rowHeight, row.bounds.height)
            if abs(laidOut - rowHeight) > 0.5 {
                row.frame.size.height = laidOut
            }
            y += row.frame.height + spacing
        }
        if !messageRows.isEmpty {
            y -= spacing
        }
        y += padBottom
        let contentHeight = max(scroll.contentSize.height, y)
        transcriptRoot.frame = NSRect(x: 0, y: 0, width: width, height: contentHeight)
    }

    private func scrollToBottom(animated: Bool) {
        layoutTranscriptStack()
        scroll.layoutSubtreeIfNeeded()
        let clip = scroll.contentView
        let docHeight = transcriptRoot.bounds.height
        let visible = clip.bounds.height
        let originY = max(0, docHeight - visible)
        let point = NSPoint(x: 0, y: originY)
        if animated {
            clip.animator().setBoundsOrigin(point)
        } else {
            clip.setBoundsOrigin(point)
        }
        scroll.reflectScrolledClipView(clip)
        updateJumpButton()
    }

    private func updateJumpButton() {
        let near = isNearBottomNow()
        jumpBottomButton.isHidden = !ChatScrollPolicy.shouldShowJumpToBottom(
            userScrolledAway: userScrolledAway,
            nearBottom: near
        )
    }

    private func isNearBottomNow() -> Bool {
        let clip = scroll.contentView
        let visibleMaxY = clip.bounds.maxY
        let contentHeight = max(
            transcriptRoot.bounds.height,
            scroll.documentView?.bounds.height ?? 0
        )
        return ChatScrollPolicy.isNearBottom(visibleMaxY: visibleMaxY, contentHeight: contentHeight)
    }

    @objc private func scrollBoundsChanged(_ note: Notification) {
        let near = isNearBottomNow()
        if near {
            userScrolledAway = false
        } else if streaming || !messages.isEmpty {
            userScrolledAway = ChatScrollPolicy.userScrolledAwayAfterScroll(nearBottom: near)
        }
        updateJumpButton()
    }

    @objc private func jumpToBottom() {
        userScrolledAway = false
        scrollToBottom(animated: true)
    }

    @objc private func stop() { onStop?() }
    @objc private func retry() {
        if currentActions.contains(.retry) {
            onRecoveryAction?(.retry)
        } else {
            onRetry?()
        }
    }
    @objc private func newChat() {
        sessionsPanel.isHidden = true
        onNewChat?()
    }
    @objc private func showSessions() {
        if sessionsPanel.isHidden {
            onShowSessions?()
            sessionsPanel.render(
                sessions: sessions,
                currentSessionId: currentSessionId,
                busy: streaming
            )
            sessionsPanel.isHidden = false
        } else {
            sessionsPanel.isHidden = true
        }
        needsLayout = true
    }
    @objc private func effortChanged() {
        guard let title = effortButton.titleOfSelectedItem else { return }
        onEffortChange?(title)
    }

    @objc private func modelChanged() {
        if let title = modelButton.titleOfSelectedItem {
            onModelChange?(title)
        }
    }

    @objc private func dismissErrorTapped() {
        onDismissError?()
    }

    @objc private func recoveryTapped(_ sender: NSButton) {
        guard sender.tag >= 0, sender.tag < currentActions.count else { return }
        onRecoveryAction?(currentActions[sender.tag])
    }

    @objc func copyTranscriptSelection() {
        if let text = selectedTranscriptText(), !text.isEmpty {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
            return
        }
        copyNearestMessage()
    }

    @objc private func copyLastReply() {
        if let content = ChatMessageActions.lastAssistantContent(in: messages) {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(content, forType: .string)
        }
        onCopyLastReply?()
    }

    @objc private func copyNearestMessage() {
        let idx = messageIndexAtCaret()
        guard idx >= 0, idx < messages.count else {
            copyLastReply()
            return
        }
        let text = messages[idx].content.isEmpty
            ? ChatBubbleLayout.displayContent(
                for: messages[idx],
                streaming: streaming,
                isLast: idx == messages.count - 1
            )
            : messages[idx].content
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    @objc private func copyNearestCodeBlock() {
        let idx = messageIndexAtCaret()
        let content: String
        if idx >= 0, idx < messages.count {
            content = messages[idx].content
        } else {
            content = ChatMessageActions.lastAssistantContent(in: messages) ?? ""
        }
        let payload = ChatMessageActions.preferredCopyPayload(for: content)
        guard !payload.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(payload, forType: .string)
    }

    private func selectedTranscriptText() -> String? {
        for row in messageRows {
            if let text = row.selectedText(), !text.isEmpty {
                return text
            }
        }
        return nil
    }

    private func messageIndexAtCaret() -> Int {
        if let fr = window?.firstResponder as? NSView {
            for row in messageRows {
                if fr === row.textView || fr.isDescendant(of: row) {
                    return row.messageIndex
                }
            }
        }
        return messages.count - 1
    }

    /// Allow controller to push an updated sessions list into an open panel.
    func updateSessionsList(_ sessions: [ChatSessionSummaryView], currentId: String?) {
        self.sessions = sessions
        self.currentSessionId = currentId
        if !sessionsPanel.isHidden {
            sessionsPanel.render(sessions: sessions, currentSessionId: currentId, busy: streaming)
        }
    }

    func dismissSessionsPanel() {
        sessionsPanel.isHidden = true
        needsLayout = true
    }
}

// MARK: - Transcript root (flipped for top-down chat layout)

@MainActor
private final class ChatTranscriptRootView: NSView {
    override var isFlipped: Bool { true }
}

// MARK: - Flat message row (no bubble chrome)

@MainActor
private final class ChatMessageRowView: NSView {
    let textView = NSTextView()
    private let actionsStack = NSStackView()
    private var side: ChatBubbleSide = .leading
    private var cachedText = ""
    private var actions: [ChatSuggestedActions.Action] = []
    var messageIndex: Int = 0
    var onAction: ((ChatSuggestedActions.Action) -> Void)?
    var onDismissActions: (() -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        addSubview(textView)
        addSubview(actionsStack)

        textView.isEditable = false
        textView.isSelectable = true
        textView.isRichText = true
        textView.drawsBackground = false
        textView.font = .systemFont(ofSize: 13)
        textView.textContainerInset = NSSize(
            width: 0,
            height: ChatBubbleLayout.verticalPadding
        )
        textView.textContainer?.lineFragmentPadding = 0
        textView.textContainer?.widthTracksTextView = false
        textView.textContainer?.lineBreakMode = .byWordWrapping
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.maxSize = NSSize(
            width: CGFloat.greatestFiniteMagnitude,
            height: CGFloat.greatestFiniteMagnitude
        )
        textView.minSize = .zero

        actionsStack.orientation = .horizontal
        actionsStack.alignment = .centerY
        actionsStack.spacing = 6
        actionsStack.distribution = .gravityAreas
        actionsStack.edgeInsets = NSEdgeInsets(top: 0, left: 0, bottom: 0, right: 0)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func configure(
        text: String,
        side: ChatBubbleSide,
        isError: Bool,
        isThinking: Bool,
        menu: NSMenu,
        actions: [ChatSuggestedActions.Action] = []
    ) {
        self.side = side
        cachedText = text
        self.actions = actions
        textView.menu = menu
        let color: NSColor
        if isThinking {
            color = SpotlightTokens.muted
        } else if isError {
            color = SpotlightTokens.text
        } else if side == .trailing {
            // Slight accent tint distinguishes user lines without a bubble.
            color = SpotlightTokens.userMessageText
        } else {
            color = SpotlightTokens.text
        }
        applyAttributedText(text, color: color, side: side)
        rebuildActionChips()
        needsLayout = true
    }

    private func rebuildActionChips() {
        for view in actionsStack.arrangedSubviews {
            actionsStack.removeArrangedSubview(view)
            view.removeFromSuperview()
        }
        actionsStack.isHidden = actions.isEmpty || side == .trailing
        guard !actionsStack.isHidden else { return }
        for (idx, action) in actions.enumerated() {
            let btn = NSButton(title: action.label, target: self, action: #selector(actionTapped(_:)))
            btn.tag = idx
            btn.bezelStyle = .rounded
            btn.isBordered = true
            btn.font = .systemFont(ofSize: 11, weight: .medium)
            btn.contentTintColor = SpotlightTokens.accent
            btn.setButtonType(.momentaryPushIn)
            actionsStack.addArrangedSubview(btn)
        }
        let dismiss = NSButton(title: "关闭建议", target: self, action: #selector(dismissActionsTapped))
        dismiss.isBordered = false
        dismiss.font = .systemFont(ofSize: 10, weight: .medium)
        dismiss.contentTintColor = SpotlightTokens.muted
        dismiss.toolTip = "关闭建议（切换 Tab 后仍保持关闭）"
        actionsStack.addArrangedSubview(dismiss)
    }

    @objc private func actionTapped(_ sender: NSButton) {
        let idx = sender.tag
        guard idx >= 0, idx < actions.count else { return }
        onAction?(actions[idx])
    }

    @objc private func dismissActionsTapped() {
        onDismissActions?()
    }

    private func applyAttributedText(_ text: String, color: NSColor, side: ChatBubbleSide) {
        let paragraph = NSMutableParagraphStyle()
        paragraph.alignment = side == .trailing ? .right : .left
        paragraph.lineBreakMode = .byWordWrapping
        paragraph.allowsDefaultTighteningForTruncation = false
        let attrs: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 13),
            .foregroundColor: color,
            .paragraphStyle: paragraph,
        ]
        textView.textStorage?.setAttributedString(NSAttributedString(string: text, attributes: attrs))
        textView.alignment = side == .trailing ? .right : .left
    }

    func selectedText() -> String? {
        let range = textView.selectedRange()
        guard range.length > 0 else { return nil }
        let ns = textView.string as NSString
        guard range.location + range.length <= ns.length else { return nil }
        return ns.substring(with: range)
    }

    func preferredHeight(forWidth width: CGFloat) -> CGFloat {
        let textWidth = ChatBubbleLayout.rowContentWidth(transcriptWidth: width)
        guard let container = textView.textContainer, let layout = textView.layoutManager else {
            return ChatBubbleLayout.rowHeight(forTextHeight: 18)
        }
        // Measure against the full usable column — never shrink-to-fit glyph width.
        container.containerSize = NSSize(width: textWidth, height: CGFloat.greatestFiniteMagnitude)
        layout.ensureLayout(for: container)
        let used = layout.usedRect(for: container).height
        let inset = textView.textContainerInset.height * 2
        var height = ChatBubbleLayout.rowHeight(forTextHeight: used + inset)
        if !actionsStack.isHidden, !actions.isEmpty {
            height += 28
        }
        return height
    }

    override func layout() {
        super.layout()
        let insetX = ChatBubbleLayout.horizontalInset
        let textWidth = ChatBubbleLayout.rowContentWidth(transcriptWidth: bounds.width)
        guard let container = textView.textContainer, let layout = textView.layoutManager else { return }
        container.containerSize = NSSize(width: textWidth, height: CGFloat.greatestFiniteMagnitude)
        layout.ensureLayout(for: container)
        let used = layout.usedRect(for: container)
        let inset = textView.textContainerInset.height * 2
        let textH = ChatBubbleLayout.rowHeight(forTextHeight: used.height + inset)
        // Full-width text column; alignment comes from paragraph style (right for user).
        // AppKit y grows upward: text at top of row, chips below.
        let chipsH: CGFloat = (!actionsStack.isHidden && !actions.isEmpty) ? 26 : 0
        let rowH = textH + (chipsH > 0 ? chipsH + 2 : 0)
        textView.frame = NSRect(x: insetX, y: chipsH > 0 ? chipsH + 2 : 0, width: textWidth, height: textH)
        if chipsH > 0 {
            actionsStack.frame = NSRect(x: insetX, y: 0, width: textWidth, height: chipsH)
        } else {
            actionsStack.frame = .zero
        }
        if abs(frame.size.height - rowH) > 0.5 {
            frame.size.height = rowH
        }
    }
}

// MARK: - Sessions panel

@MainActor
private final class ChatSessionsPanelView: NSView {
    private let searchField = NSTextField()
    private let scroll = NSScrollView()
    private let stack = NSStackView()
    private let emptyLabel = NSTextField(labelWithString: "暂无会话")
    private let newButton = NSButton(title: "新聊天", target: nil, action: nil)
    private let closeButton = NSButton(title: "关闭", target: nil, action: nil)

    private var allSessions: [ChatSessionSummaryView] = []
    private var currentSessionId: String?
    private var busy = false

    var onSelect: ((String) -> Void)?
    var onRename: ((String, String) -> Void)?
    var onDelete: ((String) -> Void)?
    var onNewChat: (() -> Void)?
    var onDismiss: (() -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 10
        layer?.borderWidth = 1
        refreshTheme()

        addSubview(searchField)
        addSubview(scroll)
        addSubview(emptyLabel)
        addSubview(newButton)
        addSubview(closeButton)

        searchField.placeholderString = "搜索会话"
        searchField.isBordered = true
        searchField.bezelStyle = .roundedBezel
        searchField.font = .systemFont(ofSize: 12)
        searchField.target = self
        searchField.action = #selector(queryChanged)

        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        scroll.borderType = .noBorder
        scroll.documentView = stack
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 2
        stack.edgeInsets = NSEdgeInsets(top: 2, left: 2, bottom: 2, right: 2)

        emptyLabel.font = .systemFont(ofSize: 11)
        emptyLabel.textColor = SpotlightTokens.muted
        emptyLabel.alignment = .center

        newButton.target = self
        newButton.action = #selector(newChat)
        newButton.isBordered = false
        newButton.font = .systemFont(ofSize: 11, weight: .semibold)
        newButton.contentTintColor = SpotlightTokens.accent

        closeButton.target = self
        closeButton.action = #selector(dismiss)
        closeButton.isBordered = false
        closeButton.font = .systemFont(ofSize: 11)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func render(sessions: [ChatSessionSummaryView], currentSessionId: String?, busy: Bool) {
        allSessions = sessions
        self.currentSessionId = currentSessionId
        self.busy = busy
        rebuildRows()
        needsLayout = true
    }

    func refreshTheme() {
        layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.surfaceElevated(opacityPercent: 96), in: self)
        layer?.borderColor = SpotlightTokens.cg(SpotlightTokens.lineStrong, in: self)
        emptyLabel.textColor = SpotlightTokens.muted
        newButton.contentTintColor = SpotlightTokens.accent
        rebuildRows()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refreshTheme()
    }

    override func layout() {
        super.layout()
        let pad: CGFloat = 8
        searchField.frame = NSRect(x: pad, y: bounds.height - 30, width: bounds.width - pad * 2, height: 22)
        newButton.frame = NSRect(x: pad, y: 6, width: 56, height: 22)
        closeButton.frame = NSRect(x: bounds.width - pad - 40, y: 6, width: 40, height: 22)
        let listTop = searchField.frame.minY - 6
        let listBottom: CGFloat = 32
        scroll.frame = NSRect(
            x: pad,
            y: listBottom,
            width: bounds.width - pad * 2,
            height: max(40, listTop - listBottom)
        )
        emptyLabel.frame = scroll.frame
        let rowW = scroll.contentSize.width
        stack.frame = NSRect(x: 0, y: 0, width: rowW, height: max(scroll.contentSize.height, CGFloat(stack.arrangedSubviews.count) * 44))
        for view in stack.arrangedSubviews {
            view.frame.size.width = rowW
        }
    }

    @objc private func queryChanged() {
        rebuildRows()
    }

    private func rebuildRows() {
        for v in stack.arrangedSubviews {
            stack.removeArrangedSubview(v)
            v.removeFromSuperview()
        }
        let filtered = ChatSessionFiltering.filter(allSessions, query: searchField.stringValue)
        emptyLabel.isHidden = !filtered.isEmpty
        scroll.isHidden = filtered.isEmpty
        for session in filtered {
            let row = ChatSessionRowView()
            row.configure(
                session: session,
                selected: session.id == currentSessionId,
                busy: busy
            )
            row.onOpen = { [weak self] in self?.onSelect?(session.id) }
            row.onRename = { [weak self] in self?.promptRename(session) }
            row.onDelete = { [weak self] in self?.confirmDelete(session) }
            stack.addArrangedSubview(row)
            row.translatesAutoresizingMaskIntoConstraints = false
            row.heightAnchor.constraint(equalToConstant: 42).isActive = true
            row.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        }
        needsLayout = true
    }

    private func promptRename(_ session: ChatSessionSummaryView) {
        let alert = NSAlert()
        alert.messageText = "重命名会话"
        alert.informativeText = session.title
        let field = NSTextField(string: session.title)
        field.frame = NSRect(x: 0, y: 0, width: 240, height: 24)
        alert.accessoryView = field
        alert.addButton(withTitle: "保存")
        alert.addButton(withTitle: "取消")
        let response = alert.runModal()
        if response == .alertFirstButtonReturn {
            let title = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
            if !title.isEmpty {
                onRename?(session.id, title)
            }
        }
    }

    private func confirmDelete(_ session: ChatSessionSummaryView) {
        let alert = NSAlert()
        alert.messageText = "删除会话？"
        alert.informativeText = "将删除「\(session.title)」，此操作不可撤销。"
        alert.alertStyle = .warning
        alert.addButton(withTitle: "删除")
        alert.addButton(withTitle: "取消")
        if alert.runModal() == .alertFirstButtonReturn {
            onDelete?(session.id)
        }
    }

    @objc private func newChat() { onNewChat?() }
    @objc private func dismiss() { onDismiss?() }
}

@MainActor
private final class ChatSessionRowView: NSView {
    private let titleLabel = NSTextField(labelWithString: "")
    private let metaLabel = NSTextField(labelWithString: "")
    private let renameButton = NSButton(title: "改名", target: nil, action: nil)
    private let deleteButton = NSButton(title: "删除", target: nil, action: nil)

    var onOpen: (() -> Void)?
    var onRename: (() -> Void)?
    var onDelete: (() -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 6
        for v in [titleLabel, metaLabel, renameButton, deleteButton] {
            addSubview(v)
        }
        titleLabel.font = .systemFont(ofSize: 12, weight: .medium)
        titleLabel.textColor = SpotlightTokens.text
        titleLabel.lineBreakMode = .byTruncatingTail
        metaLabel.font = .systemFont(ofSize: 10)
        metaLabel.textColor = SpotlightTokens.muted
        metaLabel.lineBreakMode = .byTruncatingTail

        renameButton.target = self
        renameButton.action = #selector(rename)
        renameButton.isBordered = false
        renameButton.font = .systemFont(ofSize: 10)
        renameButton.contentTintColor = SpotlightTokens.muted

        deleteButton.target = self
        deleteButton.action = #selector(deleteSession)
        deleteButton.isBordered = false
        deleteButton.font = .systemFont(ofSize: 10)
        deleteButton.contentTintColor = SpotlightTokens.muted
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func configure(session: ChatSessionSummaryView, selected: Bool, busy: Bool) {
        titleLabel.stringValue = session.title
        let when = session.updatedAt > 0
            ? TimeDisplay.formatRelativePast(session.updatedAt)
            : ""
        metaLabel.stringValue = [when, session.model].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
        titleLabel.textColor = SpotlightTokens.text
        metaLabel.textColor = SpotlightTokens.muted
        renameButton.contentTintColor = SpotlightTokens.muted
        deleteButton.contentTintColor = SpotlightTokens.muted
        layer?.backgroundColor = selected
            ? SpotlightTokens.cg(SpotlightTokens.accent.withAlphaComponent(0.14), in: self)
            : NSColor.clear.cgColor
        renameButton.isEnabled = !busy
        deleteButton.isEnabled = !busy
        needsLayout = true
    }

    override func layout() {
        super.layout()
        let textX = SpotlightLayout.listRowHorizontalPadding
        let actionsW = SpotlightLayout.listChatActionsWidth
        deleteButton.frame = NSRect(x: bounds.width - 40, y: 10, width: 36, height: 20)
        renameButton.frame = NSRect(x: deleteButton.frame.minX - 40, y: 10, width: 36, height: 20)
        let textW = max(40, bounds.width - textX - actionsW - 4)
        // Title and meta (tag-like) share one leading edge; actions share the trailing rail.
        titleLabel.frame = NSRect(x: textX, y: 20, width: textW, height: 16)
        metaLabel.frame = NSRect(x: textX, y: 4, width: textW, height: 14)
    }

    override func mouseDown(with event: NSEvent) {
        onOpen?()
    }

    @objc private func rename() { onRename?() }
    @objc private func deleteSession() { onDelete?() }
}
