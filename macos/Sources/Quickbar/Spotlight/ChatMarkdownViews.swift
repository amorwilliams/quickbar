import AppKit
import QuickbarKit

enum ChatMarkdownAttributed {
    static func prose(
        _ text: String,
        color: NSColor,
        side: ChatBubbleSide,
        fontSize: CGFloat
    ) -> NSAttributedString {
        let paragraph = NSMutableParagraphStyle()
        paragraph.alignment = side == .trailing ? .right : .left
        paragraph.lineBreakMode = .byWordWrapping
        paragraph.allowsDefaultTighteningForTruncation = false
        let baseFont = NSFont.systemFont(ofSize: fontSize)
        let codeFont = NSFont.monospacedSystemFont(ofSize: fontSize, weight: .regular)
        let result = NSMutableAttributedString()
        let spans = ChatMarkdownRender.parseInline(text)
        if spans.isEmpty {
            result.append(NSAttributedString(string: text, attributes: [
                .font: baseFont,
                .foregroundColor: color,
                .paragraphStyle: paragraph,
            ]))
            return result
        }
        for span in spans {
            switch span {
            case .text(let value):
                result.append(NSAttributedString(string: value, attributes: [
                    .font: baseFont,
                    .foregroundColor: color,
                    .paragraphStyle: paragraph,
                ]))
            case .inlineCode(let value):
                result.append(NSAttributedString(string: value, attributes: [
                    .font: codeFont,
                    .foregroundColor: color,
                    .backgroundColor: SpotlightTokens.inlineCodeFill,
                    .paragraphStyle: paragraph,
                ]))
            case .link(let display, let url):
                var attrs: [NSAttributedString.Key: Any] = [
                    .font: baseFont,
                    .foregroundColor: SpotlightTokens.accent,
                    .underlineStyle: NSUnderlineStyle.single.rawValue,
                    .paragraphStyle: paragraph,
                    .toolTip: url,
                ]
                if let parsed = URL(string: url) {
                    attrs[.link] = parsed
                }
                result.append(NSAttributedString(string: display, attributes: attrs))
            }
        }
        return result
    }

    static func code(_ text: String, fontSize: CGFloat = 12) -> NSAttributedString {
        let paragraph = NSMutableParagraphStyle()
        paragraph.alignment = .left
        paragraph.lineBreakMode = .byCharWrapping
        return NSAttributedString(string: text, attributes: [
            .font: NSFont.monospacedSystemFont(ofSize: fontSize, weight: .regular),
            .foregroundColor: SpotlightTokens.text,
            .paragraphStyle: paragraph,
        ])
    }
}

@MainActor
final class ChatProseTextView: NSTextView {
    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        commonInit()
    }

    override init(frame frameRect: NSRect, textContainer container: NSTextContainer?) {
        super.init(frame: frameRect, textContainer: container)
        commonInit()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    private func commonInit() {
        isEditable = false
        isSelectable = true
        isRichText = true
        drawsBackground = false
        isAutomaticLinkDetectionEnabled = false
        textContainerInset = NSSize(width: 0, height: ChatBubbleLayout.verticalPadding)
        textContainer?.lineFragmentPadding = 0
        textContainer?.widthTracksTextView = false
        textContainer?.lineBreakMode = .byWordWrapping
        isVerticallyResizable = true
        isHorizontallyResizable = false
        maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        minSize = .zero
        linkTextAttributes = [
            .foregroundColor: SpotlightTokens.accent,
            .underlineStyle: NSUnderlineStyle.single.rawValue,
            .cursor: NSCursor.pointingHand,
        ]
    }

    override func clicked(onLink link: Any, at charIndex: Int) {
        let url: URL?
        if let value = link as? URL {
            url = value
        } else if let value = link as? String {
            url = URL(string: value)
        } else {
            url = nil
        }
        guard let url, let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https" else {
            return
        }
        NSWorkspace.shared.open(url)
    }
}

@MainActor
final class ChatCodeBlockView: NSView {
    private let languageLabel = NSTextField(labelWithString: "")
    private let copyButton = NSButton(title: "复制", target: nil, action: nil)
    private let codeView = NSTextView()
    private let expandButton = NSButton(title: "", target: nil, action: nil)
    private var rawCode = ""
    private var language: String?
    private var expanded = false
    private var copiedReset: DispatchWorkItem?
    var onCopy: ((String) -> Void)?
    var onExpandChanged: (() -> Void)?

    var isExpanded: Bool { expanded }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 8
        layer?.masksToBounds = true

        languageLabel.font = .systemFont(ofSize: 10, weight: .medium)
        languageLabel.textColor = SpotlightTokens.muted
        languageLabel.alignment = .right
        languageLabel.isSelectable = false

        copyButton.isBordered = false
        copyButton.font = .systemFont(ofSize: 11, weight: .medium)
        copyButton.contentTintColor = SpotlightTokens.accent
        copyButton.target = self
        copyButton.action = #selector(copyTapped)
        copyButton.toolTip = "复制代码"

        expandButton.isBordered = false
        expandButton.font = .systemFont(ofSize: 11, weight: .medium)
        expandButton.contentTintColor = SpotlightTokens.accent
        expandButton.target = self
        expandButton.action = #selector(expandTapped)
        expandButton.isHidden = true

        codeView.isEditable = false
        codeView.isSelectable = true
        codeView.isRichText = true
        codeView.drawsBackground = false
        codeView.textContainerInset = NSSize(width: 0, height: 0)
        codeView.textContainer?.lineFragmentPadding = 0
        codeView.textContainer?.widthTracksTextView = false
        codeView.textContainer?.lineBreakMode = .byCharWrapping
        codeView.isVerticallyResizable = true
        codeView.isHorizontallyResizable = false
        codeView.maxSize = NSSize(
            width: CGFloat.greatestFiniteMagnitude,
            height: CGFloat.greatestFiniteMagnitude
        )
        codeView.minSize = .zero

        addSubview(languageLabel)
        addSubview(copyButton)
        addSubview(codeView)
        addSubview(expandButton)
        refreshTheme()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func refreshTheme() {
        layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.codeBlockFill, in: self)
        languageLabel.textColor = SpotlightTokens.muted
        copyButton.contentTintColor = SpotlightTokens.accent
        expandButton.contentTintColor = SpotlightTokens.accent
    }

    func configure(language: String?, code: String, expanded: Bool) {
        self.language = language
        rawCode = code
        self.expanded = expanded
        let lang = language?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        languageLabel.stringValue = lang
        languageLabel.isHidden = lang.isEmpty
        applyFoldedText()
        needsLayout = true
    }

    func preferredHeight(forWidth width: CGFloat) -> CGFloat {
        layoutCode(width: width)
        let header: CGFloat = 22
        let pad: CGFloat = 8
        let codeH = measuredCodeHeight(width: max(1, width - 20))
        let expandH: CGFloat = expandButton.isHidden ? 0 : 20
        return pad + header + codeH + expandH + pad
    }

    override func layout() {
        super.layout()
        let pad: CGFloat = 8
        copyButton.sizeToFit()
        let copyW = max(36, copyButton.fittingSize.width + 8)
        copyButton.frame = NSRect(
            x: bounds.width - pad - copyW,
            y: bounds.height - pad - 18,
            width: copyW,
            height: 18
        )
        let langW = max(0, copyButton.frame.minX - pad - 8)
        languageLabel.frame = NSRect(
            x: pad,
            y: bounds.height - pad - 16,
            width: langW,
            height: 14
        )
        let expandH: CGFloat = expandButton.isHidden ? 0 : 20
        if expandButton.isHidden {
            expandButton.frame = .zero
        } else {
            expandButton.frame = NSRect(x: pad, y: pad, width: bounds.width - pad * 2, height: 18)
        }
        let codeY = pad + expandH
        let codeH = max(16, languageLabel.frame.minY - 4 - codeY)
        codeView.frame = NSRect(x: 10, y: codeY, width: max(1, bounds.width - 20), height: codeH)
        layoutCode(width: bounds.width)
    }

    func selectedText() -> String? {
        let range = codeView.selectedRange()
        guard range.length > 0 else { return nil }
        let ns = codeView.string as NSString
        guard range.location + range.length <= ns.length else { return nil }
        return ns.substring(with: range)
    }

    private func applyFoldedText() {
        let folded = ChatMarkdownRender.fold(rawCode, expanded: expanded)
        codeView.textStorage?.setAttributedString(ChatMarkdownAttributed.code(folded.text))
        if folded.collapsed {
            expandButton.title = ChatMarkdownRender.expandLabel(lineCount: folded.totalLines)
            expandButton.isHidden = false
        } else if expanded, ChatMarkdownRender.lineCount(rawCode) > ChatMarkdownRender.collapsedLineLimit {
            expandButton.title = "收起"
            expandButton.isHidden = false
        } else {
            expandButton.title = ""
            expandButton.isHidden = true
        }
    }

    private func layoutCode(width: CGFloat) {
        guard let container = codeView.textContainer, let layout = codeView.layoutManager else { return }
        container.containerSize = NSSize(width: max(1, width - 20), height: CGFloat.greatestFiniteMagnitude)
        layout.ensureLayout(for: container)
    }

    private func measuredCodeHeight(width: CGFloat) -> CGFloat {
        guard let container = codeView.textContainer, let layout = codeView.layoutManager else {
            return 16
        }
        container.containerSize = NSSize(width: max(1, width), height: CGFloat.greatestFiniteMagnitude)
        layout.ensureLayout(for: container)
        return max(16, layout.usedRect(for: container).height)
    }

    @objc private func copyTapped() {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(rawCode, forType: .string)
        onCopy?(rawCode)
        copyButton.title = ChatMarkdownRender.copyButtonTitle(copied: true)
        copiedReset?.cancel()
        let work = DispatchWorkItem { [weak self] in
            self?.copyButton.title = ChatMarkdownRender.copyButtonTitle(copied: false)
        }
        copiedReset = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.2, execute: work)
    }

    @objc private func expandTapped() {
        expanded.toggle()
        applyFoldedText()
        onExpandChanged?()
        needsLayout = true
    }
}
