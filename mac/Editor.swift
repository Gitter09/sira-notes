import AppKit

@MainActor
private final class EditorTextView: NSTextView {
    private let vim = VimKeys()
    private var wantsVim = false
    private var usesVim = false
    var onFocus: () -> Void = {}
    var onMode: (String) -> Void = { _ in }

    func setVim(_ enabled: Bool) {
        wantsVim = enabled
        applyMode()
    }

    private func applyMode() {
        guard !hasMarkedText(), wantsVim != usesVim else { return }
        usesVim = wantsVim
        vim.reset()
        if window?.firstResponder === self { reportMode() }
    }

    private func reportMode() {
        onMode(usesVim ? "Vim · \(vim.mode)" : "Rich Text")
    }

    override func becomeFirstResponder() -> Bool {
        guard super.becomeFirstResponder() else { return false }
        onFocus()
        reportMode()
        return true
    }

    override func keyDown(with event: NSEvent) {
        if usesVim, !hasMarkedText(), !event.modifierFlags.contains(.command) {
            let previous = vim.mode
            let handled = vim.handle(event, in: self)
            if previous != vim.mode { reportMode() }
            if handled { return }
        }
        super.keyDown(with: event)
        applyMode()
    }

    override func unmarkText() {
        super.unmarkText()
        applyMode()
    }

    override func insertText(_ string: Any, replacementRange: NSRange) {
        super.insertText(string, replacementRange: replacementRange)
        applyMode()
    }
}

@MainActor
final class Editor: NSView, NSTextViewDelegate {
    private static let bodyFont = NSFont(name: "Georgia", size: 18) ?? .systemFont(ofSize: 18)
    private let document: String
    private let sessions: Sessions
    private let scrollView = NSScrollView()
    private let textView: EditorTextView
    private var pendingScroll: CGFloat?
    private var sizingDocument = false
    var onFocus: () -> Void = {}
    var onMode: (String) -> Void = { _ in }

    init(tab: Tab, sessions: Sessions) {
        document = tab.document
        self.sessions = sessions
        let manager = NSLayoutManager()
        let container = NSTextContainer(containerSize: NSSize(width: 400, height: CGFloat.greatestFiniteMagnitude))
        container.widthTracksTextView = false
        container.heightTracksTextView = false
        container.lineFragmentPadding = 0
        manager.addTextContainer(container)
        let storage = sessions.storage(tab.document)
        storage.addLayoutManager(manager)
        textView = EditorTextView(frame: NSRect(x: 0, y: 0, width: 400, height: 1), textContainer: container)
        super.init(frame: .zero)

        textView.delegate = self
        textView.isRichText = true
        textView.importsGraphics = false
        textView.allowsUndo = true
        textView.drawsBackground = false
        textView.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.textContainerInset = NSSize(width: 0, height: 8)
        textView.isContinuousSpellCheckingEnabled = false
        textView.isGrammarCheckingEnabled = false
        textView.isAutomaticSpellingCorrectionEnabled = false
        textView.isAutomaticQuoteSubstitutionEnabled = false
        textView.isAutomaticDashSubstitutionEnabled = false
        textView.isAutomaticTextReplacementEnabled = false
        textView.isAutomaticLinkDetectionEnabled = false
        textView.isAutomaticDataDetectionEnabled = false
        textView.isAutomaticTextCompletionEnabled = false
        textView.smartInsertDeleteEnabled = false
        textView.onFocus = { [weak self] in self?.onFocus() }
        textView.onMode = { [weak self] mode in self?.onMode(mode) }

        scrollView.drawsBackground = false
        scrollView.hasVerticalScroller = true
        scrollView.documentView = textView
        scrollView.translatesAutoresizingMaskIntoConstraints = false
        addSubview(scrollView)
        NSLayoutConstraint.activate([
            scrollView.leadingAnchor.constraint(equalTo: leadingAnchor),
            scrollView.trailingAnchor.constraint(equalTo: trailingAnchor),
            scrollView.topAnchor.constraint(equalTo: topAnchor),
            scrollView.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        let clip = scrollView.contentView
        clip.postsFrameChangedNotifications = true
        NotificationCenter.default.addObserver(self, selector: #selector(invalidateDocumentSize),
                                               name: NSView.frameDidChangeNotification, object: clip)
        NotificationCenter.default.addObserver(self, selector: #selector(invalidateDocumentSize),
                                               name: NSTextStorage.didProcessEditingNotification, object: storage)
        restore(tab)
    }

    deinit {
        // Detaching can update typing attributes and weakly reference the still-live text view.
        MainActor.assumeIsolated {
            textView.delegate = nil
            if let manager = textView.layoutManager { manager.textStorage?.removeLayoutManager(manager) }
        }
    }

    required init?(coder: NSCoder) { nil }

    override func layout() {
        super.layout()
        sizeDocument()
    }

    // Defer until the layout manager has processed the storage edit.
    @objc private func invalidateDocumentSize(_ notification: Notification) {
        needsLayout = true
    }

    var position: (NSRange, CGFloat) {
        (textView.selectedRange(), pendingScroll ?? scrollView.contentView.bounds.minY)
    }

    func restore(_ tab: Tab) {
        guard let storage = textView.textStorage else { return }
        let start = min(tab.selection.location, storage.length)
        let length = min(tab.selection.length, storage.length - start)
        textView.setSelectedRange(NSRange(location: start, length: length))
        if storage.length == 0 {
            textView.typingAttributes = [.font: Self.bodyFont, .foregroundColor: NSColor.labelColor]
        }
        pendingScroll = tab.scroll
        sizeDocument()
    }

    private func sizeDocument() {
        let clip = scrollView.contentView
        let viewport = clip.bounds.size
        guard !sizingDocument, viewport.width > 0, viewport.height > 0,
              let container = textView.textContainer, let manager = textView.layoutManager else { return }
        sizingDocument = true
        defer { sizingDocument = false }

        var bounds = clip.bounds
        bounds.origin.y = pendingScroll ?? bounds.origin.y
        pendingScroll = nil
        if textView.frame.width != viewport.width {
            textView.setFrameSize(NSSize(width: viewport.width, height: textView.frame.height))
        }
        let inset = NSSize(width: readingInset(viewport.width), height: 8)
        if textView.textContainerInset != inset { textView.textContainerInset = inset }
        let width = viewport.width - 2 * inset.width
        if container.containerSize.width != width {
            container.containerSize = NSSize(width: width, height: CGFloat.greatestFiniteMagnitude)
        }
        manager.ensureLayout(for: container)
        let bottom = max(manager.usedRect(for: container).maxY, manager.extraLineFragmentUsedRect.maxY)
        let height = max(ceil(bottom + 2 * inset.height), viewport.height)
        if textView.frame.height != height {
            textView.setFrameSize(NSSize(width: viewport.width, height: height))
        }
        let origin = clip.constrainBoundsRect(bounds).origin
        if origin != clip.bounds.origin { clip.scroll(to: origin) }
        scrollView.reflectScrolledClipView(clip)
    }

    func focus() { window?.makeFirstResponder(textView) }
    func setVim(_ enabled: Bool) { textView.setVim(enabled) }

    func undoManager(for view: NSTextView) -> UndoManager? { sessions.undo(document) }
    func textDidChange(_ notification: Notification) { sessions.changed(document) }

    func format(_ trait: NSFontTraitMask) {
        guard !textView.hasMarkedText(), let storage = textView.textStorage else { return }
        let selection = textView.selectedRange()
        let fonts = NSFontManager.shared
        let current = textView.typingAttributes[.font] as? NSFont ?? Self.bodyFont
        let base = selection.length == 0 ? current
            : (storage.attribute(.font, at: selection.location, effectiveRange: nil) as? NSFont ?? current)
        let remove = fonts.traits(of: base).contains(trait)
        func toggled(_ font: NSFont) -> NSFont {
            remove ? fonts.convert(font, toNotHaveTrait: trait) : fonts.convert(font, toHaveTrait: trait)
        }
        guard selection.length > 0 else {
            textView.typingAttributes[.font] = toggled(current)
            return
        }

        let before = storage.attributedSubstring(from: selection)
        let after = NSMutableAttributedString(attributedString: before)
        before.enumerateAttribute(.font, in: NSRange(location: 0, length: before.length)) { value, range, _ in
            after.addAttribute(.font, value: toggled(value as? NSFont ?? Self.bodyFont), range: range)
        }
        guard !before.isEqual(to: after) else { return }
        textView.breakUndoCoalescing()
        Self.applyFormatting(after, replacing: before, in: storage, at: selection,
                             sessions: sessions, document: document)
    }

    private static func applyFormatting(_ value: NSAttributedString, replacing previous: NSAttributedString,
                                        in storage: NSTextStorage, at range: NSRange,
                                        sessions: Sessions, document: String) {
        sessions.undo(document).registerUndo(withTarget: storage) { [weak sessions] storage in
            guard let sessions else { return }
            Self.applyFormatting(previous, replacing: value, in: storage, at: range,
                                 sessions: sessions, document: document)
        }
        storage.beginEditing()
        value.enumerateAttribute(.font, in: NSRange(location: 0, length: value.length)) { font, relative, _ in
            let absolute = NSRange(location: range.location + relative.location, length: relative.length)
            if let font { storage.addAttribute(.font, value: font, range: absolute) }
            else { storage.removeAttribute(.font, range: absolute) }
        }
        storage.endEditing()
        sessions.changed(document)
    }
}
