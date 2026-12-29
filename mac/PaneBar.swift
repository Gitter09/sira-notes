import AppKit

@MainActor
final class PaneBar: NSView {
    var onSelect: ((UUID) -> Void)?
    var onCloseTab: ((UUID) -> Void)?
    var onAction: ((Action) -> Void)?

    fileprivate struct Pane: Equatable {
        let id: UUID
        let title: String
        let kind: PaneKind
        let pinned: Bool
        let position: String

        var kindName: String { kind.rawValue.capitalized }
        var label: String { title.isEmpty ? kindName : title }
        var symbol: String {
            switch kind {
            case .editor: "square.and.pencil"
            case .reader: "book"
            case .search: "magnifyingglass"
            case .connections: "link"
            case .sources: "quote.opening"
            case .history: "clock"
            case .inbox: "tray"
            }
        }
    }

    private var groups: [[Pane]] = []
    private var selected: UUID?
    private var tabs: [PaneStripButton] = []
    private var overflow = NSButton()
    private var picker: NSPanel?
    private var hoverTask: Task<Void, Never>?

    init() {
        super.init(frame: NSRect(x: 0, y: 0, width: 0, height: 30))
        overflow = NSButton(image: NSImage(systemSymbolName: "ellipsis", accessibilityDescription: "More Tabs") ?? NSImage(size: .zero),
                            target: self, action: #selector(showOverflow))
        overflow.isBordered = false
        overflow.toolTip = "More Tabs"
        overflow.setAccessibilityLabel("More Tabs")
        overflow.isHidden = true
        addSubview(overflow)
    }

    required init?(coder: NSCoder) { nil }

    override var intrinsicContentSize: NSSize {
        NSSize(width: NSView.noIntrinsicMetric, height: 30)
    }

    func update(groups: [[Tab]], selected: UUID, positions: [UUID: String], title: (Tab) -> String) {
        let next = groups.filter { !$0.isEmpty }.map { group in
            group.map { Pane(id: $0.id, title: title($0), kind: $0.kind, pinned: $0.pinned, position: positions[$0.id] ?? "") }
        }
        guard next != self.groups || selected != self.selected else { return }
        dismissPicker()
        hoverTask?.cancel()
        self.selected = selected
        self.groups = next
        tabs.forEach { $0.removeFromSuperview() }
        tabs = next.map { group in
            let pane = group[0]
            let tab = PaneStripButton(pane: pane, back: group.dropFirst().first,
                                      selected: next.count > 1 && group.contains { $0.id == selected },
                                      plain: next.count == 1)
            tab.invoke = { [weak self] in self?.choose(pane.id) }
            tab.makeMenu = { [weak self] in self?.contextMenu(group) }
            if !pane.pinned {
                tab.addClose { [weak self] in self?.onCloseTab?(pane.id) }
            }
            if group.count > 1 {
                tab.hoverChanged = { [weak self, weak tab] entered in
                    guard entered, let tab else { return }
                    self?.schedulePicker(group, anchor: tab)
                }
            }
            addSubview(tab, positioned: .below, relativeTo: overflow)
            return tab
        }
        needsLayout = true
        needsDisplay = true
    }

    override func layout() {
        super.layout()
        let width = bounds.width
        let y = (bounds.height - 30) / 2
        let needsOverflow = tabs.count > 1 && CGFloat(tabs.count) * 64 > width
        let reserve = needsOverflow ? min(30, width) : 0
        let count = needsOverflow ? Int((width - reserve) / 64) : tabs.count
        let active = groups.firstIndex { group in group.contains { $0.id == selected } } ?? 0
        let start = min(max(0, active - count + 1), tabs.count - count)
        let segment = count > 0 ? (width - reserve) / CGFloat(count) : 0
        for (index, tab) in tabs.enumerated() {
            tab.isHidden = !(start..<(start + count)).contains(index)
            if !tab.isHidden {
                tab.frame = NSRect(x: CGFloat(index - start) * segment, y: y, width: segment, height: 30)
            }
        }
        overflow.isHidden = !needsOverflow
        overflow.frame = NSRect(x: width - reserve, y: y, width: reserve, height: 30)
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        guard tabs.count > 1 else { return }
        let track = NSRect(x: 0, y: (bounds.height - 30) / 2, width: bounds.width, height: 30)
        WorkspaceColors.hover.setFill()
        NSBezierPath(roundedRect: track, xRadius: 15, yRadius: 15).fill()
        var previous: PaneStripButton?
        for tab in tabs where !tab.isHidden {
            if let previous, !previous.chosen, !tab.chosen {
                NSColor.separatorColor.setFill()
                NSRect(x: tab.frame.minX - 0.5, y: track.midY - 6, width: 1, height: 12).fill()
            }
            previous = tab
        }
    }

    private func choose(_ id: UUID) {
        hoverTask?.cancel()
        dismissPicker()
        onSelect?(id)
    }

    private func schedulePicker(_ group: [Pane], anchor: PaneStripButton) {
        hoverTask?.cancel()
        dismissPicker()
        hoverTask = Task { [weak self, weak anchor] in
            try? await Task.sleep(for: .milliseconds(350))
            guard !Task.isCancelled, let anchor, anchor.hovered, anchor.window != nil else { return }
            self?.showPicker(group, anchor: anchor)
        }
    }

    private func showPicker(_ group: [Pane], anchor: PaneStripButton) {
        let height = CGFloat(min(group.count, 9) * 30 + 12)
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 260, height: height))
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = group.count > 9
        scroll.autohidesScrollers = true
        let content = NSView(frame: NSRect(x: 0, y: 0, width: 260, height: CGFloat(group.count * 30 + 12)))
        scroll.documentView = content
        for (index, pane) in group.enumerated() {
            let row = PaneStripButton(pane: pane, back: nil, selected: pane.id == group[0].id,
                                      plain: false, pickerRow: true)
            row.frame = NSRect(x: 6, y: CGFloat(6 + (group.count - 1 - index) * 30), width: 248, height: 30)
            row.invoke = { [weak self] in self?.choose(pane.id) }
            row.makeMenu = { [weak self] in self?.contextMenu([pane], fromPicker: true) }
            content.addSubview(row)
        }
        guard let window = anchor.window else { return }
        let rect = window.convertToScreen(anchor.convert(anchor.bounds, to: nil))
        let x = min(rect.minX, window.frame.maxX - 272)
        let frame = NSRect(x: x, y: rect.minY - height - 6, width: 260, height: height)
        let popover = NSPanel(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel],
                              backing: .buffered, defer: false)
        popover.isOpaque = false
        popover.backgroundColor = .clear
        popover.hasShadow = true
        popover.isReleasedWhenClosed = false
        popover.animationBehavior = .none
        let surface = NSView(frame: scroll.frame)
        surface.wantsLayer = true
        surface.layer?.backgroundColor = WorkspaceColors.chrome.cgColor
        surface.layer?.borderColor = WorkspaceColors.line.cgColor
        surface.layer?.borderWidth = 1
        surface.layer?.cornerRadius = 12
        surface.layer?.masksToBounds = true
        surface.addSubview(scroll)
        popover.contentView = surface
        picker = popover
        window.addChildWindow(popover, ordered: .above)
        popover.orderFront(nil)
        scroll.contentView.scroll(to: NSPoint(x: 0, y: content.bounds.height - scroll.contentView.bounds.height))
        scroll.reflectScrolledClipView(scroll.contentView)
        // A brief leave grace period bridges the space between the toolbar and popover windows.
        hoverTask = Task { [weak self, weak popover, weak anchor] in
            let clock = ContinuousClock()
            var lastInside = clock.now
            while !Task.isCancelled, let popover, popover.isVisible {
                let inPicker = popover.frame.contains(NSEvent.mouseLocation)
                if inPicker || anchor?.pointerInside == true {
                    lastInside = clock.now
                } else if clock.now - lastInside > .milliseconds(300) {
                    self?.dismissPicker()
                    return
                }
                try? await Task.sleep(for: .milliseconds(50))
            }
        }
    }

    private func dismissPicker() {
        if let picker {
            picker.parent?.removeChildWindow(picker)
            picker.orderOut(nil)
        }
        picker = nil
    }

    private func menuItem(_ title: String, id: UUID, action: Action? = nil) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: #selector(invokeMenuItem(_:)), keyEquivalent: "")
        item.target = self
        item.representedObject = MenuChoice(id: id, action: action)
        return item
    }

    private struct MenuChoice {
        let id: UUID
        let action: Action?
    }

    private func contextMenu(_ group: [Pane], fromPicker: Bool = false) -> NSMenu {
        if !fromPicker {
            hoverTask?.cancel()
            dismissPicker()
        }
        let pane = group[0]
        let menu = NSMenu()
        if group.count > 1 {
            let choices = NSMenu()
            for member in group {
                let item = menuItem("\(member.label) — \(member.kindName)", id: member.id)
                item.state = member.id == pane.id ? .on : .off
                choices.addItem(item)
            }
            let item = NSMenuItem(title: "Select Pane", action: nil, keyEquivalent: "")
            item.submenu = choices
            menu.addItem(item)
            menu.addItem(.separator())
        }
        var actions: [Action] = [.splitLeft, .splitRight, .splitAbove, .splitBelow, .moveWindow, .pinTab]
        if !pane.pinned {
            actions.append(.closeTab)
        }
        if pane.kind == .editor { actions.append(.deleteNote) }
        for action in actions {
            let title = action == .pinTab && pane.pinned ? "Unpin Tab" : action.binding.title
            menu.addItem(menuItem(title, id: pane.id, action: action))
        }
        return menu
    }

    @objc private func showOverflow() {
        let menu = NSMenu()
        for (index, group) in groups.enumerated() where tabs[index].isHidden {
            let focused = group[0]
            let item = menuItem(focused.label, id: focused.id)
            item.state = group.contains { $0.id == selected } ? .on : .off
            if group.count > 1 {
                item.submenu = NSMenu()
                for pane in group {
                    let choice = menuItem("\(pane.label) — \(pane.kindName)", id: pane.id)
                    choice.state = pane.id == focused.id ? .on : .off
                    item.submenu?.addItem(choice)
                }
            }
            menu.addItem(item)
        }
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: 0), in: overflow)
    }

    @objc private func invokeMenuItem(_ item: NSMenuItem) {
        guard let choice = item.representedObject as? MenuChoice else { return }
        choose(choice.id)
        if let action = choice.action { onAction?(action) }
    }
}

@MainActor
private final class PaneStripButton: NSButton {
    let chosen: Bool
    var invoke: (() -> Void)?
    var hoverChanged: ((Bool) -> Void)?
    var makeMenu: (() -> NSMenu?)?
    private let plain: Bool
    private let text: NSAttributedString
    private let icon: NSImage?
    private let backIcon: NSImage?
    private let pinIcon: NSImage?
    private var tracking: NSTrackingArea?
    private var closeButton: NSButton?
    private var close: (() -> Void)?
    private(set) var hovered = false

    init(pane: PaneBar.Pane, back: PaneBar.Pane?, selected: Bool, plain: Bool, pickerRow: Bool = false) {
        chosen = selected
        self.plain = plain
        let label = pickerRow ? "\(pane.position)  ·  \(pane.label)" : pane.label
        let color = WorkspaceColors.ink
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byTruncatingTail
        text = NSAttributedString(string: label, attributes: [
            .font: NSFont.systemFont(ofSize: 12, weight: selected ? .semibold : .regular),
            .foregroundColor: color, .paragraphStyle: style
        ])
        icon = Self.symbol(pane.symbol, color: color)
        backIcon = back.flatMap { Self.symbol($0.symbol, color: color.withAlphaComponent(0.48)) }
        pinIcon = pane.pinned ? Self.symbol("pin.fill", color: color) : nil
        super.init(frame: .zero)
        title = label
        isBordered = false
        focusRingType = .exterior
        target = self
        action = #selector(pressed)
        toolTip = back == nil ? label : nil
        setAccessibilityLabel("\(pane.label), \(pane.kindName)" + (pane.pinned ? ", pinned" : ""))
        setAccessibilitySelected(selected || plain)
        if back != nil { setAccessibilityHelp("Contains multiple panes. Open the context menu to choose a pane.") }
    }

    required init?(coder: NSCoder) { nil }

    private static func symbol(_ name: String, color: NSColor) -> NSImage? {
        let size = NSImage.SymbolConfiguration(pointSize: 11, weight: .medium)
        let tint = NSImage.SymbolConfiguration(paletteColors: [color])
        return NSImage(systemSymbolName: name, accessibilityDescription: nil)?
            .withSymbolConfiguration(size.applying(tint))
    }

    func addClose(_ handler: @escaping () -> Void) {
        let button = PaneStripCloseButton(frame: .zero)
        button.isBordered = false
        button.target = self
        button.action = #selector(closePressed)
        button.toolTip = "Close Tab"
        button.setAccessibilityLabel("Close \(title) Tab")
        button.isHidden = true
        close = handler
        closeButton = button
        addSubview(button)
    }

    var pointerInside: Bool {
        guard !isHidden, let window, window.isKeyWindow else { return false }
        return bounds.contains(convert(window.mouseLocationOutsideOfEventStream, from: nil))
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeInActiveApp, .inVisibleRect],
                                  owner: self, userInfo: nil)
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) { setHover(true) }
    override func mouseExited(with event: NSEvent) { setHover(false) }
    override func menu(for event: NSEvent) -> NSMenu? { makeMenu?() }
    override func accessibilityPerformShowMenu() -> Bool {
        guard let menu = makeMenu?() else { return false }
        return menu.popUp(positioning: nil, at: NSPoint(x: bounds.midX, y: bounds.minY), in: self)
    }

    private func setHover(_ value: Bool) {
        hovered = value
        closeButton?.isHidden = !value || bounds.width < 54
        needsDisplay = true
        hoverChanged?(value)
    }

    override func layout() {
        super.layout()
        closeButton?.frame = NSRect(x: bounds.width - 26, y: 4, width: 22, height: 22)
        closeButton?.isHidden = !hovered || bounds.width < 54
    }

    override var focusRingMaskBounds: NSRect { bounds }
    override func drawFocusRingMask() {
        NSBezierPath(roundedRect: bounds, xRadius: 15, yRadius: 15).fill()
    }

    override func draw(_ dirtyRect: NSRect) {
        if chosen {
            WorkspaceColors.selection.setFill()
            NSBezierPath(roundedRect: bounds, xRadius: 15, yRadius: 15).fill()
        }
        guard bounds.width >= 24 else { return }
        NSGraphicsContext.saveGraphicsState()
        defer { NSGraphicsContext.restoreGraphicsState() }
        if !chosen && !plain && !hovered && !isHighlighted {
            NSGraphicsContext.current?.cgContext.setAlpha(0.68)
        }
        if let backIcon {
            let rear = NSRect(x: 14, y: 9, width: 17, height: 15)
            WorkspaceColors.accent.withAlphaComponent(0.7).setFill()
            NSBezierPath(roundedRect: rear, xRadius: 4, yRadius: 4).fill()
            backIcon.draw(in: rear.insetBy(dx: 2, dy: 1))
            let front = NSRect(x: 8, y: 6, width: 18, height: 16)
            WorkspaceColors.chrome.setFill()
            NSBezierPath(roundedRect: front, xRadius: 4, yRadius: 4).fill()
            icon?.draw(in: front.insetBy(dx: 2, dy: 1))
        } else {
            icon?.draw(in: NSRect(x: plain ? 8 : 10, y: 8.5, width: 13, height: 13))
        }
        if bounds.width >= 54 { pinIcon?.draw(in: NSRect(x: bounds.width - 22, y: 9, width: 12, height: 12)) }
        let start: CGFloat = backIcon == nil ? 30 : 38
        let end: CGFloat = closeButton != nil || pinIcon != nil ? 30 : 8
        let height = ceil(text.size().height)
        if bounds.width > start + end {
            text.draw(with: NSRect(x: start, y: floor((bounds.height - height) / 2), width: bounds.width - start - end, height: height),
                      options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine])
        }
    }

    @objc private func pressed() { invoke?() }
    @objc private func closePressed() { close?() }
}

@MainActor
private final class PaneStripCloseButton: NSButton {
    private let glyph = NSImage(systemSymbolName: "xmark", accessibilityDescription: nil)?
        .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 10, weight: .semibold)
            .applying(.init(paletteColors: [WorkspaceColors.ink])))

    override func draw(_ dirtyRect: NSRect) {
        (isHighlighted ? WorkspaceColors.selection : WorkspaceColors.hover).setFill()
        NSBezierPath(ovalIn: bounds).fill()
        glyph?.draw(in: NSRect(x: 6, y: 6, width: 10, height: 10))
    }
}
