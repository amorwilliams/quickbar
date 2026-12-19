import Foundation

/// Chat transcript markdown-ish rendering rules (item 69): fenced code, inline code, http(s) links.
public enum ChatMarkdownRender {
    /// Long code blocks fold to this many lines until the user expands them.
    public static let collapsedLineLimit = 12

    public struct CodeBlock: Equatable, Sendable {
        public let language: String?
        public let code: String
        public let isClosed: Bool

        public init(language: String?, code: String, isClosed: Bool) {
            self.language = language
            self.code = code
            self.isClosed = isClosed
        }

        public var lineCount: Int {
            ChatMarkdownRender.lineCount(code)
        }
    }

    public enum Block: Equatable, Sendable {
        case prose(String)
        case code(CodeBlock)
    }

    public enum InlineSpan: Equatable, Sendable {
        case text(String)
        case inlineCode(String)
        case link(display: String, url: String)
    }

    public struct FoldedCode: Equatable, Sendable {
        public let text: String
        public let collapsed: Bool
        public let totalLines: Int

        public init(text: String, collapsed: Bool, totalLines: Int) {
            self.text = text
            self.collapsed = collapsed
            self.totalLines = totalLines
        }
    }

    public struct LinkMatch: Equatable, Sendable {
        public let display: String
        public let url: String
        public let range: Range<String.Index>

        public init(display: String, url: String, range: Range<String.Index>) {
            self.display = display
            self.url = url
            self.range = range
        }
    }

    /// Split a message into prose and fenced code. An unclosed trailing fence is still a code block.
    public static func parseBlocks(_ content: String) -> [Block] {
        let lines = splitLines(content)
        var blocks: [Block] = []
        var prose = ""
        var index = 0
        while index < lines.count {
            let line = lines[index]
            if let language = openingFenceLanguage(line.body) {
                if !prose.isEmpty {
                    blocks.append(.prose(prose))
                    prose = ""
                }
                index += 1
                var codeLines: [String] = []
                var closed = false
                while index < lines.count {
                    if isClosingFence(lines[index].body) {
                        closed = true
                        index += 1
                        break
                    }
                    codeLines.append(lines[index].raw)
                    index += 1
                }
                var code = codeLines.joined()
                if code.hasSuffix("\n") {
                    code.removeLast()
                    if code.hasSuffix("\r") { code.removeLast() }
                }
                blocks.append(.code(CodeBlock(language: language, code: code, isClosed: closed)))
            } else {
                prose += line.raw
                index += 1
            }
        }
        if !prose.isEmpty {
            blocks.append(.prose(prose))
        }
        if blocks.isEmpty, !content.isEmpty {
            return [.prose(content)]
        }
        return blocks
    }

    /// Inline `code` and http(s) links inside a prose segment. Unclosed backticks stay plain text.
    public static func parseInline(_ prose: String) -> [InlineSpan] {
        var spans: [InlineSpan] = []
        var index = prose.startIndex
        var textStart = index
        while index < prose.endIndex {
            if prose[index] == "`", !isFenceTick(prose, at: index) {
                let afterOpen = prose.index(after: index)
                if let close = closingInlineTick(in: prose, from: afterOpen) {
                    if textStart < index {
                        appendProseText(String(prose[textStart..<index]), into: &spans)
                    }
                    let code = String(prose[afterOpen..<close])
                    if !code.isEmpty {
                        spans.append(.inlineCode(code))
                    } else {
                        appendProseText("``", into: &spans)
                    }
                    index = prose.index(after: close)
                    textStart = index
                    continue
                }
            }
            index = prose.index(after: index)
        }
        if textStart < prose.endIndex {
            appendProseText(String(prose[textStart...]), into: &spans)
        }
        return mergeAdjacentText(spans)
    }

    /// http/https URLs only. Bare domains and emails are ignored.
    public static func detectLinks(in text: String) -> [LinkMatch] {
        guard let regex = linkRegex else { return [] }
        let ns = text as NSString
        let full = NSRange(location: 0, length: ns.length)
        var matches: [LinkMatch] = []
        regex.enumerateMatches(in: text, options: [], range: full) { result, _, _ in
            guard let result, result.range.location != NSNotFound else { return }
            let raw = ns.substring(with: result.range)
            let trimmed = trimTrailingURLPunctuation(raw)
            guard !trimmed.isEmpty, let url = normalizedHTTPURL(trimmed) else { return }
            guard let start = Range(result.range, in: text)?.lowerBound else { return }
            let end = text.index(start, offsetBy: trimmed.count)
            matches.append(LinkMatch(display: trimmed, url: url, range: start..<end))
        }
        return matches
    }

    public static func lineCount(_ code: String) -> Int {
        if code.isEmpty { return 0 }
        return code.split(separator: "\n", omittingEmptySubsequences: false).count
    }

    public static func fold(_ code: String, expanded: Bool) -> FoldedCode {
        let total = lineCount(code)
        let shouldCollapse = !expanded && total > collapsedLineLimit
        guard shouldCollapse else {
            return FoldedCode(text: code, collapsed: false, totalLines: total)
        }
        let lines = code.split(separator: "\n", omittingEmptySubsequences: false)
        let shown = lines.prefix(collapsedLineLimit).joined(separator: "\n")
        return FoldedCode(text: shown, collapsed: true, totalLines: total)
    }

    public static func expandLabel(lineCount: Int) -> String {
        "展开全部（\(lineCount) 行）"
    }

    public static func copyButtonTitle(copied: Bool) -> String {
        copied ? "已复制" : "复制"
    }

    /// Original message text for copy. Never injects hidden characters or rewritten URLs.
    public static func copyPayload(originalContent: String) -> String {
        originalContent
    }

    public static func hasFencedCode(_ content: String) -> Bool {
        parseBlocks(content).contains { block in
            if case .code = block { return true }
            return false
        }
    }

    // MARK: - Internals

    private struct Line {
        let body: String
        let raw: String
    }

    private static let linkRegex: NSRegularExpression? = {
        try? NSRegularExpression(
            pattern: #"https?://[^\s<>"'`]+"#,
            options: [.caseInsensitive]
        )
    }()

    private static func splitLines(_ content: String) -> [Line] {
        if content.isEmpty { return [] }
        var lines: [Line] = []
        var start = content.startIndex
        var index = content.startIndex
        while index < content.endIndex {
            if content[index] == "\n" {
                let body = String(content[start..<index])
                let next = content.index(after: index)
                lines.append(Line(body: body, raw: String(content[start..<next])))
                start = next
                index = next
            } else {
                index = content.index(after: index)
            }
        }
        if start < content.endIndex {
            let body = String(content[start...])
            lines.append(Line(body: body, raw: body))
        } else if content.hasSuffix("\n") {
            // Trailing newline already emitted with the previous line.
        }
        return lines
    }

    private static func openingFenceLanguage(_ line: String) -> String?? {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        guard trimmed.hasPrefix("```") else { return nil }
        let info = String(trimmed.dropFirst(3)).trimmingCharacters(in: .whitespaces)
        if info.isEmpty { return .some(nil) }
        let token = info.split(whereSeparator: { $0.isWhitespace }).first.map(String.init) ?? ""
        let language = token.trimmingCharacters(in: .whitespacesAndNewlines)
        return .some(language.isEmpty ? nil : language)
    }

    private static func isClosingFence(_ line: String) -> Bool {
        let trimmed = line.trimmingCharacters(in: .whitespaces)
        guard trimmed.hasPrefix("```") else { return false }
        let rest = trimmed.dropFirst(3).trimmingCharacters(in: .whitespaces)
        return rest.isEmpty
    }

    private static func isFenceTick(_ text: String, at index: String.Index) -> Bool {
        // Three consecutive backticks belong to a fence, not inline code.
        let chars = text[index...]
        return chars.hasPrefix("```")
    }

    private static func closingInlineTick(in text: String, from start: String.Index) -> String.Index? {
        var index = start
        while index < text.endIndex {
            if text[index] == "\n" { return nil }
            if text[index] == "`" { return index }
            index = text.index(after: index)
        }
        return nil
    }

    private static func appendProseText(_ text: String, into spans: inout [InlineSpan]) {
        guard !text.isEmpty else { return }
        let links = detectLinks(in: text)
        if links.isEmpty {
            spans.append(.text(text))
            return
        }
        var cursor = text.startIndex
        for link in links {
            if cursor < link.range.lowerBound {
                spans.append(.text(String(text[cursor..<link.range.lowerBound])))
            }
            spans.append(.link(display: link.display, url: link.url))
            cursor = link.range.upperBound
        }
        if cursor < text.endIndex {
            spans.append(.text(String(text[cursor...])))
        }
    }

    private static func mergeAdjacentText(_ spans: [InlineSpan]) -> [InlineSpan] {
        var merged: [InlineSpan] = []
        for span in spans {
            if case .text(let next) = span, case .text(let prev)? = merged.last {
                merged[merged.count - 1] = .text(prev + next)
            } else {
                merged.append(span)
            }
        }
        return merged
    }

    private static func trimTrailingURLPunctuation(_ raw: String) -> String {
        var value = raw
        let trailing = CharacterSet(charactersIn: ".,;:!?)]}'\"。．，、！？；：」』）】>")
        while let last = value.unicodeScalars.last, trailing.contains(last) {
            value.removeLast()
        }
        return value
    }

    private static func normalizedHTTPURL(_ raw: String) -> String? {
        let lower = raw.lowercased()
        guard lower.hasPrefix("http://") || lower.hasPrefix("https://") else { return nil }
        guard URL(string: raw) != nil else { return nil }
        return raw
    }
}
