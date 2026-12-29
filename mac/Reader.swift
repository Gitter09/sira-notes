import AppKit

@MainActor
private final class ReaderTextView: NSTextView {
    var onFocus: () -> Void = {}

    override func becomeFirstResponder() -> Bool {
        guard super.becomeFirstResponder() else { return false }
        onFocus()
        return true
    }

    override func keyDown(with event: NSEvent) {
        let modifiers = event.modifierFlags.intersection([.command, .option, .control, .shift])
        if event.keyCode == 49, modifiers.isEmpty || modifiers == .shift {
            if modifiers.isEmpty { scrollPageDown(nil) } else { scrollPageUp(nil) }
            return
        }
        super.keyDown(with: event)
    }
}

@MainActor
final class Reader: NSView, NSTextViewDelegate {
    private let sessions: Sessions
    private let document: String
    private let scrollView = NSScrollView()
    private let textView = ReaderTextView(frame: .zero)
    private var target: Hit?
    private var reading: Reading?
    private var liveStorage: NSTextStorage?
    private var load: Task<Void, Never>?
    private var failure: String?
    private var pendingScroll: CGFloat?
    private var pendingMatch: NSRange?
    private var revealMatch: Bool
    private var sizing = false
    private var titleBaseSize: CGFloat = 28
    private var titleLength = 0
    private static let textSizeKey = "readerTextSize"
    private var textSize: CGFloat = {
        let size = CGFloat(UserDefaults.standard.double(forKey: Reader.textSizeKey))
        return size == 0 ? 17 : min(30, max(12, size))
    }()
    private lazy var smaller = GlyphButton("textformat.size.smaller", label: "Decrease reading text size") { [weak self] in
        self?.resizeText(-2)
    }
    private lazy var larger = GlyphButton("textformat.size.larger", label: "Increase reading text size") { [weak self] in
        self?.resizeText(2)
    }
    var onFocus: () -> Void = {}
    var onOpen: (Hit, Bool) -> Void = { _, _ in }

    init(tab: Tab, sessions: Sessions) {
        self.sessions = sessions
        document = tab.document
        target = tab.target
        pendingScroll = tab.scroll
        revealMatch = tab.scroll == 0
        super.init(frame: .zero)

        textView.isEditable = false
        textView.isSelectable = true
        textView.isRichText = true
        textView.allowsUndo = false
        textView.drawsBackground = false
        textView.isVerticallyResizable = false
        textView.isHorizontallyResizable = false
        textView.textContainer?.widthTracksTextView = false
        textView.textContainer?.heightTracksTextView = false
        textView.textContainer?.lineFragmentPadding = 0
        textView.delegate = self
        textView.onFocus = { [weak self] in self?.onFocus() }
        textView.setAccessibilityLabel("Reading text")

        scrollView.drawsBackground = false
        scrollView.hasVerticalScroller = true
        scrollView.documentView = textView
        let reload = GlyphButton("arrow.clockwise", label: "Reload reading pane") { [weak self] in
            self?.refresh()
        }
        let controls = NSStackView(views: [smaller, larger, reload])
        controls.spacing = 4
        smaller.isEnabled = textSize > 12
        larger.isEnabled = textSize < 30
        let views: [NSView] = [scrollView, controls]
        for view in views {
            view.translatesAutoresizingMaskIntoConstraints = false
            addSubview(view)
        }
        NSLayoutConstraint.activate([
            controls.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
            controls.topAnchor.constraint(equalTo: topAnchor, constant: 4),
            scrollView.leadingAnchor.constraint(equalTo: leadingAnchor),
            scrollView.trailingAnchor.constraint(equalTo: trailingAnchor),
            scrollView.topAnchor.constraint(equalTo: controls.bottomAnchor, constant: 2),
            scrollView.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        observeLiveNote()
        render()
        refresh()
    }

    required init?(coder: NSCoder) { nil }

    deinit { load?.cancel() }

    var scroll: CGFloat { pendingScroll ?? scrollView.contentView.bounds.minY }
    private var objectID: String { target?.id ?? document }

    func focus() { window?.makeFirstResponder(textView) }

    func show(_ hit: Hit) {
        guard target != hit else { return }
        let sameObject = target?.id == hit.id && target?.revision == hit.revision
        target = hit
        if sameObject {
            revealMatch = true
            render()
            return
        }
        reading = nil
        failure = nil
        pendingScroll = 0
        pendingMatch = nil
        revealMatch = true
        observeLiveNote()
        render(preserveSelection: false)
        refresh()
    }

    func refresh() {
        load?.cancel()
        observeLiveNote()
        let library = sessions.library
        let id = objectID
        let revision = target?.revision
        load = Task { [weak self] in
            do {
                let value = try await library.reading(id, revision: revision)
                guard !Task.isCancelled, let self else { return }
                self.reading = value
                self.failure = nil
                self.render()
            } catch {
                guard !Task.isCancelled, let self else { return }
                self.failure = error.localizedDescription
                self.render()
            }
        }
    }

    private func observeLiveNote() {
        let storage = target?.revision == nil && sessions.ids.contains(objectID) ? sessions.storage(objectID) : nil
        guard storage !== liveStorage else { return }
        if let liveStorage {
            NotificationCenter.default.removeObserver(self, name: NSTextStorage.didProcessEditingNotification, object: liveStorage)
        }
        liveStorage = storage
        if let storage {
            NotificationCenter.default.addObserver(self, selector: #selector(liveNoteChanged(_:)),
                                                   name: NSTextStorage.didProcessEditingNotification, object: storage)
        }
    }

    @objc private func liveNoteChanged(_ notification: Notification) { render() }

    private func resizeText(_ delta: CGFloat) {
        textSize = min(30, max(12, textSize + delta))
        UserDefaults.standard.set(Double(textSize), forKey: Self.textSizeKey)
        smaller.isEnabled = textSize > 12
        larger.isEnabled = textSize < 30
        render()
    }

    private var titleFont: NSFont {
        let size = titleBaseSize + textSize - 17
        return NSFont(name: "Georgia", size: size) ?? .systemFont(ofSize: size)
    }

    private func render(preserveSelection: Bool = true) {
        pendingScroll = scroll
        let selection = textView.selectedRange()
        let title = liveStorage != nil ? sessions.title(objectID) : reading?.title ?? target?.title ?? "Note"
        let body = liveStorage?.string ?? reading?.text
        let titleStyle = NSMutableParagraphStyle()
        titleStyle.paragraphSpacing = 8
        let detailStyle = NSMutableParagraphStyle()
        detailStyle.paragraphSpacing = 8
        let bodyStyle = NSMutableParagraphStyle()
        bodyStyle.lineSpacing = 5
        bodyStyle.paragraphSpacing = 8

        let result = NSMutableAttributedString(string: title + "\n", attributes: [
            .font: titleFont,
            .foregroundColor: WorkspaceColors.ink, .paragraphStyle: titleStyle,
        ])
        titleLength = result.length
        let detail: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: max(11, textSize - 6)),
            .foregroundColor: WorkspaceColors.muted, .paragraphStyle: detailStyle,
        ]
        let kind = (reading?.kind ?? target?.kind ?? "note").replacingOccurrences(of: "_", with: " ").capitalized
        var metadata = target?.revision != nil ? "Historical \(kind.lowercased())" : kind
        if liveStorage != nil { metadata += " · Live" }
        if let reading, reading.version > 0 { metadata += " · Version \(reading.version)" }
        result.append(NSAttributedString(string: metadata + "\n", attributes: detail))
        var hitDetail = target?.detail == title ? "" : target?.detail ?? ""
        var match: NSRange?
        if !hitDetail.isEmpty, let body {
            // Retrieval appends the excerpt after any labels and source locators.
            let separator = hitDetail.range(of: " · ", options: .backwards)
            let excerpt = String(hitDetail[(separator?.upperBound ?? hitDetail.startIndex)...])
            if !excerpt.isEmpty, let excerptMatch = matchExcerpt(excerpt, in: body) {
                match = excerptMatch
                hitDetail = String(hitDetail[..<(separator?.lowerBound ?? hitDetail.startIndex)])
            } else {
                match = matchExcerpt(hitDetail, in: body)
            }
        }
        if !hitDetail.isEmpty, hitDetail != title, hitDetail != metadata {
            result.append(NSAttributedString(string: hitDetail + "\n", attributes: detail))
        }
        if target?.revision != nil, sessions.ids.contains(objectID) {
            var link = detail
            link[.link] = "current-note"
            result.append(NSAttributedString(string: "Open current note", attributes: link))
            result.append(NSAttributedString(string: "\n", attributes: detail))
        }
        if let failure {
            result.append(NSAttributedString(string: "Could not load this item. Use Reload to try again.\n\(failure)\n", attributes: detail))
        } else if body == nil {
            result.append(NSAttributedString(string: "Loading…\n", attributes: detail))
        }
        pendingMatch = nil
        if let body {
            let start = result.length
            result.append(NSAttributedString(string: body.isEmpty ? "This item has no text." : body, attributes: [
                .font: NSFont(name: "Georgia", size: textSize) ?? .systemFont(ofSize: textSize),
                .foregroundColor: WorkspaceColors.ink, .paragraphStyle: bodyStyle,
            ]))
            compactBlankParagraphs(in: result, body: body as NSString, offset: start, style: bodyStyle)
            if let match {
                let range = NSRange(location: start + match.location, length: match.length)
                result.addAttribute(.backgroundColor, value: NSColor.selectedTextBackgroundColor, range: range)
                if revealMatch { pendingMatch = range }
            }
        }
        textView.textStorage?.setAttributedString(result)
        let start = preserveSelection ? min(selection.location, result.length) : 0
        let length = preserveSelection ? min(selection.length, result.length - start) : 0
        textView.setSelectedRange(NSRange(location: start, length: length))
        needsLayout = true
    }

    private func compactBlankParagraphs(in result: NSMutableAttributedString, body: NSString,
                                        offset: Int, style: NSParagraphStyle) {
        let beforeBlank = NSMutableParagraphStyle()
        beforeBlank.lineSpacing = style.lineSpacing
        let blank = NSMutableParagraphStyle()
        blank.minimumLineHeight = 16
        blank.maximumLineHeight = 16
        let nonWhitespace = CharacterSet.whitespaces.inverted
        var previous: NSRange?
        var start = 0
        while start < body.length {
            var end = 0
            var contentsEnd = 0
            body.getParagraphStart(nil, end: &end, contentsEnd: &contentsEnd, for: NSRange(location: start, length: 0))
            let content = NSRange(location: start, length: contentsEnd - start)
            let paragraph = NSRange(location: offset + start, length: end - start)
            if body.rangeOfCharacter(from: nonWhitespace, range: content).location == NSNotFound {
                // The explicit blank line supplies the gap; don't also space the preceding paragraph.
                if let previous { result.addAttribute(.paragraphStyle, value: beforeBlank, range: previous) }
                result.addAttribute(.paragraphStyle, value: blank, range: paragraph)
                previous = nil
            } else {
                previous = paragraph
            }
            start = end
        }
    }

    private func matchExcerpt(_ excerpt: String, in body: String) -> NSRange? {
        let text = body as NSString
        let options: NSString.CompareOptions = [.caseInsensitive, .diacriticInsensitive]
        let whole = text.range(of: excerpt, options: options)
        if whole.location != NSNotFound { return whole }
        let pieces = excerpt.replacingOccurrences(of: "...", with: "…")
            .replacingOccurrences(of: " · ", with: "…").components(separatedBy: "…")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { $0.count >= 8 }.sorted { $0.count > $1.count }
        for piece in pieces {
            let match = text.range(of: piece, options: options)
            if match.location != NSNotFound { return match }
        }
        return nil
    }

    override func layout() {
        super.layout()
        let clip = scrollView.contentView
        let viewport = clip.bounds.size
        guard !sizing, viewport.width > 0, viewport.height > 0,
              let container = textView.textContainer, let manager = textView.layoutManager else { return }
        sizing = true
        defer { sizing = false }
        let offset = scroll
        let baseSize: CGFloat = bounds.width < 320 ? 22 : bounds.width < 420 ? 25 : 28
        if baseSize != titleBaseSize {
            titleBaseSize = baseSize
            textView.textStorage?.addAttribute(.font, value: titleFont, range: NSRange(location: 0, length: titleLength))
        }
        let inset = NSSize(width: readingInset(viewport.width), height: 8)
        textView.textContainerInset = inset
        container.containerSize = NSSize(width: viewport.width - 2 * inset.width, height: CGFloat.greatestFiniteMagnitude)
        manager.ensureLayout(for: container)
        let height = max(viewport.height, ceil(manager.usedRect(for: container).maxY) + 2 * inset.height)
        textView.setFrameSize(NSSize(width: viewport.width, height: height))
        // Do not consume a restored position while only the loading or error copy is visible.
        if reading != nil || liveStorage != nil { pendingScroll = nil }
        var y = offset
        if let match = pendingMatch {
            pendingMatch = nil
            revealMatch = false
            let glyphs = manager.glyphRange(forCharacterRange: match, actualCharacterRange: nil)
            let rect = manager.boundingRect(forGlyphRange: glyphs, in: container)
            y = rect.minY + textView.textContainerOrigin.y - viewport.height * 0.25
        }
        clip.scroll(to: NSPoint(x: 0, y: max(0, min(y, height - viewport.height))))
        scrollView.reflectScrolledClipView(clip)
    }

    func textView(_ textView: NSTextView, clickedOnLink link: Any, at charIndex: Int) -> Bool {
        guard link as? String == "current-note" else { return false }
        onOpen(Hit(id: objectID, title: sessions.title(objectID), kind: "note", detail: ""),
               NSApp.currentEvent?.modifierFlags.contains(.option) == true)
        return true
    }
}
