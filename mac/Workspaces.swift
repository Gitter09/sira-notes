import AppKit

@MainActor
final class Workspaces {
    private let file: URL

    init(root: URL) {
        file = root.appendingPathComponent("workspaces.json")
    }

    var names: [String] {
        get throws { try read().keys.sorted { $0.localizedStandardCompare($1) == .orderedAscending } }
    }

    func save(_ desk: Desk, as name: String) throws {
        var layouts = try read()
        let name = try Self.trimmed(name)
        if let match = Self.existing(name, in: layouts) { throw Failure.duplicate(match) }
        layouts[name] = desk
        try write(layouts)
    }

    func load(_ name: String) throws -> Desk {
        let layouts = try read()
        let key = try Self.key(name, in: layouts)
        return layouts[key]!
    }

    func rename(_ name: String, to newName: String) throws {
        var layouts = try read()
        let key = try Self.key(name, in: layouts)
        let newName = try Self.trimmed(newName)
        if key == newName { return }
        if let match = Self.existing(newName, in: layouts), match != key { throw Failure.duplicate(newName) }
        layouts[newName] = layouts.removeValue(forKey: key)
        try write(layouts)
    }

    func delete(_ name: String) throws {
        var layouts = try read()
        let key = try Self.key(name, in: layouts)
        layouts.removeValue(forKey: key)
        try write(layouts)
    }

    private func read() throws -> [String: Desk] {
        let data: Data
        do { data = try Data(contentsOf: file) }
        catch let error as CocoaError where error.code == .fileReadNoSuchFile { return [:] }
        return try JSONDecoder().decode([String: Desk].self, from: data)
    }

    private func write(_ layouts: [String: Desk]) throws {
        let data = try JSONEncoder().encode(layouts)
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try data.write(to: file, options: .atomic)
    }

    private static func trimmed(_ name: String) throws -> String {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { throw Failure.empty }
        return name
    }

    private static func existing(_ name: String, in layouts: [String: Desk]) -> String? {
        layouts.keys.first { $0.caseInsensitiveCompare(name) == .orderedSame }
    }

    private static func key(_ name: String, in layouts: [String: Desk]) throws -> String {
        let name = try trimmed(name)
        guard let key = existing(name, in: layouts) else { throw Failure.missing(name) }
        return key
    }

    func manage(_ action: Action, in window: NSWindow, desk: Desk, open: @escaping (Desk) -> Void) {
        guard window.attachedSheet == nil else { return }
        switch action {
        case .saveWorkspace:
            name(in: window, title: "Save Workspace", button: "Save") { proposed in
                do { try self.save(desk, as: proposed) }
                catch Failure.duplicate(let existing) {
                    self.prompt(in: window, title: "Replace “\(existing)”?", button: "Replace",
                                detail: "This replaces the saved layout with the current window.", destructive: true) {
                        var layouts = try self.read()
                        guard layouts[existing] != nil else { throw Failure.missing(existing) }
                        layouts[existing] = desk
                        try self.write(layouts)
                    }
                }
            }
        case .openWorkspace:
            select(in: window, title: "Open Workspace", button: "Open") { open(try self.load($0)) }
        case .renameWorkspace:
            select(in: window, title: "Rename Workspace", button: "Continue") { selected in
                self.name(in: window, title: "Rename Workspace", button: "Rename", initial: selected) {
                    try self.rename(selected, to: $0)
                }
            }
        case .deleteWorkspace:
            select(in: window, title: "Delete Workspace", button: "Continue") { selected in
                self.prompt(in: window, title: "Delete “\(selected)”?", button: "Delete",
                            detail: "This removes the saved layout, not its notes.", destructive: true) {
                    try self.delete(selected)
                }
            }
        default: break
        }
    }

    private func name(in window: NSWindow, title: String, button: String, initial: String = "",
                      submit: @escaping (String) throws -> Void) {
        let field = NSTextField(string: initial)
        field.placeholderString = "Workspace name"
        field.frame.size.width = 260
        field.setAccessibilityLabel("Workspace name")
        prompt(in: window, title: title, button: button, accessory: field) { try submit(field.stringValue) }
    }

    private func select(in window: NSWindow, title: String, button: String, submit: @escaping (String) throws -> Void) {
        do {
            let names = try names
            guard !names.isEmpty else { throw Failure.noWorkspaces }
            let list = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 260, height: 26), pullsDown: false)
            list.setAccessibilityLabel("Saved workspace")
            list.addItems(withTitles: names)
            prompt(in: window, title: title, button: button, accessory: list) {
                if let selected = list.titleOfSelectedItem { try submit(selected) }
            }
        } catch { show(error, in: window) }
    }

    private func prompt(in window: NSWindow, title: String, button: String, accessory: NSView? = nil,
                        detail: String = "", destructive: Bool = false, submit: @escaping () throws -> Void) {
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = detail
        let accept = alert.addButton(withTitle: button)
        let cancel = alert.addButton(withTitle: "Cancel")
        alert.accessoryView = accessory
        if destructive {
            alert.alertStyle = .warning
            accept.hasDestructiveAction = true
            accept.keyEquivalent = ""
            alert.window.defaultButtonCell = cancel.cell as? NSButtonCell
            alert.window.initialFirstResponder = cancel
        } else if let accessory {
            alert.window.initialFirstResponder = accessory
        }
        alert.beginSheetModal(for: window) { response in
            guard response == .alertFirstButtonReturn else { return }
            do { try submit() }
            catch { self.show(error, in: window) }
        }
    }

    private func show(_ error: Error, in window: NSWindow) {
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = "Workspace Action Unavailable"
        alert.informativeText = error.localizedDescription
        alert.beginSheetModal(for: window, completionHandler: nil)
    }

    private enum Failure: LocalizedError {
        case empty, noWorkspaces, duplicate(String), missing(String)

        var errorDescription: String? {
            switch self {
            case .empty: "Enter a workspace name."
            case .noWorkspaces: "No saved workspaces. Use Save Workspace to save the current layout."
            case .duplicate(let name): "A workspace named “\(name)” already exists. Choose a different name."
            case .missing(let name): "The workspace “\(name)” no longer exists."
            }
        }
    }
}
