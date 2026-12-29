import AppKit

@MainActor
final class PaneKeys: NSObject {
    private static let modifiers: NSEvent.ModifierFlags = [.command, .control, .option, .shift, .function]
    private weak var owner: NSWindow?
    private var hud: NSView?
    private var monitor: Any?
    private var timeout: Task<Void, Never>?

    static func action(for event: NSEvent) -> Action? {
        guard event.type == .keyDown, !event.isARepeat else { return nil }
        let modifiers = event.modifierFlags.intersection(Self.modifiers)
        // On layouts such as US English, producing a literal plus requires Shift.
        if event.characters == "+", modifiers.isEmpty || modifiers == .shift { return .grow }
        if modifiers == .shift && event.characters == "V" { return .splitLeft }
        if modifiers == .shift && event.characters == "S" { return .splitAbove }
        guard modifiers.isEmpty else { return nil }
        switch event.characters {
        case "t": return .newTab
        case "h": return .previousPane
        case "l": return .nextPane
        case "v": return .splitRight
        case "s": return .splitBelow
        case "z": return .focusPane
        case "x": return .closeTab
        case "-": return .shrink
        default: return nil
        }
    }

    func begin(in window: NSWindow, dispatch: @escaping (Action) -> Void) {
        cancel()
        guard window.isKeyWindow, window.attachedSheet == nil,
              (window.firstResponder as? NSTextInputClient)?.hasMarkedText() != true,
              let content = window.contentView else { return }
        if let event = NSApp.currentEvent, event.type == .keyDown, event.isARepeat { return }

        let hud = Self.makeHUD()
        let anchor = (window.windowController as? WorkspaceWindow)?.paneCommandsAnchor ?? content
        content.addSubview(hud, positioned: .above, relativeTo: nil)
        NSLayoutConstraint.activate([
            hud.topAnchor.constraint(equalTo: anchor.topAnchor),
            hud.trailingAnchor.constraint(equalTo: anchor.trailingAnchor)
        ])
        self.hud = hud
        owner = window

        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(windowChanged(_:)), name: NSWindow.didResignKeyNotification, object: window)
        center.addObserver(self, selector: #selector(windowChanged(_:)), name: NSWindow.willCloseNotification, object: window)
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] event in
            guard let self else { return event }
            let owner = self.owner
            self.cancel()
            guard let owner, event.window === owner, owner.isKeyWindow, event.type == .keyDown,
                  (owner.firstResponder as? NSTextInputClient)?.hasMarkedText() != true else { return event }
            if event.keyCode == 53, event.modifierFlags.intersection(Self.modifiers).isEmpty { return nil }
            guard let action = Self.action(for: event) else { return event }
            dispatch(action)
            return nil
        }
        timeout = Task { [weak self] in
            try? await Task.sleep(for: .seconds(5))
            guard !Task.isCancelled else { return }
            self?.cancel()
        }
        NSAccessibility.post(element: window, notification: .announcementRequested, userInfo: [
            .announcement: "Pane keys. H previous, L next, V right, Shift V left, S below, Shift S above, X close pane, Z focus, plus grow, minus shrink, Escape cancel.",
            .priority: NSAccessibilityPriorityLevel.high.rawValue
        ])
    }

    @objc private func windowChanged(_ notification: Notification) { cancel() }

    func cancel() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        timeout?.cancel()
        timeout = nil
        NotificationCenter.default.removeObserver(self)
        hud?.removeFromSuperview()
        hud = nil
        owner = nil
    }

    private static func makeHUD() -> NSView {
        let title = NSTextField(labelWithString: "Pane Keys")
        title.font = .systemFont(ofSize: 13, weight: .semibold)
        title.textColor = WorkspaceColors.ink
        func command(_ key: String, _ name: String) -> [NSView] {
            let shortcut = NSTextField(labelWithString: key)
            shortcut.font = .monospacedSystemFont(ofSize: 11, weight: .medium)
            shortcut.textColor = WorkspaceColors.ink
            let label = NSTextField(labelWithString: name)
            label.font = .systemFont(ofSize: 11)
            label.textColor = WorkspaceColors.ink
            return [shortcut, label]
        }
        let rows = [
            command("h", "Previous pane") + command("l", "Next pane"),
            command("⇧V", "Split left") + command("v", "Split right"),
            command("⇧S", "Split above") + command("s", "Split below"),
            command("x", "Close") + command("t", "New tab"),
            command("z", "Toggle focus") + command("Esc", "Cancel"),
            command("+", "Grow") + command("−", "Shrink")
        ]
        let grid = NSGridView(views: rows)
        for index in 0..<2 {
            let width = rows.flatMap { [$0[index], $0[index + 2]] }.map(\.fittingSize.width).max() ?? 0
            grid.column(at: index).width = ceil(width)
            grid.column(at: index + 2).width = ceil(width)
        }
        grid.columnSpacing = 8
        grid.column(at: 2).leadingPadding = 16
        grid.rowSpacing = 4
        grid.rowAlignment = .firstBaseline
        let stack = NSStackView(views: [title, grid])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        let hud = NSView()
        let background = NSBox()
        background.boxType = .custom
        background.cornerRadius = 8
        background.borderWidth = 1
        background.borderColor = WorkspaceColors.line
        background.fillColor = WorkspaceColors.chrome
        background.contentViewMargins = .zero
        background.contentView = hud
        hud.addSubview(stack)
        stack.translatesAutoresizingMaskIntoConstraints = false
        background.translatesAutoresizingMaskIntoConstraints = false
        let size = stack.fittingSize
        NSLayoutConstraint.activate([
            background.widthAnchor.constraint(equalToConstant: ceil(size.width) + 26),
            background.heightAnchor.constraint(equalToConstant: ceil(size.height) + 26),
            stack.topAnchor.constraint(equalTo: hud.topAnchor, constant: 12),
            stack.leadingAnchor.constraint(equalTo: hud.leadingAnchor, constant: 12),
            stack.trailingAnchor.constraint(equalTo: hud.trailingAnchor, constant: -12),
            stack.bottomAnchor.constraint(equalTo: hud.bottomAnchor, constant: -12)
        ])
        return background
    }
}
