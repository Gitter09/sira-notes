import AppKit
import SwiftUI

@MainActor
func knowledgeChecks(sandbox: URL) async throws {
    let root = sandbox.appendingPathComponent("knowledge", isDirectory: true)
    let library = Library(root: root)
    let seed = try await library.bootstrap()
    guard seed.count >= 2 else {
        throw CheckFailure(message: "Knowledge checks require the seeded DNS explanation and study copy")
    }
    let explanation = seed[0]
    let studyCopy = seed[1]
    try await checkCollections(library, member: explanation.id)
    let search = try await library.search("old")
    guard let hit = search.items.first(where: { $0.id == explanation.id && $0.kind == "note" }) else {
        throw CheckFailure(message: "Library Search for 'old' missed the seeded explanation: \(search.items)")
    }
    try require(hit.revision == nil, "Library Search pinned a live note to revision \(hit.revision ?? "nil")")
    let connections = try await library.connections(explanation.id)
    try require(connections.items.contains { $0.id == studyCopy.id && $0.revision == nil },
                "Connections did not resolve the seeded relationship to a live study copy: \(connections.items)")

    let sources = try await library.sources(explanation.id)
    guard let evidence = sources.items.first(where: {
        $0.kind == "source" && $0.id != studyCopy.id && $0.id != explanation.id
    }), let revision = evidence.revision else {
        throw CheckFailure(message: "Sources returned no revision-pinned original evidence for the seeded relationship: \(sources.items)")
    }
    try require(evidence.detail.contains("Bytes 0") && evidence.detail.contains("recursive resolver"),
                "Source evidence is missing its byte anchor or passage: \(evidence.detail)")
    let original = try await library.reading(evidence.id, revision: revision)
    try require(original.kind == "source" && original.revision == revision && original.text.contains(studyCopy.text),
                "Reading the source reference did not recover the original DNS passage (kind: \(original.kind))")

    let note = try await library.create(title: "Revision check", text: "Initial explanation for the knowledge check.")
    let sessions = Sessions(root: root, library: library)
    sessions.load(seed + [note])
    try await checkInbox(root: root, sessions: sessions, source: evidence.id)
    let disposable = try await sessions.create()
    var navigation = Desk(document: disposable)
    navigation.navigate(explanation.id)
    navigation.add(Tab(document: disposable))
    try await sessions.trash(disposable)
    navigation.forget(disposable, fallback: explanation.id)
    try require(!sessions.ids.contains(disposable) && navigation.tabs.count == 1 && !navigation.canGoBack,
                "Deleted note survived in tabs or navigation")
    let restarted = try await library.bootstrap()
    try require(!restarted.contains { $0.id == disposable }, "Trash returned after reopening")
    let before = try await library.reading(note.id)
    let priorHistory = try await library.history(note.id)
    try require(priorHistory.items.contains { $0.revision == before.revision },
                "History omitted the original revision \(before.revision)")
    let updated = try await library.save(note, text: "Updated DNS explanation for the knowledge check.")
    sessions.load([updated])
    let after = try await library.reading(note.id)
    let history = try await library.history(note.id)
    guard after.revision != before.revision, after.text == updated.text,
          history.items.contains(where: { $0.revision == after.revision }),
          let entry = history.items.first(where: { $0.revision == before.revision }) else {
        throw CheckFailure(message: "History did not expose distinct current and prior revisions after changing the body: \(history.items)")
    }
    let previous = try await library.reading(entry.id, revision: entry.revision)
    try require(previous.version == before.version && previous.text == note.text,
                "Opening a prior history entry returned a different version or body")

    let title = "DNS explanation renamed by the knowledge check"
    try await sessions.rename(note.id, to: title)
    let renamed = try await Library(root: root).read(note.id)
    try require(renamed.title == title && sessions.title(note.id) == title && renamed.text == updated.text &&
                sessions.storage(note.id).string == updated.text,
                "Renaming did not update the persisted and session titles while preserving the edited body")

    try checkToolDesk(note: explanation.id, hit: hit, evidence: evidence)
    var desk = Desk(document: explanation.id)
    desk.present(.search)
    let searchTab = desk.current.id
    desk.updatePanel(searchTab, query: "old", target: hit)
    desk.present(.reader, target: hit, beside: true, follow: true)
    try await checkToolWindow(desk: desk, sessions: sessions, result: hit)
}

private func checkCollections(_ library: Library, member: String) async throws {
    let created = try await library.createCollection("Synthetic collections check")
    try require(!created.pinned && created.members.isEmpty, "A new collection was not empty and unpinned")
    let renamed = try await library.updateCollection(created, .rename("Renamed collections check"))
    let pinned = try await library.updateCollection(renamed, .pin(true))
    let added = try await library.updateCollection(pinned, .membership(member, true))
    let listed = try await library.collections()
    try require(listed.first?.id == added.id && listed.first?.title == renamed.title &&
                listed.first?.pinned == true, "Collection search did not surface the renamed, pinned collection")
    let members = try await library.collectionMembers(added)
    try require(members.map(\.id) == [member], "Browsing a collection did not return its live member")
    let removed = try await library.updateCollection(added, .membership(member, false))
    let unpinned = try await library.updateCollection(removed, .pin(false))
    try require(unpinned.members.isEmpty && !unpinned.pinned, "Removing and unpinning did not persist")
    try await library.trashCollection(unpinned)
    let remaining = try await library.collections()
    let original = try await library.read(member)
    try require(!remaining.contains { $0.id == created.id } && original.id == member,
                "Trashing a collection did not remove just the collection")
}

private extension NSView {
    func firstDescendantBar() -> PaneBar? {
        if let bar = self as? PaneBar { return bar }
        return subviews.lazy.compactMap { $0.firstDescendantBar() }.first
    }

    func paneChoices() -> [NSButton] {
        if let button = self as? NSButton, button.title.contains("Capture check") { return [button] }
        return subviews.flatMap { $0.paneChoices() }
    }
}

private func require(_ condition: Bool, _ message: @autoclosure () -> String) throws {
    guard condition else { throw CheckFailure(message: message()) }
}

private func checkToolDesk(note: String, hit: Hit, evidence: Hit) throws {
    let legacyPane = UUID()
    let legacyTab = UUID()
    let legacy = """
    {"active":"\(legacyPane)","frame":"","layout":{"pane":{"id":"\(legacyPane)","selected":"\(legacyTab)",
      "tabs":[{"id":"\(legacyTab)","document":"\(note)","scroll":9,"selectionLocation":2,"selectionLength":3}]}}}
    """
    var desk = try JSONDecoder().decode(Desk.self, from: Data(legacy.utf8))
    try require(desk.active == legacyPane && desk.current.id == legacyTab && desk.current.document == note &&
                desk.current.kind == .editor && desk.current.target == nil && desk.current.query == nil &&
                desk.current.follow == nil && desk.current.scroll == 9 &&
                desk.current.selection == NSRange(location: 2, length: 3),
                "A pre-tool workspace did not restore its editor, selection, and scroll")

    desk.split(vertical: true)
    desk.present(.search)
    let leader = desk.active
    let searchTab = desk.current.id
    desk.updatePanel(searchTab, query: "old", target: hit)
    desk.present(.reader, target: hit, beside: true, follow: true)
    let reader = desk.current.id
    let readerPane = desk.active
    desk.preview(evidence, from: leader)
    try require(desk.current.target == evidence && desk.current.follow == leader && desk.current.document == note,
                "A follower did not preview the leader's evidence while preserving its editor fallback")

    let restored = try JSONDecoder().decode(Desk.self, from: JSONEncoder().encode(desk))
    guard restored.groups.count == 2, case .split = restored.groups[0].layout,
          case .split(_, true, _, .pane, .pane) = restored.layout else {
        throw CheckFailure(message: "Restoring tool tabs lost the nested split layout")
    }
    let search = restored.tabs.first { $0.id == searchTab }
    try require(restored.active == readerPane && restored.current.id == reader && restored.current.kind == .reader &&
                restored.current.target == evidence && restored.current.follow == leader &&
                search?.kind == .search && search?.query == "old" && search?.target == hit,
                "Restoring nested tools lost focus, reader linkage, search query, or selection")
    var frozen = restored
    frozen.freeze()
    frozen.preview(hit, from: leader)
    try require(frozen.current.follow == nil && frozen.current.target == evidence,
                "Freezing the reader did not pin its last evidence against later previews")
}

@MainActor
private func checkInbox(root: URL, sessions: Sessions, source: String) async throws {
    let path = root.appendingPathComponent("library").path
    let store = try Store.open(path: path)
    let manifest = #"{"payload_version":1,"id":"01944160-0000-7000-8000-000000000001","origin_device":"01944160-0000-7000-8000-000000000002","captured_at":"2026-12-27T09:30:00Z","metadata":{"comment":"Why is the old address still cached?"},"assets":[]}"#
    _ = try store.saveCapture(manifestJson: manifest, stagedFiles: [], requestId: "inbox-check")
    let library = sessions.library
    guard let item = try await library.captures(root: path, archived: false, offset: 0).first else {
        throw CheckFailure(message: "Saved capture did not reach Inbox")
    }
    let id = try await library.process(root: path, id: item.id, text: "First", title: "Capture check", note: nil, source: source)
    try sessions.acceptInboxNote(await library.read(id))
    let storage = sessions.storage(id)
    _ = try await library.process(root: path, id: item.id, text: "Second", title: "", note: id, source: nil)
    try sessions.acceptInboxNote(await library.read(id))
    try require(storage === sessions.storage(id) && storage.string == "First\n\nSecond", "Append detached or lost the original text")
    storage.append(NSAttributedString(string: "!"))
    sessions.changed(id)
    let saved = await sessions.flush()
    let record = try await library.read(id)
    try require(saved && record.text == "First\n\nSecond!", "Appended note is no longer editable")
    if let prefix = ProcessInfo.processInfo.environment["SIRA_SNAPSHOT"] {
        var desk = Desk(document: id)
        let workspace = WorkspaceWindow(desk: desk, sessions: sessions) { _ in
            NSHostingView(rootView: InboxView(root: path, sessions: sessions) { _ in })
        }
        guard let window = workspace.window else { throw CheckFailure(message: "Missing Inbox workspace") }
        defer { workspace.close() }
        window.orderFrontRegardless()
        try captureKnowledgeWindow(window, to: prefix, suffixes: [".single.png"])
        desk.present(.inbox)
        workspace.desk = desk
        workspace.render()
        try await Task.sleep(for: .milliseconds(350))
        try captureKnowledgeWindow(window, to: prefix, suffixes: [".inbox.png"])
        workspace.performAction(.splitRight)
        workspace.desk.navigate(id)
        workspace.render()
        try await Task.sleep(for: .milliseconds(180))
        try captureKnowledgeWindow(window, to: prefix, suffixes: [".mixed.png"])
        _ = workspace.desk.remove()
        workspace.desk.nextTab(-1)
        workspace.render()
        workspace.performAction(.splitRight)
        workspace.desk.add(Tab(document: sessions.ids[0]))
        workspace.render()
        try captureKnowledgeWindow(window, to: prefix, suffixes: [".tabs.png"])
        guard let bar = window.contentView?.firstDescendantBar(),
              let stacked = bar.subviews.compactMap({ $0 as? NSButton }).first(where: { $0.title == "Capture check" }),
              let hover = NSEvent.enterExitEvent(with: .mouseEntered, location: .zero, modifierFlags: [],
                  timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 1, trackingNumber: 1, userData: nil)
        else { throw CheckFailure(message: "Missing grouped tab") }
        let target = workspace.desk.groups[0].panes[0].id
        stacked.mouseEntered(with: hover)
        try await Task.sleep(for: .milliseconds(440))
        guard let picker = window.childWindows?.first(where: { $0.isVisible }),
              let rows = picker.contentView?.paneChoices(), rows.count == 2 else {
            throw CheckFailure(message: "Hover did not expose the two split panes")
        }
        try captureKnowledgeWindow(window, overlay: picker, to: prefix, suffixes: [".picker.png"])
        rows[1].performClick(nil)
        try require(workspace.desk.current.id == target, "Picker did not focus the exact pane")
        let popup = SearchPopup()
        popup.show(in: window, library: library) { _, _ in }
        defer { popup.dismiss() }
        guard let panel = window.childWindows?.first(where: { $0.title == "Search Library" }) else {
            throw CheckFailure(message: "Search popup not attached to workspace")
        }
        try await Task.sleep(for: .milliseconds(100))
        try captureKnowledgeWindow(window, overlay: panel, to: prefix, suffixes: [".search.png"])
        guard let field = panel.contentView?.subviews.compactMap({ $0 as? NSTextField }).first else {
            throw CheckFailure(message: "Missing popup query field")
        }
        field.stringValue = "Capture check"
        popup.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: field))
        try await Task.sleep(for: .milliseconds(400))
        try captureKnowledgeWindow(window, overlay: panel, to: prefix, suffixes: [".results.png"])
    }
}

@MainActor
private func checkToolWindow(desk: Desk, sessions: Sessions, result: Hit) async throws {
    _ = NSApplication.shared
    let workspace = WorkspaceWindow(desk: desk, sessions: sessions)
    guard let window = workspace.window, let content = window.contentView else {
        throw CheckFailure(message: "Restoring tool tabs did not create a native workspace window")
    }
    defer { window.close() }
    let defaultSize = NSSize(width: 1280, height: 760)
    window.setContentSize(defaultSize)
    content.layoutSubtreeIfNeeded()

    func descendants<T: NSView>(_ type: T.Type, _ view: NSView) -> [T] {
        (view as? T).map { [$0] } ?? view.subviews.flatMap { descendants(type, $0) }
    }
    let panels = descendants(ToolPanel.self, content)
    guard panels.count == 2,
          let reader = panels.first(where: { !descendants(Reader.self, $0).isEmpty }),
          let search = panels.first(where: { $0 !== reader }) else {
        throw CheckFailure(message: "Expected mounted Search and Reader in different panes; found \(panels.count) tool panels")
    }
    for panel in panels {
        try require(panel.window === window && !panel.isHiddenOrHasHiddenAncestor && !panel.bounds.isEmpty,
                    "The workspace created a tool panel without mounting it visibly")
    }
    func hasFocus(_ panel: ToolPanel) -> Bool {
        guard let responder = window.firstResponder as? NSView else { return false }
        if responder.isDescendant(of: panel) { return true }
        return descendants(NSSearchField.self, panel).contains { $0.currentEditor() === responder }
    }
    try require(hasFocus(reader), "Restoring the workspace did not focus the selected Reader")
    workspace.performAction(.previousPane)
    workspace.focusTool()
    try require(hasFocus(search) && workspace.desk.current.kind == .search,
                "Focusing the Search pane did not move the native first responder from the Reader")

    let deadline = ContinuousClock.now + .seconds(3)
    func hasResult() -> Bool {
        content.layoutSubtreeIfNeeded()
        return descendants(NSTextField.self, search).contains {
            $0.stringValue == result.title && !$0.isHiddenOrHasHiddenAncestor
        }
    }
    func hasReading() -> Bool {
        descendants(NSTextView.self, reader).contains {
            $0.string.contains("the old address still works") && !$0.isEditable
        }
    }
    while !(hasResult() && hasReading()), ContinuousClock.now < deadline {
        try await Task.sleep(for: .milliseconds(20))
    }
    try require(hasResult(), "Search did not render the visible result row '\(result.title)' for 'old'")
    try require(hasReading(), "Linked Reader did not render the DNS explanation: \(descendants(NSTextView.self, reader).map { ($0.isEditable, $0.string.prefix(450)) })")
    guard let input = descendants(NSSearchField.self, search).first,
          let results = descendants(NSTableView.self, search).first?.enclosingScrollView,
          let reading = descendants(NSTextView.self, reader).first(where: { !$0.isEditable })?.enclosingScrollView,
          let sidebar = descendants(Sidebar.self, content).first else {
        throw CheckFailure(message: "Missing native search, reader, or sidebar controls")
    }
    func checkVisible(_ view: NSView) throws {
        let rect = view.convert(view.bounds, to: content)
        let visible = view.visibleRect
        try require(view.window === window && !view.isHiddenOrHasHiddenAncestor &&
                    !rect.isEmpty && content.bounds.insetBy(dx: -1, dy: -1).contains(rect) &&
                    visible.insetBy(dx: -1, dy: -1).contains(view.bounds),
                    "\(type(of: view)) is clipped at \(content.bounds.size): frame \(rect), visible bounds \(visible)")
    }
    for view in [search as NSView, reader, input, results, reading, sidebar] {
        try checkVisible(view)
    }
    try require(!search.convert(search.bounds, to: content).intersects(reader.convert(reader.bounds, to: content)),
                "Search and Reader panes overlap at the default window size")

    workspace.performAction(.sidebar)
    content.layoutSubtreeIfNeeded()
    try require(sidebar.isHiddenOrHasHiddenAncestor && !workspace.desk.sidebarVisible && hasFocus(search),
                "Hiding the sidebar displaced Search or failed to hide the sidebar")
    workspace.performAction(.sidebar)
    content.layoutSubtreeIfNeeded()
    try checkVisible(sidebar)
    try require(workspace.desk.sidebarVisible && hasFocus(search),
                "Restoring the sidebar displaced Search or failed to restore the sidebar preference")

    let path = ProcessInfo.processInfo.environment["SIRA_SNAPSHOT"]
    let appearance = window.appearance
    defer { window.appearance = appearance }
    if let path {
        window.appearance = NSAppearance(named: .aqua)
        try captureKnowledgeWindow(window, to: path, suffixes: [".light.png", ".knowledge.png"])
        window.appearance = NSAppearance(named: .darkAqua)
        try captureKnowledgeWindow(window, to: path, suffixes: [".dark.png"])
        window.appearance = NSAppearance(named: .aqua)
    }

    for (size, suffix) in [(NSSize(width: 760, height: 600), ".narrow.png"),
                           (NSSize(width: 480, height: 500), ".min.png")] {
        window.setContentSize(size)
        content.layoutSubtreeIfNeeded()
        workspace.performAction(.nextPane)
        try require(hasFocus(reader) && workspace.desk.current.kind == .reader && hasReading(),
                    "Reader lost its content or native focus at \(size)")
        try checkVisible(reading)
        workspace.performAction(.previousPane)
        try require(hasFocus(search) && workspace.desk.current.kind == .search && hasResult(),
                    "Search lost its result or native focus at \(size)")
        try checkVisible(input)
        if let path { try captureKnowledgeWindow(window, to: path, suffixes: [suffix]) }
    }
    try require(workspace.desk.sidebarVisible && sidebar.isHiddenOrHasHiddenAncestor,
                "The minimum-width layout did not collapse the sidebar without changing its preference")
    window.setContentSize(defaultSize)
    content.layoutSubtreeIfNeeded()
    try checkVisible(sidebar)

    if let path {
        window.makeKeyAndOrderFront(nil)
        let commands = Commands { [weak workspace] in workspace?.performAction($0) }
        let visibleWindows = Set(NSApp.windows.filter(\.isVisible).map(\.windowNumber))
        commands.show(in: window, notes: sessions.ids.map { ($0, sessions.title($0)) }) { _, _ in }
        guard let panel = NSApp.windows.first(where: {
            $0 is NSPanel && $0.isVisible && !visibleWindows.contains($0.windowNumber)
        }) else {
            throw CheckFailure(message: "The command palette did not show a native panel")
        }
        defer { panel.orderOut(nil) }
        panel.appearance = window.appearance
        try captureKnowledgeWindow(window, overlay: panel, to: path, suffixes: [".palette.png"])
    }
}

@MainActor
private func captureKnowledgeWindow(_ window: NSWindow, overlay: NSWindow? = nil,
                                    to path: String, suffixes: [String]) throws {
    // Cache the real window views, including the titlebar, over their actual background colors.
    func render(_ source: NSWindow) throws -> NSImage {
        guard let view = source.contentView?.superview ?? source.contentView else {
            throw CheckFailure(message: "Could not find the native window snapshot view")
        }
        view.layoutSubtreeIfNeeded()
        let bounds = view.bounds
        guard let bitmap = view.bitmapImageRepForCachingDisplay(in: bounds) else {
            throw CheckFailure(message: "Could not allocate knowledge workspace snapshot for \(bounds)")
        }
        view.cacheDisplay(in: bounds, to: bitmap)
        let image = NSImage(size: bounds.size)
        image.addRepresentation(bitmap)
        return image
    }

    let base = try render(window)
    let foreground = try overlay.map(render)
    let image = NSImage(size: base.size, flipped: false) { bounds in
        window.effectiveAppearance.performAsCurrentDrawingAppearance {
            window.backgroundColor.setFill()
            bounds.fill()
            base.draw(in: bounds)
            if let overlay, let foreground {
                let rect = NSRect(origin: NSPoint(x: overlay.frame.minX - window.frame.minX,
                                                  y: overlay.frame.minY - window.frame.minY),
                                  size: foreground.size)
                foreground.draw(in: rect)
            }
        }
        return true
    }
    guard let tiff = image.tiffRepresentation, let bitmap = NSBitmapImageRep(data: tiff),
          let png = bitmap.representation(using: .png, properties: [:]) else {
        throw CheckFailure(message: "Could not encode knowledge workspace snapshot at \(base.size)")
    }
    for suffix in suffixes {
        try png.write(to: URL(fileURLWithPath: path + suffix), options: .atomic)
    }
}
