import AppKit
import SwiftUI

enum Action: String, CaseIterable {
    case palette, newNote, newTab, newWindow, moveWindow, closeTab, reopen
    case splitLeft, splitRight, splitAbove, splitBelow, nextPane, previousPane, nextTab, previousTab, grow, shrink
    case save, undo, redo, vim, bold, italic, openNote, source
    case sidebar, back, forward, focusPane, pinTab, tabLeft, tabRight, settings
    case saveWorkspace, openWorkspace, deleteWorkspace, renameWorkspace, quickOpen
    case librarySearch, reader, connections, history, linkedReader, freezeReader
    case inbox
    case collections, createCollection, renameCollection, pinCollection, deleteCollection
    case addToCollection, removeFromCollection
    case renameNote, deleteNote, editNote, refreshPane, focusTool, paneKeys

    var binding: (title: String, key: String, modifiers: NSEvent.ModifierFlags, aliases: String) {
        switch self {
        case .palette: ("Command Palette…", "k", .command, "search commands")
        case .newNote: ("New Note", "n", .command, "create document")
        case .inbox: ("Inbox", "i", [.command, .shift], "captures archive review receive pair device")
        case .collections: ("Browse Collections…", "", [], "members groups")
        case .createCollection: ("New Collection…", "", [], "create group")
        case .renameCollection: ("Rename Collection…", "", [], "change title")
        case .pinCollection: ("Pin or Unpin Collection…", "", [], "favorite")
        case .deleteCollection: ("Move Collection to Trash…", "", [], "delete collection")
        case .addToCollection: ("Add Active Item to Collection…", "", [], "membership")
        case .removeFromCollection: ("Remove Active Item from Collection…", "", [], "membership")
        case .newTab: ("New Tab", "t", .command, "duplicate")
        case .newWindow: ("New Window", "n", [.command, .shift], "workspace")
        case .moveWindow: ("Move Tab to New Window", "t", [.command, .option], "detach")
        case .closeTab: ("Close", "w", .command, "close pane close tab dismiss")
        case .reopen: ("Reopen Closed Tab", "t", [.command, .shift], "restore")
        case .splitLeft: ("Split Left", "d", [.command, .control], "side by side pane")
        case .splitAbove: ("Split Above", "d", [.command, .control, .shift], "top up pane")
        case .splitRight: ("Split Right", "d", .command, "side by side pane")
        case .splitBelow: ("Split Below", "d", [.command, .shift], "stack pane")
        case .nextPane: ("Focus Next Pane", "]", [.command, .option], "move focus")
        case .previousPane: ("Focus Previous Pane", "[", [.command, .option], "move focus")
        case .nextTab: ("Select Next Tab", "\t", .control, "switch tab")
        case .previousTab: ("Select Previous Tab", "\t", [.control, .shift], "switch tab")
        case .grow: ("Grow Pane", "=", [.command, .option], "resize wider larger")
        case .shrink: ("Shrink Pane", "-", [.command, .option], "resize narrower smaller")
        case .save: ("Save", "s", .command, "write flush")
        case .undo: ("Undo", "z", .command, "revert")
        case .redo: ("Redo", "z", [.command, .shift], "repeat")
        case .vim: ("Switch Editing Mode", "m", [.command, .shift], "vim normal insert rich text")
        case .bold: ("Bold", "b", .command, "format strong")
        case .italic: ("Italic", "i", .command, "format emphasis")
        case .openNote: ("Open Note…", "o", .command, "find search document")
        case .source: ("Source References", "o", [.command, .shift], "inspect provenance origin excerpt evidence citation")
        case .quickOpen: ("Quick Open…", "p", .command, "find search notes")
        case .librarySearch: ("Search Library", "l", [.command, .shift], "full library search content full text passages notes sources")
        case .reader: ("Open Reader", "r", [.command, .shift], "read preview view note read only")
        case .connections: ("Connections", "c", [.command, .option], "related notes relationships backlinks links")
        case .history: ("Revision History", "y", [.command, .option], "versions previous changes revisions")
        case .linkedReader: ("Open Linked Reader", "l", [.command, .option], "follow selection live preview beside")
        case .freezeReader: ("Freeze Reader", "l", [.command, .control], "pin preview stop following unlink")
        case .renameNote: ("Rename Note…", "e", [.command, .shift], "change title name")
        case .deleteNote: ("Move Note to Trash…", "\u{7f}", [.command, .shift], "delete remove note")
        case .editNote: ("Edit Note", "e", [.command, .option], "open editor write modify")
        case .refreshPane: ("Refresh Pane", "r", .command, "reload update current results")
        case .focusTool: ("Focus Tool", "f", [.command, .option], "move focus search field results reader")
        case .paneKeys: ("Pane Commands…", ";", .command, "leader sequence vim split zoom resize")
        case .sidebar: ("Toggle Sidebar", "s", [.command, .control], "show hide navigator")
        case .back: ("Go Back", "[", .command, "previous note history")
        case .forward: ("Go Forward", "]", .command, "next note history")
        case .focusPane: ("Toggle Focus Pane", "f", [.command, .shift], "maximize restore pane")
        case .pinTab: ("Pin or Unpin Tab", "p", [.command, .shift], "keep tab")
        case .tabLeft: ("Move Tab Left", "[", [.command, .shift], "reorder tab")
        case .tabRight: ("Move Tab Right", "]", [.command, .shift], "reorder tab")
        case .settings: ("Settings…", ",", .command, "preferences appearance shortcuts")
        case .saveWorkspace: ("Save Workspace…", "s", [.command, .shift], "name layout snapshot")
        case .openWorkspace: ("Open Workspace…", "o", [.command, .option], "restore layout snapshot")
        case .deleteWorkspace: ("Delete Workspace…", "d", [.command, .option, .shift], "remove layout snapshot")
        case .renameWorkspace: ("Rename Workspace…", "r", [.command, .option, .shift], "change layout snapshot name")
        }
    }

    fileprivate var symbol: String {
        switch self {
        case .palette, .librarySearch: "magnifyingglass"
        case .quickOpen, .openNote: "doc.text.magnifyingglass"
        case .newNote: "doc.badge.plus"
        case .inbox: "tray"
        case .collections: "folder"
        case .createCollection: "folder.badge.plus"
        case .renameCollection: "character.cursor.ibeam"
        case .pinCollection: "pin"
        case .deleteCollection: "trash"
        case .addToCollection: "plus"
        case .removeFromCollection: "minus"
        case .newTab: "plus.rectangle"
        case .newWindow: "macwindow.badge.plus"
        case .moveWindow: "macwindow.on.rectangle"
        case .closeTab: "xmark.rectangle"
        case .reopen: "arrow.uturn.backward"
        case .splitLeft, .splitRight: "rectangle.split.2x1"
        case .splitAbove, .splitBelow: "rectangle.split.1x2"
        case .nextPane, .previousPane: "rectangle.on.rectangle"
        case .nextTab, .previousTab: "rectangle.topthird.inset.filled"
        case .grow: "arrow.up.left.and.arrow.down.right"
        case .shrink: "arrow.down.right.and.arrow.up.left"
        case .save, .saveWorkspace: "tray.and.arrow.down"
        case .undo: "arrow.uturn.backward"
        case .redo: "arrow.uturn.forward"
        case .vim, .paneKeys: "keyboard"
        case .bold: "bold"
        case .italic: "italic"
        case .source: "quote.opening"
        case .sidebar: "sidebar.left"
        case .back: "chevron.left"
        case .forward: "chevron.right"
        case .focusPane: "viewfinder"
        case .pinTab: "pin"
        case .tabLeft: "arrow.left.to.line"
        case .tabRight: "arrow.right.to.line"
        case .settings: "gearshape"
        case .openWorkspace: "folder"
        case .deleteWorkspace: "trash"
        case .renameWorkspace, .renameNote: "character.cursor.ibeam"
        case .deleteNote: "trash"
        case .reader: "book"
        case .connections: "link"
        case .history: "clock.arrow.circlepath"
        case .linkedReader: "book.closed"
        case .freezeReader: "lock"
        case .editNote: "square.and.pencil"
        case .refreshPane: "arrow.clockwise"
        case .focusTool: "scope"
        }
    }
}

@MainActor
final class Commands: NSObject, NSWindowDelegate {
    private let run: (Action) -> Void
    private var panel: CommandPanel?
    private var aboutPanel: NSPanel?
    private weak var owner: NSWindow?
    private weak var priorResponder: NSResponder?

    init(run: @escaping (Action) -> Void) {
        self.run = run
        super.init()
    }

    func install() {
        let main = NSMenu()
        func menu(_ title: String) -> NSMenu {
            let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
            let submenu = NSMenu(title: title)
            main.addItem(item)
            main.setSubmenu(submenu, for: item)
            return submenu
        }
        func add(_ actions: [Action], to menu: NSMenu) {
            for action in actions {
                let (key, modifiers) = Shortcuts.shared.binding(action)
                let equivalent = modifiers.contains(.shift) ? key.uppercased() : key
                let item = menu.addItem(withTitle: action.binding.title, action: #selector(invoke(_:)), keyEquivalent: equivalent)
                item.keyEquivalentModifierMask = modifiers
                item.target = self
                item.representedObject = action.rawValue
            }
        }

        let app = menu("Sira")
        app.addItem(withTitle: "About Sira", action: #selector(showAbout), keyEquivalent: "").target = self
        app.addItem(.separator())
        add([.settings], to: app)
        app.addItem(.separator())
        app.addItem(withTitle: "Hide Sira", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        app.addItem(withTitle: "Quit Sira", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")

        let file = menu("File")
        add([.newNote, .openNote, .quickOpen, .librarySearch, .inbox, .newTab, .newWindow, .moveWindow], to: file)
        file.addItem(.separator())
        add([.closeTab, .reopen, .save], to: file)
        file.addItem(.separator())
        add([.saveWorkspace, .openWorkspace, .renameWorkspace, .deleteWorkspace], to: file)

        let edit = menu("Edit")
        add([.undo, .redo], to: edit)
        edit.addItem(.separator())
        for (title, selector, key) in [("Cut", "cut:", "x"), ("Copy", "copy:", "c"), ("Paste", "paste:", "v"), ("Select All", "selectAll:", "a")] {
            edit.addItem(withTitle: title, action: NSSelectorFromString(selector), keyEquivalent: key)
        }
        edit.addItem(.separator())
        add([.bold, .italic, .vim], to: edit)
        edit.addItem(.separator())
        add([.editNote, .renameNote, .deleteNote], to: edit)

        let view = menu("View")
        add([.palette, .sidebar, .back, .forward, .focusPane, .focusTool, .refreshPane], to: view)
        view.addItem(.separator())
        add([.reader, .linkedReader, .freezeReader], to: view)
        view.addItem(.separator())
        add([.connections, .source, .history], to: view)

        let collections = menu("Collections")
        add([.collections, .createCollection, .renameCollection, .pinCollection, .deleteCollection], to: collections)
        collections.addItem(.separator())
        add([.addToCollection, .removeFromCollection], to: collections)

        let windows = menu("Window")
        windows.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        windows.addItem(withTitle: "Zoom", action: #selector(NSWindow.performZoom(_:)), keyEquivalent: "")
        windows.addItem(.separator())
        add([.paneKeys, .splitLeft, .splitRight, .splitAbove, .splitBelow,
             .nextPane, .previousPane, .nextTab, .previousTab, .grow, .shrink], to: windows)
        add([.pinTab, .tabLeft, .tabRight], to: windows)
        windows.addItem(.separator())
        windows.addItem(withTitle: "Bring All to Front", action: #selector(NSApplication.arrangeInFront(_:)), keyEquivalent: "")
        NSApp.mainMenu = main
        NSApp.windowsMenu = windows
    }

    @objc private func showAbout() {
        if let aboutPanel {
            aboutPanel.makeKeyAndOrderFront(nil)
            return
        }
        let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 300, height: 180),
                            styleMask: [.titled, .closable], backing: .buffered, defer: false)
        panel.title = "About Sira"
        panel.isReleasedWhenClosed = false
        panel.contentView = NSHostingView(rootView: SiraAbout())
        panel.center()
        panel.makeKeyAndOrderFront(nil)
        aboutPanel = panel
    }

    @objc private func invoke(_ item: NSMenuItem) {
        guard let raw = item.representedObject as? String, let action = Action(rawValue: raw) else { return }
        if let panel {
            switch action {
            case .undo: panel.firstResponder?.undoManager?.undo(); return
            case .redo: panel.firstResponder?.undoManager?.redo(); return
            case .palette, .closeTab: dismiss(restoreFocus: true); return
            default: break
            }
        }
        perform(action)
    }

    private func perform(_ action: Action) {
        dismiss(restoreFocus: true)
        run(action)
    }

    func show(in window: NSWindow, notes: [(String, String)], notesOnly: Bool = false, open: @escaping (String, Bool) -> Void) {
        dismiss(restoreFocus: true)
        owner = window
        priorResponder = window.firstResponder
        let model = PaletteModel(notes: notes, notesOnly: notesOnly) { [weak self] choice, newTab in
            guard let self else { return }
            switch choice {
            case .command(let action): self.perform(action)
            case .note(let id):
                self.dismiss(restoreFocus: true)
                open(id, newTab)
            }
        }
        let screen = window.screen?.visibleFrame ?? window.frame
        let visibleOwner = window.frame.intersection(screen)
        let bounds = visibleOwner.isEmpty ? screen : visibleOwner
        let size = NSSize(width: min(560, bounds.width), height: min(368, bounds.height))
        let panel = CommandPanel(
            contentRect: NSRect(origin: .zero, size: size), styleMask: .borderless,
            backing: .buffered, defer: false
        )
        panel.title = notesOnly ? "Quick Open" : "Command Palette"
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.isMovableByWindowBackground = true
        panel.isFloatingPanel = true
        panel.isExcludedFromWindowsMenu = true
        panel.isReleasedWhenClosed = false
        let hosting = NSHostingView(rootView: PaletteView(model: model, target: window.title))
        hosting.sizingOptions = []
        panel.contentView = hosting
        panel.setFrame(NSRect(
            x: bounds.midX - size.width / 2,
            y: max(bounds.minY, bounds.maxY - size.height - 56),
            width: size.width, height: size.height
        ), display: false)
        panel.keys = { [weak self] key, modifiers in
            if modifiers == .command, key == 36 || key == 76 {
                model.activate(newTab: true)
                return true
            }
            guard modifiers.isEmpty else { return false }
            switch key {
            case 36, 76: model.activate()
            case 53: self?.dismiss(restoreFocus: true)
            case 125: model.move(1)
            case 126: model.move(-1)
            default: return false
            }
            return true
        }
        panel.delegate = self
        self.panel = panel
        let reduceMotion = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        panel.animationBehavior = .none
        panel.alphaValue = reduceMotion ? 1 : 0.85
        panel.makeKeyAndOrderFront(nil)
        if !reduceMotion {
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0.12
                panel.animator().alphaValue = 1
            }
        }
    }

    func windowDidResignKey(_ notification: Notification) {
        let returningToOwner = NSApp.keyWindow === owner
        dismiss(restoreFocus: returningToOwner)
    }

    private func dismiss(restoreFocus: Bool) {
        guard let panel else { return }
        let window = owner
        let responder = priorResponder
        self.panel = nil
        owner = nil
        priorResponder = nil
        panel.delegate = nil
        panel.orderOut(nil)
        if restoreFocus, let window, window.isVisible {
            window.makeKeyAndOrderFront(nil)
            if let responder { window.makeFirstResponder(responder) }
        }
    }
}

@MainActor
private final class CommandPanel: NSPanel {
    var keys: (UInt16, NSEvent.ModifierFlags) -> Bool = { _, _ in false }

    override var canBecomeKey: Bool { true }

    override func sendEvent(_ event: NSEvent) {
        let modifiers = event.modifierFlags.intersection([.command, .control, .option, .shift])
        if event.type == .keyDown,
           (firstResponder as? NSTextInputClient)?.hasMarkedText() != true,
           keys(event.keyCode, modifiers) { return }
        super.sendEvent(event)
    }
}

private enum PaletteChoice: Hashable {
    case command(Action)
    case note(String)
}

private struct PaletteRow: Identifiable {
    let id: PaletteChoice
    let title: String
    let detail: String
    let symbol: String
    let aliases: String

    func rank(_ query: String, words: [Substring]) -> Int? {
        let title = self.title.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: .current)
        if title == query { return 0 }
        if title.hasPrefix(query) { return 1 }
        if words.allSatisfy({ title.contains($0) }) { return 2 }
        let searchable = "\(title) \(aliases)"
        if words.allSatisfy({ searchable.contains($0) }) { return 3 }
        if words.allSatisfy({ word in
            var remaining = title[...]
            for character in word {
                guard let index = remaining.firstIndex(of: character) else { return false }
                remaining = remaining[remaining.index(after: index)...]
            }
            return true
        }) { return 4 }
        return nil
    }
}

@MainActor
private final class PaletteModel: ObservableObject {
    @Published var query = "" {
        didSet {
            let words = query.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: .current)
                .split(whereSeparator: \.isWhitespace)
            let phrase = words.joined(separator: " ")
            stationaryPointer = NSEvent.mouseLocation
            selectedByMouse = false
            selected = 0
            guard !words.isEmpty else { rows = all; return }
            rows = all.enumerated().compactMap { index, row -> (Int, Int, PaletteRow)? in
                row.rank(phrase, words: words).map { ($0, index, row) }
            }.sorted { ($0.0, $0.1) < ($1.0, $1.1) }.map { $0.2 }
        }
    }
    @Published private(set) var rows: [PaletteRow]
    @Published private(set) var selected = 0
    private(set) var selectedByMouse = false
    private var stationaryPointer = NSEvent.mouseLocation
    private let all: [PaletteRow]
    private let choose: (PaletteChoice, Bool) -> Void
    let notesOnly: Bool

    init(notes: [(String, String)], notesOnly: Bool, choose: @escaping (PaletteChoice, Bool) -> Void) {
        var rows = notes.map { id, title in
            PaletteRow(id: .note(id), title: title.isEmpty ? "Untitled Note" : title, detail: "Note", symbol: "doc.text", aliases: "open note")
        }
        if !notesOnly {
            rows += Action.allCases.filter { $0 != .palette }.map { action in
                PaletteRow(id: .command(action), title: action.binding.title, detail: Shortcuts.shared.label(action),
                           symbol: action.symbol, aliases: action.binding.aliases)
            }
        }
        self.notesOnly = notesOnly
        self.choose = choose
        all = rows
        self.rows = rows
    }

    var selection: PaletteChoice? { rows.indices.contains(selected) ? rows[selected].id : nil }

    var opensNote: Bool {
        if case .note? = selection { return true }
        return false
    }

    func select(_ choice: PaletteChoice) { choose(choice, false) }

    func highlight(_ choice: PaletteChoice) {
        // Scrolling rows under a stationary pointer must not undo keyboard selection.
        guard NSEvent.mouseLocation != stationaryPointer, selection != choice,
              let index = rows.firstIndex(where: { $0.id == choice }) else { return }
        selectedByMouse = true
        selected = index
    }

    func move(_ delta: Int) {
        guard !rows.isEmpty else { return }
        stationaryPointer = NSEvent.mouseLocation
        selectedByMouse = false
        selected = min(max(selected + delta, 0), rows.count - 1)
    }

    func activate(newTab: Bool = false) {
        guard let selection, !newTab || opensNote else { return }
        choose(selection, newTab)
    }
}

@MainActor
private struct PaletteView: View {
    @ObservedObject var model: PaletteModel
    let target: String
    @FocusState private var searching: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .font(.system(size: 13))
                    .foregroundStyle(Color(nsColor: WorkspaceColors.muted))
                    .frame(width: 16)
                    .accessibilityHidden(true)
                TextField(model.notesOnly ? "Search notes" : "Search notes and commands", text: $model.query)
                    .textFieldStyle(.plain)
                    .font(.system(size: 15))
                    .disableAutocorrection(true)
                    .focused($searching)
            }
            .padding(.horizontal, 16)
            .frame(height: 40)
            .background(Color(nsColor: WorkspaceColors.chrome))
            separator
            if model.rows.isEmpty {
                Text(model.notesOnly
                     ? (model.query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "No notes in this library" : "No matching notes")
                     : "No matching notes or commands")
                    .font(.system(size: 13))
                    .foregroundStyle(Color(nsColor: WorkspaceColors.muted))
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 12)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollViewReader { proxy in
                    ScrollView {
                        LazyVStack(spacing: 0) {
                            ForEach(model.rows, content: row)
                        }
                        .padding(8)
                    }
                    .onChange(of: model.selection) { _, selection in
                        if let selection, !model.selectedByMouse { proxy.scrollTo(selection) }
                    }
                    .onChange(of: model.query) {
                        if let first = model.rows.first { proxy.scrollTo(first.id, anchor: .top) }
                    }
                }
            }
            separator
            footer
        }
        .foregroundStyle(Color(nsColor: WorkspaceColors.ink))
        .background(Color(nsColor: WorkspaceColors.paper))
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        .defaultFocus($searching, true)
        .onAppear { searching = true }
    }

    private var separator: some View {
        Rectangle().fill(Color(nsColor: WorkspaceColors.line)).frame(height: 1)
    }

    private func row(_ row: PaletteRow) -> some View {
        let selected = row.id == model.selection
        return Button { model.select(row.id) } label: {
            HStack(spacing: 8) {
                Image(systemName: row.symbol)
                    .frame(width: 16)
                    .foregroundStyle(Color(nsColor: selected ? WorkspaceColors.accent : WorkspaceColors.muted))
                    .accessibilityHidden(true)
                Text(row.title)
                    .fontWeight(selected ? .semibold : .regular)
                    .lineLimit(1)
                Spacer(minLength: 8)
                Text(row.detail)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(Color(nsColor: WorkspaceColors.muted))
                    .fixedSize()
            }
            .font(.system(size: 13))
            .padding(.horizontal, 8)
            .frame(height: 36)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .background(selected ? Color(nsColor: WorkspaceColors.selection) : .clear, in: RoundedRectangle(cornerRadius: 8))
        .accessibilityAddTraits(selected ? .isSelected : [])
        .help(row.detail.isEmpty ? row.title : "\(row.title) · \(row.detail)")
        .onContinuousHover { phase in
            if case .active = phase { model.highlight(row.id) }
        }
        .id(row.id)
    }

    private var footer: some View {
        HStack(spacing: 12) {
            Text(target).lineLimit(1)
            Spacer(minLength: 0)
            if model.selection != nil {
                if model.opensNote {
                    Text("↵ Open").fixedSize()
                    Text("⌘↵ New Tab").fixedSize()
                } else {
                    Text("↵ Run").fixedSize()
                }
            }
            Text("Esc Close").fixedSize()
        }
        .font(.system(size: 11))
        .foregroundStyle(Color(nsColor: WorkspaceColors.muted))
        .padding(.horizontal, 16)
        .frame(height: 32)
        .background(Color(nsColor: WorkspaceColors.chrome))
    }
}
