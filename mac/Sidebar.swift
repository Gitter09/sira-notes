import AppKit
import SwiftUI

@MainActor
final class Sidebar: NSView, NSTableViewDataSource, NSTableViewDelegate, NSSearchFieldDelegate {
    var onAction: (Action) -> Void = { _ in }
    var onOpen: (String, Bool) -> Void = { _, _ in }
    var onDelete: (String) -> Void = { _ in }

    private let table = NoteTable()
    private let filter = NSSearchField()
    private let searchShortcut = NSTextField(labelWithString: "")
    private lazy var filterToggle = GlyphButton("line.3.horizontal.decrease", label: "Filter Notes") { [weak self] in
        self?.toggleFilter()
    }
    private let empty = NSTextField(labelWithString: "No notes yet")
    private var notes: [(String, String)] = []
    private var visibleNotes: [(String, String)] = []
    private var appliedFilter = ""
    private var selected: String?
    private var shortcuts: [(NSButton, Action, String)] = []
    private static let noteColumn = NSUserInterfaceItemIdentifier("Note")

    init() {
        super.init(frame: .zero)
        clipsToBounds = true
        let heading = NSTextField(labelWithString: "Notes")
        heading.font = .systemFont(ofSize: 11, weight: .semibold)
        heading.textColor = WorkspaceColors.muted

        let column = NSTableColumn(identifier: Self.noteColumn)
        column.resizingMask = .autoresizingMask
        table.addTableColumn(column)
        table.columnAutoresizingStyle = .firstColumnOnlyAutoresizingStyle
        table.autoresizingMask = [.width]
        table.headerView = nil
        table.style = .plain
        table.backgroundColor = .clear
        table.rowHeight = 30
        table.intercellSpacing = .zero
        table.dataSource = self
        table.delegate = self
        table.target = self
        table.action = #selector(openClickedNote)
        let menu = NSMenu()
        let trash = menu.addItem(withTitle: Action.deleteNote.binding.title, action: #selector(deleteClickedNote), keyEquivalent: "")
        trash.target = self
        table.menu = menu
        table.setAccessibilityLabel("Notes")
        table.setAccessibilityHelp("Use the arrow keys or J and K to select a note. Press Return to open it, or Command-Return to open it in a new tab.")
        table.open = { [weak self] row, newTab in self?.open(row, newTab: newTab) }

        let scroll = NSScrollView()
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.documentView = table
        empty.textColor = WorkspaceColors.muted
        empty.font = .systemFont(ofSize: 12)
        empty.translatesAutoresizingMaskIntoConstraints = false
        let list = NSView()
        list.clipsToBounds = true
        for view in [scroll, empty] { list.addSubview(view) }
        scroll.translatesAutoresizingMaskIntoConstraints = false

        filter.placeholderString = "Filter note titles"
        filter.font = .systemFont(ofSize: 12)
        filter.delegate = self
        filter.target = self
        filter.action = #selector(filterChanged)
        filter.isHidden = true
        filter.setAccessibilityLabel("Filter note titles")
        filter.setAccessibilityHelp("Press Down Arrow to enter the list or Escape to close the filter.")

        let search = button(.librarySearch, "Search Library", "magnifyingglass")
        let inbox = button(.inbox, "Inbox", "tray")
        let collections = button(.collections, "Collections", "folder")
        let wordmark = NSHostingView(rootView: SiraWordmark())
        searchShortcut.font = .monospacedSystemFont(ofSize: 11, weight: .regular)
        searchShortcut.textColor = WorkspaceColors.muted
        searchShortcut.lineBreakMode = .byTruncatingTail
        searchShortcut.setAccessibilityElement(false)
        searchShortcut.translatesAutoresizingMaskIntoConstraints = false
        search.addSubview(searchShortcut)

        let openWorkspace = button(.openWorkspace, "Open Workspace", "folder")
        openWorkspace.contentTintColor = WorkspaceColors.muted

        let header = NSStackView(views: [heading, NSView(), filterToggle, glyph(.newNote, "New Note", "plus")])
        header.alignment = .centerY
        header.spacing = 0
        let tools = NSStackView(views: [
            glyph(.quickOpen, "Quick Open", "bolt"),
            glyph(.saveWorkspace, "Save Workspace", "square.and.arrow.down"),
            NSView(),
            glyph(.settings, "Settings", "gearshape")
        ])
        tools.alignment = .centerY
        tools.spacing = 4

        let stack = NSStackView(views: [wordmark, search, inbox, collections, openWorkspace, header, filter, list, tools])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 4
        stack.setCustomSpacing(12, after: openWorkspace)
        stack.setCustomSpacing(8, after: list)
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            widthAnchor.constraint(equalToConstant: 228),
            stack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            stack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
            stack.topAnchor.constraint(equalTo: topAnchor, constant: 12),
            stack.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -12),
            search.widthAnchor.constraint(equalTo: stack.widthAnchor),
            inbox.widthAnchor.constraint(equalTo: stack.widthAnchor),
            collections.widthAnchor.constraint(equalTo: stack.widthAnchor),
            searchShortcut.trailingAnchor.constraint(equalTo: search.trailingAnchor, constant: -8),
            searchShortcut.centerYAnchor.constraint(equalTo: search.centerYAnchor),
            searchShortcut.widthAnchor.constraint(lessThanOrEqualToConstant: 64),
            openWorkspace.widthAnchor.constraint(equalTo: stack.widthAnchor),
            header.widthAnchor.constraint(equalTo: stack.widthAnchor),
            filter.widthAnchor.constraint(equalTo: stack.widthAnchor),
            list.widthAnchor.constraint(equalTo: stack.widthAnchor),
            tools.widthAnchor.constraint(equalTo: stack.widthAnchor),
            scroll.leadingAnchor.constraint(equalTo: list.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: list.trailingAnchor),
            scroll.topAnchor.constraint(equalTo: list.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: list.bottomAnchor),
            empty.leadingAnchor.constraint(equalTo: list.leadingAnchor, constant: 8),
            empty.topAnchor.constraint(equalTo: list.topAnchor, constant: 4)
        ])
        refreshShortcuts()
        NotificationCenter.default.addObserver(self, selector: #selector(windowBecameKey(_:)),
                                               name: NSWindow.didBecomeKeyNotification, object: nil)
    }

    required init?(coder: NSCoder) { nil }

    override var isHidden: Bool {
        willSet {
            if newValue, filter.currentEditor() != nil { window?.makeFirstResponder(nil) }
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        WorkspaceColors.chrome.setFill()
        bounds.intersection(dirtyRect).fill()
    }

    func update(notes: [(String, String)], selected: String) {
        refreshShortcuts()
        let changed = !self.notes.elementsEqual(notes) { $0.0 == $1.0 && $0.1 == $1.1 }
        let selectionChanged = self.selected != selected
        guard changed || selectionChanged else { return }
        self.selected = selected
        if changed {
            self.notes = notes
            reloadNotes(preferred: selectionChanged ? selected : selectedRowID)
        } else {
            selectNote(preferred: selected)
        }
    }

    private var selectedRowID: String? {
        visibleNotes.indices.contains(table.selectedRow) ? visibleNotes[table.selectedRow].0 : nil
    }

    private func toggleFilter() {
        let show = filter.isHidden
        if !show {
            if filter.currentEditor() != nil { window?.makeFirstResponder(table) }
            filter.stringValue = ""
            filterChanged()
        }
        filter.isHidden = !show
        filterToggle.setSymbol(show ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease",
                               label: show ? "Hide Note Filter" : "Filter Notes")
        if show { window?.makeFirstResponder(filter) }
    }

    func controlTextDidBeginEditing(_ notification: Notification) {
        if let editor = filter.currentEditor() as? NSTextView {
            editor.isAutomaticSpellingCorrectionEnabled = false
        }
    }

    @objc private func filterChanged() {
        let query = filter.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard query != appliedFilter else { return }
        appliedFilter = query
        reloadNotes(preferred: selectedRowID)
    }

    func controlTextDidChange(_ note: Notification) { filterChanged() }

    private func reloadNotes(preferred: String?) {
        visibleNotes = appliedFilter.isEmpty ? notes : notes.filter {
            noteTitle($0.1).localizedStandardContains(appliedFilter)
        }
        table.reloadData()
        empty.stringValue = notes.isEmpty ? "No notes yet" : "No matching notes"
        empty.isHidden = !visibleNotes.isEmpty
        selectNote(preferred: preferred)
    }

    private func selectNote(preferred: String?) {
        let row = visibleNotes.firstIndex { $0.0 == preferred }
            ?? visibleNotes.firstIndex { $0.0 == selected }
            ?? (visibleNotes.isEmpty ? nil : 0)
        if let row {
            table.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false)
            table.scrollRowToVisible(row)
        } else {
            table.deselectAll(nil)
        }
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy command: Selector) -> Bool {
        guard !textView.hasMarkedText() else { return false }
        if command == #selector(NSResponder.cancelOperation(_:)) {
            toggleFilter()
            return true
        }
        guard !visibleNotes.isEmpty else { return false }
        if command == #selector(NSResponder.moveDown(_:)) {
            window?.makeFirstResponder(table)
            return true
        }
        if command == #selector(NSResponder.insertNewline(_:)) {
            open(table.selectedRow, newTab: false)
            return true
        }
        return false
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection([.command, .control, .option, .shift])
        if let editor = filter.currentEditor() as? NSTextView, window?.firstResponder === editor,
           !editor.hasMarkedText(), flags == .command, event.keyCode == 36 || event.keyCode == 76,
           table.selectedRow >= 0 {
            if !event.isARepeat { open(table.selectedRow, newTab: true) }
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    private func noteTitle(_ title: String) -> String { title.isEmpty ? "Untitled Note" : title }

    func numberOfRows(in tableView: NSTableView) -> Int { visibleNotes.count }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let title = noteTitle(visibleNotes[row].1)
        let cell = tableView.makeView(withIdentifier: Self.noteColumn, owner: nil) as? NSTableCellView ?? makeCell()
        cell.textField?.stringValue = title
        cell.toolTip = title
        NoteRow.style(cell, selected: tableView.selectedRow == row)
        return cell
    }

    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? { NoteRow() }

    private func makeCell() -> NSTableCellView {
        let cell = NSTableCellView()
        cell.identifier = Self.noteColumn
        let icon = NSImageView()
        icon.image = NSImage(systemSymbolName: "doc.text", accessibilityDescription: nil)?
            .withSymbolConfiguration(.init(pointSize: 12, weight: .regular))
        icon.setAccessibilityElement(false)
        icon.translatesAutoresizingMaskIntoConstraints = false
        cell.addSubview(icon)
        cell.imageView = icon
        let text = NSTextField(labelWithString: "")
        text.maximumNumberOfLines = 1
        text.lineBreakMode = .byTruncatingTail
        text.translatesAutoresizingMaskIntoConstraints = false
        cell.addSubview(text)
        cell.textField = text
        NSLayoutConstraint.activate([
            icon.leadingAnchor.constraint(equalTo: cell.leadingAnchor, constant: 8),
            icon.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
            icon.widthAnchor.constraint(equalToConstant: 14),
            text.leadingAnchor.constraint(equalTo: icon.trailingAnchor, constant: 8),
            text.trailingAnchor.constraint(equalTo: cell.trailingAnchor, constant: -16),
            text.centerYAnchor.constraint(equalTo: cell.centerYAnchor)
        ])
        return cell
    }

    @objc private func openClickedNote() { open(table.clickedRow, newTab: false) }

    @objc private func deleteClickedNote() {
        guard visibleNotes.indices.contains(table.clickedRow) else { return }
        onDelete(visibleNotes[table.clickedRow].0)
    }

    private func open(_ row: Int, newTab: Bool) {
        guard visibleNotes.indices.contains(row) else { return }
        onOpen(visibleNotes[row].0, newTab)
    }

    private func button(_ action: Action, _ title: String, _ symbol: String) -> NSButton {
        let button = SidebarButton(title: title, target: self, action: #selector(runAction(_:)))
        button.command = action
        button.image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)
        button.imagePosition = .imageLeading
        button.alignment = .left
        button.bezelStyle = .rounded
        button.isBordered = false
        button.font = .systemFont(ofSize: 13)
        button.contentTintColor = WorkspaceColors.ink
        button.setAccessibilityLabel(title)
        button.heightAnchor.constraint(equalToConstant: 30).isActive = true
        shortcuts.append((button, action, title))
        return button
    }

    private func glyph(_ action: Action, _ title: String, _ symbol: String) -> GlyphButton {
        let button = GlyphButton(symbol, label: title, command: action) { [weak self] in self?.onAction(action) }
        shortcuts.append((button, action, title))
        return button
    }

    @objc private func windowBecameKey(_ note: Notification) {
        if (note.object as? NSWindow) === window { refreshShortcuts() }
    }

    private func refreshShortcuts() {
        for (button, action, title) in shortcuts {
            let label = Shortcuts.shared.label(action)
            button.toolTip = label.isEmpty ? title : "\(title) (\(label))"
            button.setAccessibilityHelp(button.toolTip)
            if action == .librarySearch, searchShortcut.stringValue != label {
                searchShortcut.stringValue = label
            }
        }
    }

    @objc private func runAction(_ sender: SidebarButton) {
        if let action = sender.command { onAction(action) }
    }
}

@MainActor
private final class SidebarButton: NSButton {
    var command: Action?

    override func draw(_ dirtyRect: NSRect) {
        if command == .librarySearch {
            WorkspaceColors.hover.setFill()
            NSBezierPath(roundedRect: bounds, xRadius: 8, yRadius: 8).fill()
        }
        super.draw(dirtyRect)
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        super.hitTest(point) == nil ? nil : self
    }
}

@MainActor
private final class NoteRow: NSTableRowView {
    private var tracking: NSTrackingArea?
    private var hovered = false

    override var isSelected: Bool {
        didSet {
            if let cell = subviews.first(where: { $0 is NSTableCellView }) as? NSTableCellView {
                Self.style(cell, selected: isSelected)
            }
        }
    }

    static func style(_ cell: NSTableCellView, selected: Bool) {
        cell.textField?.font = .systemFont(ofSize: 13, weight: selected ? .semibold : .regular)
        cell.textField?.textColor = WorkspaceColors.ink
        cell.imageView?.contentTintColor = selected ? WorkspaceColors.accent : WorkspaceColors.muted
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
                                  owner: self, userInfo: nil)
        tracking = area
        addTrackingArea(area)
        if let window {
            hovered = visibleRect.contains(convert(window.mouseLocationOutsideOfEventStream, from: nil))
        }
    }

    override func mouseEntered(with event: NSEvent) { hovered = true; needsDisplay = true }
    override func mouseExited(with event: NSEvent) { hovered = false; needsDisplay = true }

    override func drawBackground(in dirtyRect: NSRect) {
        if hovered, !isSelected { fill(WorkspaceColors.hover) }
    }

    override func drawSelection(in dirtyRect: NSRect) {
        fill(WorkspaceColors.selection)
        WorkspaceColors.accent.setFill()
        NSBezierPath(ovalIn: NSRect(x: bounds.maxX - 10, y: bounds.midY - 2, width: 4, height: 4)).fill()
    }

    private func fill(_ color: NSColor) {
        color.setFill()
        NSBezierPath(roundedRect: bounds.insetBy(dx: 0, dy: 1), xRadius: 8, yRadius: 8).fill()
    }
}

@MainActor
private final class NoteTable: NSTableView {
    var open: (Int, Bool) -> Void = { _, _ in }

    override func mouseDown(with event: NSEvent) {
        let row = self.row(at: convert(event.locationInWindow, from: nil))
        if row >= 0, event.modifierFlags.contains(.command) {
            open(row, true)
        } else {
            super.mouseDown(with: event)
        }
    }

    override func keyDown(with event: NSEvent) {
        if openOnReturn(event) { return }
        let flags = event.modifierFlags.intersection([.command, .control, .option, .shift])
        if window?.firstResponder === self, flags.isEmpty, numberOfRows > 0 {
            switch event.characters {
            case "j": moveDown(nil); return
            case "k": moveUp(nil); return
            default: break
            }
        }
        super.keyDown(with: event)
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if window?.firstResponder === self, event.modifierFlags.contains(.command), openOnReturn(event) {
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    private func openOnReturn(_ event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection([.command, .control, .option, .shift])
        guard selectedRow >= 0, event.keyCode == 36 || event.keyCode == 76,
              flags.isEmpty || flags == .command else { return false }
        if !event.isARepeat { open(selectedRow, flags == .command) }
        return true
    }
}
