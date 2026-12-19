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
    private let newButton = NSButton(title: "新对话", target: nil, action: nil)
    private let copyLastButton = NSButton(title: "复制回复", target: nil, action: nil)
    private let stopButton = NSButton(title: "停止", target: nil, action: nil)
    private let retryButton = NSButton(title: "重试", target: nil, action: nil)
    private let scroll = NSScrollView()
    private let transcriptRoot = ChatTranscriptRootView()
    private var messageRows: [ChatMessageRowView] = []
    private let statusLabel = NSTextField(labelWithString: "")
    private let emptyLabel = NSTextField(labelWithString: ChatEmptyStateLogic.emptyCopy)
    private let jumpBottomButton = NSButton(title: "回到底部", target: nil, action: nil)

    /// Inline actionable error strip inside the chat body (item 14).
    private let errorStrip = NSView()
    private let errorTitle = NSTextField(labelWithString: "")
    private let errorDetail = NSTextField(labelWithString: "")
    private let errorActions = NSStackView()
    private let dismissErrorButton = NSButton(title: "关闭", target: nil, action: nil)

    private var messages: [ChatMessageView] = []
    private var items: [ChatEventItemView] = []
    private var visibleRows: [ChatEventLog.VisibleRow] = []
    private var streaming = false
    private var lastFocusToken: UInt64 = 0
    private var currentActions: [ChatRecoveryAction] = []
    private var userScrolledAway = false
    private var observingScroll = false
    private var suggestionVisibility: ((String) -> Bool)?

    var onStop: (() -> Void)?
    var onNewChat: (() -> Void)?
    var onModelChange: ((String) -> Void)?
    var onEffortChange: ((String) -> Void)?
    var onRetry: (() -> Void)?
    var onRegenerate: ((Int) -> Void)?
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
        items: [ChatEventItemView] = [],
        streaming: Bool,
        status: String?,
        models: [String],
        effort: String = "default",
        error: ChatErrorPresentation?,
        recoveryBusy: Bool,
        focusModelPickerToken: UInt64,
        suggestionVisibility: ((String) -> Bool)? = nil
    ) {
        let wasStreaming = self.streaming
        self.streaming = streaming
        self.messages = messages
        self.items = items.isEmpty ? ChatEventLog.items(fromMessages: messages) : items
        self.visibleRows = ChatEventLog.visibleRows(from: self.items)
        self.suggestionVisibility = suggestionVisibility
        localityLabel.isHidden = true
        providerStatusLabel.stringValue = providerStatus.isEmpty ? locality : providerStatus
        statusLabel.stringValue = status ?? title
        stopButton.isHidden = !streaming
        let lastAssistant = messages.last(where: { $0.role == "assistant" })?.content
        retryButton.isHidden = !ChatRegenerateLogic.showsRetry(
            streaming: streaming,
            hasErrorBanner: error != nil,
            lastAssistantContent: lastAssistant
        )
        copyLastButton.isHidden = ChatMessageActions.lastAssistantContent(in: messages) == nil
        emptyLabel.isHidden = !visibleRows.isEmpty || error != nil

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
        for v in [header, scroll, errorStrip, statusLabel, emptyLabel, jumpBottomButton] {
            addSubview(v)
        }
        header.addSubview(modelButton)
        header.addSubview(effortButton)
        header.addSubview(localityLabel)
        header.addSubview(providerStatusLabel)
        header.addSubview(newButton)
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
        newButton.toolTip = ChatEmptyStateLogic.newChatTooltip
        newButton.refusesFirstResponder = true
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
        emptyLabel.maximumNumberOfLines = 2
        emptyLabel.isSelectable = false
        emptyLabel.refusesFirstResponder = true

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
        while messageRows.count > visibleRows.count {
            let row = messageRows.removeLast()
            row.removeFromSuperview()
        }
        let menu = makeTranscriptMenu()
        let lastMessageOrdinal = visibleRows.last(where: { $0.kind == .message })?.item.ordinal
        var nextMessageIndex = 0
        for (index, visible) in visibleRows.enumerated() {
            if index >= messageRows.count {
                let row = ChatMessageRowView()
                messageRows.append(row)
                transcriptRoot.addSubview(row)
            }
            let row = messageRows[index]
            row.messageIndex = index
            switch visible.kind {
            case .message:
                let msg = visible.message ?? ChatMessageView(
                    role: visible.item.role ?? "assistant",
                    content: visible.item.content ?? "",
                    createdAt: visible.item.createdAt
                )
                let chatMessageIndex = nextMessageIndex
                nextMessageIndex += 1
                let isLastMessage = visible.item.ordinal == lastMessageOrdinal
                let display = ChatSuggestedActions.displayText(
                    for: msg,
                    streaming: streaming,
                    isLast: isLastMessage
                )
                let actions: [ChatSuggestedActions.Action]
                let messageKey = msg.messageId ?? msg.id
                let suggestionsAllowed = suggestionVisibility?(messageKey) ?? true
                if msg.role == "assistant", !(streaming && isLastMessage), suggestionsAllowed {
                    actions = ChatSuggestedActions.actions(for: msg)
                } else {
                    actions = []
                }
                let isThinking = msg.role == "assistant"
                    && msg.content.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                    && streaming
                    && isLastMessage
                let isError = ChatBubbleLayout.isErrorContent(msg.content)
                let canRegenerate = ChatRegenerateLogic.showsRegenerate(
                    role: msg.role,
                    content: msg.content,
                    streaming: streaming
                )
                row.configure(
                    text: display,
                    copyText: msg.content,
                    tooltip: nil,
                    side: ChatBubbleLayout.side(forRole: msg.role),
                    isError: isError,
                    isThinking: isThinking,
                    compact: false,
                    tone: .normal,
                    menu: menu,
                    actions: actions,
                    richText: true,
                    canRegenerate: canRegenerate,
                    regenerateEnabled: !streaming
                )
                row.chatMessageIndex = chatMessageIndex
                row.onAction = { [weak self] action in
                    self?.onSuggestedAction?(action)
                }
                row.onDismissActions = { [weak self] in
                    self?.onDismissSuggestions?(messageKey)
                }
                row.onRegenerate = { [weak self] in
                    guard let self, !self.streaming else { return }
                    self.onRegenerate?(chatMessageIndex)
                }
                row.onLayoutChanged = { [weak self] in
                    self?.layoutTranscriptStack()
                    if ChatScrollPolicy.shouldAutoFollow(userScrolledAway: self?.userScrolledAway ?? false) {
                        self?.scrollToBottom(animated: false)
                    }
                }
            case .toolCall:
                row.configure(
                    text: visible.line.display,
                    copyText: visible.line.full,
                    tooltip: visible.line.truncated ? visible.line.full : nil,
                    side: .leading,
                    isError: false,
                    isThinking: false,
                    compact: true,
                    tone: .muted,
                    menu: menu,
                    actions: []
                )
                row.onAction = nil
                row.onDismissActions = nil
                row.onRegenerate = nil
                row.onLayoutChanged = nil
                row.chatMessageIndex = -1
            case .toolResult(let ok):
                row.configure(
                    text: visible.line.display,
                    copyText: visible.line.full,
                    tooltip: visible.line.truncated ? visible.line.full : visible.line.full,
                    side: .leading,
                    isError: false,
                    isThinking: false,
                    compact: true,
                    tone: ok ? .normal : .failure,
                    menu: menu,
                    actions: []
                )
                row.onAction = nil
                row.onDismissActions = nil
                row.onRegenerate = nil
                row.onLayoutChanged = nil
                row.chatMessageIndex = -1
            case .error:
                row.configure(
                    text: visible.line.display,
                    copyText: visible.line.full,
                    tooltip: nil,
                    side: .leading,
                    isError: true,
                    isThinking: false,
                    compact: false,
                    tone: .normal,
                    menu: menu,
                    actions: []
                )
                row.onAction = nil
                row.onDismissActions = nil
                row.onRegenerate = nil
                row.onLayoutChanged = nil
                row.chatMessageIndex = -1
            case .meta:
                row.configure(
                    text: visible.line.display,
                    copyText: "",
                    tooltip: nil,
                    side: .leading,
                    isError: false,
                    isThinking: false,
                    compact: true,
                    tone: .muted,
                    menu: NSMenu(),
                    actions: [],
                    selectable: false
                )
                row.onAction = nil
                row.onDismissActions = nil
                row.onRegenerate = nil
                row.onLayoutChanged = nil
                row.chatMessageIndex = -1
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
        } else if streaming || !visibleRows.isEmpty {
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
        onNewChat?()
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
        guard idx >= 0, idx < visibleRows.count else {
            copyLastReply()
            return
        }
        let text: String
        if idx >= 0, idx < visibleRows.count {
            let row = visibleRows[idx]
            if row.kind == .meta {
                copyLastReply()
                return
            }
            if row.kind == .message, let msg = row.message {
                text = msg.content.isEmpty
                    ? ChatBubbleLayout.displayContent(
                        for: msg,
                        streaming: streaming,
                        isLast: idx == visibleRows.count - 1
                    )
                    : msg.content
            } else {
                text = row.line.full
            }
        } else {
            copyLastReply()
            return
        }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    @objc private func copyNearestCodeBlock() {
        let idx = messageIndexAtCaret()
        let content: String
        if idx >= 0, idx < visibleRows.count, let msg = visibleRows[idx].message {
            content = msg.content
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
        return visibleRows.count - 1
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
    private let regenerateButton = NSButton(title: "重新生成", target: nil, action: nil)
    private var proseViews: [ChatProseTextView] = []
    private var codeViews: [ChatCodeBlockView] = []
    private var segmentOrder: [Segment] = []
    private var expandedBlocks: Set<Int> = []
    private var side: ChatBubbleSide = .leading
    private var cachedText = ""
    private var copyText = ""
    private var compact = false
    private var richText = false
    private var canRegenerate = false
    private var hovering = false
    private var actions: [ChatSuggestedActions.Action] = []
    private var bodyColor: NSColor = .labelColor
    var messageIndex: Int = 0
    var chatMessageIndex: Int = -1
    var onAction: ((ChatSuggestedActions.Action) -> Void)?
    var onDismissActions: (() -> Void)?
    var onRegenerate: (() -> Void)?
    var onLayoutChanged: (() -> Void)?

    private enum Segment {
        case prose(Int)
        case code(Int)
    }

    enum Tone {
        case normal
        case muted
        case failure
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        addSubview(textView)
        addSubview(actionsStack)
        addSubview(regenerateButton)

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

        regenerateButton.isBordered = false
        regenerateButton.font = .systemFont(ofSize: 11, weight: .medium)
        regenerateButton.contentTintColor = SpotlightTokens.accent
        regenerateButton.target = self
        regenerateButton.action = #selector(regenerateTapped)
        regenerateButton.isHidden = true
        regenerateButton.toolTip = "用此前对话重新生成这条回复"
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        for area in trackingAreas {
            removeTrackingArea(area)
        }
        addTrackingArea(
            NSTrackingArea(
                rect: bounds,
                options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect],
                owner: self,
                userInfo: nil
            )
        )
    }

    override func mouseEntered(with event: NSEvent) {
        hovering = true
        updateRegenerateVisibility()
    }

    override func mouseExited(with event: NSEvent) {
        hovering = false
        updateRegenerateVisibility()
    }

    func configure(
        text: String,
        copyText: String? = nil,
        tooltip: String? = nil,
        side: ChatBubbleSide,
        isError: Bool,
        isThinking: Bool,
        compact: Bool = false,
        tone: Tone = .normal,
        menu: NSMenu,
        actions: [ChatSuggestedActions.Action] = [],
        selectable: Bool = true,
        richText: Bool = false,
        canRegenerate: Bool = false,
        regenerateEnabled: Bool = true
    ) {
        self.side = side
        cachedText = text
        self.copyText = copyText ?? text
        self.compact = compact
        self.richText = richText && !compact
        self.canRegenerate = canRegenerate
        self.actions = actions
        textView.isSelectable = selectable
        textView.menu = selectable ? menu : nil
        textView.toolTip = tooltip
        toolTip = tooltip
        textView.font = compact ? .systemFont(ofSize: selectable ? 11 : 10) : .systemFont(ofSize: 13)
        let color: NSColor
        if isThinking {
            color = SpotlightTokens.muted
        } else if tone == .failure {
            color = SpotlightTokens.statusFailure
        } else if tone == .muted {
            color = SpotlightTokens.muted
        } else if isError {
            color = SpotlightTokens.text
        } else if side == .trailing {
            // Slight accent tint distinguishes user lines without a bubble.
            color = SpotlightTokens.userMessageText
        } else {
            color = SpotlightTokens.text
        }
        bodyColor = color
        regenerateButton.isEnabled = regenerateEnabled
        regenerateButton.contentTintColor = SpotlightTokens.accent
        if self.richText {
            textView.isHidden = true
            rebuildRichSegments(text: text, color: color, menu: selectable ? menu : nil)
        } else {
            textView.isHidden = false
            clearRichSegments()
            applyAttributedText(text, color: color, side: side)
        }
        rebuildActionChips()
        updateRegenerateVisibility()
        needsLayout = true
    }

    private func rebuildRichSegments(text: String, color: NSColor, menu: NSMenu?) {
        let blocks = ChatMarkdownRender.parseBlocks(text)
        let signature = blocks.map { block -> String in
            switch block {
            case .prose: return "p"
            case .code: return "c"
            }
        }
        let current = segmentOrder.map { segment -> String in
            switch segment {
            case .prose: return "p"
            case .code: return "c"
            }
        }
        if signature != current {
            clearRichSegments()
            expandedBlocks.removeAll()
            var proseIndex = 0
            var codeIndex = 0
            for block in blocks {
                switch block {
                case .prose:
                    let view = ChatProseTextView()
                    view.menu = menu
                    addSubview(view)
                    proseViews.append(view)
                    segmentOrder.append(.prose(proseIndex))
                    proseIndex += 1
                case .code:
                    let view = ChatCodeBlockView()
                    let capturedIndex = codeIndex
                    view.onExpandChanged = { [weak self, weak view] in
                        guard let self, let view else { return }
                        if view.isExpanded {
                            self.expandedBlocks.insert(capturedIndex)
                        } else {
                            self.expandedBlocks.remove(capturedIndex)
                        }
                        self.onLayoutChanged?()
                    }
                    addSubview(view)
                    codeViews.append(view)
                    segmentOrder.append(.code(codeIndex))
                    codeIndex += 1
                }
            }
        }
        var proseIndex = 0
        var codeIndex = 0
        for block in blocks {
            switch block {
            case .prose(let prose):
                if proseIndex < proseViews.count {
                    let view = proseViews[proseIndex]
                    view.menu = menu
                    view.textStorage?.setAttributedString(
                        ChatMarkdownAttributed.prose(prose, color: color, side: side, fontSize: 13)
                    )
                    view.alignment = side == .trailing ? .right : .left
                }
                proseIndex += 1
            case .code(let code):
                if codeIndex < codeViews.count {
                    let view = codeViews[codeIndex]
                    view.refreshTheme()
                    view.configure(
                        language: code.language,
                        code: code.code,
                        expanded: expandedBlocks.contains(codeIndex)
                    )
                }
                codeIndex += 1
            }
        }
    }

    private func clearRichSegments() {
        for view in proseViews { view.removeFromSuperview() }
        for view in codeViews { view.removeFromSuperview() }
        proseViews.removeAll()
        codeViews.removeAll()
        segmentOrder.removeAll()
    }

    private func updateRegenerateVisibility() {
        regenerateButton.isHidden = !(canRegenerate && hovering)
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

    @objc private func regenerateTapped() {
        guard canRegenerate, regenerateButton.isEnabled else { return }
        onRegenerate?()
    }

    private func applyAttributedText(_ text: String, color: NSColor, side: ChatBubbleSide) {
        let paragraph = NSMutableParagraphStyle()
        paragraph.alignment = side == .trailing ? .right : .left
        paragraph.lineBreakMode = .byWordWrapping
        paragraph.allowsDefaultTighteningForTruncation = false
        let attrs: [NSAttributedString.Key: Any] = [
            .font: textView.font ?? NSFont.systemFont(ofSize: compact ? 11 : 13),
            .foregroundColor: color,
            .paragraphStyle: paragraph,
        ]
        textView.textStorage?.setAttributedString(NSAttributedString(string: text, attributes: attrs))
        textView.alignment = side == .trailing ? .right : .left
    }

    func selectedText() -> String? {
        if richText {
            for view in proseViews {
                let range = view.selectedRange()
                if range.length > 0 {
                    let ns = view.string as NSString
                    if range.location + range.length <= ns.length {
                        return ns.substring(with: range)
                    }
                }
            }
            for view in codeViews {
                if let text = view.selectedText(), !text.isEmpty {
                    return text
                }
            }
            return nil
        }
        let range = textView.selectedRange()
        guard range.length > 0 else { return nil }
        let ns = textView.string as NSString
        guard range.location + range.length <= ns.length else { return nil }
        return ns.substring(with: range)
    }

    func preferredHeight(forWidth width: CGFloat) -> CGFloat {
        let textWidth = ChatBubbleLayout.rowContentWidth(transcriptWidth: width)
        var height: CGFloat
        if richText {
            height = richContentHeight(textWidth: textWidth)
        } else {
            guard let container = textView.textContainer, let layout = textView.layoutManager else {
                return ChatBubbleLayout.rowHeight(forTextHeight: 18)
            }
            container.containerSize = NSSize(width: textWidth, height: CGFloat.greatestFiniteMagnitude)
            layout.ensureLayout(for: container)
            let used = layout.usedRect(for: container).height
            let inset = textView.textContainerInset.height * 2
            height = ChatBubbleLayout.rowHeight(forTextHeight: used + inset)
            if compact {
                height = max(22, used + inset + 4)
            }
        }
        if !actionsStack.isHidden, !actions.isEmpty {
            height += 28
        }
        return height
    }

    override func layout() {
        super.layout()
        let insetX = ChatBubbleLayout.horizontalInset
        let textWidth = ChatBubbleLayout.rowContentWidth(transcriptWidth: bounds.width)
        let chipsH: CGFloat = (!actionsStack.isHidden && !actions.isEmpty) ? 26 : 0
        if richText {
            let contentH = richContentHeight(textWidth: textWidth)
            let rowH = contentH + (chipsH > 0 ? chipsH + 2 : 0)
            layoutRichSegments(
                textWidth: textWidth,
                insetX: insetX,
                contentHeight: contentH,
                chipsH: chipsH
            )
            if chipsH > 0 {
                actionsStack.frame = NSRect(x: insetX, y: 0, width: textWidth, height: chipsH)
            } else {
                actionsStack.frame = .zero
            }
            regenerateButton.sizeToFit()
            let regenW = max(64, regenerateButton.fittingSize.width + 8)
            regenerateButton.frame = NSRect(
                x: bounds.width - regenW - 2,
                y: max(0, rowH - 20),
                width: regenW,
                height: 18
            )
            if abs(frame.size.height - rowH) > 0.5 {
                frame.size.height = rowH
            }
            return
        }
        guard let container = textView.textContainer, let layout = textView.layoutManager else { return }
        container.containerSize = NSSize(width: textWidth, height: CGFloat.greatestFiniteMagnitude)
        layout.ensureLayout(for: container)
        let used = layout.usedRect(for: container)
        let inset = textView.textContainerInset.height * 2
        let textH = ChatBubbleLayout.rowHeight(forTextHeight: used.height + inset)
        // Full-width text column; alignment comes from paragraph style (right for user).
        // AppKit y grows upward: text at top of row, chips below.
        let rowH = textH + (chipsH > 0 ? chipsH + 2 : 0)
        textView.frame = NSRect(x: insetX, y: chipsH > 0 ? chipsH + 2 : 0, width: textWidth, height: textH)
        if chipsH > 0 {
            actionsStack.frame = NSRect(x: insetX, y: 0, width: textWidth, height: chipsH)
        } else {
            actionsStack.frame = .zero
        }
        regenerateButton.frame = .zero
        if abs(frame.size.height - rowH) > 0.5 {
            frame.size.height = rowH
        }
    }

    private func richContentHeight(textWidth: CGFloat) -> CGFloat {
        var height: CGFloat = 0
        for segment in segmentOrder {
            switch segment {
            case .prose(let idx):
                height += proseHeight(proseViews[idx], textWidth: textWidth)
            case .code(let idx):
                height += codeViews[idx].preferredHeight(forWidth: textWidth) + 6
            }
        }
        return max(28, height)
    }

    private func proseHeight(_ view: ChatProseTextView, textWidth: CGFloat) -> CGFloat {
        guard let container = view.textContainer, let layout = view.layoutManager else {
            return 22
        }
        container.containerSize = NSSize(width: textWidth, height: CGFloat.greatestFiniteMagnitude)
        layout.ensureLayout(for: container)
        let used = layout.usedRect(for: container).height
        let inset = view.textContainerInset.height * 2
        return ChatBubbleLayout.rowHeight(forTextHeight: used + inset)
    }

    private func layoutRichSegments(
        textWidth: CGFloat,
        insetX: CGFloat,
        contentHeight: CGFloat,
        chipsH: CGFloat
    ) {
        var top = chipsH + contentHeight + (chipsH > 0 ? 2 : 0)
        for segment in segmentOrder {
            switch segment {
            case .prose(let idx):
                let view = proseViews[idx]
                let h = proseHeight(view, textWidth: textWidth)
                top -= h
                view.frame = NSRect(x: insetX, y: top, width: textWidth, height: h)
            case .code(let idx):
                let view = codeViews[idx]
                let h = view.preferredHeight(forWidth: textWidth)
                top -= h
                view.frame = NSRect(x: insetX, y: top, width: textWidth, height: h)
                top -= 6
            }
        }
    }
}
