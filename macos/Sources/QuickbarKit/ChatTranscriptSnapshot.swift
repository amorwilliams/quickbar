import Foundation

/// Deterministic transcript export for tests: line structure and button state, no UI dump hooks.
public enum ChatTranscriptSnapshot {
    public struct CodeCopyButton: Equatable, Sendable, Codable {
        public let title: String
        public let payload: String

        public init(title: String, payload: String) {
            self.title = title
            self.payload = payload
        }
    }

    public struct ExpandButton: Equatable, Sendable, Codable {
        public let title: String
        public let totalLines: Int
        public let visibleLines: Int
        public let expanded: Bool

        public init(title: String, totalLines: Int, visibleLines: Int, expanded: Bool) {
            self.title = title
            self.totalLines = totalLines
            self.visibleLines = visibleLines
            self.expanded = expanded
        }
    }

    public struct LinkState: Equatable, Sendable, Codable {
        public let display: String
        public let url: String
        public let tooltip: String

        public init(display: String, url: String, tooltip: String) {
            self.display = display
            self.url = url
            self.tooltip = tooltip
        }
    }

    public struct Export: Equatable, Sendable, Codable {
        public let role: String
        public let side: String
        public let copyText: String
        public let lines: [String]
        public let codeCopyButtons: [CodeCopyButton]
        public let expandButtons: [ExpandButton]
        public let links: [LinkState]
        public let regenerateVisible: Bool
        public let retryVisible: Bool
        public let streaming: Bool

        public init(
            role: String,
            side: String,
            copyText: String,
            lines: [String],
            codeCopyButtons: [CodeCopyButton],
            expandButtons: [ExpandButton],
            links: [LinkState],
            regenerateVisible: Bool,
            retryVisible: Bool,
            streaming: Bool
        ) {
            self.role = role
            self.side = side
            self.copyText = copyText
            self.lines = lines
            self.codeCopyButtons = codeCopyButtons
            self.expandButtons = expandButtons
            self.links = links
            self.regenerateVisible = regenerateVisible
            self.retryVisible = retryVisible
            self.streaming = streaming
        }
    }

    public static func export(
        message: ChatMessageView,
        streaming: Bool,
        isLast: Bool,
        expandedBlockIndexes: Set<Int> = [],
        hasErrorBanner: Bool = false,
        lastAssistantContent: String? = nil
    ) -> Export {
        let display = ChatSuggestedActions.displayText(
            for: message,
            streaming: streaming,
            isLast: isLast
        )
        let blocks = ChatMarkdownRender.parseBlocks(display)
        var lines: [String] = []
        var copyButtons: [CodeCopyButton] = []
        var expandButtons: [ExpandButton] = []
        var links: [LinkState] = []
        var codeIndex = 0

        for block in blocks {
            switch block {
            case .prose(let prose):
                let spans = ChatMarkdownRender.parseInline(prose)
                var proseLine = ""
                for span in spans {
                    switch span {
                    case .text(let text):
                        proseLine += text
                    case .inlineCode(let code):
                        proseLine += code
                        lines.append("inline:\(code)")
                    case .link(let displayText, let url):
                        proseLine += displayText
                        links.append(LinkState(display: displayText, url: url, tooltip: url))
                        lines.append("link:\(url)")
                    }
                }
                let trimmed = proseLine.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmed.isEmpty {
                    lines.append("prose:\(trimmed)")
                }
            case .code(let code):
                let expanded = expandedBlockIndexes.contains(codeIndex)
                let folded = ChatMarkdownRender.fold(code.code, expanded: expanded)
                let lang = code.language ?? ""
                lines.append("code-lang:\(lang)")
                lines.append("code-closed:\(code.isClosed)")
                for line in folded.text.split(separator: "\n", omittingEmptySubsequences: false) {
                    lines.append("code:\(line)")
                }
                copyButtons.append(
                    CodeCopyButton(
                        title: ChatMarkdownRender.copyButtonTitle(copied: false),
                        payload: code.code
                    )
                )
                if folded.collapsed || expanded && code.lineCount > ChatMarkdownRender.collapsedLineLimit {
                    expandButtons.append(
                        ExpandButton(
                            title: folded.collapsed
                                ? ChatMarkdownRender.expandLabel(lineCount: folded.totalLines)
                                : "收起",
                            totalLines: folded.totalLines,
                            visibleLines: ChatMarkdownRender.lineCount(folded.text),
                            expanded: expanded
                        )
                    )
                }
                codeIndex += 1
            }
        }

        return Export(
            role: message.role,
            side: ChatBubbleLayout.side(forRole: message.role).rawValue,
            copyText: ChatMarkdownRender.copyPayload(originalContent: message.content),
            lines: lines,
            codeCopyButtons: copyButtons,
            expandButtons: expandButtons,
            links: links,
            regenerateVisible: ChatRegenerateLogic.showsRegenerate(
                role: message.role,
                content: message.content,
                streaming: streaming && isLast
            ),
            retryVisible: ChatRegenerateLogic.showsRetry(
                streaming: streaming,
                hasErrorBanner: hasErrorBanner,
                lastAssistantContent: lastAssistantContent ?? (message.role == "assistant" ? message.content : nil)
            ),
            streaming: streaming
        )
    }
}
