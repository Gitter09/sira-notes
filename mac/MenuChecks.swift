import AppKit

private struct MenuCheckFailure: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

@MainActor
func verifyMenuRouting(in window: NSWindow) throws {
    guard let menu = NSApplication.shared.mainMenu else {
        throw MenuCheckFailure(message: "Workspace has no installed main menu")
    }
    func items(in menu: NSMenu) -> [NSMenuItem] {
        menu.items.flatMap { item in
            [item] + (item.submenu.map { items(in: $0) } ?? [])
        }
    }
    let menuItems = items(in: menu)
    for action in Action.allCases {
        let matches = menuItems.filter { $0.representedObject as? String == action.rawValue }
        guard matches.count == 1, let item = matches.first,
              item.target is Commands, item.action != nil,
              item.keyEquivalent.isEmpty == Shortcuts.shared.binding(action).key.isEmpty else {
            throw MenuCheckFailure(message: "Expected one main menu binding for \(action.rawValue)")
        }
    }
    guard let editor = window.firstResponder as? NSTextView, editor.window === window, !editor.isFieldEditor else {
        throw MenuCheckFailure(message: "Workspace editor is not the first responder before Command-K")
    }

    func key(_ characters: String, code: UInt16, modifiers: NSEvent.ModifierFlags = [], in target: NSWindow) throws -> NSEvent {
        guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: modifiers,
                                          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: target.windowNumber,
                                          context: nil, characters: characters, charactersIgnoringModifiers: characters,
                                          isARepeat: false, keyCode: code) else {
            throw MenuCheckFailure(message: "Could not construct key event for key code \(code)")
        }
        return event
    }
    // A panel can be ordered in without becoming key when the app is in the background.
    func orderedPalettes() -> [NSPanel] {
        NSApplication.shared.windows.compactMap { window in
            guard let panel = window as? NSPanel, panel.title == "Command Palette", panel.isVisible else { return nil }
            return panel
        }
    }
    guard orderedPalettes().isEmpty else {
        throw MenuCheckFailure(message: "Command Palette was already ordered in before Command-K")
    }
    guard menu.performKeyEquivalent(with: try key("k", code: 40, modifiers: .command, in: window)) else {
        throw MenuCheckFailure(message: "Installed main menu did not handle Command-K")
    }
    let palettes = orderedPalettes()
    guard palettes.count == 1, let panel = palettes.first else {
        throw MenuCheckFailure(message: "Command-K did not order in exactly one Command Palette panel")
    }

    // Make restoration observable: opening another window need not clear this window's responder.
    guard window.makeFirstResponder(nil), window.firstResponder !== editor else {
        throw MenuCheckFailure(message: "Could not relinquish editor focus before Escape")
    }
    panel.sendEvent(try key("\u{1B}", code: 53, in: panel))
    guard orderedPalettes().isEmpty else {
        throw MenuCheckFailure(message: "Escape did not dismiss the Command Palette panel")
    }
    guard window.firstResponder === editor else {
        throw MenuCheckFailure(message: "Escape did not restore the workspace editor as first responder")
    }
}
