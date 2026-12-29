import AppKit

struct CheckFailure: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

@MainActor
func runChecks(root: URL) async throws {
    func expect(_ condition: Bool, _ message: String) throws {
        guard condition else { throw CheckFailure(message: message) }
    }

    let sandbox = root.appendingPathComponent("checks-\(UUID().uuidString)", isDirectory: true)
    try FileManager.default.createDirectory(at: sandbox, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: sandbox) }
    try phaseOneChecks(root: sandbox)
    try await knowledgeChecks(sandbox: sandbox)

    let library = Library(root: sandbox)
    let seed = try await library.bootstrap()
    try expect(seed.count >= 2, "Checks require a seeded note and source")
    let note = try await library.create(title: "Workspace check", text: "alpha beta")
    let sessions = Sessions(root: sandbox, library: library)
    sessions.load(seed + [note])

    var desk = Desk(document: note.id)
    let initial = desk.current.id
    let source = Tab(document: seed[1].id)
    desk.add(source)
    desk.select(source.id)
    desk.nextTab(1)
    try expect(desk.current.id == initial, "Next tab did not wrap to the initial note")
    desk.nextTab(-1)
    try expect(desk.current.id == source.id, "Previous tab did not wrap to the source")
    desk.select(initial)
    desk.split(vertical: true)
    desk.split(vertical: false)
    guard case let .split(outer, true, _, first, second) = desk.layout else {
        throw CheckFailure(message: "Expected a vertical root split")
    }
    let inner: UUID
    switch (first, second) {
    case let (.split(id, false, _, _, _), .pane), let (.pane, .split(id, false, _, _, _)):
        inner = id
    default:
        throw CheckFailure(message: "Expected a nested horizontal split")
    }
    let originalActive = desk.active
    desk.focusNext(1)
    try expect(desk.active != originalActive, "Next pane did not move focus")
    desk.focusNext(-1)
    try expect(desk.active == originalActive, "Previous pane did not restore focus")

    desk.ratio(outer, 0.625)
    desk.ratio(inner, 0.375)
    let selected = desk.current.id
    let selection = NSRange(location: 2, length: 3)
    desk.position(selected, selection, 42)
    let before = Set(desk.tabs.map(\.id))
    var restored = try JSONDecoder().decode(Desk.self, from: JSONEncoder().encode(desk))
    try expect(restored.active == originalActive && restored.current.id == selected && Set(restored.tabs.map(\.id)) == before,
               "Restoring the workspace lost the focused pane, selected tab, or tab identities")
    try expect(restored.current.selection == selection && restored.current.scroll == 42,
               "Selection or scroll position was lost on restore")
    guard case let .split(restoredOuter, true, outerRatio, left, right) = restored.layout, restoredOuter == outer else {
        throw CheckFailure(message: "Restoring the workspace lost the root split")
    }
    let innerRatio: CGFloat
    switch (left, right) {
    case let (.split(id, false, ratio, _, _), .pane), let (.pane, .split(id, false, ratio, _, _)):
        try expect(id == inner, "Restoring the workspace changed the nested split identity")
        innerRatio = ratio
    default:
        throw CheckFailure(message: "Restoring the workspace lost the nested split")
    }
    try expect(outerRatio == 0.625 && innerRatio == 0.375, "Split ratios did not round-trip")

    guard let moved = restored.remove() else {
        throw CheckFailure(message: "Could not remove the selected tab for a window move")
    }
    let destination = Desk(tab: moved)
    try expect(destination.current.id == selected && destination.current.selection == selection && destination.current.scroll == 42,
               "Moving a tab lost its identity or view position")
    try expect(Set(restored.tabs.map(\.id)) == before.subtracting([selected]), "Moving a tab changed unrelated tabs")
    guard case .split(_, true, _, .pane, .pane) = restored.layout else {
        throw CheckFailure(message: "Removing the nested pane's only tab did not collapse the split")
    }

    _ = NSApplication.shared
    let longNote = try await library.create(title: "Layout check", text: (1...200).map {
        "Line \($0): A deterministic note for checking independent editor positions."
    }.joined(separator: "\n"))
    sessions.load([longNote])
    try checkWorkspace(sessions: sessions, note: longNote.id, alternate: note.id, root: sandbox)

    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 840, height: 420),
                          styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    defer { window.close() }
    var primaryTab = Tab(document: note.id)
    primaryTab.selection = NSRange(location: 0, length: 0)
    var secondaryTab = Tab(document: note.id)
    secondaryTab.selection = NSRange(location: 5, length: 0)
    let primary = Editor(tab: primaryTab, sessions: sessions)
    let secondary = Editor(tab: secondaryTab, sessions: sessions)
    let content = NSStackView(views: [primary, secondary])
    content.orientation = .horizontal
    content.distribution = .fillEqually
    window.contentView = content
    content.layoutSubtreeIfNeeded()

    func textView(in view: NSView) throws -> NSTextView {
        if let text = view as? NSTextView { return text }
        if let scroll = view as? NSScrollView, let text = scroll.documentView as? NSTextView { return text }
        for child in view.subviews {
            if let text = try? textView(in: child) { return text }
        }
        throw CheckFailure(message: "Editor does not host a native text view")
    }
    let firstText = try textView(in: primary)
    let secondText = try textView(in: secondary)
    let storage = sessions.storage(note.id)
    try expect(firstText.textStorage === storage && secondText.textStorage === storage,
               "The two editor views do not share their document storage")
    try expect(firstText.layoutManager !== secondText.layoutManager, "The two views share a layout manager")
    primary.focus()
    firstText.setSelectedRange(primaryTab.selection)
    try expect(window.firstResponder === firstText, "Primary editor did not receive focus")
    secondary.focus()
    secondText.setSelectedRange(secondaryTab.selection)
    try expect(window.firstResponder === secondText && primary.position.0 == primaryTab.selection && secondary.position.0 == secondaryTab.selection,
               "Focus switch did not preserve independent editor selections")

    func press(_ key: String, _ code: UInt16) throws {
        guard let responder = window.firstResponder,
              let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
                                           windowNumber: window.windowNumber, context: nil, characters: key,
                                           charactersIgnoringModifiers: key, isARepeat: false, keyCode: code) else {
            throw CheckFailure(message: "Could not synthesize an editor key event")
        }
        responder.keyDown(with: event)
    }
    primary.focus()
    primary.setVim(true)
    try press("l", 37)
    try expect(primary.position.0 == NSRange(location: 1, length: 0), "Vim Normal-mode motion did not move the caret")
    guard let undo = secondText.undoManager else {
        throw CheckFailure(message: "Secondary editor has no native undo manager")
    }
    let groupsByEvent = undo.groupsByEvent
    undo.groupsByEvent = false
    undo.beginUndoGrouping()
    try press("i", 34)
    try press("x", 7)
    firstText.breakUndoCoalescing()
    undo.endUndoGrouping()
    try expect(secondText.string == "axlpha beta", "Vim Insert did not update the other editor")
    try press("\u{1B}", 53)
    let afterEscape = primary.position.0
    try press("l", 37)
    try expect(firstText.string == "axlpha beta" && primary.position.0.location == afterEscape.location + 1,
               "Escape did not return Vim to Normal-mode motions")
    primary.setVim(false)
    secondary.focus()
    undo.undo()
    try expect(firstText.string == "alpha beta" && secondText.string == "alpha beta",
               "Native undo from the second editor did not reverse Vim insertion in both views")
    undo.redo()
    try expect(firstText.string == "axlpha beta" && secondText.string == "axlpha beta",
               "Native redo from the second editor did not restore Vim insertion in both views")
    undo.groupsByEvent = groupsByEvent
    primary.focus()
    firstText.setSelectedRange(NSRange(location: 0, length: 2))
    primary.format(.boldFontMask)
    try expect(await sessions.flush(), "Saving editor text and formatting failed")

    let reopenedLibrary = Library(root: sandbox)
    let persisted = try await reopenedLibrary.read(note.id)
    try expect(persisted.text == "axlpha beta" && persisted.version != note.version, "Reopened Rust note lost the session edit")
    let reopened = Sessions(root: sandbox, library: reopenedLibrary)
    reopened.load([persisted])
    let restoredStorage = reopened.storage(note.id)
    let font = restoredStorage.attribute(.font, at: 0, effectiveRange: nil) as? NSFont
    try expect(restoredStorage.string == persisted.text && font.map { NSFontManager.shared.traits(of: $0).contains(.boldFontMask) } == true,
               "Formatting did not survive reopening the session")

    let blankID = try await sessions.create()
    let blankEditor = Editor(tab: Tab(document: blankID), sessions: sessions)
    window.contentView = blankEditor
    blankEditor.layoutSubtreeIfNeeded()
    blankEditor.focus()
    let blankText = try textView(in: blankEditor)
    try expect(blankText.string.isEmpty && window.firstResponder === blankText,
               "The new blank note is not empty and focused")
    try press("x", 7)
    try expect(blankText.string == "x", "Typing did not update the blank note")
    try expect(await sessions.flush(), "Saving the new note failed")
    let typedNote = try await library.read(blankID)
    try expect(typedNote.text == "x", "The new note did not retain the typed text")

    let external = try await library.save(persisted, text: "Newer external revision")
    let localDraft = "Stale local draft"
    let existingIDs = Set(reopened.ids)
    restoredStorage.replaceCharacters(in: NSRange(location: 0, length: restoredStorage.length), with: localDraft)
    reopened.changed(note.id)
    try expect(await reopened.flush(), "Saving the stale draft to a separate recovery note failed")
    let newIDs = Set(reopened.ids).subtracting(existingIDs)
    guard newIDs.count == 1, let recoveredID = newIDs.first else {
        throw CheckFailure(message: "A stale save did not produce exactly one separate recovery note")
    }
    let recovered = try await reopenedLibrary.read(recoveredID)
    try expect(recovered.text == localDraft && reopened.storage(recoveredID).string == localDraft,
               "The recovery note did not retain the local draft")
    let latest = try await reopenedLibrary.read(note.id)
    try expect(latest.version == external.version && latest.text == external.text && restoredStorage.string == external.text,
               "The original note did not retain and display the external revision")

    let restartedLibrary = Library(root: sandbox)
    let restarted = Sessions(root: sandbox, library: restartedLibrary)
    restarted.load(try await restartedLibrary.bootstrap())
    try expect(restarted.ids.contains(recoveredID) && restarted.storage(recoveredID).string == localDraft,
               "Restarting the session lost the separate recovery note")
    try expect(restarted.ids.contains(note.id) && restarted.storage(note.id).string == external.text,
               "Restarting the session did not preserve the original external edit")

    let retryNote = try await library.create(title: "Save retry check", text: "Before failure")
    let retryRoot = sandbox.appendingPathComponent("retry", isDirectory: true)
    let retry = Sessions(root: retryRoot, library: library)
    retry.load([retryNote])
    let blockedDirectory = retryRoot.appendingPathComponent("editor-state")
    try FileManager.default.removeItem(at: blockedDirectory)
    // A file in place of the private directory blocks journaling even under an elevated runner.
    try Data().write(to: blockedDirectory)
    var saveStatus = ""
    retry.status = { saveStatus = $0 }
    let retryStorage = retry.storage(retryNote.id)
    let retryDraft = "Draft held for retry"
    retryStorage.replaceCharacters(in: NSRange(location: 0, length: retryStorage.length), with: retryDraft)
    retry.changed(retryNote.id)
    try expect(!(await retry.flush()) && saveStatus.contains("Could not save") && retryStorage.string == retryDraft,
               "A failed save did not report the error and retain the draft for retry")
    let unsaved = try await library.read(retryNote.id)
    try expect(unsaved.version == retryNote.version && unsaved.text == retryNote.text,
               "A failed save modified the persisted note")
    try FileManager.default.removeItem(at: blockedDirectory)
    try expect(await retry.flush(), "Retrying the save after restoring journal access failed")
    let saved = try await library.read(retryNote.id)
    try expect(saved.text == retryDraft, "Retrying the save did not persist the retained draft")
}

@MainActor
private func checkWorkspace(sessions: Sessions, note: String, alternate: String, root: URL) throws {
    func expect(_ condition: Bool, _ message: @autoclosure () -> String) throws {
        guard condition else { throw CheckFailure(message: message()) }
    }

    func descendants<T: NSView>(_ type: T.Type, in view: NSView) -> [T] {
        ((view as? T).map { [$0] } ?? []) + view.subviews.flatMap { descendants(type, in: $0) }
    }

    func frame(_ view: NSView, in content: NSView) throws -> NSRect {
        let rect = view.convert(view.bounds, to: content)
        try expect(view.window === content.window && !view.isHiddenOrHasHiddenAncestor &&
                   rect.width > 0 && rect.height > 0 && content.bounds.contains(rect),
                   "\(type(of: view)) is outside the workspace: frame \(rect), content \(content.bounds)")
        return rect
    }

    func editors(in content: NSView, count: Int) throws -> [Editor] {
        content.layoutSubtreeIfNeeded()
        let editors = descendants(Editor.self, in: content)
        let frames = try editors.map { try frame($0, in: content) }
        try expect(editors.count == count,
                   "Expected \(count) mounted editors, got \(frames) in content \(content.bounds)")
        for (index, rect) in frames.enumerated() {
            try expect(!frames.dropFirst(index + 1).contains { $0.intersects(rect) },
                       "Workspace editor frames overlap: \(frames)")
        }
        return editors
    }

    func text(in editor: Editor) throws -> NSTextView {
        guard let view = descendants(NSTextView.self, in: editor).first else {
            throw CheckFailure(message: "Workspace editor at \(editor.frame) has no native text view")
        }
        return view
    }

    func capture(_ content: NSView) throws {
        guard let path = ProcessInfo.processInfo.environment["SIRA_SNAPSHOT"] else { return }
        let bounds = content.bounds
        guard let bitmap = content.bitmapImageRepForCachingDisplay(in: bounds) else {
            throw CheckFailure(message: "Could not allocate workspace snapshot for \(bounds)")
        }
        content.cacheDisplay(in: bounds, to: bitmap)
        guard let png = bitmap.representation(using: .png, properties: [:]) else {
            throw CheckFailure(message: "Could not encode workspace snapshot for \(bounds)")
        }
        try png.write(to: URL(fileURLWithPath: path), options: .atomic)
    }

    var desk = Desk(document: alternate)
    desk.navigate(note)
    let primary = desk.current.id
    let other = Tab(document: alternate)
    desk.add(other)
    desk.select(primary)
    let workspace = WorkspaceWindow(desk: desk, sessions: sessions)
    guard let window = workspace.window, let content = window.contentView else {
        throw CheckFailure(message: "Workspace did not create a window and content view")
    }
    defer { window.close() }

    let paneKeys: [(String, String, UInt16, NSEvent.ModifierFlags, Action?)] = [
        ("h", "h", 4, [], .previousPane), ("l", "l", 37, [], .nextPane),
        ("v", "v", 9, [], .splitRight), ("s", "s", 1, [], .splitBelow),
        ("z", "z", 6, [], .focusPane), ("+", "+", 24, .shift, .grow),
        ("-", "-", 27, [], .shrink), ("\u{1B}", "\u{1B}", 53, [], nil),
        ("x", "x", 7, .command, nil), ("s", "s", 1, .command, nil)
    ]
    for (characters, unmodified, code, flags, action) in paneKeys {
        guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
                                           timestamp: 0, windowNumber: window.windowNumber, context: nil,
                                           characters: characters, charactersIgnoringModifiers: unmodified,
                                           isARepeat: false, keyCode: code) else {
            throw CheckFailure(message: "Could not synthesize a pane key event")
        }
        try expect(PaneKeys.action(for: event) == action,
                   "Pane key \(characters.debugDescription) (\(flags.rawValue)) did not resolve to \(String(describing: action))")
    }
    window.setContentSize(NSSize(width: 1280, height: content.bounds.height))
    workspace.onAction = { [weak workspace] in workspace?.performAction($0) }
    let mainMenu = NSApp.mainMenu
    let windowsMenu = NSApp.windowsMenu
    defer {
        NSApp.mainMenu = mainMenu
        NSApp.windowsMenu = windowsMenu
    }
    let commands = Commands { [weak workspace] in workspace?.performAction($0) }
    commands.install()

    func key(_ characters: String, _ code: UInt16, _ flags: NSEvent.ModifierFlags) throws {
        guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
                                          timestamp: 0, windowNumber: window.windowNumber, context: nil,
                                          characters: characters, charactersIgnoringModifiers: characters,
                                          isARepeat: false, keyCode: code),
              NSApp.mainMenu?.performKeyEquivalent(with: event) == true else {
            throw CheckFailure(message: "Workspace shortcut \(characters.debugDescription) (\(flags.rawValue)) was not handled")
        }
    }

    func button(_ title: String) throws -> NSButton {
        guard let button = descendants(NSButton.self, in: content).first(where: {
            $0.title == title || $0.accessibilityLabel() == title
        }) else {
            throw CheckFailure(message: "Missing native workspace button \(title) in content \(content.bounds)")
        }
        _ = try frame(button, in: content)
        return button
    }

    let initial = try editors(in: content, count: 1)[0]
    let initialText = try text(in: initial)
    try expect(initialText.string == sessions.storage(note).string && window.firstResponder === initialText,
               "The initial workspace note is not loaded and focused")
    for title in ["Commands", "Split Pane", "New Tab"] { _ = try button(title) }
    let sidebarToggle = try button("Hide Sidebar")
    if let light = window.standardWindowButton(.closeButton) {
        let center = light.convert(light.bounds, to: content).midY
        try expect(abs(sidebarToggle.convert(sidebarToggle.bounds, to: content).midY - center) <= 1,
                   "Toolbar does not align with the traffic lights")
    }
    workspace.windowWillEnterFullScreen(Notification(name: NSWindow.willEnterFullScreenNotification, object: window))
    content.layoutSubtreeIfNeeded()
    try expect(sidebarToggle.convert(sidebarToggle.bounds, to: content).minX == 12,
               "Fullscreen still reserves the traffic light inset")
    workspace.windowDidExitFullScreen(Notification(name: NSWindow.didExitFullScreenNotification, object: window))
    content.layoutSubtreeIfNeeded()
    guard let close = descendants(NSButton.self, in: content).first(where: {
        $0.accessibilityLabel()?.hasPrefix("Close ") == true
    }), let tab = close.superview, let hover = NSEvent.enterExitEvent(with: .mouseEntered, location: .zero,
        modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 1,
        trackingNumber: 1, userData: nil) else { throw CheckFailure(message: "Missing tab close affordance") }
    var closeTarget: UUID?
    workspace.onCloseTab = { closeTarget = $0 }
    tab.mouseEntered(with: hover)
    try expect(!close.isHidden && close.toolTip == "Close Tab" && close.frame.minY == 4 &&
               tab.bounds.maxX - close.frame.maxX == 4 &&
               close.sendAction(close.action, to: close.target) && closeTarget == workspace.desk.current.id,
               "Hover close failed to target the visible tab")
    tab.mouseExited(with: hover)
    try expect(close.isHidden, "Close button remained visible after leaving the tab")
    guard let sidebar = descendants(Sidebar.self, in: content).first,
          let notes = descendants(NSTableView.self, in: sidebar).first,
          let notesScroll = notes.enclosingScrollView, notes.selectedRow >= 0,
          let selected = notes.view(atColumn: 0, row: notes.selectedRow, makeIfNecessary: true) as? NSTableCellView,
          selected.textField?.stringValue == "Layout check" else {
        throw CheckFailure(message: "The native sidebar does not show the selected Layout check note")
    }
    _ = try frame(notesScroll, in: content)

    func sidebarIsVisible() -> Bool {
        descendants(Sidebar.self, in: content).contains { !$0.isHiddenOrHasHiddenAncestor }
    }

    try expect(sidebarIsVisible(), "The sidebar is not visible by default")
    try key("s", 1, [.command, .control])
    let expanded = try editors(in: content, count: 1)[0]
    try expect(!workspace.desk.sidebarVisible && !sidebarIsVisible() && expanded.bounds.width > 0 &&
               window.firstResponder === initialText, "Hiding the sidebar did not keep the editor focused")
    let expandedWidth = expanded.bounds.width
    workspace.performAction(.focusPane)
    try expect(descendants(PaneBar.self, in: content).count == 1 && !sidebarIsVisible() &&
               expanded.bounds.height > 0, "Focus lost the window tab strip")
    _ = try button("Restore Pane Layout")
    workspace.performAction(.focusPane)
    try expect(!sidebarIsVisible() && !descendants(PaneBar.self, in: content).isEmpty,
               "Leaving focus lost the hidden sidebar preference")
    try key("s", 1, [.command, .control])
    let narrowed = try editors(in: content, count: 1)[0]
    try expect(workspace.desk.sidebarVisible && sidebarIsVisible() && narrowed.bounds.width < expandedWidth,
               "Restoring the sidebar did not reclaim its space")

    try key("d", 2, [.command, .control])
    let leftSplit = try editors(in: content, count: 2)
    try expect(leftSplit[1] === initial, "Split Left did not put the new pane first")
    _ = workspace.desk.remove()
    workspace.render()
    try key("D", 2, [.command, .shift, .control])
    let aboveSplit = try editors(in: content, count: 2)
    try expect(aboveSplit[1] === initial &&
               aboveSplit[0].convert(aboveSplit[0].bounds, to: content).minY > aboveSplit[1].convert(aboveSplit[1].bounds, to: content).minY,
               "Split Above did not put the new pane above the original")
    _ = workspace.desk.remove()
    workspace.render()
    try key("d", 2, .command)
    let sideBySide = try editors(in: content, count: 2)
    let left = sideBySide[0].convert(sideBySide[0].bounds, to: content)
    let right = sideBySide[1].convert(sideBySide[1].bounds, to: content)
    try expect(left.maxX <= right.minX && abs(left.height - right.height) < 1 && left.width < content.bounds.width,
               "Split Right did not size editors side by side: left \(left), right \(right), content \(content.bounds)")

    try key("D", 2, [.command, .shift])
    let nested = try editors(in: content, count: 3)
    let nestedText = try nested.map { try text(in: $0) }
    let frames = nested.map { $0.convert($0.bounds, to: content) }
    try expect(frames[0].maxX <= frames[1].minX && abs(frames[1].minX - frames[2].minX) < 1 &&
               abs(frames[1].width - frames[2].width) < 1 &&
               frames[1].height < frames[0].height && frames[2].height < frames[0].height,
               "Split Below did not size both nested editors inside the right column: \(frames)")
    try expect(window.firstResponder === nestedText[2], "Split Below did not focus the new editor")
    let focusedPane = workspace.desk.active
    workspace.performAction(.focusPane)
    let focusedEditor = try editors(in: content, count: 1)[0]
    try expect(focusedEditor === nested[2] && window.firstResponder === nestedText[2] &&
               workspace.desk.active == focusedPane && workspace.desk.sidebarVisible && !sidebarIsVisible(),
               "Focus Pane did not isolate the active editor while preserving the desk")
    workspace.performAction(.focusPane)
    let unfocused = try editors(in: content, count: 3)
    try expect(unfocused[2] === nested[2] && window.firstResponder === nestedText[2] && sidebarIsVisible(),
               "Leaving Focus Pane did not restore the split layout and sidebar")
    try key("=", 24, [.command, .option])
    let grown = try editors(in: content, count: 3)[2].bounds.height
    try expect(grown > frames[2].height, "Grow Pane did not grow the nested editor: \(frames[2].height) → \(grown)")
    try key("-", 27, [.command, .option])
    let shrunk = try editors(in: content, count: 3)[2].bounds.height
    try expect(shrunk < grown, "Shrink Pane did not shrink the nested editor: \(grown) → \(shrunk)")

    try key("]", 30, [.command, .option])
    try expect(window.firstResponder === nestedText[0], "Focus Next Pane did not wrap to the first editor")
    try key("[", 33, [.command, .option])
    try expect(window.firstResponder === nestedText[2], "Focus Previous Pane did not wrap to the nested editor")
    try key("]", 30, [.command, .option])

    let positions = [NSRange(location: 4, length: 3), NSRange(location: 80, length: 6), NSRange(location: 156, length: 2)]
    let offsets: [CGFloat] = [70, 140, 210]
    content.layoutSubtreeIfNeeded()
    let textLayouts = try nestedText.map { view in
        guard let scroll = view.enclosingScrollView, let manager = view.layoutManager,
              let container = view.textContainer else {
            throw CheckFailure(message: "Workspace text view at \(view.frame) has no native scroll view or text layout")
        }
        manager.ensureLayout(for: container)
        return (scroll, manager, container)
    }
    content.layoutSubtreeIfNeeded()
    try capture(content)
    for (index, view) in nestedText.enumerated() {
        let (scroll, manager, container) = textLayouts[index]
        let clip = scroll.contentView
        try expect(view.bounds.height > clip.bounds.height + offsets[index],
                   "Test note does not overflow editor \(index): text bounds \(view.bounds), clip bounds \(clip.bounds), "
                   + "glyph usedRect \(manager.usedRect(for: container)), text length \(view.string.utf16.count), "
                   + "container bounds \(NSRect(origin: .zero, size: container.containerSize))")
        view.setSelectedRange(positions[index])
        clip.scroll(to: NSPoint(x: clip.bounds.minX, y: offsets[index]))
        scroll.reflectScrolledClipView(clip)
    }

    func checkPositions(_ editors: [Editor], stage: String) throws {
        for (index, editor) in editors.enumerated() {
            let (selection, offset) = editor.position
            try expect(selection == positions[index] && abs(offset - offsets[index]) < 1,
                       "\(stage) changed editor \(index) at \(editor.frame): selection \(selection), scroll \(offset); expected \(positions[index]), \(offsets[index])")
        }
    }

    try checkPositions(nested, stage: "Independent selections and scrolling")
    try key("\t", 48, .control)
    let switched = try editors(in: content, count: 1)
    let alternateText = try text(in: switched[0])
    try expect(workspace.desk.current.id == other.id && window.firstResponder === alternateText &&
               alternateText.string == sessions.storage(alternate).string,
               "Next Tab did not display and focus the alternate note")
    try key("\t", 48, [.control, .shift])
    try expect(workspace.desk.current.id == primary && window.firstResponder === nestedText[0],
               "Previous Tab did not return focus to the original note")
    try checkPositions(try editors(in: content, count: 3), stage: "Switching tabs")

    workspace.snapshot()
    let layout = root.appendingPathComponent("workspace-check.json")
    try JSONEncoder().encode([workspace.desk]).write(to: layout, options: .atomic)
    let saved = try JSONDecoder().decode([Desk].self, from: Data(contentsOf: layout))[0]
    let reopened = WorkspaceWindow(desk: saved, sessions: sessions)
    guard let reopenedWindow = reopened.window, let reopenedContent = reopenedWindow.contentView else {
        throw CheckFailure(message: "Restored workspace did not create a window and content view")
    }
    defer { reopenedWindow.close() }
    let restoredEditors = try editors(in: reopenedContent, count: 3)
    let restoredText = try text(in: restoredEditors[0])
    try expect(reopened.desk.active == workspace.desk.active && reopened.desk.current.id == primary &&
               reopenedWindow.firstResponder === restoredText &&
               reopened.desk.tabs.map(\.id) == workspace.desk.tabs.map(\.id),
               "Recreating the workspace did not restore focused pane and tab identities")
    try checkPositions(restoredEditors, stage: "Recreating the workspace")

    try capture(reopenedContent)

    try key("[", 33, .command)
    let backEditor = try editors(in: content, count: 3)[0]
    let backText = try text(in: backEditor)
    try expect(workspace.desk.current.document == alternate && workspace.desk.current.id != primary &&
               backText.string == sessions.storage(alternate).string && window.firstResponder === backText,
               "Go Back did not open and focus the previous document")
    try key("]", 30, .command)
    let forwardEditors = try editors(in: content, count: 3)
    let forwardText = try text(in: forwardEditors[0])
    try expect(workspace.desk.current.document == note && forwardText.string == sessions.storage(note).string &&
               window.firstResponder === forwardText, "Go Forward did not reopen and focus the original document")
    try checkPositions(forwardEditors, stage: "Going back and forward")

    window.makeKeyAndOrderFront(nil)
    window.makeFirstResponder(forwardText)
    for newTab in [false, true] {
        var picked: (String, Bool)?
        let visibleWindows = Set(NSApp.windows.filter(\.isVisible).map(\.windowNumber))
        commands.show(in: window, notes: [(alternate, sessions.title(alternate))], notesOnly: true) {
            picked = ($0, $1)
        }
        guard let panel = NSApp.windows.first(where: {
            $0 is NSPanel && $0.isVisible && !visibleWindows.contains($0.windowNumber)
        }) as? NSPanel,
              let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: newTab ? .command : [],
                                           timestamp: 0, windowNumber: panel.windowNumber, context: nil,
                                           characters: "\r", charactersIgnoringModifiers: "\r", isARepeat: false,
                                           keyCode: 36) else {
            throw CheckFailure(message: "Notes-only palette did not show a native panel")
        }
        defer { panel.orderOut(nil) }
        panel.sendEvent(event)
        try expect(picked?.0 == alternate && picked?.1 == newTab && !panel.isVisible &&
                   window.firstResponder === forwardText,
                   "Notes-only palette Return (new tab: \(newTab)) did not open the selected note and restore editor focus")
    }
}
