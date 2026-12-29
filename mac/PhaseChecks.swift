import AppKit

@MainActor
func phaseOneChecks(root: URL) throws {
    func expect(_ condition: Bool, _ message: String) throws {
        guard condition else { throw CheckFailure(message: message) }
    }

    func rejects(_ message: String, _ attempt: () throws -> Void) throws {
        do { try attempt() } catch { return }
        throw CheckFailure(message: message)
    }

    let firstPosition = NSRange(location: 5, length: 2)
    let secondPosition = NSRange(location: 18, length: 3)
    var desk = Desk(document: "first")
    let initialID = desk.current.id
    desk.position(initialID, firstPosition, 48)
    desk.navigate("second")
    try expect(desk.current.document == "second" && desk.current.id != initialID && desk.canGoBack && !desk.canGoForward,
               "Navigating did not open the target under a fresh editor identity")
    desk.position(desk.current.id, secondPosition, 96)
    desk.goBack()
    try expect(desk.current.document == "first" && desk.current.selection == firstPosition && desk.current.scroll == 48 &&
               !desk.canGoBack && desk.canGoForward, "Going back did not restore the previous entry and its position")
    desk.goForward()
    try expect(desk.current.document == "second" && desk.current.selection == secondPosition && desk.current.scroll == 96,
               "Going forward did not restore the next entry and its position")

    let primaryID = desk.current.id
    let isolated = Tab(document: "isolated")
    desk.add(isolated)
    desk.select(isolated.id)
    try expect(!desk.canGoBack && !desk.canGoForward, "A new tab inherited another tab's history")
    desk.navigate("isolated-next")
    let isolatedNextID = desk.current.id
    desk.select(primaryID)
    desk.goBack()
    desk.navigate("branch")
    try expect(desk.current.document == "branch" && desk.canGoBack && !desk.canGoForward,
               "Navigating from an earlier entry did not discard the forward branch")
    desk.togglePin()
    let branchID = desk.current.id
    desk.select(isolatedNextID)
    desk.goBack()
    try expect(desk.current.document == "isolated" && desk.canGoForward && !desk.current.pinned,
               "Branching or pinning one tab changed another tab")
    let isolatedID = desk.current.id
    desk.moveTab(-1)
    try expect(desk.tabs.map(\.id) == [isolatedID, branchID] && desk.current.id == isolatedID,
               "Reordering did not move the selected tab without changing selection")
    desk.select(branchID)
    try expect(desk.current.pinned, "Reordering lost another tab's pin")
    desk.sidebarVisible = false

    var decoded = try JSONDecoder().decode(Desk.self, from: JSONEncoder().encode(desk))
    try expect(!decoded.sidebarVisible && decoded.current.pinned && decoded.tabs.map(\.id) == [isolatedID, branchID] &&
               decoded.current.document == "branch" && !decoded.canGoForward,
               "Persisted layout lost the sidebar, pin, order, selection or branch")
    decoded.goBack()
    try expect(decoded.current.document == "first" && decoded.current.selection == firstPosition && decoded.current.scroll == 48,
               "Persisted history lost the previous position")
    decoded.goForward()
    try expect(decoded.current.document == "branch", "Persisted history could not go forward")
    decoded.select(isolatedID)
    decoded.goForward()
    try expect(decoded.current.document == "isolated-next", "Persisted layout lost another tab's forward history")

    let pane = UUID(), tab = UUID()
    let legacy = """
    {"active":"\(pane)","frame":"","layout":{"pane":{"id":"\(pane)","selected":"\(tab)","tabs":[
    {"id":"\(tab)","document":"legacy","scroll":72,"selectionLocation":11,"selectionLength":4}]}}}
    """
    let migrated = try JSONDecoder().decode(Desk.self, from: Data(legacy.utf8))
    try expect(migrated.active == pane && migrated.current.id == tab && migrated.current.document == "legacy" &&
               migrated.current.scroll == 72 && migrated.current.selection == NSRange(location: 11, length: 4) &&
               migrated.sidebarVisible && !migrated.current.pinned && !migrated.canGoBack && !migrated.canGoForward,
               "Phase 0 layout did not preserve its position and acquire Phase 1 defaults")

    let workspaces = Workspaces(root: root)
    try workspaces.save(desk, as: "Reading")
    try workspaces.save(migrated, as: "Writing")
    try rejects("Saving a duplicate workspace replaced the original") { try workspaces.save(migrated, as: "reading") }
    try rejects("Renaming to an occupied name replaced its workspace") { try workspaces.rename("Reading", to: "writing") }
    try workspaces.rename("Reading", to: "Reference")
    let restored = try Workspaces(root: root).load("Reference")
    let writing = try workspaces.load("Writing")
    let names = try workspaces.names
    try expect(Set(names) == ["Reference", "Writing"] && writing.current.document == "legacy" &&
               restored.active == desk.active && restored.current.document == "branch" && restored.current.pinned &&
               !restored.sidebarVisible && restored.canGoBack && restored.tabs.map(\.id) == desk.tabs.map(\.id),
               "Named workspaces did not preserve both snapshots across a rename and collisions")
    try rejects("Renamed workspace still loads under its old name") { _ = try workspaces.load("Reading") }
    try workspaces.delete("Reference")
    try rejects("Deleted workspace still loads") { _ = try workspaces.load("Reference") }
    try expect(try workspaces.names == ["Writing"], "Deleting a workspace did not preserve the other snapshot")

    let suite = "Sira.checks.\(UUID().uuidString)"
    guard let defaults = UserDefaults(suiteName: suite) else {
        throw CheckFailure(message: "Could not create isolated shortcut preferences")
    }
    defer { defaults.removePersistentDomain(forName: suite) }
    let settings = Shortcuts(defaults: defaults)
    let baseline = settings.binding(.sidebar)
    try settings.set(.sidebar, key: "j", modifiers: [.control, .option])
    try rejects("A built-in app shortcut could be reassigned") { try settings.set(.sidebar, key: "q", modifiers: .command) }
    try rejects("A shortcut already bound to another action could be duplicated") { try settings.set(.sidebar, key: "p", modifiers: .command) }
    let reloaded = Shortcuts(defaults: defaults)
    let remap = reloaded.binding(.sidebar)
    try expect(remap.key == "j" && remap.modifiers == [.control, .option], "Shortcut remap did not survive reload")
    reloaded.reset()
    let reset = Shortcuts(defaults: defaults).binding(.sidebar)
    try expect(reset.key == baseline.key && reset.modifiers == baseline.modifiers, "Reset did not restore the persisted default binding")

    let originalAppearance = NSApp.appearance
    defer { NSApp.appearance = originalAppearance }
    let appearances: [(String, NSAppearance.Name?)] = [("Dark", .darkAqua), ("Light", .aqua), ("System", nil)]
    for (preference, expected) in appearances {
        defaults.set(preference, forKey: "Sira.Appearance")
        reloaded.applyAppearance()
        try expect(NSApp.appearance?.name == expected, "\(preference) preference did not set the application appearance")
    }
}
