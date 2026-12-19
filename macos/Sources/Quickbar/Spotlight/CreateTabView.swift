import AppKit
import QuickbarKit

@MainActor
final class CreateTabView: NSView {
    // MARK: - Controls

    private let rootStack = NSStackView()
    private let headerRow = NSView()
    private let headerTitle = NSTextField(labelWithString: "创建工具")
    private let providerLabel = NSTextField(labelWithString: "Pi")
    private let headerActionButton = NSButton(title: "⌘↩ 生成", target: nil, action: nil)

    private let promptCard = CardView(cornerRadius: 12)
    private let placeholderLabel = NSTextField(wrappingLabelWithString: "描述你想要的工具，例如：选中文本后翻译成英文，或一键整理下载目录…")
    private let promptField = PromptTextView()
    private let promptScroll = NSScrollView()

    private let promptSummaryCard = CardView(cornerRadius: 10, fillAlpha: 0.04, borderAlpha: 0.07)
    private let promptSummaryLabel = NSTextField(wrappingLabelWithString: "")

    private let guideCard = CardView(cornerRadius: 12)

    private let progressCard = CardView(cornerRadius: 10, fillAlpha: 0.04, borderAlpha: 0.07)
    private let activityLabel = NSTextField(labelWithString: "正在生成…")
    private let activityCountLabel = NSTextField(labelWithString: "")
    private let expandButton = NSButton(title: "展开", target: nil, action: nil)

    private let chatCard = CardView(cornerRadius: 12, fillAlpha: 0.04, borderAlpha: 0.07)
    private let chatCountLabel = NSTextField(labelWithString: "")
    private let collapseButton = NSButton(title: "收起", target: nil, action: nil)
    private let chatScroll = NSScrollView()
    private let chatScroller = OverlayScrollerView()
    private let chatDoc = ChatDocumentView()

    private let draftCard = CardView(cornerRadius: 12)
    private let draftTopTitle = NSTextField(labelWithString: "")
    private let draftTopSubtitle = NSTextField(labelWithString: "")
    private let draftStatusLabel = NSTextField(labelWithString: "")
    private let draftDetailLabel = NSTextField(labelWithString: "")
    private let draftPermissionLabel = NSTextField(labelWithString: "")
    private let draftErrorLabel = NSTextField(wrappingLabelWithString: "")
    private var rootStackTopConstraint: NSLayoutConstraint?
    private let validateRow = DraftCheckRow(title: "校验")
    private let testRow = DraftCheckRow(title: "测试")
    private let installRow = DraftCheckRow(title: "安装")

    private let relatedRow = NSView()
    private let relatedCaption = NSTextField(labelWithString: "相关工具")
    private let relatedStack = NSStackView()

    private let errorLabel = NSTextField(wrappingLabelWithString: "")
    private let dismissErrorButton = NSButton(title: "关闭错误", target: nil, action: nil)
    private let buttonContainer = NSView()
    private let buttonRow = NSStackView()

    private let retryButton = NSButton(title: "重试", target: nil, action: nil)
    private let testButton = NSButton(title: "测试", target: nil, action: nil)
    private let installButton = NSButton(title: "创建", target: nil, action: nil)
    private let discardButton = NSButton(title: "丢弃", target: nil, action: nil)
    private let finishButton = NSButton(title: "完成", target: nil, action: nil)
    private let trialToggle = NSButton(checkboxWithTitle: "创建后立刻试跑", target: nil, action: nil)
    private let trialStatusLabel = NSTextField(wrappingLabelWithString: "")
    private let trialPreviewLabel = NSTextField(wrappingLabelWithString: "")
    private let trialErrorLabel = NSTextField(wrappingLabelWithString: "")
    private let trialHintLabel = NSTextField(wrappingLabelWithString: "")
    private let viewFullOutputButton = NSButton(title: "查看完整输出", target: nil, action: nil)
    private let trialFullOutputLabel = NSTextField(wrappingLabelWithString: "")
    private let fixRetryButton = NSButton(title: "让 AI 修一下，重新生成", target: nil, action: nil)
    private let confirmTrialButton = NSButton(title: "确认并试跑", target: nil, action: nil)
    private let openToolButton = NSButton(title: "打开工具页", target: nil, action: nil)
    private let createAnotherButton = NSButton(title: "再建一个", target: nil, action: nil)
    private let trialNoteLabel = NSTextField(labelWithString: CreatorCreateFlowLogic.trialPreviewNote)

    private var relatedTools: [RelatedToolContext] = []
    private var chatLines: [CreatorChatLine] = []
    private var phase: CreatorUIPhase = .input
    private var headerActionIsCancel = false
    private var builtChatWidth: CGFloat = 0

    var onPromptChange: ((String) -> Void)?
    var onSubmit: (() -> Void)?
    var onCancel: (() -> Void)?
    var onRetry: (() -> Void)?
    var onTest: (() -> Void)?
    var onInstall: (() -> Void)?
    var onDiscard: (() -> Void)?
    var onFinish: (() -> Void)?
    var onJumpTool: ((String) -> Void)?
    var onEscape: (() -> Void)?
    var onToggleDetails: (() -> Void)?
    var onDismissError: (() -> Void)?
    var onTrialToggle: ((Bool) -> Void)?
    var onViewFullOutput: (() -> Void)?
    var onFixRetry: (() -> Void)?
    var onConfirmTrial: (() -> Void)?
    var onOpenTool: (() -> Void)?
    var onCreateAnother: (() -> Void)?
    private var installedToolId: String?

    // MARK: - Init

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        setup()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layout() {
        super.layout()
        layoutChatIfNeeded(force: false)
    }

    func refreshTheme() {
        headerTitle.textColor = SpotlightTokens.text
        promptField.textColor = SpotlightTokens.text
        placeholderLabel.textColor = SpotlightTokens.muted
        dismissErrorButton.contentTintColor = SpotlightTokens.muted
        errorLabel.textColor = SpotlightTokens.statusFailure
        draftErrorLabel.textColor = SpotlightTokens.statusFailure
        promptCard.needsDisplay = true
        promptSummaryCard.needsDisplay = true
        guideCard.needsDisplay = true
        progressCard.needsDisplay = true
        chatCard.needsDisplay = true
        draftCard.needsDisplay = true
        chatScroller.needsDisplay = true
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refreshTheme()
    }

    // MARK: - Render

    func render(prompt: String, providers: [ProviderStatus], providerId: String,
                draft: CreatorDraftView?, lines: [CreatorChatLine],
                error: String?, busy: Bool, detailsExpanded: Bool = false,
                generatingStatus: String = CreatorCreateFlowLogic.generatingText,
                trialEnabled: Bool = true,
                trialOutcome: CreatorCreateFlowLogic.TrialOutcome? = nil,
                trialSkipHint: String? = nil,
                trialNeedsConfirm: Bool = false,
                trialFullOutputVisible: Bool = false,
                fixRetryHint: String? = nil) {
        if promptField.string != prompt {
            promptField.string = prompt
        }
        placeholderLabel.isHidden = !prompt.isEmpty
        let provider = providers.first(where: { $0.id == providerId })
        providerLabel.stringValue = provider?.pillText ?? "Pi"
        providerLabel.textColor = (provider?.available ?? false) ? .secondaryLabelColor : SpotlightTokens.statusWarning

        phase = CreatorChat.uiPhase(for: draft)
        let running = busy || phase == .running
        // Keep vertical breathing room balanced with the surrounding chrome.
        switch phase {
        case .input: rootStackTopConstraint?.constant = 12
        case .running: rootStackTopConstraint?.constant = 7
        case .result, .done: rootStackTopConstraint?.constant = 0
        }

        promptCard.isHidden = phase != .input
        promptSummaryCard.isHidden = phase == .input
        guideCard.isHidden = phase != .input
        trialToggle.isHidden = phase != .input
        trialToggle.state = trialEnabled ? .on : .off
        trialToggle.isEnabled = !running
        progressCard.isHidden = !(phase == .running && !detailsExpanded)
        chatCard.isHidden = !(phase == .running && detailsExpanded)
        draftCard.isHidden = !(phase == .result || phase == .done)
        relatedRow.isHidden = relatedToolsEmpty(draft) || phase == .input || phase == .running

        let summaryText = !prompt.isEmpty ? prompt : (draft?.prompt ?? "")
        promptSummaryLabel.stringValue = summaryText
        promptSummaryLabel.toolTip = summaryText

        // Error banner (generation error or validation errors)
        var banner = error ?? draft?.error ?? ""
        if banner.isEmpty, let v = draft?.validate, !v.ok {
            banner = "校验失败：" + v.errors.prefix(2).joined(separator: "；")
        }
        errorLabel.stringValue = banner
        errorLabel.isHidden = banner.isEmpty
        dismissErrorButton.isHidden = banner.isEmpty

        // Draft details
        if let draft {
            populateDraftCard(draft: draft)
        }
        if phase == .done {
            applyTrialPresentation(
                outcome: trialOutcome,
                skipHint: trialSkipHint,
                fullOutputVisible: trialFullOutputVisible,
                fixRetryHint: fixRetryHint
            )
        } else {
            applyTrialPresentation(outcome: nil, skipHint: nil, fullOutputVisible: false, fixRetryHint: nil)
        }

        // Chat transcript / collapsed activity line
        if phase == .running {
            chatLines = lines
            let latest = lines.last(where: { $0.role == .system && !$0.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty })
                ?? lines.last(where: { !$0.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty })
            activityLabel.stringValue = generatingStatus
            activityLabel.textColor = latest?.role == .error ? SpotlightTokens.statusFailure : .secondaryLabelColor
            activityCountLabel.stringValue = "\(lines.count) 条记录"
            chatCountLabel.stringValue = "\(lines.count) 条记录 · 实时输出"
            if detailsExpanded {
                layoutChatIfNeeded(force: true)
            } else {
                chatDoc.removeAllLineViews()
            }
        } else {
            chatLines = []
            chatDoc.removeAllLineViews()
        }

        // Related tools
        relatedTools = (phase == .result || phase == .done) ? (draft?.relatedTools ?? []) : []
        rebuildRelatedTools()

        // Header action: "⌘↩ 生成" in input, "取消" while generating; bottom row for draft actions.
        if phase == .input, !running {
            headerActionIsCancel = false
            headerActionButton.title = "⌘↩ 生成"
            headerActionButton.isHidden = false
            headerActionButton.isEnabled = !prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        } else if running {
            headerActionIsCancel = true
            headerActionButton.title = "取消"
            headerActionButton.isHidden = false
            headerActionButton.isEnabled = true
        } else {
            headerActionIsCancel = false
            headerActionButton.isHidden = true
            headerActionButton.isEnabled = false
        }
        retryButton.isHidden = !(phase == .result && draft?.phase == .failed)
        testButton.isHidden = !(phase == .result && draft?.phase == .ready)
        installButton.isHidden = !(phase == .result && draft?.phase == .ready)
        discardButton.isHidden = draft == nil || phase == .input || phase == .done || running
        let installed = phase == .done && !running
        finishButton.isHidden = true
        openToolButton.isHidden = !installed
        createAnotherButton.isHidden = !installed
        let trialFailed = trialOutcome?.kind == .failure || trialOutcome?.kind == .timeout
        fixRetryButton.isHidden = !(installed && trialFailed)
        confirmTrialButton.isHidden = !(installed && trialNeedsConfirm)
        installedToolId = draft?.install?.id ?? draft?.preview?.id

        let anyVisible = [finishButton, retryButton, testButton, installButton, discardButton,
                          openToolButton, createAnotherButton, fixRetryButton, confirmTrialButton]
            .contains { !$0.isHidden }
        buttonContainer.isHidden = !anyVisible
        applyButtonStyles()
    }

    private func relatedToolsEmpty(_ draft: CreatorDraftView?) -> Bool {
        (draft?.relatedTools ?? []).isEmpty
    }

    private func populateDraftCard(draft: CreatorDraftView) {
        let preview = draft.preview
        draftTopTitle.stringValue = preview?.name ?? draft.nameHint ?? "工具草稿"
        var subParts: [String] = []
        if let id = preview?.id ?? draft.toolIdHint { subParts.append(id) }
        if let g = preview?.group, !g.isEmpty { subParts.append(g) }
        if let t = preview?.toolType, !t.isEmpty { subParts.append(t) }
        if let r = preview?.runtime, !r.isEmpty { subParts.append(r) }
        draftTopSubtitle.stringValue = subParts.joined(separator: " · ")

        let failed = draft.phase == .failed
        let installed = draft.phase == .installed || (draft.install?.ok ?? false)
        let invalid = draft.validate?.ok == false
        if installed {
            draftStatusLabel.stringValue = "已安装"
            draftStatusLabel.textColor = SpotlightTokens.statusSuccess
        } else if failed {
            draftStatusLabel.stringValue = "生成失败"
            draftStatusLabel.textColor = SpotlightTokens.statusFailure
        } else if invalid {
            draftStatusLabel.stringValue = "校验失败"
            draftStatusLabel.textColor = SpotlightTokens.statusFailure
        } else {
            draftStatusLabel.stringValue = "待安装"
            draftStatusLabel.textColor = SpotlightTokens.statusRunning
        }

        let actions = preview?.actions.map(\.label) ?? []
        if actions.isEmpty {
            draftDetailLabel.stringValue = ""
            draftDetailLabel.isHidden = true
        } else {
            draftDetailLabel.stringValue = "动作：" + actions.joined(separator: "、")
            draftDetailLabel.isHidden = false
        }

        let perms = preview?.permissions ?? []
        if perms.isEmpty {
            draftPermissionLabel.isHidden = true
        } else {
            let dangerous = preview?.dangerousPermissions ?? false
            draftPermissionLabel.stringValue = "权限：" + perms.joined(separator: "、")
            draftPermissionLabel.textColor = dangerous ? SpotlightTokens.statusWarning : .secondaryLabelColor
            draftPermissionLabel.isHidden = false
        }

        // Validation row
        if let validate = draft.validate {
            let warnings = validate.warnings.isEmpty ? "" : " · \(validate.warnings.count) 个提示"
            let detail = validate.ok ? (validate.files.isEmpty ? "通过" + warnings : "通过 · \(validate.files.count) 个文件" + warnings)
                : (validate.errors.first ?? "失败")
            validateRow.configure(ok: validate.ok, detail: detail)
        } else {
            validateRow.configure(ok: nil, detail: "尚未校验")
        }

        // Test row
        if let test = draft.test {
            validateRow.styleCheck(testRow, ok: test.ok, detail: test.ok ? (test.message.isEmpty ? "通过" : test.message) : test.message)
        } else {
            testRow.configure(ok: nil, detail: "安装前可先测试")
        }

        // Install row
        if let install = draft.install {
            installRow.configure(ok: install.ok, detail: install.ok ? "已安装 · \(install.path)" : (install.message ?? "安装失败"))
        } else if installed {
            installRow.configure(ok: true, detail: "已安装")
        } else {
            installRow.configure(ok: nil, detail: "确认后安装到 ~/.quickbar/tools")
        }

        draftErrorLabel.stringValue = draft.error ?? ""
        draftErrorLabel.isHidden = (draft.error ?? "").isEmpty
    }

    func applyTrialPresentation(
        outcome: CreatorCreateFlowLogic.TrialOutcome?,
        skipHint: String?,
        fullOutputVisible: Bool,
        fixRetryHint: String?
    ) {
        if let outcome {
            let card = CreatorCreateFlowLogic.trialCard(outcome)
            trialStatusLabel.stringValue = card.statusLine
            trialStatusLabel.textColor = card.isSuccess ? SpotlightTokens.statusSuccess : SpotlightTokens.statusFailure
            trialStatusLabel.isHidden = false
            trialPreviewLabel.stringValue = card.previewLines.joined(separator: "\n")
            trialPreviewLabel.isHidden = card.previewLines.isEmpty
            trialErrorLabel.stringValue = card.errorFirstLine ?? ""
            trialErrorLabel.isHidden = (card.errorFirstLine ?? "").isEmpty
            viewFullOutputButton.isHidden = card.fullOutputAction == nil
            let full = [outcome.error, outcome.output]
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                .filter { !$0.isEmpty }
                .joined(separator: "\n")
            trialFullOutputLabel.stringValue = full
            trialFullOutputLabel.isHidden = !fullOutputVisible || full.isEmpty
            trialNoteLabel.isHidden = false
            trialHintLabel.isHidden = true
        } else if let skipHint, !skipHint.isEmpty {
            trialStatusLabel.isHidden = true
            trialPreviewLabel.isHidden = true
            trialErrorLabel.isHidden = true
            viewFullOutputButton.isHidden = true
            trialFullOutputLabel.isHidden = true
            trialHintLabel.stringValue = skipHint
            trialHintLabel.isHidden = false
            trialNoteLabel.isHidden = true
        } else {
            trialStatusLabel.isHidden = true
            trialPreviewLabel.isHidden = true
            trialErrorLabel.isHidden = true
            viewFullOutputButton.isHidden = true
            trialFullOutputLabel.isHidden = true
            trialHintLabel.isHidden = true
            trialNoteLabel.isHidden = true
        }
        if let fixRetryHint, !fixRetryHint.isEmpty, outcome?.kind != .success {
            trialHintLabel.stringValue = [trialHintLabel.isHidden ? nil : trialHintLabel.stringValue, fixRetryHint]
                .compactMap { $0 }
                .filter { !$0.isEmpty }
                .joined(separator: " · ")
            trialHintLabel.isHidden = trialHintLabel.stringValue.isEmpty
        }
    }

    private func rebuildRelatedTools() {
        relatedStack.arrangedSubviews.forEach { $0.removeFromSuperview() }
        for tool in relatedTools {
            let btn = NSButton(title: tool.name, target: self, action: #selector(relatedClicked(_:)))
            btn.bezelStyle = .rounded
            btn.controlSize = .small
            btn.font = NSFont.systemFont(ofSize: 11, weight: .medium)
            btn.identifier = NSUserInterfaceItemIdentifier(tool.toolId)
            btn.toolTip = tool.description
            relatedStack.addArrangedSubview(btn)
        }
        relatedRow.isHidden = relatedTools.isEmpty || phase == .input || phase == .running
    }

    // MARK: - Setup

    private func setup() {
        // Header
        let headerTile = GradientIconTile(
            symbol: "sparkles",
            size: 30,
            start: NSColor.systemPurple,
            end: NSColor.systemIndigo,
            symbolSize: 14
        )
        headerTile.translatesAutoresizingMaskIntoConstraints = false
        headerTitle.font = NSFont.systemFont(ofSize: 14, weight: .semibold)
        headerTitle.textColor = .labelColor
        providerLabel.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        providerLabel.textColor = .secondaryLabelColor
        providerLabel.lineBreakMode = .byTruncatingTail
        let titleStack = NSStackView(views: [headerTitle, providerLabel])
        titleStack.orientation = .vertical
        titleStack.alignment = .leading
        titleStack.spacing = 1
        titleStack.translatesAutoresizingMaskIntoConstraints = false
        headerActionButton.bezelStyle = .rounded
        headerActionButton.controlSize = .small
        headerActionButton.font = NSFont.systemFont(ofSize: 11, weight: .medium)
        headerActionButton.target = self
        headerActionButton.action = #selector(headerActionClicked)
        headerActionButton.translatesAutoresizingMaskIntoConstraints = false
        headerRow.addSubview(headerTile)
        headerRow.addSubview(titleStack)
        headerRow.addSubview(headerActionButton)
        NSLayoutConstraint.activate([
            headerTile.leadingAnchor.constraint(equalTo: headerRow.leadingAnchor, constant: 2),
            headerTile.centerYAnchor.constraint(equalTo: headerRow.centerYAnchor),
            titleStack.leadingAnchor.constraint(equalTo: headerTile.trailingAnchor, constant: 10),
            titleStack.centerYAnchor.constraint(equalTo: headerRow.centerYAnchor),
            titleStack.trailingAnchor.constraint(lessThanOrEqualTo: headerActionButton.leadingAnchor, constant: -8),
            headerActionButton.trailingAnchor.constraint(equalTo: headerRow.trailingAnchor, constant: -2),
            headerActionButton.centerYAnchor.constraint(equalTo: headerRow.centerYAnchor),
            headerRow.heightAnchor.constraint(equalToConstant: 34),
        ])

        // Prompt card
        placeholderLabel.font = NSFont.systemFont(ofSize: 13, weight: .regular)
        placeholderLabel.textColor = SpotlightTokens.muted
        placeholderLabel.translatesAutoresizingMaskIntoConstraints = false
        promptField.font = NSFont.systemFont(ofSize: 13.5, weight: .regular)
        promptField.textColor = .labelColor
        promptField.insertionPointColor = .labelColor
        promptField.isRichText = false
        promptField.allowsUndo = true
        promptField.delegate = self
        promptField.onCommandReturn = { [weak self] in self?.onSubmit?() }
        promptField.drawsBackground = false
        promptField.backgroundColor = .clear
        promptField.textContainerInset = NSSize(width: 8, height: 8)
        promptField.isVerticallyResizable = true
        promptField.isHorizontallyResizable = false
        promptField.minSize = NSSize(width: 0, height: 0)
        promptField.maxSize = NSSize(width: 10_000, height: 10_000)
        promptField.autoresizingMask = [.width]
        promptScroll.documentView = promptField
        promptScroll.hasVerticalScroller = false
        promptScroll.drawsBackground = false
        promptScroll.borderType = .noBorder
        promptScroll.translatesAutoresizingMaskIntoConstraints = false
        promptScroll.autohidesScrollers = true
        promptCard.addSubview(placeholderLabel)
        promptCard.addSubview(promptScroll)
        NSLayoutConstraint.activate([
            promptCard.heightAnchor.constraint(equalToConstant: 96),
            placeholderLabel.leadingAnchor.constraint(equalTo: promptCard.leadingAnchor, constant: 14),
            placeholderLabel.topAnchor.constraint(equalTo: promptCard.topAnchor, constant: 11),
            placeholderLabel.trailingAnchor.constraint(equalTo: promptCard.trailingAnchor, constant: -14),
            promptScroll.leadingAnchor.constraint(equalTo: promptCard.leadingAnchor, constant: 4),
            promptScroll.trailingAnchor.constraint(equalTo: promptCard.trailingAnchor, constant: -4),
            promptScroll.topAnchor.constraint(equalTo: promptCard.topAnchor, constant: 4),
            promptScroll.bottomAnchor.constraint(equalTo: promptCard.bottomAnchor, constant: -4),
        ])

        // Prompt summary card (running / result)
        promptSummaryLabel.font = NSFont.systemFont(ofSize: 12, weight: .regular)
        promptSummaryLabel.textColor = SpotlightTokens.muted
        promptSummaryLabel.maximumNumberOfLines = 2
        promptSummaryLabel.usesSingleLineMode = false
        promptSummaryLabel.lineBreakMode = .byTruncatingTail
        promptSummaryLabel.cell?.wraps = true
        promptSummaryLabel.cell?.isScrollable = false
        promptSummaryLabel.translatesAutoresizingMaskIntoConstraints = false
        let quoteIcon = NSImageView()
        quoteIcon.image = (NSImage(systemSymbolName: "text.bubble", accessibilityDescription: nil))?
            .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 12, weight: .medium))
        quoteIcon.contentTintColor = SpotlightTokens.muted
        quoteIcon.translatesAutoresizingMaskIntoConstraints = false
        promptSummaryCard.addSubview(quoteIcon)
        promptSummaryCard.addSubview(promptSummaryLabel)
        NSLayoutConstraint.activate([
            promptSummaryCard.heightAnchor.constraint(equalToConstant: 46),
            quoteIcon.leadingAnchor.constraint(equalTo: promptSummaryCard.leadingAnchor, constant: 12),
            quoteIcon.centerYAnchor.constraint(equalTo: promptSummaryCard.centerYAnchor),
            quoteIcon.widthAnchor.constraint(equalToConstant: 16),
            quoteIcon.heightAnchor.constraint(equalToConstant: 16),
            promptSummaryLabel.leadingAnchor.constraint(equalTo: quoteIcon.trailingAnchor, constant: 8),
            promptSummaryLabel.trailingAnchor.constraint(equalTo: promptSummaryCard.trailingAnchor, constant: -12),
            promptSummaryLabel.centerYAnchor.constraint(equalTo: promptSummaryCard.centerYAnchor),
        ])

        // Guide card (input phase)
        let guideStack = NSStackView()
        guideStack.orientation = .horizontal
        guideStack.distribution = .fillEqually
        guideStack.alignment = .centerY
        guideStack.spacing = 8
        guideStack.translatesAutoresizingMaskIntoConstraints = false
        guideStack.addArrangedSubview(guideColumn(symbol: "doc.text", tint: .systemBlue, title: "生成草稿", subtitle: "YAML 工具定义"))
        guideStack.addArrangedSubview(guideColumn(symbol: "checkmark.shield", tint: .systemGreen, title: "自动校验", subtitle: "schema 与权限"))
        guideStack.addArrangedSubview(guideColumn(symbol: "play.circle", tint: .systemOrange, title: "创建后试跑", subtitle: "马上看行不行"))
        guideCard.addSubview(guideStack)
        NSLayoutConstraint.activate([
            guideCard.heightAnchor.constraint(equalToConstant: 46),
            guideStack.leadingAnchor.constraint(equalTo: guideCard.leadingAnchor, constant: 14),
            guideStack.trailingAnchor.constraint(equalTo: guideCard.trailingAnchor, constant: -14),
            guideStack.centerYAnchor.constraint(equalTo: guideCard.centerYAnchor),
        ])

        // Collapsed progress card (default while generating)
        let activityTile = GradientIconTile(
            symbol: "sparkles",
            size: 22,
            start: NSColor.systemPurple,
            end: NSColor.systemIndigo,
            symbolSize: 10
        )
        activityTile.translatesAutoresizingMaskIntoConstraints = false
        activityLabel.font = NSFont.systemFont(ofSize: 12, weight: .regular)
        activityLabel.textColor = .secondaryLabelColor
        activityLabel.lineBreakMode = .byTruncatingTail
        activityLabel.translatesAutoresizingMaskIntoConstraints = false
        activityCountLabel.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        activityCountLabel.textColor = SpotlightTokens.muted
        activityCountLabel.translatesAutoresizingMaskIntoConstraints = false
        activityCountLabel.setContentHuggingPriority(.required, for: .horizontal)
        activityCountLabel.setContentCompressionResistancePriority(.required, for: .horizontal)
        expandButton.bezelStyle = .rounded
        expandButton.controlSize = .small
        expandButton.font = NSFont.systemFont(ofSize: 11, weight: .medium)
        expandButton.target = self
        expandButton.action = #selector(toggleDetailsClicked)
        expandButton.translatesAutoresizingMaskIntoConstraints = false
        progressCard.addSubview(activityTile)
        progressCard.addSubview(activityLabel)
        progressCard.addSubview(activityCountLabel)
        progressCard.addSubview(expandButton)
        NSLayoutConstraint.activate([
            progressCard.heightAnchor.constraint(equalToConstant: 46),
            activityTile.leadingAnchor.constraint(equalTo: progressCard.leadingAnchor, constant: 12),
            activityTile.centerYAnchor.constraint(equalTo: progressCard.centerYAnchor),
            activityLabel.leadingAnchor.constraint(equalTo: activityTile.trailingAnchor, constant: 10),
            activityLabel.centerYAnchor.constraint(equalTo: progressCard.centerYAnchor),
            activityCountLabel.leadingAnchor.constraint(greaterThanOrEqualTo: activityLabel.trailingAnchor, constant: 8),
            activityCountLabel.centerYAnchor.constraint(equalTo: progressCard.centerYAnchor),
            expandButton.leadingAnchor.constraint(equalTo: activityCountLabel.trailingAnchor, constant: 8),
            expandButton.trailingAnchor.constraint(equalTo: progressCard.trailingAnchor, constant: -12),
            expandButton.centerYAnchor.constraint(equalTo: progressCard.centerYAnchor),
        ])
        activityLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        // Chat card (expanded details)
        let chatHeaderTitle = NSTextField(labelWithString: "生成过程")
        chatHeaderTitle.font = NSFont.systemFont(ofSize: 11, weight: .semibold)
        chatHeaderTitle.textColor = .secondaryLabelColor
        chatHeaderTitle.translatesAutoresizingMaskIntoConstraints = false
        chatCountLabel.font = NSFont.systemFont(ofSize: 10, weight: .regular)
        chatCountLabel.textColor = SpotlightTokens.muted
        chatCountLabel.translatesAutoresizingMaskIntoConstraints = false
        collapseButton.bezelStyle = .rounded
        collapseButton.controlSize = .small
        collapseButton.font = NSFont.systemFont(ofSize: 11, weight: .medium)
        collapseButton.target = self
        collapseButton.action = #selector(toggleDetailsClicked)
        collapseButton.translatesAutoresizingMaskIntoConstraints = false
        chatCard.addSubview(chatHeaderTitle)
        chatCard.addSubview(chatCountLabel)
        chatCard.addSubview(collapseButton)
        chatScroll.drawsBackground = false
        chatScroll.hasVerticalScroller = false
        chatScroll.borderType = .noBorder
        chatScroll.translatesAutoresizingMaskIntoConstraints = false
        chatDoc.lineContainer = self
        chatScroll.documentView = chatDoc
        chatScroller.translatesAutoresizingMaskIntoConstraints = false
        chatCard.addSubview(chatScroll)
        chatCard.addSubview(chatScroller)
        chatScroller.attach(to: chatScroll)
        NSLayoutConstraint.activate([
            chatCard.heightAnchor.constraint(greaterThanOrEqualToConstant: 88),
            chatHeaderTitle.leadingAnchor.constraint(equalTo: chatCard.leadingAnchor, constant: 12),
            chatHeaderTitle.topAnchor.constraint(equalTo: chatCard.topAnchor, constant: 8),
            chatCountLabel.leadingAnchor.constraint(equalTo: chatHeaderTitle.trailingAnchor, constant: 8),
            chatCountLabel.centerYAnchor.constraint(equalTo: chatHeaderTitle.centerYAnchor),
            collapseButton.trailingAnchor.constraint(equalTo: chatCard.trailingAnchor, constant: -10),
            collapseButton.centerYAnchor.constraint(equalTo: chatHeaderTitle.centerYAnchor),
            chatScroll.leadingAnchor.constraint(equalTo: chatCard.leadingAnchor, constant: 2),
            chatScroll.trailingAnchor.constraint(equalTo: chatCard.trailingAnchor, constant: -2),
            chatScroll.topAnchor.constraint(equalTo: chatHeaderTitle.bottomAnchor, constant: 6),
            chatScroll.bottomAnchor.constraint(equalTo: chatCard.bottomAnchor, constant: -2),
            chatScroller.leadingAnchor.constraint(equalTo: chatCard.leadingAnchor),
            chatScroller.trailingAnchor.constraint(equalTo: chatCard.trailingAnchor),
            chatScroller.topAnchor.constraint(equalTo: chatCard.topAnchor),
            chatScroller.bottomAnchor.constraint(equalTo: chatCard.bottomAnchor),
        ])

        // Draft card
        let draftTile = GradientIconTile(
            symbol: "wrench.and.screwdriver.fill",
            size: 30,
            start: NSColor.systemBlue,
            end: NSColor.systemIndigo,
            symbolSize: 13
        )
        draftTile.translatesAutoresizingMaskIntoConstraints = false
        draftTopTitle.font = NSFont.systemFont(ofSize: 14, weight: .semibold)
        draftTopTitle.textColor = .labelColor
        draftTopTitle.lineBreakMode = .byTruncatingTail
        draftTopSubtitle.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        draftTopSubtitle.textColor = .secondaryLabelColor
        draftTopSubtitle.lineBreakMode = .byTruncatingTail
        let draftTitleStack = NSStackView(views: [draftTopTitle, draftTopSubtitle])
        draftTitleStack.orientation = .vertical
        draftTitleStack.alignment = .leading
        draftTitleStack.spacing = 1
        draftTitleStack.translatesAutoresizingMaskIntoConstraints = false
        draftStatusLabel.font = NSFont.systemFont(ofSize: 12, weight: .medium)
        draftStatusLabel.alignment = .right
        draftStatusLabel.setContentHuggingPriority(.required, for: .horizontal)
        draftStatusLabel.translatesAutoresizingMaskIntoConstraints = false

        let topRow = NSView()
        topRow.translatesAutoresizingMaskIntoConstraints = false
        topRow.addSubview(draftTile)
        topRow.addSubview(draftTitleStack)
        topRow.addSubview(draftStatusLabel)
        NSLayoutConstraint.activate([
            topRow.heightAnchor.constraint(equalToConstant: 32),
            draftTile.leadingAnchor.constraint(equalTo: topRow.leadingAnchor),
            draftTile.centerYAnchor.constraint(equalTo: topRow.centerYAnchor),
            draftTitleStack.leadingAnchor.constraint(equalTo: draftTile.trailingAnchor, constant: 10),
            draftTitleStack.centerYAnchor.constraint(equalTo: topRow.centerYAnchor),
            draftTitleStack.trailingAnchor.constraint(lessThanOrEqualTo: draftStatusLabel.leadingAnchor, constant: -8),
            draftStatusLabel.trailingAnchor.constraint(equalTo: topRow.trailingAnchor),
            draftStatusLabel.centerYAnchor.constraint(equalTo: topRow.centerYAnchor),
        ])

        draftDetailLabel.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        draftDetailLabel.textColor = .secondaryLabelColor
        draftDetailLabel.lineBreakMode = .byTruncatingTail
        draftPermissionLabel.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        draftPermissionLabel.textColor = .secondaryLabelColor
        draftPermissionLabel.lineBreakMode = .byTruncatingTail

        let separator = NSView()
        separator.wantsLayer = true
        separator.layer?.backgroundColor = SpotlightTokens.cg(NSColor.labelColor.withAlphaComponent(0.08), in: separator)
        separator.translatesAutoresizingMaskIntoConstraints = false
        separator.heightAnchor.constraint(equalToConstant: 1).isActive = true

        draftErrorLabel.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        draftErrorLabel.textColor = SpotlightTokens.statusFailure
        draftErrorLabel.maximumNumberOfLines = 3

        trialStatusLabel.font = NSFont.systemFont(ofSize: 12, weight: .semibold)
        trialStatusLabel.maximumNumberOfLines = 2
        trialPreviewLabel.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        trialPreviewLabel.textColor = .secondaryLabelColor
        trialPreviewLabel.maximumNumberOfLines = 3
        trialErrorLabel.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        trialErrorLabel.textColor = SpotlightTokens.statusFailure
        trialErrorLabel.maximumNumberOfLines = 2
        trialHintLabel.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        trialHintLabel.textColor = SpotlightTokens.statusWarning
        trialHintLabel.maximumNumberOfLines = 2
        trialNoteLabel.font = NSFont.systemFont(ofSize: 10, weight: .regular)
        trialNoteLabel.textColor = SpotlightTokens.muted
        trialFullOutputLabel.font = NSFont.monospacedSystemFont(ofSize: 11, weight: .regular)
        trialFullOutputLabel.textColor = .secondaryLabelColor
        trialFullOutputLabel.maximumNumberOfLines = 8
        viewFullOutputButton.bezelStyle = .inline
        viewFullOutputButton.controlSize = .small
        viewFullOutputButton.font = NSFont.systemFont(ofSize: 11, weight: .medium)
        viewFullOutputButton.target = self
        viewFullOutputButton.action = #selector(viewFullOutputClicked)
        trialToggle.font = NSFont.systemFont(ofSize: 12, weight: .regular)
        trialToggle.target = self
        trialToggle.action = #selector(trialToggleClicked)
        trialToggle.state = .on
        trialToggle.isHidden = true
        applyTrialPresentation(outcome: nil, skipHint: nil, fullOutputVisible: false, fixRetryHint: nil)

        let draftStack = NSStackView(views: [
            topRow, draftDetailLabel, draftPermissionLabel, separator,
            validateRow, testRow, installRow, draftErrorLabel,
            trialStatusLabel, trialPreviewLabel, trialErrorLabel, trialHintLabel,
            viewFullOutputButton, trialFullOutputLabel, trialNoteLabel
        ])
        draftStack.orientation = .vertical
        draftStack.alignment = .leading
        draftStack.spacing = 8
        draftStack.translatesAutoresizingMaskIntoConstraints = false
        draftStack.setCustomSpacing(6, after: topRow)
        draftStack.setCustomSpacing(8, after: separator)
        draftStack.setCustomSpacing(4, after: validateRow)
        draftStack.setCustomSpacing(4, after: testRow)
        draftCard.addSubview(draftStack)
        for v in [topRow, draftDetailLabel, draftPermissionLabel, separator, validateRow, testRow, installRow, draftErrorLabel,
                  trialStatusLabel, trialPreviewLabel, trialErrorLabel, trialHintLabel,
                  viewFullOutputButton, trialFullOutputLabel, trialNoteLabel] {
            v.widthAnchor.constraint(equalTo: draftStack.widthAnchor).isActive = true
            v.translatesAutoresizingMaskIntoConstraints = false
        }
        NSLayoutConstraint.activate([
            draftStack.leadingAnchor.constraint(equalTo: draftCard.leadingAnchor, constant: 12),
            draftStack.trailingAnchor.constraint(equalTo: draftCard.trailingAnchor, constant: -12),
            draftStack.topAnchor.constraint(equalTo: draftCard.topAnchor, constant: 12),
            draftStack.bottomAnchor.constraint(equalTo: draftCard.bottomAnchor, constant: -12),
        ])

        // Related tools row
        relatedCaption.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        relatedCaption.textColor = .secondaryLabelColor
        relatedCaption.translatesAutoresizingMaskIntoConstraints = false
        relatedStack.orientation = .horizontal
        relatedStack.spacing = 6
        relatedStack.alignment = .centerY
        relatedStack.translatesAutoresizingMaskIntoConstraints = false
        relatedRow.addSubview(relatedCaption)
        relatedRow.addSubview(relatedStack)
        NSLayoutConstraint.activate([
            relatedRow.heightAnchor.constraint(equalToConstant: 26),
            relatedCaption.leadingAnchor.constraint(equalTo: relatedRow.leadingAnchor, constant: 2),
            relatedCaption.centerYAnchor.constraint(equalTo: relatedRow.centerYAnchor),
            relatedStack.leadingAnchor.constraint(equalTo: relatedCaption.trailingAnchor, constant: 8),
            relatedStack.trailingAnchor.constraint(lessThanOrEqualTo: relatedRow.trailingAnchor),
            relatedStack.centerYAnchor.constraint(equalTo: relatedRow.centerYAnchor),
        ])

        // Error banner
        errorLabel.font = NSFont.systemFont(ofSize: 12, weight: .regular)
        errorLabel.textColor = SpotlightTokens.statusFailure
        errorLabel.maximumNumberOfLines = 2
        errorLabel.preferredMaxLayoutWidth = 600
        dismissErrorButton.isBordered = false
        dismissErrorButton.font = .systemFont(ofSize: 11, weight: .medium)
        dismissErrorButton.contentTintColor = SpotlightTokens.muted
        dismissErrorButton.target = self
        dismissErrorButton.action = #selector(dismissErrorClicked)
        dismissErrorButton.isHidden = true
        dismissErrorButton.toolTip = "关闭错误提示（切换 Tab 后仍保持关闭）"

        // Buttons
        styleButton(retryButton, primary: true)
        styleButton(testButton, primary: false)
        styleButton(installButton, primary: true)
        styleButton(discardButton, primary: false)
        styleButton(finishButton, primary: true)
        styleButton(openToolButton, primary: true)
        styleButton(createAnotherButton, primary: false)
        styleButton(fixRetryButton, primary: true)
        styleButton(confirmTrialButton, primary: true)
        buttonRow.orientation = .horizontal
        buttonRow.spacing = 8
        buttonRow.alignment = .centerY
        buttonRow.translatesAutoresizingMaskIntoConstraints = false
        for btn in [discardButton, testButton, retryButton, installButton, finishButton,
                    confirmTrialButton, fixRetryButton, createAnotherButton, openToolButton] {
            btn.translatesAutoresizingMaskIntoConstraints = false
            btn.heightAnchor.constraint(equalToConstant: 28).isActive = true
            buttonRow.addArrangedSubview(btn)
        }
        retryButton.target = self; retryButton.action = #selector(retryClicked)
        testButton.target = self; testButton.action = #selector(testClicked)
        installButton.target = self; installButton.action = #selector(installClicked)
        discardButton.target = self; discardButton.action = #selector(discardClicked)
        finishButton.target = self; finishButton.action = #selector(finishClicked)
        openToolButton.target = self; openToolButton.action = #selector(openToolClicked)
        createAnotherButton.target = self; createAnotherButton.action = #selector(createAnotherClicked)
        fixRetryButton.target = self; fixRetryButton.action = #selector(fixRetryClicked)
        confirmTrialButton.target = self; confirmTrialButton.action = #selector(confirmTrialClicked)
        buttonContainer.addSubview(buttonRow)
        NSLayoutConstraint.activate([
            buttonContainer.heightAnchor.constraint(equalToConstant: 30),
            buttonRow.trailingAnchor.constraint(equalTo: buttonContainer.trailingAnchor, constant: -2),
            buttonRow.centerYAnchor.constraint(equalTo: buttonContainer.centerYAnchor),
        ])

        // Root stack
        rootStack.orientation = .vertical
        rootStack.alignment = .leading
        rootStack.spacing = 8
        rootStack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(rootStack)
        for view in [
            headerRow, promptCard, trialToggle, promptSummaryCard, guideCard, progressCard, chatCard,
            draftCard, relatedRow, errorLabel, dismissErrorButton, buttonContainer,
        ] {
            view.translatesAutoresizingMaskIntoConstraints = false
            rootStack.addArrangedSubview(view)
            view.widthAnchor.constraint(equalTo: rootStack.widthAnchor).isActive = true
        }
        chatCard.setContentHuggingPriority(.defaultLow, for: .vertical)
        chatCard.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
        let rootTop = rootStack.topAnchor.constraint(equalTo: topAnchor, constant: 0)
        rootStackTopConstraint = rootTop
        NSLayoutConstraint.activate([
            rootStack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8),
            rootStack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            rootTop,
        ])
        let bottom = rootStack.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -4)
        bottom.priority = .init(750)
        bottom.isActive = true
    }

    private func guideColumn(symbol: String, tint: NSColor, title: String, subtitle: String) -> NSView {
        let icon = NSImageView()
        icon.image = (NSImage(systemSymbolName: symbol, accessibilityDescription: nil))?
            .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 15, weight: .medium))
        icon.contentTintColor = tint
        icon.imageScaling = .scaleProportionallyDown
        icon.translatesAutoresizingMaskIntoConstraints = false
        icon.widthAnchor.constraint(equalToConstant: 20).isActive = true
        icon.heightAnchor.constraint(equalToConstant: 20).isActive = true

        let t = NSTextField(labelWithString: title)
        t.font = NSFont.systemFont(ofSize: 11, weight: .semibold)
        t.textColor = .labelColor
        t.lineBreakMode = .byTruncatingTail
        let s = NSTextField(labelWithString: subtitle)
        s.font = NSFont.systemFont(ofSize: 10, weight: .regular)
        s.textColor = .secondaryLabelColor
        s.lineBreakMode = .byTruncatingTail
        let textStack = NSStackView(views: [t, s])
        textStack.orientation = .vertical
        textStack.alignment = .leading
        textStack.spacing = 1
        textStack.translatesAutoresizingMaskIntoConstraints = false

        let row = NSStackView(views: [icon, textStack])
        row.orientation = .horizontal
        row.alignment = .centerY
        row.spacing = 7
        row.translatesAutoresizingMaskIntoConstraints = false

        let container = NSView()
        container.translatesAutoresizingMaskIntoConstraints = false
        container.addSubview(row)
        NSLayoutConstraint.activate([
            row.centerXAnchor.constraint(equalTo: container.centerXAnchor),
            row.centerYAnchor.constraint(equalTo: container.centerYAnchor),
            row.leadingAnchor.constraint(greaterThanOrEqualTo: container.leadingAnchor, constant: 4),
            row.trailingAnchor.constraint(lessThanOrEqualTo: container.trailingAnchor, constant: -4),
        ])
        return container
    }

    private func styleButton(_ button: NSButton, primary: Bool) {
        button.bezelStyle = .rounded
        button.controlSize = .regular
        let font = NSFont.systemFont(ofSize: 12, weight: primary ? .semibold : .medium)
        let title = button.title
        let textColor: NSColor
        if primary, button.isEnabled {
            button.bezelColor = .controlAccentColor
            textColor = .white
        } else if !button.isEnabled {
            button.bezelColor = nil
            textColor = SpotlightTokens.muted
        } else {
            button.bezelColor = nil
            textColor = .labelColor
        }
        button.attributedTitle = NSAttributedString(
            string: title,
            attributes: [.font: font, .foregroundColor: textColor]
        )
    }

    private func applyButtonStyles() {
        styleButton(retryButton, primary: true)
        styleButton(installButton, primary: true)
        styleButton(testButton, primary: false)
        styleButton(discardButton, primary: false)
        styleButton(finishButton, primary: true)
        styleButton(openToolButton, primary: true)
        styleButton(createAnotherButton, primary: false)
        styleButton(fixRetryButton, primary: true)
        styleButton(confirmTrialButton, primary: true)
    }

    // MARK: - Chat layout

    private func layoutChatIfNeeded(force: Bool) {
        guard !chatCard.isHidden else { return }
        let available = max(200, chatScroll.contentSize.width)
        if !force, abs(available - builtChatWidth) < 1, !chatLines.isEmpty { return }
        builtChatWidth = available
        chatDoc.setLines(chatLines, width: available)
        let docHeight = max(chatDoc.frame.height, chatScroll.contentSize.height)
        chatDoc.frame = NSRect(x: 0, y: 0, width: available, height: docHeight)
        chatScroller.refresh()
        let maxScroll = max(0, chatDoc.frame.height - chatScroll.contentSize.height)
        chatScroll.contentView.scroll(to: NSPoint(x: 0, y: maxScroll))
        chatScroll.reflectScrolledClipView(chatScroll.contentView)
    }

    @objc private func toggleDetailsClicked() {
        onToggleDetails?()
    }

    @objc private func headerActionClicked() {
        if headerActionIsCancel {
            onCancel?()
        } else {
            onSubmit?()
        }
    }

    @objc private func retryClicked() { onRetry?() }
    @objc private func testClicked() { onTest?() }
    @objc private func installClicked() { onInstall?() }
    @objc private func discardClicked() { onDiscard?() }
    @objc private func finishClicked() { onFinish?() }
    @objc private func dismissErrorClicked() { onDismissError?() }
    @objc private func trialToggleClicked() { onTrialToggle?(trialToggle.state == .on) }
    @objc private func viewFullOutputClicked() { onViewFullOutput?() }
    @objc private func fixRetryClicked() { onFixRetry?() }
    @objc private func confirmTrialClicked() { onConfirmTrial?() }
    @objc private func openToolClicked() { onOpenTool?() }
    @objc private func createAnotherClicked() { onCreateAnother?() }

    @objc private func relatedClicked(_ sender: NSButton) {
        onJumpTool?(sender.identifier?.rawValue ?? "")
    }

    func focusPrompt() {
        window?.makeFirstResponder(promptField)
    }
}

// MARK: - Text view delegate

extension CreateTabView: NSTextViewDelegate {
    func textDidChange(_ notification: Notification) {
        // Hide the placeholder while IME composition (marked text) is drawn,
        // even though the committed string is still empty.
        placeholderLabel.isHidden = !promptField.string.isEmpty || promptField.hasMarkedText()
        onPromptChange?(promptField.string)
    }

    func textView(_ textView: NSTextView, shouldChangeTextIn affectedCharRange: NSRange, replacementString: String?) -> Bool {
        if let replacementString {
            placeholderLabel.isHidden = !replacementString.isEmpty || !textView.string.isEmpty || textView.hasMarkedText()
        }
        return true
    }

    func textView(_ textView: NSTextView, doCommandBy commandSelector: Selector) -> Bool {
        if commandSelector == #selector(NSResponder.insertNewline(_:)) {
            let flags = NSApp.currentEvent?.modifierFlags ?? []
            if flags.contains(.command) {
                onSubmit?()
                return true
            }
            // Plain Return inserts a newline (multi-line prompt).
            return false
        }
        if commandSelector == #selector(NSResponder.cancelOperation(_:)) {
            onEscape?()
            return true
        }
        return false
    }
}

private final class PromptTextView: NSTextView {
    var onCommandReturn: (() -> Void)?

    override func keyDown(with event: NSEvent) {
        if event.modifierFlags.contains(.command), event.keyCode == 36 || event.keyCode == 76 {
            onCommandReturn?()
            return
        }
        super.keyDown(with: event)
    }
}

// MARK: - Small components

private final class DraftCheckRow: NSView {
    private let icon = NSImageView()
    private let titleLabel: NSTextField
    private let detailLabel = NSTextField(labelWithString: "")
    private var fixedTitle: String

    init(title: String) {
        self.fixedTitle = title
        self.titleLabel = NSTextField(labelWithString: title)
        super.init(frame: .zero)
        icon.imageScaling = .scaleProportionallyDown
        icon.translatesAutoresizingMaskIntoConstraints = false

        titleLabel.font = NSFont.systemFont(ofSize: 12, weight: .medium)
        titleLabel.textColor = .labelColor
        titleLabel.translatesAutoresizingMaskIntoConstraints = false
        titleLabel.setContentHuggingPriority(.required, for: .horizontal)

        detailLabel.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        detailLabel.textColor = .secondaryLabelColor
        detailLabel.lineBreakMode = .byTruncatingTail
        detailLabel.maximumNumberOfLines = 6
        detailLabel.usesSingleLineMode = false
        detailLabel.cell?.wraps = true
        detailLabel.cell?.isScrollable = false
        detailLabel.translatesAutoresizingMaskIntoConstraints = false

        addSubview(icon)
        addSubview(titleLabel)
        addSubview(detailLabel)
        NSLayoutConstraint.activate([
            heightAnchor.constraint(greaterThanOrEqualToConstant: 20),
            icon.leadingAnchor.constraint(equalTo: leadingAnchor),
            icon.topAnchor.constraint(equalTo: topAnchor, constant: 2),
            icon.widthAnchor.constraint(equalToConstant: 16),
            icon.heightAnchor.constraint(equalToConstant: 16),
            titleLabel.leadingAnchor.constraint(equalTo: icon.trailingAnchor, constant: 6),
            titleLabel.topAnchor.constraint(equalTo: topAnchor, constant: 2),
            detailLabel.leadingAnchor.constraint(equalTo: titleLabel.trailingAnchor, constant: 8),
            detailLabel.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor),
            detailLabel.topAnchor.constraint(equalTo: topAnchor, constant: 2),
            detailLabel.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -2),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func configure(ok: Bool?, detail: String) {
        update(ok: ok, detail: detail)
    }

    func styleCheck(_ other: DraftCheckRow, ok: Bool, detail: String) {
        other.update(ok: ok, detail: detail)
    }

    private func update(ok: Bool?, detail: String) {
        switch ok {
        case .some(true):
            icon.image = (NSImage(systemSymbolName: "checkmark.circle.fill", accessibilityDescription: nil))?
                .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 13, weight: .semibold))
            icon.contentTintColor = SpotlightTokens.statusSuccess
        case .some(false):
            icon.image = (NSImage(systemSymbolName: "xmark.circle.fill", accessibilityDescription: nil))?
                .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 13, weight: .semibold))
            icon.contentTintColor = SpotlightTokens.statusFailure
        case .none:
            icon.image = (NSImage(systemSymbolName: "circle", accessibilityDescription: nil))?
                .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 12, weight: .regular))
            icon.contentTintColor = SpotlightTokens.muted
        }
        titleLabel.stringValue = fixedTitle
        detailLabel.stringValue = detail
        detailLabel.textColor = ok == false ? SpotlightTokens.statusFailure : .secondaryLabelColor
    }
}

private final class ChatDocumentView: NSView {
    weak var lineContainer: CreateTabView?
    private var lineViews: [NSView] = []

    override var isFlipped: Bool { true }

    func removeAllLineViews() {
        lineViews.forEach { $0.removeFromSuperview() }
        lineViews = []
    }

    func setLines(_ lines: [CreatorChatLine], width: CGFloat) {
        removeAllLineViews()
        let contentWidth = max(120, width - 16)
        var y: CGFloat = 8
        for line in lines {
            let view = makeLineView(line, width: contentWidth)
            var frame = view.frame
            frame.origin = NSPoint(x: 8, y: y)
            view.frame = frame
            addSubview(view)
            lineViews.append(view)
            y += frame.height + 6
        }
        frame = NSRect(x: 0, y: 0, width: width, height: max(y + 2, 40))
    }

    private func makeLineView(_ line: CreatorChatLine, width: CGFloat) -> NSView {
        switch line.role {
        case .assistant:
            return makeAssistantBubble(line.text, width: width)
        case .system:
            return makeSystemLine(line.text, width: width)
        case .error:
            return makeErrorBubble(line.text, width: width)
        }
    }

    private func makeAssistantBubble(_ text: String, width: CGFloat) -> NSView {
        let bubble = NSView(frame: .zero)
        bubble.wantsLayer = true
        bubble.layer?.cornerRadius = 10
        bubble.layer?.backgroundColor = SpotlightTokens.cg(NSColor.labelColor.withAlphaComponent(0.04), in: bubble)
        bubble.layer?.borderWidth = 1
        bubble.layer?.borderColor = SpotlightTokens.cg(NSColor.labelColor.withAlphaComponent(0.05), in: bubble)

        let tile = GradientIconTile(
            symbol: "sparkles",
            size: 20,
            start: NSColor.systemPurple,
            end: NSColor.systemIndigo,
            symbolSize: 9
        )
        let bubbleX: CGFloat = 28
        let textWidth = max(120, width - bubbleX - 20)
        let font = NSFont.systemFont(ofSize: 12.5, weight: .regular)
        let attr = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: SpotlightTokens.muted])
        let bounds = attr.boundingRect(
            with: NSSize(width: textWidth, height: .greatestFiniteMagnitude),
            options: [.usesLineFragmentOrigin, .usesFontLeading]
        )
        let textHeight = ceil(bounds.height) + 2
        let bubbleHeight = textHeight + 16
        let totalHeight = max(30, bubbleHeight)

        tile.frame = NSRect(x: 0, y: max(0, totalHeight - 24), width: 20, height: 20)
        bubble.frame = NSRect(x: bubbleX, y: 0, width: min(width - bubbleX, textWidth + 20), height: bubbleHeight)

        let label = NSTextField(wrappingLabelWithString: text)
        label.font = font
        label.textColor = .secondaryLabelColor
        label.maximumNumberOfLines = 0
        label.frame = NSRect(x: 10, y: 8, width: textWidth, height: textHeight)
        bubble.addSubview(label)

        let wrap = NSView(frame: NSRect(x: 0, y: 0, width: width, height: totalHeight))
        wrap.addSubview(tile)
        wrap.addSubview(bubble)
        return wrap
    }

    private func makeSystemLine(_ text: String, width: CGFloat) -> NSView {
        let font = NSFont.systemFont(ofSize: 11, weight: .regular)
        let attr = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: SpotlightTokens.muted])
        let textWidth = max(120, width - 14)
        let bounds = attr.boundingRect(
            with: NSSize(width: textWidth, height: .greatestFiniteMagnitude),
            options: [.usesLineFragmentOrigin, .usesFontLeading]
        )
        let textHeight = ceil(bounds.height) + 2

        let dot = NSView(frame: NSRect(x: 0, y: 7, width: 5, height: 5))
        dot.wantsLayer = true
        dot.layer?.cornerRadius = 2.5
        dot.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.muted, in: dot)

        let label = NSTextField(wrappingLabelWithString: text)
        label.font = font
        label.textColor = SpotlightTokens.muted
        label.maximumNumberOfLines = 0
        label.frame = NSRect(x: 12, y: 0, width: textWidth, height: textHeight)

        let wrap = NSView(frame: NSRect(x: 0, y: 0, width: width, height: textHeight))
        wrap.addSubview(dot)
        wrap.addSubview(label)
        return wrap
    }

    private func makeErrorBubble(_ text: String, width: CGFloat) -> NSView {
        let font = NSFont.systemFont(ofSize: 12, weight: .regular)
        let textWidth = max(120, width - 36)
        let attr = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: SpotlightTokens.statusFailure])
        let bounds = attr.boundingRect(
            with: NSSize(width: textWidth, height: .greatestFiniteMagnitude),
            options: [.usesLineFragmentOrigin, .usesFontLeading]
        )
        let textHeight = ceil(bounds.height) + 2
        let bubbleHeight = textHeight + 16

        let icon = NSImageView(frame: NSRect(x: 2, y: 10, width: 14, height: 14))
        icon.image = (NSImage(systemSymbolName: "exclamationmark.triangle.fill", accessibilityDescription: nil))?
            .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 11, weight: .semibold))
        icon.contentTintColor = SpotlightTokens.statusFailure

        let bubble = NSView(frame: NSRect(x: 22, y: 0, width: min(width - 22, textWidth + 20), height: bubbleHeight))
        bubble.wantsLayer = true
        bubble.layer?.cornerRadius = 10
        bubble.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.statusFailure.withAlphaComponent(0.12), in: bubble)
        bubble.layer?.borderWidth = 1
        bubble.layer?.borderColor = SpotlightTokens.cg(SpotlightTokens.statusFailure.withAlphaComponent(0.25), in: bubble)

        let label = NSTextField(wrappingLabelWithString: text)
        label.font = font
        label.textColor = SpotlightTokens.statusFailure
        label.maximumNumberOfLines = 0
        label.frame = NSRect(x: 10, y: 8, width: textWidth, height: textHeight)
        bubble.addSubview(label)

        let wrap = NSView(frame: NSRect(x: 0, y: 0, width: width, height: bubbleHeight))
        wrap.addSubview(icon)
        wrap.addSubview(bubble)
        return wrap
    }
}
