import AppKit

@MainActor
final class ToolPanel: NSView, NSTableViewDataSource, NSTableViewDelegate, NSSearchFieldDelegate {
    var onFocus: () -> Void = {}
    var onChange: (String?, Hit?) -> Void = { _, _ in }
    var onOpen: (Hit, Bool) -> Void = { _, _ in }
    var onPreview: (Hit) -> Void = { _ in }

    private let tab: Tab
    private let library: Library
    private let reader: Reader?
    private let input = ResultSearchField()
    private let filter = NSPopUpButton(frame: .zero, pullsDown: false)
    private let table = ResultTable()
    private let scroller = NSScrollView()
    private let status = NSTextField(wrappingLabelWithString: "")
    private lazy var collapsedStatus = status.heightAnchor.constraint(equalToConstant: 0)
    private lazy var open = GlyphButton("arrow.up.right", label: "Open") { [weak self] in
        self?.openClicked()
    }
    private let more = NSButton(title: "Load More", target: nil, action: nil)
    private lazy var buttons = NSStackView(views: [open, more])
    private var task: Task<Void, Never>?
    private var restoreScroll: CGFloat?
    private var updatingRows = false

    private struct ListState {
        var query: String
        var filter = 0
        var items: [Hit] = []
        var cursor: String?
        var selection: Hit?
        var loaded = false

        init(tab: Tab) {
            query = tab.query ?? ""
            selection = tab.kind == .search ? tab.target : nil
        }
    }

    private static let kinds: [(String, String?)] = [
        ("All kinds", nil), ("Notes", "note"), ("Concepts", "concept"), ("Blocks", "block"),
        ("Sources", "source"), ("Excerpts", "excerpt"), ("Chats", "conversation"), ("Messages", "message")
    ]
    private var state: ListState

    init(tab: Tab, sessions: Sessions) {
        self.tab = tab
        library = sessions.library
        reader = tab.kind == .reader ? Reader(tab: tab, sessions: sessions) : nil
        state = ListState(tab: tab)
        super.init(frame: .zero)
        if let reader {
            reader.onFocus = { [weak self] in self?.onFocus() }
            reader.onOpen = { [weak self] hit, beside in self?.onOpen(hit, beside) }
            embed(reader, inset: 0)
        } else {
            configureList()
            restoreScroll = tab.scroll > 0 ? tab.scroll : nil
            load()
        }
    }

    required init?(coder: NSCoder) { nil }
    deinit { task?.cancel() }

    var scroll: CGFloat { reader?.scroll ?? restoreScroll ?? scroller.contentView.bounds.minY }

    func focus() {
        if let reader { reader.focus(); return }
        if tab.kind == .search {
            window?.makeFirstResponder(input)
        } else {
            window?.makeFirstResponder(table)
        }
        focused()
    }

    func show(_ hit: Hit) { reader?.show(hit) }

    func refresh() {
        if let reader { reader.refresh(); return }
        restoreScroll = scroll
        load()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard reader == nil, window != nil else { return }
        // The follower may be mounted later in the same workspace render.
        Task { [weak self] in
            guard let self, self.window != nil, let hit = self.selected else { return }
            if self.tab.kind == .search, self.tab.target != hit {
                self.onChange(self.state.query, hit)
            }
            self.onPreview(hit)
        }
    }

    override func layout() {
        super.layout()
        if let restoreScroll, state.loaded, scroller.contentView.bounds.height > 0 {
            self.restoreScroll = nil
            var bounds = scroller.contentView.bounds
            bounds.origin.y = restoreScroll
            scroller.contentView.scroll(to: scroller.contentView.constrainBoundsRect(bounds).origin)
            scroller.reflectScrolledClipView(scroller.contentView)
        }
    }

    private var selected: Hit? {
        state.items.indices.contains(table.selectedRow) ? state.items[table.selectedRow] : nil
    }

    private func embed(_ child: NSView, inset: CGFloat) {
        child.translatesAutoresizingMaskIntoConstraints = false
        addSubview(child)
        NSLayoutConstraint.activate([
            child.leadingAnchor.constraint(equalTo: leadingAnchor, constant: inset),
            child.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -inset),
            child.topAnchor.constraint(equalTo: topAnchor, constant: inset),
            child.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -inset)
        ])
    }

    private func configureList() {
        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        stack.detachesHiddenViews = false
        func add(_ view: NSView) {
            view.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            stack.addArrangedSubview(view)
            view.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
        }

        if tab.kind == .search {
            input.placeholderString = "Search library"
            input.setAccessibilityLabel("Search library")
            input.setAccessibilityHelp("Use the arrow keys to select a result.")
            input.stringValue = state.query
            input.delegate = self
            input.target = self
            input.action = #selector(searchAction)
            input.onFocus = { [weak self] in self?.focused() }
            input.controlSize = .small
            input.font = .systemFont(ofSize: 12)
            input.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            filter.controlSize = .small
            filter.font = .systemFont(ofSize: 11)
            filter.addItems(withTitles: Self.kinds.map { $0.0 })
            filter.selectItem(at: state.filter)
            filter.setAccessibilityLabel("Result kind")
            filter.target = self
            filter.action = #selector(changeKind)
            filter.toolTip = "Filter by result kind"
            filter.widthAnchor.constraint(equalToConstant: 88).isActive = true
            let searchBar = NSStackView(views: [input, filter])
            searchBar.alignment = .centerY
            searchBar.spacing = 4
            add(searchBar)
        }

        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("result"))
        column.minWidth = 0
        column.resizingMask = .autoresizingMask
        table.addTableColumn(column)
        table.columnAutoresizingStyle = .uniformColumnAutoresizingStyle
        table.headerView = nil
        table.backgroundColor = .clear
        table.rowHeight = 56
        table.intercellSpacing = NSSize(width: 0, height: 2)
        table.style = .plain
        table.dataSource = self
        table.delegate = self
        table.target = self
        table.doubleAction = #selector(doubleClick)
        table.onFocus = { [weak self] in self?.focused() }
        table.onReturn = { [weak self] beside in self?.openSelection(beside: beside) ?? false }
        table.setAccessibilityLabel(listName)
        table.setAccessibilityHelp("Use the arrow keys or J and K to select a result. Press Return to open it or Option-Return to open beside.")
        scroller.drawsBackground = false
        scroller.hasVerticalScroller = true
        scroller.autohidesScrollers = true
        scroller.documentView = table

        status.font = .systemFont(ofSize: 11)
        status.textColor = WorkspaceColors.muted
        status.maximumNumberOfLines = 2
        status.lineBreakMode = .byTruncatingTail
        add(status)
        add(scroller)
        open.toolTip = "Open (Return) · Open Beside (⌥Return)"
        more.controlSize = .small
        more.bezelStyle = .rounded
        more.target = self
        more.action = #selector(moreClicked)
        buttons.alignment = .centerY
        buttons.spacing = 4
        stack.addArrangedSubview(buttons)
        buttons.widthAnchor.constraint(lessThanOrEqualTo: stack.widthAnchor).isActive = true
        embed(stack, inset: 12)
    }

    private var listName: String {
        switch tab.kind {
        case .connections: return "Connections"
        case .sources: return "Sources"
        case .history: return "History"
        default: return "Search results"
        }
    }

    private func focused() {
        onFocus()
        if let hit = selected { onPreview(hit) }
    }

    func controlTextDidBeginEditing(_ notification: Notification) {
        guard let editor = input.currentEditor() as? NSTextView else { return }
        editor.isAutomaticSpellingCorrectionEnabled = false
        editor.isContinuousSpellCheckingEnabled = false
        editor.isAutomaticQuoteSubstitutionEnabled = false
        editor.isAutomaticDashSubstitutionEnabled = false
        editor.isAutomaticTextReplacementEnabled = false
        editor.isAutomaticTextCompletionEnabled = false
    }

    func controlTextDidChange(_ notification: Notification) { searchAction() }

    @objc private func searchAction() {
        guard state.query != input.stringValue else { return }
        state.query = input.stringValue
        resetSearch(debounce: true)
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        guard !textView.hasMarkedText() else { return false }
        switch selector {
        case #selector(NSResponder.moveDown(_:)), #selector(NSResponder.moveUp(_:)):
            guard !state.items.isEmpty else { return false }
            table.stepSelection(by: selector == #selector(NSResponder.moveDown(_:)) ? 1 : -1)
            return true
        case #selector(NSResponder.insertNewline(_:)), #selector(NSResponder.insertNewlineIgnoringFieldEditor(_:)),
             #selector(NSResponder.insertLineBreak(_:)):
            if !openSelection(beside: NSApp.currentEvent?.modifierFlags.contains(.option) == true),
               task != nil { load() }
            return true
        default:
            return false
        }
    }

    @objc private func changeKind() {
        guard filter.indexOfSelectedItem != state.filter else { return }
        state.filter = filter.indexOfSelectedItem
        onFocus()
        resetSearch(debounce: false)
    }

    private func resetSearch(debounce: Bool) {
        state.selection = nil
        state.items.removeAll()
        state.cursor = nil
        state.loaded = false
        restoreScroll = 0
        updateRows()
        onChange(state.query, nil)
        load(debounce: debounce)
    }

    private func load(cursor: String? = nil, debounce: Bool = false) {
        task?.cancel()
        task = nil
        let query = state.query.trimmingCharacters(in: .whitespacesAndNewlines)
        let filter = Self.kinds[state.filter].1
        let kind = tab.kind
        if kind == .search, query.isEmpty, filter == nil {
            updateStatus()
            return
        }
        let id = tab.objectID
        let library = self.library
        task = Task { [weak self] in
            do {
                if debounce { try await Task.sleep(nanoseconds: 220_000_000) }
                try Task.checkCancellation()
                let page: HitPage
                switch kind {
                case .search: page = try await library.search(query, kind: filter, cursor: cursor)
                case .connections: page = try await library.connections(id, cursor: cursor)
                case .sources: page = try await library.sources(id, cursor: cursor)
                case .history: page = try await library.history(id, cursor: cursor)
                default: return
                }
                try Task.checkCancellation()
                guard let self else { return }
                self.task = nil
                if cursor == nil { self.state.items = page.items }
                else { self.state.items.append(contentsOf: page.items) }
                self.state.cursor = page.cursor
                self.state.loaded = true
                self.updateRows()
                self.updateStatus()
                if self.window != nil, let hit = self.selected { self.onPreview(hit) }
            } catch {
                guard !Task.isCancelled, let self else { return }
                self.task = nil
                self.updateStatus(error: error, retryCursor: cursor)
            }
        }
        updateStatus()
    }

    private enum PageAction { case next(String), retry(String?) }
    private var pageAction: PageAction?

    private func updateStatus(error: Error? = nil, retryCursor: String? = nil) {
        if let error {
            status.stringValue = "Couldn’t load \(listName.lowercased())."
            status.toolTip = error.localizedDescription
            status.setAccessibilityHelp(error.localizedDescription)
            pageAction = .retry(retryCursor)
        } else {
            status.toolTip = nil
            status.setAccessibilityHelp(nil)
            pageAction = state.cursor.map(PageAction.next)
            if task != nil, state.items.isEmpty {
                status.stringValue = "Loading…"
            } else if state.items.isEmpty {
                switch tab.kind {
                case .search:
                    status.stringValue = state.query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && state.filter == 0
                        ? "Enter a phrase or choose a kind." : "No matches. Try another phrase or kind."
                case .sources: status.stringValue = "No supporting sources."
                case .connections: status.stringValue = "No connections."
                default: status.stringValue = "No revisions."
                }
            } else {
                status.stringValue = ""
            }
        }
        status.isHidden = status.stringValue.isEmpty
        collapsedStatus.isActive = status.isHidden
        (status.superview as? NSStackView)?.setCustomSpacing(status.isHidden ? 0 : 8, after: status)
        if case .retry = pageAction { more.title = "Retry" } else { more.title = "Load More" }
        more.toolTip = more.title
        more.setAccessibilityLabel(more.title)
        more.isHidden = pageAction == nil
        more.isEnabled = task == nil
        open.isHidden = selected == nil
        buttons.isHidden = open.isHidden && more.isHidden
    }

    private func updateRows() {
        updatingRows = true
        table.reloadData()
        if let index = state.selection.flatMap({ hit in
            state.items.firstIndex(of: hit) ?? state.items.firstIndex { $0.id == hit.id && $0.revision == hit.revision }
        }) ?? state.items.indices.first {
            table.selectRowIndexes(IndexSet(integer: index), byExtendingSelection: false)
        } else {
            table.deselectAll(nil)
        }
        updatingRows = false
        rememberSelection()
        needsLayout = true
    }

    private func rememberSelection() {
        let hit = selected
        open.isHidden = hit == nil
        buttons.isHidden = open.isHidden && more.isHidden
        guard state.selection != hit else { return }
        state.selection = hit
        if tab.kind == .search { onChange(state.query, hit) }
    }

    func tableViewSelectionDidChange(_ notification: Notification) {
        guard !updatingRows else { return }
        rememberSelection()
        if let hit = selected { onPreview(hit) }
    }

    @objc private func doubleClick() {
        guard table.clickedRow >= 0 else { return }
        openClicked()
    }

    private func openClicked() {
        openSelection(beside: NSApp.currentEvent?.modifierFlags.contains(.option) == true)
    }

    @objc private func moreClicked() {
        switch pageAction {
        case .next(let cursor): load(cursor: cursor)
        case .retry(let cursor): load(cursor: cursor)
        case nil: break
        }
    }

    @discardableResult
    private func openSelection(beside: Bool) -> Bool {
        guard let hit = selected else { return false }
        onFocus()
        onOpen(hit, beside)
        return true
    }

    func numberOfRows(in tableView: NSTableView) -> Int { state.items.count }

    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
        let identifier = NSUserInterfaceItemIdentifier("result-row")
        if let view = tableView.makeView(withIdentifier: identifier, owner: self) as? ResultRow { return view }
        let view = ResultRow(frame: .zero)
        view.identifier = identifier
        return view
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let identifier = NSUserInterfaceItemIdentifier("result-cell")
        let cell = tableView.makeView(withIdentifier: identifier, owner: self) as? ResultCell ?? ResultCell(identifier)
        let hit = state.items[row]
        cell.configure(hit, query: state.query, selected: tableView.selectedRowIndexes.contains(row))
        return cell
    }
}

@MainActor
private final class ResultSearchField: NSSearchField {
    var onFocus: () -> Void = {}

    override func becomeFirstResponder() -> Bool {
        let accepted = super.becomeFirstResponder()
        if accepted { onFocus() }
        return accepted
    }
}

@MainActor
private final class ResultTable: NSTableView {
    var onFocus: () -> Void = {}
    var onReturn: (Bool) -> Bool = { _ in false }

    override func becomeFirstResponder() -> Bool {
        let accepted = super.becomeFirstResponder()
        if accepted { onFocus() }
        return accepted
    }

    func stepSelection(by delta: Int) {
        guard numberOfRows > 0 else { return }
        let index = min(numberOfRows - 1, max(0, selectedRow + delta))
        selectRowIndexes(IndexSet(integer: index), byExtendingSelection: false)
        scrollRowToVisible(index)
    }

    override func keyDown(with event: NSEvent) {
        let modifiers = event.modifierFlags.intersection([.command, .control, .option, .shift])
        if (event.keyCode == 36 || event.keyCode == 76),
           modifiers.subtracting(.option).isEmpty, onReturn(modifiers.contains(.option)) { return }
        if modifiers.isEmpty {
            switch event.characters {
            case "j": stepSelection(by: 1); return
            case "k": stepSelection(by: -1); return
            default: break
            }
        }
        super.keyDown(with: event)
    }
}

@MainActor
private final class ResultRow: NSTableRowView {
    override var isSelected: Bool {
        didSet {
            guard isSelected != oldValue else { return }
            (subviews.first { $0 is ResultCell } as? ResultCell)?.setSelected(isSelected)
        }
    }

    override func drawSelection(in dirtyRect: NSRect) {
        let path = NSBezierPath(roundedRect: bounds.insetBy(dx: 1, dy: 1), xRadius: 8, yRadius: 8)
        WorkspaceColors.selection.setFill()
        path.fill()
        if isEmphasized {
            WorkspaceColors.accent.setStroke()
            path.lineWidth = 1
            path.stroke()
        }
    }
}

@MainActor
private final class ResultCell: NSTableCellView {
    private let glyph = NSImageView()
    private let title = NSTextField(wrappingLabelWithString: "")
    private let detail = NSTextField(labelWithString: "")
    private var resultTitle = ""
    private var phrase = ""

    init(_ identifier: NSUserInterfaceItemIdentifier) {
        super.init(frame: .zero)
        self.identifier = identifier
        textField = title
        title.font = .systemFont(ofSize: 13)
        title.textColor = WorkspaceColors.ink
        title.maximumNumberOfLines = 2
        title.cell?.usesSingleLineMode = false
        title.cell?.wraps = true
        title.cell?.truncatesLastVisibleLine = true
        title.clipsToBounds = true
        title.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
        detail.font = .systemFont(ofSize: 11)
        detail.textColor = WorkspaceColors.muted
        detail.maximumNumberOfLines = 1
        detail.lineBreakMode = .byTruncatingTail
        detail.cell?.usesSingleLineMode = true
        let labels = NSStackView(views: [title, detail])
        labels.orientation = .vertical
        labels.alignment = .leading
        labels.spacing = 0
        for label in [title, detail] {
            label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            label.widthAnchor.constraint(equalTo: labels.widthAnchor).isActive = true
        }
        labels.translatesAutoresizingMaskIntoConstraints = false
        glyph.translatesAutoresizingMaskIntoConstraints = false
        glyph.contentTintColor = WorkspaceColors.muted
        glyph.setAccessibilityElement(false)
        addSubview(glyph)
        addSubview(labels)
        NSLayoutConstraint.activate([
            glyph.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8),
            glyph.centerYAnchor.constraint(equalTo: centerYAnchor),
            glyph.widthAnchor.constraint(equalToConstant: 16),
            glyph.heightAnchor.constraint(equalToConstant: 16),
            labels.leadingAnchor.constraint(equalTo: glyph.trailingAnchor, constant: 8),
            labels.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            labels.centerYAnchor.constraint(equalTo: centerYAnchor),
            labels.topAnchor.constraint(greaterThanOrEqualTo: topAnchor, constant: 4),
            labels.bottomAnchor.constraint(lessThanOrEqualTo: bottomAnchor, constant: -4),
            title.heightAnchor.constraint(lessThanOrEqualToConstant: 32)
        ])
    }

    required init?(coder: NSCoder) { nil }

    func setSelected(_ selected: Bool) {
        title.attributedStringValue = emphasized(resultTitle, size: 13,
                                                  weight: selected ? .semibold : .regular, color: WorkspaceColors.ink)
    }

    func configure(_ hit: Hit, query: String, selected: Bool) {
        let symbol: String
        switch hit.kind {
        case "note": symbol = "doc.text"
        case "concept": symbol = "lightbulb"
        case "block": symbol = "text.alignleft"
        case "source": symbol = "book.closed"
        case "excerpt": symbol = "quote.opening"
        case "conversation", "message": symbol = "bubble.left"
        case "capture": symbol = "tray"
        default: symbol = "doc"
        }
        let kindName = hit.kind == "conversation" ? "Chat" : hit.kind.capitalized
        glyph.image = NSImage(systemSymbolName: symbol, accessibilityDescription: kindName)
        glyph.toolTip = kindName
        resultTitle = hit.title.isEmpty ? "Untitled" : hit.title
        phrase = query.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        setSelected(selected)
        let normalizedTitle = resultTitle.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        let prefix = normalizedTitle.count > 1 && normalizedTitle.last == "…" ? normalizedTitle.dropLast() : nil
        let excerpt = hit.detail.components(separatedBy: " · ").compactMap { part -> String? in
            let text = part.split(whereSeparator: \.isWhitespace).joined(separator: " ")
            guard !text.isEmpty, text != hit.id, text != hit.revision, UUID(uuidString: text) == nil,
                  text.caseInsensitiveCompare(normalizedTitle) != .orderedSame,
                  prefix.map({ text.range(of: $0, options: [.anchored, .caseInsensitive]) == nil }) ?? true else { return nil }
            return text
        }.joined(separator: " · ")
        let metadata = NSMutableAttributedString(string: excerpt.isEmpty ? kindName : "\(kindName) · ", attributes: [
            .font: NSFont.systemFont(ofSize: 11), .foregroundColor: WorkspaceColors.muted
        ])
        if !excerpt.isEmpty {
            metadata.append(emphasized(excerpt, size: 11, weight: .regular, color: WorkspaceColors.muted))
        }
        detail.attributedStringValue = metadata
    }

    private func emphasized(_ text: String, size: CGFloat, weight: NSFont.Weight, color: NSColor) -> NSAttributedString {
        let result = NSMutableAttributedString(string: text, attributes: [
            .font: NSFont.systemFont(ofSize: size, weight: weight), .foregroundColor: color
        ])
        guard !phrase.isEmpty else { return result }
        let string = text as NSString
        let bold = NSFont.systemFont(ofSize: size, weight: .bold)
        var start = 0
        while start < string.length {
            let match = string.range(of: phrase, options: [.caseInsensitive, .diacriticInsensitive],
                                     range: NSRange(location: start, length: string.length - start))
            guard match.location != NSNotFound else { break }
            result.addAttribute(.font, value: bold, range: match)
            start = NSMaxRange(match)
        }
        return result
    }
}
