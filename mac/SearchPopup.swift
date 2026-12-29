import AppKit

@MainActor
final class SearchPopup: NSObject, NSWindowDelegate, NSSearchFieldDelegate, NSTableViewDataSource, NSTableViewDelegate {
    private static let kinds: [(String, String?)] = [
        ("All Kinds", nil), ("Notes", "note"), ("Concepts", "concept"), ("Blocks", "block"),
        ("Sources", "source"), ("Excerpts", "excerpt"), ("Chats", "conversation"), ("Messages", "message")
    ]

    private final class Panel: NSPanel {
        override var canBecomeKey: Bool { true }
        override var canBecomeMain: Bool { false }
    }

    private let panel = Panel(contentRect: .zero, styleMask: [.borderless], backing: .buffered, defer: false)
    private let field = NSTextField()
    private let filter = NSPopUpButton()
    private let table = NSTableView()
    private let scroll = NSScrollView()
    private let status = NSTextField(wrappingLabelWithString: "")
    private weak var owner: NSWindow?
    private weak var previousResponder: NSResponder?
    private var library: Library?
    private var openHit: ((Hit, Bool) -> Void)?
    private var monitor: Any?
    private var task: Task<Void, Never>?
    private var hits: [Hit] = []
    private var cursor: String?
    private var suggesting = false
    private static let suggestions = [
        ("Notes", "Browse your writing", "doc.text"),
        ("Sources", "Find original material", "book"),
        ("Excerpts", "Review saved passages", "quote.opening"),
        ("Chats", "Revisit conversations", "bubble.left.and.bubble.right"),
        ("Concepts", "Explore ideas", "point.3.connected.trianglepath.dotted")
    ]

    var isVisible: Bool { panel.isVisible }

    override init() {
        super.init()
        panel.delegate = self
        panel.isReleasedWhenClosed = false
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.animationBehavior = .none
        panel.title = "Search Library"

        field.placeholderString = "Search notes, sources and conversations"
        field.font = .systemFont(ofSize: 16, weight: .medium)
        field.isBezeled = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.setAccessibilityLabel("Search Library")
        field.delegate = self
        filter.addItems(withTitles: Self.kinds.map { $0.0 })
        filter.setAccessibilityLabel("Result Kind")
        filter.target = self
        filter.action = #selector(filterChanged)

        table.addTableColumn(NSTableColumn(identifier: NSUserInterfaceItemIdentifier("Result")))
        table.headerView = nil
        table.columnAutoresizingStyle = .uniformColumnAutoresizingStyle
        table.rowHeight = 42
        table.backgroundColor = .clear
        table.dataSource = self
        table.delegate = self
        table.target = self
        table.action = #selector(openClicked)
        table.style = .inset
        table.setAccessibilityLabel("Search Results")
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        status.textColor = .secondaryLabelColor
        status.alignment = .center
        status.font = .systemFont(ofSize: 13)
        field.nextKeyView = filter
        filter.nextKeyView = table
        table.nextKeyView = field
    }

    func show(in window: NSWindow, library: Library, open: @escaping (Hit, Bool) -> Void) {
        dismiss()
        owner = window
        if let editor = window.firstResponder as? NSTextView, editor.isFieldEditor,
           let control = editor.delegate as? NSControl {
            previousResponder = control
        } else {
            previousResponder = window.firstResponder
        }
        self.library = library
        openHit = open
        field.stringValue = ""
        filter.selectItem(at: 0)
        load()
        layout(in: window)
        window.addChildWindow(panel, ordered: .above)
        panel.makeKeyAndOrderFront(nil)
        panel.makeFirstResponder(field)
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] event in
            guard let self else { return event }
            return self.handle(event)
        }
    }

    func dismiss() { hide(activateOwner: panel.isKeyWindow) }

    private func hide(activateOwner: Bool) {
        guard let window = owner else { return }
        owner = nil
        task?.cancel()
        task = nil
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        window.removeChildWindow(panel)
        panel.orderOut(nil)
        if activateOwner { window.makeKey() }
        if let previousResponder { window.makeFirstResponder(previousResponder) }
        previousResponder = nil
        library = nil
        openHit = nil
    }

    func windowDidResignKey(_ notification: Notification) { hide(activateOwner: false) }

    private func layout(in window: NSWindow) {
        let available = window.screen?.visibleFrame ?? window.frame
        let width = min(660, window.frame.width - 32, available.width - 32)
        let height = min(324, window.frame.height - 32)
        let x = min(max(window.frame.midX - width / 2, available.minX), available.maxX - width)
        let y = min(max(window.frame.midY - height / 2, available.minY), available.maxY - height)
        panel.setFrame(NSRect(x: x, y: y, width: width, height: height), display: false)
        let surface = NSView(frame: NSRect(x: 0, y: 0, width: width, height: height))
        surface.wantsLayer = true
        surface.layer?.backgroundColor = WorkspaceColors.chrome.cgColor
        surface.layer?.borderColor = WorkspaceColors.line.cgColor
        surface.layer?.borderWidth = 1
        surface.layer?.cornerRadius = 14
        surface.layer?.masksToBounds = true
        panel.contentView = surface

        let icon = NSImageView(frame: NSRect(x: 18, y: height - 37, width: 18, height: 18))
        icon.image = NSImage(systemSymbolName: "magnifyingglass", accessibilityDescription: nil)
        icon.contentTintColor = WorkspaceColors.muted
        surface.addSubview(icon)
        field.frame = NSRect(x: 46, y: height - 40, width: width - 186, height: 24)
        filter.frame = NSRect(x: width - 128, y: height - 40, width: 112, height: 24)
        scroll.frame = NSRect(x: 8, y: 35, width: width - 16, height: height - 90)
        status.frame = NSRect(x: 20, y: height / 2 - 28, width: width - 40, height: 44)
        for view in [field, filter, scroll, status] as [NSView] { surface.addSubview(view) }
        for y in [CGFloat(34), height - 55] {
            let line = NSBox(frame: NSRect(x: 0, y: y, width: width, height: 1))
            line.boxType = .separator
            surface.addSubview(line)
        }
        let keys = ["↑ ↓  Navigate", "↩  Open", "⌥ ↩  Open Beside", "Esc  Dismiss"]
        let footer = NSStackView(views: keys.map { key in
            let label = NSTextField(labelWithString: key)
            label.font = .systemFont(ofSize: 11)
            label.textColor = .secondaryLabelColor
            return label
        })
        footer.spacing = 18
        footer.translatesAutoresizingMaskIntoConstraints = false
        surface.addSubview(footer)
        NSLayoutConstraint.activate([
            footer.leadingAnchor.constraint(equalTo: surface.leadingAnchor, constant: 18),
            footer.centerYAnchor.constraint(equalTo: surface.bottomAnchor, constant: -17)
        ])
    }

    func controlTextDidChange(_ notification: Notification) { load(debounce: true) }
    @objc private func filterChanged() { load() }

    private func load(more: Bool = false, debounce: Bool = false) {
        guard let library else { return }
        let next = more ? cursor : nil
        if more {
            guard next != nil, task == nil else { return }
        } else {
            task?.cancel()
            task = nil
            hits.removeAll()
            cursor = nil
        }
        let query = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        let kind = Self.kinds[filter.indexOfSelectedItem].1
        suggesting = query.isEmpty && kind == nil
        if suggesting {
            refresh(message: "")
            return
        }
        if !more { refresh(message: "Searching…") }
        task = Task { [weak self] in
            do {
                if debounce { try await Task.sleep(for: .milliseconds(180)) }
                try Task.checkCancellation()
                let page = try await library.search(query, kind: kind, cursor: next)
                try Task.checkCancellation()
                guard let self else { return }
                self.task = nil
                let previousCount = self.hits.count
                self.hits.append(contentsOf: page.items)
                self.cursor = page.cursor
                self.refresh(message: "No results. Try a shorter query or a different kind.",
                             select: more ? previousCount : 0)
            } catch {
                guard !Task.isCancelled, let self else { return }
                self.task = nil
                if more {
                    if let row = self.table.view(atColumn: 0, row: self.hits.count, makeIfNecessary: false) as? NSTextField {
                        row.stringValue = "Couldn’t load more results. Try again."
                    }
                } else {
                    self.refresh(message: "Search failed. Change the query to try again.")
                }
            }
        }
    }

    private func refresh(message: String, select: Int = 0) {
        status.stringValue = message
        status.isHidden = suggesting || !hits.isEmpty || cursor != nil
        scroll.isHidden = !status.isHidden
        table.reloadData()
        selectRow(select)
    }

    func numberOfRows(in tableView: NSTableView) -> Int {
        suggesting ? Self.suggestions.count : hits.count + (cursor == nil ? 0 : 1)
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        if suggesting {
            let (kind, description, symbol) = Self.suggestions[row]
            let icon = NSImageView(image: NSImage(systemSymbolName: symbol, accessibilityDescription: nil) ?? NSImage())
            icon.contentTintColor = WorkspaceColors.muted
            icon.widthAnchor.constraint(equalToConstant: 20).isActive = true
            let name = NSTextField(labelWithString: kind)
            name.font = .systemFont(ofSize: 13, weight: .semibold)
            name.widthAnchor.constraint(equalToConstant: 84).isActive = true
            let detail = NSTextField(labelWithString: description)
            detail.textColor = .secondaryLabelColor
            let stack = NSStackView(views: [icon, name, detail, NSView()])
            stack.spacing = 12
            stack.edgeInsets = NSEdgeInsets(top: 0, left: 10, bottom: 0, right: 10)
            return stack
        }
        let identifier = NSUserInterfaceItemIdentifier("SearchResultLabel")
        let label = (tableView.makeView(withIdentifier: identifier, owner: nil) as? NSTextField)
            ?? NSTextField(labelWithString: "")
        label.identifier = identifier
        label.maximumNumberOfLines = 2
        label.lineBreakMode = .byTruncatingTail
        if hits.indices.contains(row) {
            let hit = hits[row]
            let subtitle = ([hit.kind.capitalized, hit.detail].filter { !$0.isEmpty }).joined(separator: " · ")
            let text = NSMutableAttributedString(string: hit.title, attributes: [
                .font: NSFont.systemFont(ofSize: 13, weight: .medium), .foregroundColor: NSColor.labelColor
            ])
            text.append(NSAttributedString(string: "\n" + subtitle, attributes: [
                .font: NSFont.systemFont(ofSize: 11), .foregroundColor: NSColor.secondaryLabelColor
            ]))
            label.attributedStringValue = text
        } else {
            label.stringValue = "Load More Results"
        }
        return label
    }

    private func selectRow(_ row: Int) {
        guard numberOfRows(in: table) > 0 else { return }
        let row = min(max(0, row), numberOfRows(in: table) - 1)
        table.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false)
        table.scrollRowToVisible(row)
    }

    private func handle(_ event: NSEvent) -> NSEvent? {
        if event.type != .keyDown {
            if event.window !== panel { hide(activateOwner: event.window === owner) }
            return event
        }
        guard event.window === panel else { return event }
        if let editor = field.currentEditor() as? NSTextView, editor.hasMarkedText() { return event }
        if !event.modifierFlags.intersection([.command, .control, .shift]).isEmpty { return event }
        switch event.keyCode {
        case 53: dismiss()
        case 125, 126:
            if panel.firstResponder === filter { return event }
            selectRow(table.selectedRow + (event.keyCode == 125 ? 1 : -1))
        case 36, 76:
            if panel.firstResponder === filter { return event }
            activate(row: table.selectedRow, beside: event.modifierFlags.contains(.option))
        default: return event
        }
        return nil
    }

    @objc private func openClicked() {
        activate(row: table.clickedRow, beside: NSApp.currentEvent?.modifierFlags.contains(.option) == true)
    }

    private func activate(row: Int, beside: Bool) {
        if suggesting {
            guard Self.suggestions.indices.contains(row) else { return }
            filter.selectItem(withTitle: Self.suggestions[row].0)
            panel.makeFirstResponder(field)
            load()
            return
        }
        if row == hits.count { load(more: true); return }
        guard hits.indices.contains(row), let openHit else { return }
        let hit = hits[row]
        dismiss()
        openHit(hit, beside)
    }
}
