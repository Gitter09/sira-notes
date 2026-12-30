import AppKit

@MainActor
struct CollectionCommands {
    let library: Library
    let window: NSWindow
    let status: (String) -> Void
    let open: (Hit) -> Void

    func run(_ action: Action, active: Hit?) async throws {
        if action == .createCollection {
            if let title = await title("New Collection", button: "Create") {
                let collection = try await library.createCollection(title)
                status("Created “\(collection.title)”")
            }
            return
        }
        let membership = action == .addToCollection || action == .removeFromCollection
        if membership && active == nil {
            status("Select an item first")
            return
        }
        let collections = try await library.collections()
        let available = collections.filter { collection in
            guard membership, let active else { return true }
            return action == .removeFromCollection
                ? collection.members.contains(active.id)
                : collection.id != active.id && !collection.members.contains(active.id)
        }
        guard !available.isEmpty else {
            if collections.isEmpty { status("No collections yet. Use New Collection to create one.") }
            else if action == .removeFromCollection { status("The active item isn’t in a collection") }
            else { status("There are no more collections to add this item to") }
            return
        }
        let title = String(action.binding.title.dropLast())
        let names = available.map { $0.pinned ? "\($0.title) (Pinned)" : $0.title }
        guard let index = await choose(title, label: "Collection", names: names,
                                       message: membership ? active?.title : nil,
                                       button: action == .addToCollection ? "Add" : action == .removeFromCollection ? "Remove" : "Continue") else { return }
        let collection = available[index]
        switch action {
        case .collections:
            let members = try await library.collectionMembers(collection)
            if members.isEmpty {
                status("“\(collection.title)” has no available items")
            } else if let index = await choose(collection.title, label: "Collection member",
                                               names: members.map { "\($0.title) — \($0.kind.capitalized)" }, button: "Open") {
                open(members[index])
            }
        case .renameCollection:
            if let newTitle = await self.title("Rename Collection", value: collection.title, button: "Rename"),
               newTitle != collection.title {
                let renamed = try await library.updateCollection(collection, .rename(newTitle))
                status("Renamed collection to “\(renamed.title)”")
            }
        case .pinCollection:
            let changed = try await library.updateCollection(collection, .pin(!collection.pinned))
            status(changed.pinned ? "Pinned “\(changed.title)”" : "Unpinned “\(changed.title)”")
        case .deleteCollection:
            let confirm = NSAlert()
            confirm.messageText = "Move “\(collection.title)” to Trash?"
            confirm.informativeText = "Items in this collection will stay in your library."
            confirm.addButton(withTitle: "Move to Trash").hasDestructiveAction = true
            if await present(confirm) {
                try await library.trashCollection(collection)
                status("Moved collection to Trash")
            }
        case .addToCollection, .removeFromCollection:
            guard let active else { return }
            let add = action == .addToCollection
            _ = try await library.updateCollection(collection, .membership(active.id, add))
            status(add ? "Added item to “\(collection.title)”" : "Removed item from “\(collection.title)”")
        default: break
        }
    }

    private func choose(_ title: String, label: String, names: [String], message: String? = nil, button: String) async -> Int? {
        let picker = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 300, height: 26), pullsDown: false)
        for name in names {
            picker.menu?.addItem(NSMenuItem(title: name, action: nil, keyEquivalent: ""))
        }
        picker.selectItem(at: 0)
        picker.setAccessibilityLabel(label)
        let alert = NSAlert()
        alert.messageText = title
        if let message { alert.informativeText = message }
        alert.accessoryView = picker
        alert.addButton(withTitle: button)
        guard await present(alert), names.indices.contains(picker.indexOfSelectedItem) else { return nil }
        return picker.indexOfSelectedItem
    }

    private func title(_ prompt: String, value: String = "", button: String) async -> String? {
        let alert = NSAlert()
        alert.messageText = prompt
        let field = NSTextField(string: value)
        field.frame.size.width = 280
        field.setAccessibilityLabel("Collection title")
        alert.accessoryView = field
        alert.addButton(withTitle: button)
        guard await present(alert, focus: field) else { return nil }
        let title = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        if title.isEmpty {
            status("A collection title cannot be empty")
            return nil
        }
        return title
    }

    private func present(_ alert: NSAlert, focus: NSTextField? = nil) async -> Bool {
        alert.addButton(withTitle: "Cancel").keyEquivalent = "\u{1b}"
        alert.layout()
        if let focus { alert.window.initialFirstResponder = focus }
        return await withCheckedContinuation { continuation in
            alert.beginSheetModal(for: window) { response in
                continuation.resume(returning: response == .alertFirstButtonReturn)
            }
            focus?.selectText(nil)
        }
    }
}
