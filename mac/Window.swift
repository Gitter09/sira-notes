import AppKit

@MainActor
final class WorkspaceWindow: NSWindowController, NSWindowDelegate, NSSplitViewDelegate {
    var desk: Desk
    var onAction: (Action) -> Void = { _ in }
    var onOpen: (String, Bool) -> Void = { _, _ in }
    var onDelete: (String) -> Void = { _ in }
    var onCloseTab: (UUID) -> Void = { _ in }
    var onClose: () -> Void = {}
    var canClose: () -> Bool = { true }
    var makeInbox: ((UUID) -> NSView)!

    private let sessions: Sessions
    private let workspace = WorkspaceSurface(WorkspaceColors.paper, cornerRadius: 8)
    private let paneContainer = NSView()
    private let toolbar = NSView()
    private var toolbarLeading: NSLayoutConstraint!
    private let paneBar = PaneBar()
    private lazy var splitButton = GlyphButton("rectangle.split.2x1", label: "Split Pane") { [weak self] in
        self?.showSplitMenu()
    }
    private let footerSlot = NSView()
    private var footerHeight: NSLayoutConstraint!
    private var inboxViews: [UUID: NSView] = [:]
    private let motion = WorkspaceMotion()
    private let sidebar = Sidebar()
    private var workspaceLeading: NSLayoutConstraint!
    private var controls: [Action: GlyphButton] = [:]
    private var sidebarWidth: CGFloat = 0
    private var compact = false
    private var showSidebarInCompact = false
    private var focusedPaneOnly = false
    private var paneIDs: Set<UUID> = []
    private let saveLabel = NSTextField(labelWithString: "")
    private let modeLabel = NSTextField(labelWithString: "Rich Text")
    private var editors: [UUID: Editor] = [:]
    private var tools: [UUID: ToolPanel] = [:]
    private var toolTargets: [UUID: Hit] = [:]
    private var toolPreviews: [UUID: Hit] = [:]
    private var headings: [UUID: NSTextField] = [:]
    private var focusLines: [UUID: WorkspaceSurface] = [:]
    private var selectedTabs: [UUID: UUID] = [:]
    private var readerTitles: [UUID: String] = [:]
    private var modes: [UUID: String] = [:]
    private var splits: [ObjectIdentifier: Split] = [:]
    private var rendering = false

    var selectedPreview: Hit? { toolPreviews[desk.current.id] }
    var paneCommandsAnchor: NSView { paneContainer }

    private struct Split {
        let id: UUID
        var ratio: CGFloat
    }

    init(desk: Desk, sessions: Sessions, makeInbox: ((UUID) -> NSView)? = nil) {
        self.desk = desk
        self.sessions = sessions
        self.makeInbox = makeInbox
        let window = PaneTrackingWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1080, height: 740),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: false
        )
        super.init(window: window)
        window.title = "Sira"
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.backgroundColor = WorkspaceColors.chrome
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 480, height: 360)
        window.center()
        if !desk.frame.isEmpty {
            let requested = NSRectFromString(desk.frame)
            if requested.origin.x.isFinite, requested.origin.y.isFinite,
               requested.width.isFinite, requested.height.isFinite,
               requested.width > 0, requested.height > 0, let screen = NSScreen.screens.first(where: {
                $0.visibleFrame.intersects(requested)
            }) ?? NSScreen.main {
                let bounds = screen.visibleFrame
                let width = min(max(requested.width, window.minSize.width), bounds.width)
                let height = min(max(requested.height, window.minSize.height), bounds.height)
                window.setFrame(NSRect(x: min(max(requested.minX, bounds.minX), bounds.maxX - width),
                                       y: min(max(requested.minY, bounds.minY), bounds.maxY - height),
                                       width: width, height: height), display: false)
            }
        }
        let bar = row()
        bar.spacing = 4
        func addControl(_ action: Action, _ title: String, _ symbol: String) {
            let button = GlyphButton(symbol, label: title, command: action) { [weak self] in
                self?.onAction(action)
            }
            controls[action] = button
            bar.addArrangedSubview(button)
        }
        addControl(.sidebar, "Hide Sidebar", "sidebar.left")
        addControl(.back, "Go Back", "chevron.left")
        addControl(.forward, "Go Forward", "chevron.right")
        paneBar.onSelect = { [weak self] in self?.selectTab($0) }
        paneBar.onCloseTab = { [weak self] in self?.onCloseTab($0) }
        paneBar.onAction = { [weak self] in self?.onAction($0) }
        bar.addArrangedSubview(paneBar)
        addControl(.librarySearch, "Library Search", "magnifyingglass")
        addControl(.openWorkspace, "Open Workspace", "folder")
        addControl(.saveWorkspace, "Save Workspace", "square.and.arrow.down")
        bar.addArrangedSubview(splitButton)
        addControl(.focusPane, "Focus Pane", "arrow.up.left.and.arrow.down.right")
        addControl(.palette, "Commands", "command")
        addControl(.newTab, "New Tab", "plus")

        let body = NSView()
        for child in [sidebar as NSView, workspace] {
            child.translatesAutoresizingMaskIntoConstraints = false
            body.addSubview(child)
            NSLayoutConstraint.activate([
                child.topAnchor.constraint(equalTo: body.topAnchor, constant: child === workspace ? 6 : 0),
                child.bottomAnchor.constraint(equalTo: body.bottomAnchor, constant: child === workspace ? -6 : 0)
            ])
        }
        workspaceLeading = workspace.leadingAnchor.constraint(equalTo: body.leadingAnchor, constant: 6)
        NSLayoutConstraint.activate([
            workspaceLeading, sidebar.leadingAnchor.constraint(equalTo: body.leadingAnchor),
            workspace.trailingAnchor.constraint(equalTo: body.trailingAnchor, constant: -6)
        ])
        sidebar.onAction = { [weak self] in self?.onAction($0) }
        sidebar.onOpen = { [weak self] in self?.onOpen($0, $1) }
        sidebar.onDelete = { [weak self] in self?.onDelete($0) }
        let footer = row()
        for item in [saveLabel, modeLabel] {
            item.textColor = WorkspaceColors.muted
            item.font = .monospacedSystemFont(ofSize: 11, weight: .regular)
        }
        saveLabel.lineBreakMode = .byTruncatingTail
        saveLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        modeLabel.setContentCompressionResistancePriority(.required, for: .horizontal)
        saveLabel.isHidden = true
        footer.addArrangedSubview(saveLabel)
        footer.addArrangedSubview(NSView())
        footer.addArrangedSubview(modeLabel)
        sidebarWidth = sidebar.fittingSize.width
        let footerBand = band(footer, inset: 12, height: 22)
        // Hide and collapse the footer independently of its content in focus mode.
        footerBand.translatesAutoresizingMaskIntoConstraints = false
        footerSlot.addSubview(footerBand)
        footerHeight = footerSlot.heightAnchor.constraint(equalToConstant: 22)
        NSLayoutConstraint.activate([
            footerHeight,
            footerBand.topAnchor.constraint(equalTo: footerSlot.topAnchor),
            footerBand.leadingAnchor.constraint(equalTo: footerSlot.leadingAnchor),
            footerBand.trailingAnchor.constraint(equalTo: footerSlot.trailingAnchor)
        ])
        pin(column([paneContainer, footerSlot]), inside: workspace)
        bar.translatesAutoresizingMaskIntoConstraints = false
        toolbar.addSubview(bar)
        toolbarLeading = bar.leadingAnchor.constraint(equalTo: toolbar.leadingAnchor, constant: 12)
        NSLayoutConstraint.activate([
            toolbar.heightAnchor.constraint(equalToConstant: 42), toolbarLeading,
            bar.centerYAnchor.constraint(equalTo: toolbar.centerYAnchor),
            bar.trailingAnchor.constraint(equalTo: toolbar.trailingAnchor, constant: -12),
            bar.heightAnchor.constraint(equalToConstant: 34),
            paneBar.heightAnchor.constraint(equalTo: bar.heightAnchor)
        ])
        window.contentView = column([toolbar, body])
        window.onPaneClick = { [weak self] pane in
            guard let self, self.desk.active != pane, let tab = self.selectedTabs[pane] else { return }
            self.didFocus(tab, in: pane)
            if self.desk.current.kind == .inbox { self.focusCurrent() }
        }
        // Restoring a frame can deliver resize callbacks before the constraints exist.
        window.delegate = self
        render()
    }

    required init?(coder: NSCoder) { nil }

    func status(_ text: String) {
        saveLabel.stringValue = text
        saveLabel.isHidden = text.isEmpty || text == "Ready"
    }

    func refreshSidebar() {
        guard !sidebar.isHidden else { return }
        let tab = desk.current
        let selected = tab.kind == .editor ? tab.document : (tab.target?.kind == "note" ? tab.objectID : "")
        sidebar.update(notes: sessions.ids.map { ($0, sessions.title($0)) }, selected: selected)
    }

    func snapshot() {
        for (id, editor) in editors where editor.window != nil {
            let (selection, scroll) = editor.position
            desk.position(id, selection, scroll)
        }
        for (id, tool) in tools where tool.window != nil {
            desk.position(id, NSRange(location: 0, length: 0), tool.scroll)
        }
        if let window { desk.frame = NSStringFromRect(window.frame) }
    }

    private func selectTab(_ id: UUID) {
        snapshot()
        desk.select(id)
        if selectedTabs[desk.active] == id && !focusedPaneOnly {
            updateFocus()
            focusCurrent()
        } else {
            render()
        }
    }

    private func showSplitMenu() {
        let menu = NSMenu()
        for (action, title) in [(Action.splitLeft, "Split Left"), (.splitRight, "Split Right"),
                                (.splitAbove, "Split Above"), (.splitBelow, "Split Below")] {
            let binding = Shortcuts.shared.binding(action)
            let item = menu.addItem(withTitle: title, action: #selector(splitFromMenu(_:)),
                                    keyEquivalent: binding.modifiers.contains(.shift) ? binding.key.uppercased() : binding.key)
            item.keyEquivalentModifierMask = binding.modifiers
            item.target = self
            item.representedObject = action.rawValue
        }
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: splitButton.bounds.minY), in: splitButton)
    }

    @objc private func splitFromMenu(_ item: NSMenuItem) {
        if let raw = item.representedObject as? String, let action = Action(rawValue: raw) {
            onAction(action)
        }
    }

    func render() {
        render(animateSidebar: false)
    }

    private func render(animateSidebar: Bool) {
        rendering = true
        let positions = desk.tabs
        let tabs = Set(positions.map(\.id))
        inboxViews = inboxViews.filter { tabs.contains($0.key) }
        editors = editors.filter { tabs.contains($0.key) }
        tools = tools.filter { tabs.contains($0.key) }
        toolTargets = toolTargets.filter { tabs.contains($0.key) }
        toolPreviews = toolPreviews.filter { tabs.contains($0.key) }
        modes = modes.filter { tabs.contains($0.key) }
        // Link to the full layout, not only to panes currently on screen.
        let leaders = Set(positions.compactMap(\.follow))
        var nextPaneIDs: Set<UUID> = []
        updateEditorFollowers(in: desk.layout, leaders: leaders, panes: &nextPaneIDs)
        if !paneIDs.isEmpty, !nextPaneIDs.isSubset(of: paneIDs) { focusedPaneOnly = false }
        paneIDs = nextPaneIDs
        motion.begin(in: paneContainer, desk: desk, zoomed: focusedPaneOnly)
        focusLines.removeAll()
        selectedTabs.removeAll()
        readerTitles.removeAll()
        headings.removeAll()
        splits.removeAll()
        paneContainer.subviews.forEach { $0.removeFromSuperview() }
        let layout = focusedPaneOnly ? activePane(in: desk.layout) ?? desk.layout : desk.layout
        pin(build(layout), inside: paneContainer)
        updateWindowLayout(animated: animateSidebar)
        window?.contentView?.layoutSubtreeIfNeeded()
        motion.end(in: paneContainer)
        rendering = false
        updateFocus()
        focusCurrent()
        for tab in positions {
            if let editor = editors[tab.id], editor.window != nil {
                let (selection, scroll) = editor.position
                if selection != tab.selection || scroll != tab.scroll { editor.restore(tab) }
            }
        }
    }

    func focusTool() {
        if let tool = tools[desk.current.id], tool.window != nil {
            tool.focus()
        } else if let tool = firstVisibleTool(in: desk.layout) {
            tool.focus()
        } else {
            status("No tool pane is visible")
        }
    }

    private func firstVisibleTool(in layout: Layout) -> ToolPanel? {
        switch layout {
        case let .pane(_, _, selected):
            guard let tool = tools[selected], tool.window != nil else { return nil }
            return tool
        case let .split(_, _, _, first, second):
            return firstVisibleTool(in: first) ?? firstVisibleTool(in: second)
        }
    }

    private func focusCurrent() {
        let id = desk.current.id
        if let editor = editors[id] { editor.focus() }
        else if let tool = tools[id] { tool.focus() }
        else if let inbox = inboxViews[id], let window {
            if let responder = window.firstResponder as? NSView, responder.isDescendant(of: inbox) { return }
            if !window.makeFirstResponder(inbox) { window.makeFirstResponder(nil) }
        }
    }

    func refreshTitles() {
        updateTitles(refreshReaders: true)
        refreshSidebar()
    }

    private func updateTitles(refreshReaders: Bool) {
        updatePaneBar()
        for tab in desk.tabs {
            if let heading = headings[tab.id] {
                let title = tabTitle(tab)
                if heading.stringValue != title { heading.stringValue = title }
            }
            guard tab.kind == .reader, let tool = tools[tab.id] else { continue }
            let title = tabTitle(tab)
            let previous = readerTitles.updateValue(title, forKey: tab.id)
            if refreshReaders, previous != title, tab.target?.revision == nil,
               sessions.ids.contains(tab.objectID) {
                tool.refresh()
            }
        }
    }

    private func updatePaneBar() {
        var positions: [UUID: String] = [:]
        func describe(_ node: Layout, prefix: String) {
            switch node {
            case let .pane(_, _, selected): positions[selected] = prefix
            case let .split(_, vertical, _, first, second):
                let path = prefix.isEmpty ? "" : prefix + " › "
                describe(first, prefix: path + (vertical ? "Left" : "Top"))
                describe(second, prefix: path + (vertical ? "Right" : "Bottom"))
            }
        }
        for group in desk.groups { describe(group.layout, prefix: "") }
        paneBar.update(groups: desk.tabGroups, selected: desk.current.id, positions: positions, title: tabTitle)
    }

    func performAction(_ action: Action) {
        switch action {
        case .nextPane, .previousPane:
            snapshot()
            desk.focusNext(action == .nextPane ? 1 : -1)
            if focusedPaneOnly {
                render()
            } else {
                updateFocus()
                focusCurrent()
            }
        case .nextTab, .previousTab, .splitLeft, .splitRight, .splitAbove, .splitBelow, .grow, .shrink,
             .sidebar, .back, .forward, .focusPane, .pinTab, .tabLeft, .tabRight:
            snapshot()
            switch action {
            case .nextTab: desk.nextTab(1)
            case .previousTab: desk.nextTab(-1)
            case .splitLeft, .splitRight, .splitAbove, .splitBelow:
                focusedPaneOnly = false
                desk.split(vertical: action == .splitLeft || action == .splitRight,
                           before: action == .splitLeft || action == .splitAbove)
            case .grow: desk.resize(0.08)
            case .shrink: desk.resize(-0.08)
            case .sidebar:
                let wasFocused = focusedPaneOnly
                if wasFocused {
                    focusedPaneOnly = false
                } else if compact {
                    desk.sidebarVisible = sidebar.isHidden
                    showSidebarInCompact = desk.sidebarVisible
                } else {
                    desk.sidebarVisible.toggle()
                }
                if !wasFocused {
                    updateWindowLayout(animated: true)
                    refreshSidebar()
                    return
                }
            case .back: if desk.current.kind == .editor { desk.goBack() }
            case .forward: if desk.current.kind == .editor { desk.goForward() }
            case .focusPane: focusedPaneOnly.toggle()
            case .pinTab: desk.togglePin()
            case .tabLeft: desk.moveTab(-1)
            case .tabRight: desk.moveTab(1)
            default: break
            }
            render(animateSidebar: action == .sidebar || action == .focusPane)
        case .focusTool: focusTool()
        case .refreshPane:
            if desk.current.kind == .inbox {
                NotificationCenter.default.post(name: .refreshInbox, object: nil)
            } else if let tool = tools[desk.current.id] { tool.refresh() }
            else { status("The editor is already up to date") }
        case .undo:
            if desk.current.kind == .editor { sessions.undo(desk.current.document).undo() }
            else if desk.current.kind == .inbox { window?.firstResponder?.undoManager?.undo() }
        case .redo:
            if desk.current.kind == .editor { sessions.undo(desk.current.document).redo() }
            else if desk.current.kind == .inbox { window?.firstResponder?.undoManager?.redo() }
        case .bold: editors[desk.current.id]?.format(.boldFontMask)
        case .italic: editors[desk.current.id]?.format(.italicFontMask)
        case .vim:
            let enabled = UserDefaults.standard.bool(forKey: "vim")
            for editor in editors.values { editor.setVim(enabled) }
            updateFocus()
        default: break
        }
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool { canClose() }
    func windowWillClose(_ notification: Notification) { snapshot(); onClose() }
    func windowDidBecomeKey(_ notification: Notification) { updateTitlebar() }
    func windowDidMove(_ notification: Notification) { snapshot() }
    func windowDidResize(_ notification: Notification) {
        let wasHidden = sidebar.isHidden
        updateWindowLayout()
        if wasHidden && !sidebar.isHidden { refreshSidebar() }
        snapshot()
    }

    private var fullScreen = false
    func windowWillEnterFullScreen(_ notification: Notification) {
        fullScreen = true
        updateTitlebar()
    }
    func windowDidEnterFullScreen(_ notification: Notification) {
        updateTitlebar()
    }
    func windowDidFailToEnterFullScreen(_ window: NSWindow) {
        fullScreen = false
        updateTitlebar()
    }
    func windowDidExitFullScreen(_ notification: Notification) {
        fullScreen = false
        updateTitlebar()
    }

    private func updateTitlebar() {
        guard let window, let content = window.contentView else { return }
        let buttons = [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton]
            .compactMap { window.standardWindowButton($0) }
        let visible = fullScreen ? [] : buttons.filter { !$0.isHiddenOrHasHiddenAncestor }
        let centerY = content.isFlipped ? content.bounds.minY + 21 : content.bounds.maxY - 21
        for button in visible {
            guard let parent = button.superview else { continue }
            let y = parent.convert(NSPoint(x: 0, y: centerY), from: content).y
            let origin = NSPoint(x: button.frame.minX, y: y - button.frame.height / 2)
            if origin != button.frame.origin { button.setFrameOrigin(origin) }
        }
        toolbarLeading.constant = visible.map { $0.convert($0.bounds, to: content).maxX }.max().map { $0 + 12 } ?? 12
    }

    private func updateWindowLayout(animated: Bool = false) {
        guard let content = window?.contentView else { return }
        updateTitlebar()
        footerSlot.isHidden = focusedPaneOnly
        footerHeight.constant = focusedPaneOnly ? 0 : 22
        let needsCompactLayout = content.bounds.width < sidebarWidth + 12 + preferredPaperWidth(desk.layout)
        if !focusedPaneOnly, compact != needsCompactLayout {
            compact = needsCompactLayout
            showSidebarInCompact = false
        }

        let hideSidebar = !desk.sidebarVisible || focusedPaneOnly || (compact && !showSidebarInCompact)
        let sidebarChanged = sidebar.isHidden != hideSidebar
        if hideSidebar, sidebarChanged, !rendering,
           let responder = window?.firstResponder as? NSView, responder.isDescendant(of: sidebar) {
            focusCurrent()
        }
        let leading = hideSidebar ? 6 : sidebarWidth + 6
        if animated, sidebarChanged, window?.isVisible == true,
           !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0.16
                context.allowsImplicitAnimation = true
                sidebar.isHidden = hideSidebar
                workspaceLeading.constant = leading
                window?.contentView?.layoutSubtreeIfNeeded()
            }
        } else {
            sidebar.isHidden = hideSidebar
            workspaceLeading.constant = leading
        }
        if sidebarChanged {
            controls[.sidebar]?.setSymbol("sidebar.left", label: hideSidebar ? "Show Sidebar" : "Hide Sidebar")
        }
        for action in [Action.librarySearch, .openWorkspace, .saveWorkspace] {
            controls[action]?.isHidden = !hideSidebar
        }
        if sidebarChanged {
            content.layoutSubtreeIfNeeded()
            for button in controls.values { button.refreshHover() }
            splitButton.refreshHover()
        }
    }

    private func preferredPaperWidth(_ layout: Layout) -> CGFloat {
        switch layout {
        case .pane:
            return 320
        case let .split(_, vertical, _, first, second):
            let left = preferredPaperWidth(first)
            let right = preferredPaperWidth(second)
            return vertical ? left + 1 + right : max(left, right)
        }
    }

    func splitView(_ splitView: NSSplitView, resizeSubviewsWithOldSize oldSize: NSSize) {
        guard let split = splits[ObjectIdentifier(splitView)], splitView.subviews.count == 2 else { return }
        let rect = splitView.bounds
        let gap = splitView.dividerThickness
        let vertical = splitView.isVertical
        let length = max(0, (vertical ? rect.width : rect.height) - gap)
        let first = floor(splitPosition(length * split.ratio, available: length, vertical: vertical))
        let second = max(0, length - first)
        if vertical {
            splitView.subviews[0].frame = NSRect(x: 0, y: 0, width: first, height: rect.height)
            splitView.subviews[1].frame = NSRect(x: first + gap, y: 0, width: second, height: rect.height)
        } else {
            splitView.subviews[0].frame = NSRect(x: 0, y: 0, width: rect.width, height: first)
            splitView.subviews[1].frame = NSRect(x: 0, y: first + gap, width: rect.width, height: second)
        }
    }

    func splitView(_ splitView: NSSplitView, constrainSplitPosition proposedPosition: CGFloat,
                   ofSubviewAt dividerIndex: Int) -> CGFloat {
        let available = (splitView.isVertical ? splitView.bounds.width : splitView.bounds.height) - splitView.dividerThickness
        return splitPosition(proposedPosition, available: max(0, available), vertical: splitView.isVertical)
    }

    private func splitPosition(_ position: CGFloat, available: CGFloat, vertical: Bool) -> CGFloat {
        let minimum = max(available * 0.15, min(available / 2, vertical ? 110 : 115))
        return min(max(position, minimum), available - minimum)
    }

    func splitViewDidResizeSubviews(_ notification: Notification) {
        guard !rendering, let view = notification.object as? NSSplitView,
              var split = splits[ObjectIdentifier(view)], let first = view.subviews.first else { return }
        let available = (view.isVertical ? view.bounds.width : view.bounds.height) - view.dividerThickness
        guard available > 0 else { return }
        let length = view.isVertical ? first.frame.width : first.frame.height
        let expected = floor(splitPosition(available * split.ratio, available: available, vertical: view.isVertical))
        guard abs(length - expected) > 0.5 else { return }
        let ratio = length / available
        split.ratio = ratio
        splits[ObjectIdentifier(view)] = split
        desk.ratio(split.id, ratio)
        snapshot()
    }

    private func activePane(in layout: Layout) -> Layout? {
        switch layout {
        case let .pane(id, _, _):
            return id == desk.active ? layout : nil
        case let .split(_, _, _, first, second):
            return activePane(in: first) ?? activePane(in: second)
        }
    }

    private func build(_ layout: Layout) -> NSView {
        switch layout {
        case let .split(id, vertical, ratio, first, second):
            let view = WorkspaceSplitView()
            view.isVertical = vertical
            view.dividerStyle = .thin
            view.addArrangedSubview(build(first))
            view.addArrangedSubview(build(second))
            splits[ObjectIdentifier(view)] = Split(id: id, ratio: ratio)
            view.delegate = self
            return view
        case let .pane(id, tabs, selected):
            return pane(id, tabs: tabs, selected: selected)
        }
    }

    private func pane(_ id: UUID, tabs: [Tab], selected: UUID) -> NSView {
        selectedTabs[id] = selected
        for tab in tabs where tab.kind == .reader {
            readerTitles[tab.id] = tabTitle(tab)
        }

        let tab = tabs.first(where: { $0.id == selected }) ?? tabs[0]
        var children: [NSView] = []
        if !focusedPaneOnly && paneIDs.count > 1 {
            let line = WorkspaceSurface(WorkspaceColors.accent.withAlphaComponent(0.45))
            line.heightAnchor.constraint(equalToConstant: 1).isActive = true
            focusLines[id] = line
            // Reserve one point in every split so focus changes do not move the content.
            let track = WorkspaceSurface(WorkspaceColors.line)
            pin(line, inside: track)
            children.append(track)
        }
        switch tab.kind {
        case .editor:
            let editor = mountEditor(tab, in: id)
            let viewport = (editor.subviews.first as? NSScrollView)?.contentView
            let title = WorkspaceHeading(tabTitle(tab), viewport: viewport)
            headings[tab.id] = title.label
            children.append(contentsOf: [title, editor])
        case .inbox:
            let inbox: NSView
            if let existing = inboxViews[tab.id] {
                inbox = existing
            } else {
                guard let makeInbox else { preconditionFailure("An Inbox tab requires an Inbox view factory") }
                inbox = makeInbox(tab.id)
                inboxViews[tab.id] = inbox
            }
            inbox.removeFromSuperview()
            children.append(inbox)
        default:
            children.append(mountTool(tab, in: id))
        }
        let view = WorkspacePaneView(id: id)
        pin(column(children), inside: view)
        return view
    }

    private func tabTitle(_ tab: Tab) -> String {
        switch tab.kind {
        case .editor: return sessions.title(tab.document)
        case .reader:
            if let hit = tab.target {
                if hit.kind == "note", hit.revision == nil, sessions.ids.contains(hit.id) {
                    return sessions.title(hit.id)
                }
                return hit.title
            }
            return sessions.title(tab.document)
        case .search: return "Search"
        case .connections: return "Connections"
        case .sources: return "Sources"
        case .history: return "History"
        case .inbox: return "Inbox"
        }
    }

    private func mountEditor(_ tab: Tab, in pane: UUID) -> Editor {
        let editor: Editor
        if let existing = editors[tab.id] {
            editor = existing
            editor.removeFromSuperview()
        } else {
            editor = Editor(tab: tab, sessions: sessions)
            editors[tab.id] = editor
            editor.setVim(UserDefaults.standard.bool(forKey: "vim"))
            if let scroll = editor.subviews.first as? NSScrollView {
                scroll.drawsBackground = false
                (scroll.documentView as? NSTextView)?.drawsBackground = false
            }
        }
        let id = tab.id
        editor.onFocus = { [weak self] in self?.didFocus(id, in: pane) }
        editor.onMode = { [weak self] mode in
            guard let self else { return }
            self.modes[id] = mode
            if self.desk.current.id == id { self.modeLabel.stringValue = mode }
        }
        return editor
    }

    private func mountTool(_ tab: Tab, in pane: UUID) -> ToolPanel {
        let id = tab.id
        let tool: ToolPanel
        if let existing = tools[id] {
            tool = existing
            tool.removeFromSuperview()
            if tab.kind == .reader, let hit = tab.target, hit != toolTargets[id] {
                toolTargets[id] = hit
                tool.show(hit)
            }
        } else {
            tool = ToolPanel(tab: tab, sessions: sessions)
            tools[id] = tool
            if tab.kind == .reader { toolTargets[id] = tab.target }
        }
        tool.onFocus = { [weak self] in self?.didFocus(id, in: pane) }
        tool.onChange = { [weak self] query, target in
            self?.desk.updatePanel(id, query: query, target: target)
        }
        tool.onOpen = { [weak self] hit, beside in
            guard let self else { return }
            self.snapshot()
            self.desk.select(id)
            self.desk.present(.reader, target: hit, beside: beside)
            self.render()
        }
        tool.onPreview = { [weak self, weak tool] hit in
            guard let self, let tool, !self.rendering,
                  self.tools[id] === tool, tool.window != nil,
                  self.selectedTabs[pane] == id else { return }
            self.toolPreviews[id] = hit
            self.desk.preview(hit, from: pane)
            self.showVisibleFollowers(of: pane)
        }
        return tool
    }

    private func didFocus(_ id: UUID, in pane: UUID) {
        guard !rendering else { return }
        if desk.active != pane {
            snapshot()
            desk.select(id)
        }
        updateFocus()
    }

    private func updateEditorFollowers(in layout: Layout, leaders: Set<UUID>, panes: inout Set<UUID>) {
        switch layout {
        case let .pane(id, tabs, selected):
            panes.insert(id)
            guard leaders.contains(id), let tab = tabs.first(where: { $0.id == selected }),
                  tab.kind == .editor else { return }
            let hit = Hit(id: tab.document, title: sessions.title(tab.document), kind: "note", detail: "")
            desk.preview(hit, from: id)
        case let .split(_, _, _, first, second):
            updateEditorFollowers(in: first, leaders: leaders, panes: &panes)
            updateEditorFollowers(in: second, leaders: leaders, panes: &panes)
        }
    }

    private func showVisibleFollowers(of pane: UUID) {
        var changed = false
        for tab in desk.tabs where tab.follow == pane {
            guard let tool = tools[tab.id], tool.window != nil, let hit = tab.target,
                  hit != toolTargets[tab.id] else { continue }
            toolTargets[tab.id] = hit
            tool.show(hit)
            changed = true
        }
        if changed { updateTitles(refreshReaders: false) }
    }

    private func updateFocus() {
        updatePaneBar()
        for (id, line) in focusLines { line.isHidden = id != desk.active }
        let editing = desk.current.kind == .editor
        modeLabel.isHidden = !editing
        modeLabel.stringValue = modes[desk.current.id] ?? (UserDefaults.standard.bool(forKey: "vim") ? "Vim · Normal" : "Rich Text")
        controls[.back]?.isEnabled = editing && desk.canGoBack
        controls[.forward]?.isEnabled = editing && desk.canGoForward
        let focusTitle = focusedPaneOnly ? "Restore Pane Layout" : "Focus Pane"
        controls[.focusPane]?.setSymbol(
            focusedPaneOnly ? "arrow.down.right.and.arrow.up.left" : "arrow.up.left.and.arrow.down.right",
            label: focusTitle
        )
        refreshSidebar()
    }
}

@MainActor
private final class PaneTrackingWindow: NSWindow {
    var onPaneClick: ((UUID) -> Void)?

    override func sendEvent(_ event: NSEvent) {
        if event.type == .leftMouseDown || event.type == .rightMouseDown,
           let content = contentView, let parent = content.superview {
            var view = content.hitTest(parent.convert(event.locationInWindow, from: nil))
            while let candidate = view {
                if let pane = candidate as? WorkspacePaneView {
                    onPaneClick?(pane.id)
                    break
                }
                view = candidate.superview
            }
        }
        super.sendEvent(event)
    }
}

@MainActor
private final class WorkspacePaneView: NSView {
    let id: UUID

    init(id: UUID) {
        self.id = id
        super.init(frame: .zero)
    }

    required init?(coder: NSCoder) { nil }
}

@MainActor
private final class WorkspaceSplitView: NSSplitView {
    // Child zero is left for vertical dividers and above for horizontal dividers.
    override var isFlipped: Bool { true }
    override var dividerColor: NSColor { WorkspaceColors.line }
}

enum WorkspaceColors {
    static let paper = color(0xFFFEFB, 0x191A1B)
    static let chrome = color(0xF1F1EE, 0x202122)
    static let ink = color(0x222421, 0xECECE8)
    static let accent = color(0x35634D, 0xA9D4B6)

    private static func color(_ light: Int, _ dark: Int) -> NSColor {
        NSColor(name: nil) { appearance in
            let value = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light
            return NSColor(srgbRed: CGFloat((value >> 16) & 255) / 255,
                           green: CGFloat((value >> 8) & 255) / 255,
                           blue: CGFloat(value & 255) / 255, alpha: 1)
        }
    }
}

@MainActor
private final class WorkspaceSurface: NSView {
    let fill: NSColor

    init(_ fill: NSColor, cornerRadius: CGFloat = 0) {
        self.fill = fill
        super.init(frame: .zero)
        if cornerRadius > 0 {
            wantsLayer = true
            layer?.cornerRadius = cornerRadius
            layer?.cornerCurve = .continuous
            layer?.masksToBounds = true
        }
    }

    required init?(coder: NSCoder) { nil }

    override func draw(_ dirtyRect: NSRect) {
        let rect = bounds.intersection(dirtyRect)
        guard !rect.isEmpty else { return }
        fill.setFill()
        rect.fill()
    }
}

@MainActor
private func column(_ children: [NSView]) -> NSView {
    let view = NSView()
    var top = view.topAnchor
    for child in children {
        child.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(child)
        NSLayoutConstraint.activate([
            child.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            child.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            child.topAnchor.constraint(equalTo: top)
        ])
        top = child.bottomAnchor
    }
    top.constraint(equalTo: view.bottomAnchor).isActive = true
    return view
}

@MainActor
private func row() -> NSStackView {
    let view = NSStackView()
    view.orientation = .horizontal
    view.alignment = .centerY
    view.spacing = 8
    return view
}

@MainActor
private final class WorkspaceHeading: NSView {
    let label: NSTextField
    private lazy var leading = label.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12)
    private lazy var trailing = label.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12)
    private weak var viewport: NSClipView?

    init(_ title: String, viewport: NSClipView?) {
        label = NSTextField(wrappingLabelWithString: title)
        self.viewport = viewport
        super.init(frame: .zero)
        if let viewport {
            // Editor already posts clip frame changes, including scroller retiling.
            NotificationCenter.default.addObserver(self, selector: #selector(viewportResized),
                                                   name: NSView.frameDidChangeNotification, object: viewport)
        }
        label.font = NSFont(name: "Georgia", size: 28) ?? .systemFont(ofSize: 28)
        label.textColor = WorkspaceColors.ink
        label.maximumNumberOfLines = 2
        label.lineBreakMode = .byTruncatingTail
        label.setAccessibilityRole(NSAccessibility.Role(rawValue: "AXHeading"))
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        label.translatesAutoresizingMaskIntoConstraints = false
        addSubview(label)
        NSLayoutConstraint.activate([
            leading, trailing,
            label.topAnchor.constraint(equalTo: topAnchor, constant: 16),
            label.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -6)
        ])
    }

    required init?(coder: NSCoder) { nil }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        alignToEditor()
    }

    @objc private func viewportResized(_ notification: Notification) {
        alignToEditor()
    }

    private func alignToEditor() {
        guard bounds.width > 0 else { return }
        let visible = if let viewport, viewport.bounds.width > 0, let pane = superview,
                         viewport.isDescendant(of: pane) {
            convert(viewport.bounds, from: viewport)
        } else {
            bounds
        }
        let margin = readingInset(visible.width)
        let left = visible.minX + margin
        let width = min(640, visible.width - 2 * margin)
        let start = left - bounds.minX
        let end = left + width - bounds.maxX
        if leading.constant != start { leading.constant = start }
        if trailing.constant != end { trailing.constant = end }
        if label.preferredMaxLayoutWidth != width { label.preferredMaxLayoutWidth = width }
    }
}

@MainActor
private func band(_ content: NSView, inset: CGFloat, height: CGFloat) -> NSView {
    let view = NSView()
    pin(content, inside: view, inset: inset)
    view.heightAnchor.constraint(equalToConstant: height).isActive = true
    return view
}

@MainActor
private func pin(_ view: NSView, inside parent: NSView, inset: CGFloat = 0) {
    view.translatesAutoresizingMaskIntoConstraints = false
    parent.addSubview(view)
    NSLayoutConstraint.activate([
        view.leadingAnchor.constraint(equalTo: parent.leadingAnchor, constant: inset),
        view.trailingAnchor.constraint(equalTo: parent.trailingAnchor, constant: -inset),
        view.topAnchor.constraint(equalTo: parent.topAnchor),
        view.bottomAnchor.constraint(equalTo: parent.bottomAnchor)
    ])
}
