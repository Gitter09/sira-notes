import AppKit

@MainActor
final class Shortcuts {
    static var shared = Shortcuts()

    private static let keysPreference = "Sira.Shortcuts"
    private static let appearancePreference = "Sira.Appearance"
    nonisolated fileprivate static let modifierMask: NSEvent.ModifierFlags = [.control, .option, .shift, .command]

    private struct Shortcut: Codable, Equatable {
        let key: String
        let flags: UInt

        var modifiers: NSEvent.ModifierFlags { NSEvent.ModifierFlags(rawValue: flags) }

        init(_ key: String, _ modifiers: NSEvent.ModifierFlags) {
            self.key = key == "\u{19}" ? "\t" : key == "\u{3}" ? "\r" : key.lowercased()
            self.flags = modifiers.intersection(Shortcuts.modifierMask).rawValue
        }
    }

    fileprivate enum Appearance: String, CaseIterable {
        case system = "System", light = "Light", dark = "Dark"
    }

    private let defaults: UserDefaults
    private var overrides: [String: Shortcut] = [:]
    private var panel: ShortcutSettings?

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        if let data = defaults.data(forKey: Self.keysPreference),
           let saved = try? JSONDecoder().decode([String: Shortcut].self, from: data) {
            overrides = saved
        }
    }

    private func shortcut(_ action: Action) -> Shortcut {
        overrides[action.rawValue] ?? Shortcut(action.binding.key, action.binding.modifiers)
    }

    func binding(_ action: Action) -> (key: String, modifiers: NSEvent.ModifierFlags) {
        let value = shortcut(action)
        return (value.key, value.modifiers)
    }

    func set(_ action: Action, key: String, modifiers: NSEvent.ModifierFlags) throws {
        let candidate = Shortcut(key, modifiers)
        let scalar = candidate.key.unicodeScalars.first
        let nonTextKey = Self.keyNames[candidate.key] != nil
            || scalar.map { (0xF704...0xF726).contains($0.value) } == true
        let isTextKey = scalar.map {
            !CharacterSet.controlCharacters.contains($0) && $0.properties.generalCategory != .privateUse
        } == true
        guard candidate.key.unicodeScalars.count == 1, nonTextKey || isTextKey,
              !candidate.modifiers.intersection(nonTextKey ? [.command, .control, .option] : [.command, .control]).isEmpty else {
            throw ShortcutError.invalid
        }
        if (candidate.modifiers == .command && ["q", "h", "x", "c", "v", "a", "m", "\r", "\t", " "].contains(candidate.key))
            || (candidate.modifiers == [.command, .option] && ["h", "m", "\u{1B}"].contains(candidate.key))
            || Self.isNativeShortcut(candidate, in: NSApp?.mainMenu) {
            throw ShortcutError.reserved
        }
        if let other = Action.allCases.first(where: { $0 != action && shortcut($0) == candidate }) {
            throw ShortcutError.inUse(other.binding.title)
        }
        let original = Shortcut(action.binding.key, action.binding.modifiers)
        var updated = overrides
        updated[action.rawValue] = candidate == original ? nil : candidate
        defaults.set(try JSONEncoder().encode(updated), forKey: Self.keysPreference)
        overrides = updated
    }

    private static func isNativeShortcut(_ shortcut: Shortcut, in menu: NSMenu?) -> Bool {
        menu?.items.contains { item in
            if let submenu = item.submenu, isNativeShortcut(shortcut, in: submenu) { return true }
            return !(item.target is Commands) && !item.keyEquivalent.isEmpty
                && Shortcut(item.keyEquivalent, item.keyEquivalentModifierMask) == shortcut
        } ?? false
    }

    func reset() {
        overrides.removeAll()
        defaults.removeObject(forKey: Self.keysPreference)
    }

    private static let keyNames = [
        "\t": "⇥", "\r": "↩", "\u{1B}": "⎋", "\u{8}": "⌫", "\u{7F}": "⌫",
        "\u{F700}": "↑", "\u{F701}": "↓", "\u{F702}": "←", "\u{F703}": "→", "\u{F728}": "⌦",
        "\u{F729}": "Home", "\u{F72B}": "End", "\u{F72C}": "Page Up", "\u{F72D}": "Page Down"
    ]

    func label(_ action: Action) -> String {
        let (key, modifiers) = binding(action)
        let display: String
        if let code = key.unicodeScalars.first?.value, (0xF704...0xF726).contains(code) {
            display = "F\(code - 0xF703)"
        } else {
            display = Self.keyNames[key] ?? (key == " " ? "Space" : key.uppercased())
        }
        return (modifiers.contains(.control) ? "⌃" : "")
            + (modifiers.contains(.option) ? "⌥" : "")
            + (modifiers.contains(.shift) ? "⇧" : "")
            + (modifiers.contains(.command) ? "⌘" : "") + display
    }

    fileprivate var appearance: Appearance {
        get { Appearance(rawValue: defaults.string(forKey: Self.appearancePreference) ?? "") ?? .system }
        set {
            defaults.set(newValue.rawValue, forKey: Self.appearancePreference)
            applyAppearance()
        }
    }

    func applyAppearance() {
        switch appearance {
        case .system: NSApp?.appearance = nil
        case .light: NSApp?.appearance = NSAppearance(named: .aqua)
        case .dark: NSApp?.appearance = NSAppearance(named: .darkAqua)
        }
    }

    func showSettings(in window: NSWindow, changed: @escaping () -> Void) {
        if let panel {
            panel.makeKeyAndOrderFront(nil)
            return
        }
        guard window.attachedSheet == nil else { return }
        let settings = ShortcutSettings(shortcuts: self, changed: changed)
        panel = settings
        window.beginSheet(settings) { [weak self, weak settings] _ in
            settings?.stopRecording()
            self?.panel = nil
        }
    }
}

private enum ShortcutError: LocalizedError {
    case invalid, reserved, inUse(String)

    var errorDescription: String? {
        switch self {
        case .invalid: "Use Command or Control with a key. Option also works with non-text keys."
        case .reserved: "That shortcut is reserved. Try another combination."
        case .inUse(let action): "That shortcut is already assigned to \(action)."
        }
    }
}

@MainActor
private final class ShortcutSettings: NSPanel, NSTableViewDataSource, NSTableViewDelegate, NSSearchFieldDelegate {
    private unowned let shortcuts: Shortcuts
    private let changed: () -> Void
    private let search = NSSearchField()
    private let table = NSTableView()
    private let appearancePicker = NSPopUpButton()
    private let status = NSTextField(wrappingLabelWithString: "")
    private let recordButton = NSButton(title: "Record Shortcut", target: nil, action: nil)
    private let empty = NSTextField(labelWithString: "No matching shortcuts")
    private var actions = Action.allCases
    private var monitor: Any?
    private var recording: Action?

    init(shortcuts: Shortcuts, changed: @escaping () -> Void) {
        self.shortcuts = shortcuts
        self.changed = changed
        super.init(contentRect: NSRect(x: 0, y: 0, width: 544, height: 464),
                   styleMask: [.titled, .resizable], backing: .buffered, defer: false)
        title = "Settings"
        contentMinSize = NSSize(width: 392, height: 320)
        backgroundColor = WorkspaceColors.chrome
        isReleasedWhenClosed = false
        isExcludedFromWindowsMenu = true

        let content = NSView()
        contentView = content
        search.placeholderString = "Search commands or shortcuts"
        search.setAccessibilityLabel("Search commands or shortcuts")
        search.delegate = self
        appearancePicker.addItems(withTitles: Shortcuts.Appearance.allCases.map(\.rawValue))
        appearancePicker.selectItem(withTitle: shortcuts.appearance.rawValue)
        appearancePicker.setAccessibilityLabel("Appearance")
        appearancePicker.target = self
        appearancePicker.action = #selector(changeAppearance)
        let appearanceLabel = NSTextField(labelWithString: "Appearance")
        appearanceLabel.font = .systemFont(ofSize: 13, weight: .semibold)
        appearanceLabel.textColor = WorkspaceColors.ink
        let appearanceRow = NSStackView(views: [appearanceLabel, appearancePicker])
        appearanceRow.spacing = 12
        appearanceRow.alignment = .firstBaseline

        for (title, width) in [("Command", 368.0), ("Shortcut", 112.0)] {
            let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier(title))
            column.title = title
            column.width = width
            column.minWidth = title == "Command" ? 200 : width
            if title == "Shortcut" { column.resizingMask = [] }
            table.addTableColumn(column)
        }
        table.style = .plain
        table.rowHeight = 30
        table.intercellSpacing = NSSize(width: 12, height: 0)
        table.backgroundColor = WorkspaceColors.paper
        table.columnAutoresizingStyle = .firstColumnOnlyAutoresizingStyle
        table.autoresizingMask = [.width]
        table.setAccessibilityLabel("Keyboard shortcuts")
        table.dataSource = self
        table.delegate = self
        table.target = self
        table.doubleAction = #selector(record)
        let scroll = NSScrollView()
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.borderType = .noBorder
        scroll.backgroundColor = WorkspaceColors.paper
        scroll.wantsLayer = true
        scroll.layer?.cornerRadius = 8
        scroll.layer?.masksToBounds = true

        let results = NSView()
        empty.font = .systemFont(ofSize: 13)
        empty.textColor = WorkspaceColors.muted
        empty.isHidden = true
        for view in [scroll, empty] {
            view.translatesAutoresizingMaskIntoConstraints = false
            results.addSubview(view)
        }
        NSLayoutConstraint.activate([
            scroll.leadingAnchor.constraint(equalTo: results.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: results.trailingAnchor),
            scroll.topAnchor.constraint(equalTo: results.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: results.bottomAnchor),
            empty.centerXAnchor.constraint(equalTo: results.centerXAnchor),
            empty.centerYAnchor.constraint(equalTo: results.centerYAnchor)
        ])

        recordButton.target = self
        recordButton.action = #selector(record)
        let reset = NSButton(title: "Reset Shortcuts", target: self, action: #selector(resetShortcuts))
        let done = NSButton(title: "Done", target: self, action: #selector(self.done))
        let buttons = NSStackView(views: [recordButton, reset, NSView(), done])
        buttons.spacing = 8
        status.font = .systemFont(ofSize: 12)
        status.maximumNumberOfLines = 2
        let stack = NSStackView(views: [appearanceRow, search, results, status, buttons])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        stack.setCustomSpacing(16, after: appearanceRow)
        stack.translatesAutoresizingMaskIntoConstraints = false
        content.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: content.leadingAnchor, constant: 20),
            stack.trailingAnchor.constraint(equalTo: content.trailingAnchor, constant: -20),
            stack.topAnchor.constraint(equalTo: content.topAnchor, constant: 20),
            stack.bottomAnchor.constraint(equalTo: content.bottomAnchor, constant: -20),
            search.widthAnchor.constraint(equalTo: stack.widthAnchor),
            results.widthAnchor.constraint(equalTo: stack.widthAnchor),
            status.widthAnchor.constraint(equalTo: stack.widthAnchor),
            status.heightAnchor.constraint(equalToConstant: 34),
            buttons.widthAnchor.constraint(equalTo: stack.widthAnchor)
        ])
        initialFirstResponder = search
        appearancePicker.nextKeyView = search
        search.nextKeyView = table
        table.nextKeyView = recordButton
        recordButton.nextKeyView = reset
        reset.nextKeyView = done
        done.nextKeyView = appearancePicker
        table.selectRowIndexes(IndexSet(integer: 0), byExtendingSelection: false)
        message("")
    }

    func numberOfRows(in tableView: NSTableView) -> Int { actions.count }

    func tableView(_ tableView: NSTableView, viewFor column: NSTableColumn?, row: Int) -> NSView? {
        let action = actions[row]
        let isCommand = column?.identifier.rawValue == "Command"
        let label = NSTextField(labelWithString: isCommand ? action.binding.title : shortcuts.label(action))
        label.isSelectable = false
        label.lineBreakMode = .byTruncatingTail
        label.font = isCommand
            ? .systemFont(ofSize: 13, weight: tableView.selectedRow == row ? .semibold : .regular)
            : .monospacedSystemFont(ofSize: 11, weight: .regular)
        label.textColor = isCommand ? WorkspaceColors.ink : WorkspaceColors.muted
        if isCommand { label.toolTip = action.binding.title }
        return label
    }

    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
        ShortcutRow()
    }

    func tableViewSelectionDidChange(_ notification: Notification) {
        if recording != nil { stopRecording() }
        message("")
        recordButton.isEnabled = table.selectedRow >= 0
        let visible = table.rows(in: table.visibleRect)
        guard visible.length > 0 else { return }
        for row in visible.location..<(visible.location + visible.length) {
            guard let label = table.view(atColumn: 0, row: row, makeIfNecessary: false) as? NSTextField else { continue }
            label.font = .systemFont(ofSize: 13, weight: row == table.selectedRow ? .semibold : .regular)
        }
    }

    func controlTextDidBeginEditing(_ notification: Notification) {
        guard let editor = search.currentEditor() as? NSTextView else { return }
        editor.isAutomaticSpellingCorrectionEnabled = false
        editor.isAutomaticQuoteSubstitutionEnabled = false
        editor.isAutomaticDashSubstitutionEnabled = false
    }

    func controlTextDidChange(_ notification: Notification) {
        let previous = actions.indices.contains(table.selectedRow) ? actions[table.selectedRow] : nil
        stopRecording()
        refresh(select: previous)
        message("")
    }

    @objc private func changeAppearance() {
        guard let title = appearancePicker.titleOfSelectedItem, let appearance = Shortcuts.Appearance(rawValue: title) else { return }
        shortcuts.appearance = appearance
        changed()
    }

    @objc private func record() {
        if recording != nil {
            stopRecording()
            message("Recording canceled.")
            return
        }
        guard actions.indices.contains(table.selectedRow) else { return }
        let action = actions[table.selectedRow]
        recording = action
        recordButton.title = "Cancel Recording"
        message("Recording \(action.binding.title). Press a shortcut or Esc.", announce: true)
        // The local monitor sees key-down before NSApplication routes menu equivalents.
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, self.isKeyWindow, let action = self.recording else { return event }
            guard !event.isARepeat else { return nil }
            let modifiers = event.modifierFlags.intersection(Shortcuts.modifierMask)
            if event.keyCode == 53, modifiers.isEmpty {
                self.stopRecording()
                self.message("Recording canceled.", announce: true)
            } else {
                do {
                    let key = event.characters(byApplyingModifiers: []) ?? event.charactersIgnoringModifiers ?? ""
                    try self.shortcuts.set(action, key: key, modifiers: modifiers)
                    self.stopRecording()
                    self.refresh(select: action)
                    self.message("\(action.binding.title): \(self.shortcuts.label(action)).", announce: true)
                    self.changed()
                } catch {
                    self.message(error.localizedDescription, isError: true, announce: true)
                }
            }
            return nil
        }
    }

    func stopRecording() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        recording = nil
        recordButton.title = "Record Shortcut"
    }

    @objc private func resetShortcuts() {
        let selection = actions.indices.contains(table.selectedRow) ? actions[table.selectedRow] : nil
        stopRecording()
        shortcuts.reset()
        refresh(select: selection)
        message("Default shortcuts restored.", announce: true)
        changed()
    }

    @objc private func done() {
        stopRecording()
        sheetParent?.endSheet(self)
    }

    private func refresh(select action: Action?) {
        let terms = search.stringValue.split(whereSeparator: \.isWhitespace)
        actions = Action.allCases.filter { action in
            let text = "\(action.binding.title) \(action.binding.aliases) \(shortcuts.label(action))"
            return terms.allSatisfy { text.localizedStandardContains(String($0)) }
        }
        empty.isHidden = !actions.isEmpty
        table.reloadData()
        if !actions.isEmpty {
            let row = action.flatMap { actions.firstIndex(of: $0) } ?? 0
            table.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false)
            table.scrollRowToVisible(row)
        }
        recordButton.isEnabled = !actions.isEmpty
    }

    private func message(_ text: String, isError: Bool = false, announce: Bool = false) {
        status.textColor = isError ? .systemRed : WorkspaceColors.muted
        status.stringValue = text
        if announce {
            NSAccessibility.post(element: self, notification: .announcementRequested, userInfo: [
                .announcement: text, .priority: NSAccessibilityPriorityLevel.high.rawValue
            ])
        }
    }
}

@MainActor
private final class ShortcutRow: NSTableRowView {
    override var interiorBackgroundStyle: NSView.BackgroundStyle { .normal }

    override func drawSelection(in dirtyRect: NSRect) {
        WorkspaceColors.selection.setFill()
        NSBezierPath(roundedRect: bounds.insetBy(dx: 4, dy: 0), xRadius: 8, yRadius: 8).fill()
    }
}
