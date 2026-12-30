import AppKit
import SwiftUI

@main
@MainActor
final class App: NSObject, NSApplicationDelegate {
    private let root: URL
    private enum WorkspaceCheck: String {
        case exercise = "--exercise-workspace"
        case restored = "--check-restored"
    }

    private let workspaceCheck: WorkspaceCheck?
    private let library: Library
    private let sessions: Sessions
    private let workspaces: Workspaces
    private var commands: Commands?
    private let searchPopup = SearchPopup()
    private var deleting = false
    private let paneKeys = PaneKeys()
    private var windows: [WorkspaceWindow] = []
    private var closed: [WorkspaceTab] = []
    private var isCreating = false
    private var isSaving = false
    private var isRenaming = false
    private var isManagingCollections = false
    private enum QuitState {
        case idle, saving, ready
    }

    private var quitState = QuitState.idle
    private var isQuitting: Bool { quitState != .idle }
    private var sessionStatus = ""

    private var layoutURL: URL { root.appendingPathComponent("workspace.json") }
    private var front: WorkspaceWindow? {
        let app = NSApplication.shared
        return windows.first { $0.window === app.keyWindow }
            ?? windows.first { $0.window === app.mainWindow }
            ?? windows.last
    }

    static func main() {
        let arguments = CommandLine.arguments.dropFirst()
        let checks = arguments.compactMap(WorkspaceCheck.init(rawValue:))
        let explicitRoot = ProcessInfo.processInfo.environment["SIRA_HOME"].flatMap { path in
            path.isEmpty ? nil : URL(fileURLWithPath: path, isDirectory: true)
        }
        if !checks.isEmpty {
            guard checks.count == 1, !arguments.contains("--self-test"),
                  let explicitRoot, isWorkspaceCheckRoot(explicitRoot) else {
                failWorkspaceCheck("Pass one workspace check flag and set SIRA_HOME to a dedicated mktemp -d directory")
            }
            if checks.first == .exercise {
                guard let contents = try? FileManager.default.contentsOfDirectory(atPath: explicitRoot.path),
                      contents.isEmpty else {
                    failWorkspaceCheck("--exercise-workspace needs an empty SIRA_HOME")
                }
            }
        }
        let root = explicitRoot ?? FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Sira/Phase0", isDirectory: true)
        if checks.isEmpty && explicitRoot == nil && !arguments.contains("--self-test") {
            preservePreferences()
        }
        let app = NSApplication.shared
        let delegate = App(root: checks.isEmpty ? root : root.resolvingSymlinksInPath(), workspaceCheck: checks.first)
        app.delegate = delegate
        if !checks.isEmpty { app.setActivationPolicy(.accessory) }
        else if !arguments.contains("--self-test") { app.setActivationPolicy(.regular) }
        withExtendedLifetime(delegate) { app.run() }
    }

    private static func preservePreferences() {
        guard let identifier = Bundle.main.bundleIdentifier, identifier == "app.sira.mac" else { return }
        let defaults = UserDefaults.standard
        var current = defaults.persistentDomain(forName: identifier) ?? [:]
        let marker = "Sira.MigratedPhase0Preferences"
        guard current[marker] == nil else { return }
        for (key, value) in defaults.persistentDomain(forName: "local.sira.phase0") ?? [:] where current[key] == nil {
            current[key] = value
        }
        current[marker] = true
        defaults.setPersistentDomain(current, forName: identifier)
    }

    private static func isWorkspaceCheckRoot(_ url: URL) -> Bool {
        let path = url.resolvingSymlinksInPath().standardizedFileURL.path
        let temporaryRoots = [FileManager.default.temporaryDirectory, URL(fileURLWithPath: "/tmp")]
        guard temporaryRoots.contains(where: {
            path.hasPrefix($0.resolvingSymlinksInPath().standardizedFileURL.path + "/")
        }), let attributes = try? FileManager.default.attributesOfItem(atPath: path) else { return false }
        return attributes[.type] as? FileAttributeType == .typeDirectory
            && (attributes[.ownerAccountID] as? NSNumber)?.uint32Value == getuid()
            && (attributes[.posixPermissions] as? NSNumber)?.intValue == 0o700
    }

    private static func failWorkspaceCheck(_ message: String) -> Never {
        FileHandle.standardError.write(Data("Phase 0 workspace check failed: \(message)\n".utf8))
        exit(1)
    }

    private init(root: URL, workspaceCheck: WorkspaceCheck?) {
        self.root = root
        self.workspaceCheck = workspaceCheck
        let library = Library(root: root)
        self.library = library
        self.sessions = Sessions(root: root, library: library)
        self.workspaces = Workspaces(root: root)
        super.init()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let selfTest = CommandLine.arguments.contains("--self-test")
        if selfTest || workspaceCheck != nil {
            let defaults = UserDefaults(suiteName: "Sira.Checks.\(UUID())")!
            Shortcuts.shared = Shortcuts(defaults: defaults)
            let standard = UserDefaults.standard
            var arguments = standard.volatileDomain(forName: UserDefaults.argumentDomain)
            arguments["vim"] = false
            standard.removeVolatileDomain(forName: UserDefaults.argumentDomain)
            standard.setVolatileDomain(arguments, forName: UserDefaults.argumentDomain)
        }
        Shortcuts.shared.applyAppearance()
        if selfTest {
            Task {
                do {
                    try await runChecks(root: root)
                    print("Phase 0 self-test passed")
                    exit(0)
                } catch {
                    FileHandle.standardError.write(Data("Phase 0 self-test failed: \(error)\n".utf8))
                    exit(1)
                }
            }
            return
        }
        if workspaceCheck == nil { NSApplication.shared.activate(ignoringOtherApps: true) }
        Task { await launch() }
    }

    private func launch() async {
        while true {
            do {
                let records = try await library.bootstrap()
                guard let fallback = records.first?.id else { throw CocoaError(.fileReadCorruptFile) }
                let (saved, recovery) = try readLayout()
                sessions.status = { [weak self] text in
                    self?.status(text)
                    self?.windows.forEach { $0.refreshSidebar() }
                }
                sessions.load(records)
                let desks = restore(saved, fallback: fallback, available: Set(sessions.ids))
                if let recovery { status(recovery + (sessionStatus.isEmpty ? "" : " · " + sessionStatus)) }
                let commands = Commands { [weak self] action in self?.dispatch(action) }
                self.commands = commands
                commands.install()
                for desk in desks { open(desk) }
                if let workspaceCheck {
                    require(recovery == nil, "restoration used the layout recovery path")
                    switch workspaceCheck {
                    case .exercise: try await exerciseWorkspace()
                    case .restored: require(saved.count == 2, "expected two saved windows at launch")
                    }
                    verifyWorkspace()
                    NSApp.terminate(nil)
                }
                return
            } catch {
                if workspaceCheck != nil { Self.failWorkspaceCheck(String(describing: error)) }
                let alert = NSAlert()
                alert.alertStyle = .warning
                alert.messageText = "Couldn’t open the Phase 0 workspace"
                alert.informativeText = error.localizedDescription
                alert.addButton(withTitle: "Retry")
                alert.addButton(withTitle: "Quit")
                if alert.runModal() != .alertFirstButtonReturn {
                    NSApplication.shared.terminate(nil)
                    return
                }
            }
        }
    }

    private func require(_ condition: @autoclosure () -> Bool, _ message: String) {
        if !condition() { Self.failWorkspaceCheck(message) }
    }

    private func exerciseWorkspace() async throws {
        guard windows.count == 1, let workspace = windows.first, let window = workspace.window else {
            Self.failWorkspaceCheck("expected one starting window")
        }
        try verifyMenuRouting(in: window)
        window.orderOut(nil)
        print("Phase 0 menu routing passed")
        let original = workspace.desk.current.id
        dispatch(.sidebar, in: workspace)
        workspace.snapshot()
        try workspaces.save(workspace.desk, as: "Exercise")
        let named = openWorkspace(try workspaces.load("Exercise"))
        require(windows.count == 2 && named !== workspace
                && named.desk.current.id != original
                && named.desk.current.document == workspace.desk.current.document
                && !named.desk.sidebarVisible && !workspace.desk.sidebarVisible,
                "Opening a named layout did not restore an independent window and sidebar preference")
        named.close()
        require(windows.count == 1, "Closing the named layout window did not leave the original")
        let tools = openWorkspace(try workspaces.load("Exercise"))
        let leader = tools.desk.active
        let editor = tools.desk.current
        let firstNote = editor.document
        guard let secondNote = sessions.ids.first(where: { $0 != firstNote }) else {
            Self.failWorkspaceCheck("expected a second note for the linked reader")
        }
        dispatch(.linkedReader, in: tools)
        require(tools.desk.active == leader && tools.desk.current.id == editor.id,
                "Linked Reader did not keep its editor focused")
        guard let linked = tools.desk.tabs.first(where: { $0.kind == .reader && $0.follow == leader }) else {
            Self.failWorkspaceCheck("Linked Reader did not open beside its editor")
        }
        let follower = linked.id
        require(linked.objectID == firstNote, "Linked Reader did not open on its editor's note")
        openNote(secondNote, newTab: false, in: tools)
        tools.performAction(.nextPane)
        require(tools.desk.current.id == follower && tools.desk.current.objectID == secondNote,
                "Linked Reader did not follow editor navigation")
        let tabCount = tools.desk.tabs.count
        dispatch(.linkedReader, in: tools)
        require(tools.desk.current.id == follower && tools.desk.tabs.count == tabCount,
                "Linked Reader allowed a follow chain")
        dispatch(.freezeReader, in: tools)
        tools.performAction(.previousPane)
        openNote(firstNote, newTab: false, in: tools)
        tools.desk.select(follower)
        tools.render()
        require(tools.desk.current.follow == nil && tools.desk.current.objectID == secondNote,
                "Freeze Reader did not retain the last followed note")
        tools.performAction(.previousPane)
        dispatch(.source, in: tools)
        require(tools.desk.current.kind == .sources && tools.desk.current.objectID == firstNote,
                "Sources opened for the wrong note")
        let sources = try await library.sources(firstNote)
        require(sources.items.contains { $0.kind == "source" && $0.revision != nil },
                "Sources did not resolve the seeded source revision")
        let sourcePane = tools.desk.active
        let sourceTab = tools.desk.current.id
        let deadline = ContinuousClock.now + .seconds(2)
        while tools.selectedPreview == nil && ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(10))
        }
        guard let selectedSource = sources.items.first else {
            Self.failWorkspaceCheck("expected a source result")
        }
        dispatch(.linkedReader, in: tools)
        require(tools.desk.active == sourcePane && tools.desk.current.id == sourceTab
                && tools.window?.firstResponder is NSTableView,
                "Linked Reader did not keep the source results focused")
        guard let sourceReader = tools.desk.tabs.first(where: { $0.follow == sourcePane }) else {
            Self.failWorkspaceCheck("Linked Reader did not open beside the source results")
        }
        require(sourceReader.target == selectedSource && tools.desk.current.objectID == firstNote,
                "Linked Reader did not use the selected source or changed the Sources subject")
        tools.desk.select(sourceReader.id)
        _ = tools.desk.remove()
        tools.desk.select(sourceTab)
        dispatch(.librarySearch, in: tools)
        require(searchPopup.isVisible && tools.desk.current.id == sourceTab, "Search replaced the active tab")
        searchPopup.dismiss()
        dispatch(.inbox, in: tools)
        require(tools.desk.current.kind == .inbox && tools.desk.tabs.contains { $0.id == sourceTab },
                "Inbox did not open as a sibling tab")
        let inboxID = tools.desk.current.id
        dispatch(.splitLeft, in: tools)
        dispatch(.splitAbove, in: tools)
        require(tools.desk.tabGroups.last?.count == 3, "Inbox splits escaped their tab")
        openNote(secondNote, newTab: false, in: tools)
        require(tools.desk.current.document == secondNote && tools.desk.current.kind == .editor &&
                tools.desk.tabGroups.last?.filter { $0.kind == .inbox }.count == 2, "Could not work beside Inbox")
        await closeWithKeyboard(tools.window!)
        require(tools.desk.tabGroups.last?.count == 2 && tools.desk.current.kind == .inbox,
                "Command-W did not close just the active editor")
        dispatch(.moveWindow, in: tools)
        guard let detached = windows.last, detached !== tools else { Self.failWorkspaceCheck("Inbox did not detach") }
        require(detached.desk.tabGroups.first?.count == 2 && detached.desk.current.kind == .inbox,
                "Detaching Inbox lost its split")
        detached.onCloseTab(detached.desk.current.id)
        dispatch(.reopen, in: tools)
        require(tools.desk.tabGroups.last?.contains { $0.id == inboxID } == true,
                "Reopening a split Inbox lost its panes")
        await closeWithKeyboard(tools.window!)
        require(tools.desk.tabGroups.last?.count == 1 && tools.desk.current.kind == .inbox,
                "Command-W closed both remaining panes")
        await closeWithKeyboard(tools.window!)
        require(tools.desk.current.id == sourceTab, "Closing Inbox removed the previous tab")
        tools.snapshot()
        try workspaces.save(tools.desk, as: "Exercise Tools")
        let restoredTools = openWorkspace(try workspaces.load("Exercise Tools"))
        require(restoredTools.desk.current.kind == .sources
                && restoredTools.desk.tabs.contains { $0.kind == .reader && $0.objectID == secondNote && $0.follow == nil }
                && restoredTools.desk.tabs.contains { $0.kind == .sources && $0.objectID == firstNote },
                "Named layout did not restore the sources and frozen reader")
        restoredTools.close()
        tools.desk.select(follower)
        tools.render()
        dispatch(.editNote, in: tools)
        require(tools.desk.current.kind == .editor && tools.desk.current.document == secondNote
                && tools.desk.tabs.contains { $0.id == follower && $0.kind == .reader },
                "Open in Editor did not open a separate live note tab")
        guard let revision = try await library.history(secondNote).items.first else {
            Self.failWorkspaceCheck("expected a saved revision for the second note")
        }
        tools.desk.present(.reader, target: revision)
        tools.render()
        let revisionTab = tools.desk.current.id
        dispatch(.editNote, in: tools)
        require(tools.desk.current.id == revisionTab, "Open in Editor accepted a saved revision")
        tools.close()
        require(windows.count == 1, "Closing the tool exercise windows did not leave the original")
        func closeWithKeyboard(_ target: NSWindow) async {
            guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command,
                    timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: target.windowNumber,
                    context: nil, characters: "w", charactersIgnoringModifiers: "w", isARepeat: false, keyCode: 13),
                  NSApp.mainMenu?.performKeyEquivalent(with: event) == true else {
                Self.failWorkspaceCheck("Command-W was not handled")
            }
            // AppKit releases pending text-view callbacks on the next run-loop turn.
            await withCheckedContinuation { done in RunLoop.main.perform { done.resume() } }
        }
        dispatch(.newWindow, in: workspace)
        require(windows.count == 2, "Expected two windows")
        await closeWithKeyboard(windows[1].window!)
        require(windows.count == 1 && windows.first === workspace, "Command-W closed the wrong window")
        workspace.desk.add(Tab(document: secondNote))
        workspace.render()
        await closeWithKeyboard(window)
        require(workspace.desk.current.id == original, "Closing a different note lost the original tab")
        dispatch(.newTab, in: workspace)
        let duplicate = workspace.desk.current.id
        require(duplicate != original && workspace.desk.tabs.map(\.id) == [original, duplicate],
                "New Tab did not select a distinct duplicate")
        await closeWithKeyboard(window)
        require(workspace.desk.tabs.map(\.id) == [original], "Close Tab did not remove the duplicate")
        dispatch(.reopen, in: workspace)
        require(workspace.desk.tabs.map(\.id) == [original, duplicate] && workspace.desk.current.id == duplicate,
                "Reopen did not restore the closed tab and selection")
        dispatch(.splitRight, in: workspace)
        dispatch(.splitBelow, in: workspace)
        dispatch(.nextPane, in: workspace)
        require(workspace.desk.current.id == duplicate, "Next Pane did not wrap to the first pane")
        dispatch(.grow, in: workspace)
        dispatch(.newTab, in: workspace)
        let moved = workspace.desk.current.id
        dispatch(.pinTab, in: workspace)
        await closeWithKeyboard(window)
        require(workspace.desk.current.id == moved && workspace.desk.current.pinned, "Command-W closed a pinned tab")
        dispatch(.moveWindow, in: workspace)
        require(windows.count == 2 && windows.last?.desk.current.id == moved
                && !workspace.desk.tabs.contains { $0.id == moved }, "Move Tab did not transfer the selected tab")
    }

    private func verifyWorkspace() {
        guard windows.count == 2 else { Self.failWorkspaceCheck("expected two windows") }
        let first = windows[0].desk
        let second = windows[1].desk
        guard case let .split(_, vertical, ratio, left, right) = first.layout,
              case let .pane(leftID, leftTabs, leftSelection) = left,
              case let .split(_, belowVertical, belowRatio, top, bottom) = right,
              case let .pane(_, topTabs, topSelection) = top,
              case let .pane(_, bottomTabs, bottomSelection) = bottom,
              case let .pane(secondID, movedTabs, movedSelection) = second.layout else {
            Self.failWorkspaceCheck("expected right and below splits plus a detached tab window")
        }
        require(vertical && !belowVertical && abs(ratio - 0.58) < 0.01 && abs(belowRatio - 0.5) < 0.01,
                "split directions or proportions are wrong")
        require(first.groups.count == 2 && leftTabs.count == 1 && topTabs.count == 1 && bottomTabs.count == 1 && movedTabs.count == 1,
                "tab counts in the two-window arrangement are wrong")
        require(first.active == leftID && leftSelection == leftTabs[0].id
                && topSelection == topTabs[0].id && bottomSelection == bottomTabs[0].id
                && second.active == secondID && movedSelection == movedTabs[0].id && front === windows[1],
                "focused window, panes or selected tabs are wrong")
        let tabs = first.tabs + second.tabs
        require(Set(tabs.map(\.id)).count == 5 && Set(tabs.map(\.document)).count == 1,
                "expected five distinct tabs for the same note")
        require(!first.sidebarVisible && second.current.pinned, "Sidebar preference or moved pin was lost")
    }

    private func readLayout() throws -> ([Desk], String?) {
        let data: Data
        do {
            data = try Data(contentsOf: layoutURL)
        } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
            return ([], nil)
        }
        do {
            return (try JSONDecoder().decode([Desk].self, from: data), nil)
        } catch {
            let backup = root.appendingPathComponent("workspace-damaged-\(UUID().uuidString).json")
            try FileManager.default.moveItem(at: layoutURL, to: backup)
            return ([], "Unreadable arrangement preserved as \(backup.lastPathComponent)")
        }
    }

    private func restore(_ saved: [Desk], fallback: String, available: Set<String>) -> [Desk] {
        var desks = saved
        var usedIDs = Set(windows.flatMap { $0.desk.tabs.map(\.id) } + closed.flatMap(\.panes).map(\.id))
        var replaced = false
        func repair(_ layout: Layout, panes: inout [UUID]) -> Layout {
            switch layout {
            case let .pane(id, tabs, selected):
                panes.append(id)
                var selectedID: UUID?
                var repaired = tabs.map { tab in
                    var result = tab
                    result.pruneHistory { !available.contains($0) }
                    if !available.contains(tab.document) {
                        if tab.kind == .editor {
                            replaced = true
                            result = Tab(document: fallback)
                            result.id = tab.id
                            result.pinned = tab.pinned
                        } else {
                            // Tool subjects and search selections are independent of the editor fallback.
                            result.document = fallback
                        }
                    }
                    while !usedIDs.insert(result.id).inserted { result.id = UUID() }
                    if tab.id == selected, selectedID == nil { selectedID = result.id }
                    return result
                }
                if repaired.isEmpty { repaired = [Tab(document: fallback)] }
                return .pane(id: id, tabs: repaired, selected: selectedID ?? repaired[0].id)
            case let .split(id, vertical, ratio, first, second):
                let left = repair(first, panes: &panes)
                let right = repair(second, panes: &panes)
                return .split(id: id, vertical: vertical, ratio: min(0.85, max(0.15, ratio)), first: left, second: right)
            }
        }
        for index in desks.indices {
            for i in desks[index].groups.indices {
                var panes: [UUID] = []
                var group = desks[index].groups[i]
                group.layout = repair(group.layout, panes: &panes)
                if !panes.contains(group.active), let first = panes.first { group.active = first }
                desks[index].groups[i] = group
            }
        }
        if replaced, sessionStatus.isEmpty || sessionStatus == "Ready" {
            status("Missing notes replaced with the starting note")
        }
        return desks.isEmpty ? [Desk(document: fallback)] : desks
    }

    @discardableResult
    private func openWorkspace(_ saved: Desk) -> WorkspaceWindow {
        // A workspace window exists only after the library has loaded a starting note.
        let ids = sessions.ids
        return open(restore([saved], fallback: ids[0], available: Set(ids))[0])
    }

    @discardableResult
    private func open(_ desk: Desk) -> WorkspaceWindow {
        let path = root.appendingPathComponent("library").path
        let workspace = WorkspaceWindow(desk: desk, sessions: sessions) { [weak self, sessions] paneID in
            NSHostingView(rootView: InboxView(root: path, sessions: sessions) { [weak self] id in
                guard let self, let owner = self.windows.first(where: { $0.desk.tabs.contains { $0.id == paneID } }) else { return }
                self.windows.forEach { $0.refreshSidebar() }
                self.openNote(id, newTab: true, in: owner)
            })
        }
        workspace.onAction = { [weak self, weak workspace] action in
            if let workspace { self?.dispatch(action, in: workspace) }
        }
        workspace.onOpen = { [weak self, weak workspace] id, newTab in
            if let workspace { self?.openNote(id, newTab: newTab, in: workspace) }
        }
        workspace.onDelete = { [weak self, weak workspace] id in
            if let workspace { self?.confirmTrash(id, in: workspace) }
        }
        workspace.onCloseTab = { [weak self, weak workspace] id in
            if let workspace { self?.closeTab(id, in: workspace) }
        }
        workspace.canClose = { [weak self, weak workspace] in
            guard let self, !self.isQuitting else { return false }
            guard self.windows.count > 1 else {
                workspace?.status("Use Quit to save and close the last workspace window")
                return false
            }
            return true
        }
        workspace.onClose = { [weak self, weak workspace] in
            self?.windows.removeAll { $0 === workspace }
        }
        windows.append(workspace)
        if workspaceCheck == nil {
            workspace.showWindow(nil)
            workspace.window?.makeKeyAndOrderFront(nil)
        } else if workspaceCheck == .exercise && windows.count == 1 {
            // The menu check needs an ordered-in owner, but it needn't be key.
            workspace.window?.orderBack(nil)
        }
        workspace.performAction(.vim)
        if !sessionStatus.isEmpty { workspace.status(sessionStatus) }
        return workspace
    }

    private func persistLayout() throws {
        let active = front
        var desks = windows.compactMap { workspace -> Desk? in
            workspace.snapshot()
            return workspace === active ? nil : workspace.desk
        }
        if let active { desks.append(active.desk) }
        try JSONEncoder().encode(desks).write(to: layoutURL, options: .atomic)
    }

    private func status(_ text: String) {
        sessionStatus = text
        windows.forEach { $0.status(text) }
    }

    private func openNote(_ id: String, newTab: Bool, in workspace: WorkspaceWindow) {
        guard !isQuitting, windows.contains(where: { $0 === workspace }) else { return }
        guard sessions.ids.contains(id) else {
            workspace.status("This note is no longer available")
            return
        }
        workspace.snapshot()
        if newTab || ![.editor, .inbox].contains(workspace.desk.current.kind) { workspace.desk.add(Tab(document: id)) }
        else { workspace.desk.navigate(id) }
        workspace.render()
    }

    private func subject(of tab: Tab) -> Hit? {
        if tab.kind != .editor { return tab.target }
        guard sessions.ids.contains(tab.document) else { return nil }
        return Hit(id: tab.document, title: sessions.title(tab.document), kind: "note", detail: "")
    }

    private func liveNote(of tab: Tab) -> String? {
        guard tab.kind == .editor || tab.kind == .reader || tab.kind == .search,
              let hit = subject(of: tab), hit.kind == "note", hit.revision == nil,
              sessions.ids.contains(hit.id) else { return nil }
        return hit.id
    }

    private func rename(_ id: String, in workspace: WorkspaceWindow) {
        guard let window = workspace.window else { return }
        guard !isRenaming else {
            workspace.status("Finish the current rename first")
            return
        }
        isRenaming = true
        let oldTitle = sessions.title(id)
        let field = NSTextField(string: oldTitle)
        field.frame.size.width = 280
        field.setAccessibilityLabel("Note title")
        let alert = NSAlert()
        alert.messageText = "Rename Note"
        alert.informativeText = "Enter a new title for “\(oldTitle)”."
        alert.accessoryView = field
        alert.addButton(withTitle: "Rename")
        alert.addButton(withTitle: "Cancel")
        alert.layout()
        alert.window.initialFirstResponder = field
        alert.beginSheetModal(for: window) { [weak self, weak workspace] response in
            guard let self else { return }
            guard response == .alertFirstButtonReturn else {
                self.isRenaming = false
                return
            }
            let title = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !title.isEmpty, title != oldTitle else {
                self.isRenaming = false
                if title.isEmpty { workspace?.status("A note title cannot be empty") }
                return
            }
            Task {
                defer { self.isRenaming = false }
                do {
                    try await self.sessions.rename(id, to: title)
                    self.windows.forEach { $0.refreshTitles() }
                } catch {
                    self.status("Couldn’t rename note: \(error.localizedDescription)")
                }
            }
        }
        field.selectText(nil)
    }

    private func confirmTrash(_ id: String, in workspace: WorkspaceWindow) {
        guard !deleting, sessions.ids.contains(id), let window = workspace.window else { return }
        let alert = NSAlert()
        alert.messageText = "Move “\(sessions.title(id))” to Trash?"
        alert.informativeText = "This closes the note in every workspace window."
        alert.addButton(withTitle: "Move to Trash").hasDestructiveAction = true
        alert.addButton(withTitle: "Cancel").keyEquivalent = "\u{1b}"
        deleting = true
        alert.beginSheetModal(for: window) { [weak self] response in
            guard let self else { return }
            Task { @MainActor in
                defer { self.deleting = false }
                guard response == .alertFirstButtonReturn, !self.isQuitting else { return }
                do {
                    self.windows.forEach { $0.snapshot() }
                    try await self.sessions.trash(id)
                    self.closed.removeAll { $0.panes.contains { $0.document == id || $0.objectID == id } }
                    for owner in self.windows {
                        owner.desk.forget(id, fallback: self.sessions.ids[0])
                        owner.render()
                    }
                } catch { workspace.status("Couldn’t delete note: \(error.localizedDescription)") }
            }
        }
    }

    private func closeTab(_ id: UUID, in workspace: WorkspaceWindow) {
        guard let tab = workspace.desk.tabs.first(where: { $0.id == id }) else { return }
        guard !tab.pinned else { workspace.status("Unpin the tab before closing it"); return }
        workspace.snapshot()
        if let removed = workspace.desk.takeGroup(id) {
            closed.append(removed)
            workspace.render()
        } else if windows.count > 1 {
            closed.append(workspace.desk.groups[0])
            workspace.close()
        } else {
            workspace.status("The last tab stays open")
        }
    }

    private func dispatch(_ action: Action, in target: WorkspaceWindow? = nil) {
        guard !isQuitting, let workspace = target ?? front else { return }
        if searchPopup.isVisible {
            searchPopup.dismiss()
            if action == .closeTab || action == .librarySearch { return }
        }
        if workspace.desk.current.kind == .inbox {
            switch action {
            case .undo: NSApp.keyWindow?.firstResponder?.undoManager?.undo(); return
            case .redo: NSApp.keyWindow?.firstResponder?.undoManager?.redo(); return
            case .refreshPane: NotificationCenter.default.post(name: .refreshInbox, object: nil); return
            default: break
            }
        }
        switch action {
        case .paneKeys:
            guard let window = workspace.window else { return }
            paneKeys.begin(in: window) { [weak self, weak workspace] action in
                if let workspace { self?.dispatch(action, in: workspace) }
            }
        case .palette, .openNote, .quickOpen:
            guard let window = workspace.window else { return }
            commands?.show(in: window, notes: sessions.ids.map { ($0, sessions.title($0)) },
                           notesOnly: action != .palette) { [weak self, weak workspace] id, newTab in
                if let workspace { self?.openNote(id, newTab: newTab, in: workspace) }
            }
        case .settings:
            guard let window = workspace.window else { return }
            Shortcuts.shared.showSettings(in: window) { [weak self] in self?.commands?.install() }
        case .saveWorkspace, .openWorkspace, .deleteWorkspace, .renameWorkspace:
            guard let window = workspace.window else { return }
            if action == .saveWorkspace { workspace.snapshot() }
            workspaces.manage(action, in: window, desk: workspace.desk) { [weak self] desk in
                guard let self, !self.isQuitting else { return }
                self.openWorkspace(desk)
            }
        case .back, .forward:
            guard workspace.desk.current.kind == .editor else {
                workspace.status("Note navigation is available in the editor")
                return
            }
            workspace.snapshot()
            var desk = workspace.desk
            let available = Set(sessions.ids)
            while action == .back ? desk.canGoBack : desk.canGoForward {
                if action == .back { desk.goBack() } else { desk.goForward() }
                guard available.contains(desk.current.document) else { continue }
                workspace.desk = desk
                workspace.render()
                return
            }
            workspace.status(action == .back ? "No previous note available" : "No next note available")
        case .newNote:
            guard !isCreating else { return }
            isCreating = true
            Task {
                defer { isCreating = false }
                do {
                    let id = try await sessions.create()
                    windows.forEach { $0.refreshSidebar() }
                    guard let destination = windows.contains(where: { $0 === workspace }) ? workspace : front else { return }
                    openNote(id, newTab: true, in: destination)
                } catch { status("Couldn’t create note: \(error.localizedDescription)") }
            }
        case .newTab, .newWindow:
            workspace.snapshot()
            var tab = workspace.desk.current
            tab.id = UUID()
            tab.pinned = false
            if action == .newWindow { open(Desk(tab: tab)) }
            else {
                workspace.desk.add(tab)
                workspace.render()
            }
        case .moveWindow:
            workspace.snapshot()
            if let group = workspace.desk.takeGroup(workspace.desk.current.id) {
                workspace.render()
                open(Desk(group: group))
            } else {
                open(Desk(group: workspace.desk.groups[0]))
                workspace.close()
            }
        case .closeTab:
            if case .split = workspace.desk.layout {
                workspace.snapshot()
                _ = workspace.desk.remove()
                workspace.render()
            } else { closeTab(workspace.desk.current.id, in: workspace) }
        case .reopen:
            guard let group = closed.popLast() else { return }
            workspace.snapshot()
            workspace.desk.addGroup(group)
            workspace.render()
        case .inbox:
            workspace.snapshot()
            if let existing = workspace.desk.tabs.first(where: { $0.kind == .inbox }) {
                workspace.desk.select(existing.id)
            } else {
                workspace.desk.present(.inbox)
            }
            workspace.render()
        case .librarySearch:
            guard let window = workspace.window else { return }
            searchPopup.show(in: window, library: library) { [weak self, weak workspace] hit, beside in
                guard let self, let workspace else { return }
                if !beside && hit.kind == "note" && self.sessions.ids.contains(hit.id) {
                    self.openNote(hit.id, newTab: false, in: workspace)
                } else {
                    workspace.snapshot()
                    workspace.desk.present(.reader, target: hit, beside: beside)
                    workspace.render()
                }
            }
        case .collections, .createCollection, .renameCollection, .pinCollection, .deleteCollection,
             .addToCollection, .removeFromCollection:
            guard !isManagingCollections, let window = workspace.window, window.attachedSheet == nil else {
                workspace.status("Finish the current dialog first")
                return
            }
            let tab = workspace.desk.current
            let active = (tab.kind == .reader ? subject(of: tab) : workspace.selectedPreview) ?? subject(of: tab)
            let workflow = CollectionCommands(library: library, window: window, status: { [weak workspace] message in
                workspace?.status(message)
            }, open: { [weak self, weak workspace] hit in
                guard let self, let workspace else { return }
                if hit.kind == "note", self.sessions.ids.contains(hit.id) {
                    self.openNote(hit.id, newTab: true, in: workspace)
                } else {
                    workspace.snapshot()
                    workspace.desk.present(.reader, target: hit)
                    workspace.render()
                }
            })
            isManagingCollections = true
            Task {
                defer { isManagingCollections = false }
                do { try await workflow.run(action, active: active) }
                catch { workspace.status("Collection action failed: \(error.localizedDescription)") }
            }
        case .deleteNote:
            if let id = liveNote(of: workspace.desk.current) { confirmTrash(id, in: workspace) }
        case .reader, .connections, .source, .history, .linkedReader:
            let tab = workspace.desk.current
            if action == .linkedReader && tab.kind == .reader {
                workspace.status("Link a reader from an editor or results pane")
                return
            }
            let hit: Hit?
            if action == .linkedReader && tab.kind != .editor && tab.kind != .search {
                hit = workspace.selectedPreview
            } else {
                hit = subject(of: tab)
            }
            guard let hit else {
                workspace.status("Select an item first")
                return
            }
            if (action == .connections || action == .source) &&
                (hit.kind == "relation" || hit.kind == "predicate") {
                workspace.status("Connections and sources are unavailable for this item")
                return
            }
            let kind: PaneKind
            switch action {
            case .connections: kind = .connections
            case .source: kind = .sources
            case .history: kind = .history
            default: kind = .reader
            }
            workspace.snapshot()
            workspace.desk.present(kind, target: hit, beside: action == .source || action == .linkedReader,
                                   follow: action == .linkedReader)
            if action == .linkedReader { workspace.desk.select(tab.id) }
            workspace.render()
        case .freezeReader:
            let tab = workspace.desk.current
            guard tab.kind == .reader, tab.follow != nil else {
                workspace.status("Select a linked reader to freeze it")
                return
            }
            workspace.snapshot()
            workspace.desk.freeze()
            workspace.render()
            workspace.status("Reader frozen")
        case .renameNote, .editNote:
            guard let id = liveNote(of: workspace.desk.current) else {
                workspace.status("Select a live note; revisions and other items are read-only")
                return
            }
            if action == .renameNote { rename(id, in: workspace) }
            else if workspace.desk.current.kind != .editor { openNote(id, newTab: true, in: workspace) }
        case .focusTool:
            workspace.focusTool()
        case .refreshPane:
            workspace.performAction(.refreshPane)
        case .undo, .redo, .bold, .italic:
            guard workspace.desk.current.kind == .editor else {
                workspace.status("This pane is read-only")
                return
            }
            workspace.performAction(action)
        case .save:
            guard !isSaving else { return }
            isSaving = true
            Task {
                defer { isSaving = false }
                guard await sessions.flush() else { return }
                do { try persistLayout() }
                catch { status("Couldn’t save arrangement: \(error.localizedDescription). Try Save again.") }
            }
        case .vim:
            let defaults = UserDefaults.standard
            defaults.set(!defaults.bool(forKey: "vim"), forKey: "vim")
            windows.forEach { $0.performAction(.vim) }
        default:
            workspace.performAction(action)
        }
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        if quitState == .ready || windows.isEmpty { return .terminateNow }
        guard !isQuitting else { return .terminateCancel }
        guard !isCreating, !isSaving, !isRenaming, !isManagingCollections else {
            let message = "An operation is still in progress. Try Quit again when it finishes."
            if workspaceCheck != nil { Self.failWorkspaceCheck(message) }
            front?.status(message)
            return .terminateCancel
        }
        quitState = .saving
        paneKeys.cancel()
        // Text editing and pane controls can bypass dispatch while the save is suspended.
        let inputMonitor = NSEvent.addLocalMonitorForEvents(matching: [
            .keyDown, .keyUp, .leftMouseDown, .rightMouseDown, .otherMouseDown,
            .scrollWheel, .gesture, .magnify, .swipe, .rotate
        ]) { _ in nil }
        Task {
            var saved = await sessions.flush()
            if saved {
                do { try persistLayout() }
                catch {
                    saved = false
                    status("Couldn’t save arrangement: \(error.localizedDescription). Try Quit again.")
                }
            }
            if let inputMonitor { NSEvent.removeMonitor(inputMonitor) }
            guard saved else {
                quitState = .idle
                if workspaceCheck != nil {
                    Self.failWorkspaceCheck("Quit could not save the workspace: \(sessionStatus)")
                }
                return
            }
            quitState = .ready
            sender.terminate(nil)
        }
        // terminateLater enters a nested run loop that can block this main-actor task.
        return .terminateCancel
    }

    func applicationWillTerminate(_ notification: Notification) {
        if let workspaceCheck {
            guard quitState == .ready else { Self.failWorkspaceCheck("Quit did not save the workspace") }
            print("Phase 0 \(workspaceCheck.rawValue) passed: two windows, five tabs, split layout and focus; Quit saved")
        }
    }
}
