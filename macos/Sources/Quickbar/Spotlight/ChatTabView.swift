import AppKit
import QuickbarKit

/// Chat transcript + controls. Input is the Spotlight search field (Enter to send).
@MainActor
final class ChatTabView: NSView {
    private let header = NSView()
    private let modelButton = NSPopUpButton(frame: .zero, pullsDown: false)
    private let localityLabel = NSTextField(labelWithString: "")
    private let newButton = NSButton(title: "新聊天", target: nil, action: nil)
    private let sessionsButton = NSButton(title: "会话", target: nil, action: nil)
    private let stopButton = NSButton(title: "停止", target: nil, action: nil)
    private let retryButton = NSButton(title: "重试", target: nil, action: nil)
    private let scroll = NSScrollView()
    private let doc = NSTextView()
    private let statusLabel = NSTextField(labelWithString: "")
    private let emptyLabel = NSTextField(labelWithString: "在上方输入，按 Enter 发送")

    private var messages: [ChatMessageView] = []
    private var streaming = false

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
        retryButton.isHidden = streaming || messages.last(where: { $0.role == "user" }) == nil
        emptyLabel.isHidden = !messages.isEmpty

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
        needsLayout = true
    }

    private func setup() {
        for v in [header, scroll, statusLabel, emptyLabel] {
            addSubview(v)
        }
        header.addSubview(modelButton)
        header.addSubview(localityLabel)
        header.addSubview(newButton)
        header.addSubview(sessionsButton)
        header.addSubview(stopButton)
        header.addSubview(retryButton)

        modelButton.target = self
        modelButton.action = #selector(modelChanged)
        modelButton.font = .systemFont(ofSize: 11)

        localityLabel.font = .systemFont(ofSize: 10, weight: .medium)
        localityLabel.textColor = SpotlightTokens.muted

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

        var trailingX = header.bounds.width
        sessionsButton.frame = NSRect(x: trailingX - 48, y: 0, width: 48, height: 24)
        trailingX = sessionsButton.frame.minX
        newButton.frame = NSRect(x: trailingX - 56, y: 0, width: 52, height: 24)
        trailingX = newButton.frame.minX
        stopButton.frame = NSRect(x: trailingX - 48, y: 0, width: 44, height: 24)
        retryButton.frame = NSRect(x: trailingX - 48, y: 0, width: 44, height: 24)

        statusLabel.frame = NSRect(x: pad, y: pad, width: bounds.width - pad * 2, height: 14)
        let top = header.frame.minY - 6
        let bottom = statusLabel.frame.maxY + 4
        scroll.frame = NSRect(x: pad, y: bottom, width: bounds.width - pad * 2, height: max(40, top - bottom))
        doc.frame = NSRect(origin: .zero, size: scroll.contentSize)
        emptyLabel.frame = scroll.frame.insetBy(dx: 24, dy: 40)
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

    @objc private func stop() { onStop?() }
    @objc private func retry() { onRetry?() }
    @objc private func newChat() { onNewChat?() }
    @objc private func showSessions() { onShowSessions?() }
    @objc private func modelChanged() {
        if let title = modelButton.titleOfSelectedItem {
            onModelChange?(title)
        }
    }
}
