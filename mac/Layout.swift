import Foundation

enum PaneKind: String, Codable {
    case editor, reader, search, connections, sources, history, inbox
}

struct Tab: Codable {
    var id: UUID
    var document: String
    var scroll: CGFloat
    private var selectionLocation = 0
    private var selectionLength = 0
    private var isPinned: Bool?
    private var back: [Visit]?
    private var forward: [Visit]?
    private var paneKind: PaneKind?
    var target: Hit?
    var query: String?
    fileprivate(set) var follow: UUID?

    var kind: PaneKind { paneKind ?? .editor }
    var objectID: String { target?.id ?? document }

    private struct Visit: Codable {
        var document: String
        var scroll: CGFloat = 0
        var location: Int = 0
        var length: Int = 0
    }

    var pinned: Bool {
        get { isPinned ?? false }
        set { isPinned = newValue ? true : nil }
    }

    var selection: NSRange {
        get { NSRange(location: selectionLocation, length: selectionLength) }
        set {
            selectionLocation = newValue.location
            selectionLength = newValue.length
        }
    }

    init(document: String, kind: PaneKind = .editor, target: Hit? = nil) {
        id = UUID()
        self.document = document
        self.paneKind = kind == .editor ? nil : kind
        self.target = kind == .editor ? nil : target
        scroll = 0
    }

    mutating func pruneHistory(_ missing: (String) -> Bool) {
        back?.removeAll { missing($0.document) }
        forward?.removeAll { missing($0.document) }
    }

    fileprivate var canGoBack: Bool { back?.isEmpty == false }
    fileprivate var canGoForward: Bool { forward?.isEmpty == false }

    fileprivate mutating func navigate(_ document: String) {
        if back == nil { back = [] }
        let previous = visit
        back?.append(previous)
        // Bound the combined history; stepping only transfers entries between stacks.
        if let count = back?.count, count > 100 { back?.removeFirst(count - 100) }
        forward = nil
        show(Visit(document: document))
    }

    fileprivate mutating func goBack() { step(from: \.back, to: \.forward) }
    fileprivate mutating func goForward() { step(from: \.forward, to: \.back) }

    private var visit: Visit {
        Visit(document: document, scroll: scroll, location: selectionLocation, length: selectionLength)
    }

    private mutating func step(from source: WritableKeyPath<Tab, [Visit]?>,
                               to destination: WritableKeyPath<Tab, [Visit]?>) {
        guard let target = self[keyPath: source]?.popLast() else { return }
        let previous = visit
        if self[keyPath: destination] == nil { self[keyPath: destination] = [] }
        self[keyPath: destination]?.append(previous)
        show(target)
    }

    private mutating func show(_ visit: Visit) {
        if document != visit.document { id = UUID() }
        document = visit.document
        scroll = visit.scroll
        selectionLocation = visit.location
        selectionLength = visit.length
    }
}

indirect enum Layout: Codable {
    case pane(id: UUID, tabs: [Tab], selected: UUID)
    case split(id: UUID, vertical: Bool, ratio: CGFloat, first: Layout, second: Layout)

    fileprivate var paneID: UUID? {
        if case let .pane(id, _, _) = self { return id }
        return nil
    }

    fileprivate var firstPaneID: UUID {
        switch self {
        case let .pane(id, _, _): return id
        case let .split(_, _, _, first, _): return first.firstPaneID
        }
    }

    fileprivate var lastPaneID: UUID {
        switch self {
        case let .pane(id, _, _): return id
        case let .split(_, _, _, _, second): return second.lastPaneID
        }
    }

    fileprivate func visitPanes(_ visit: (UUID, [Tab]) -> Void) {
        switch self {
        case let .pane(id, tabs, _): visit(id, tabs)
        case let .split(_, _, _, first, second):
            first.visitPanes(visit)
            second.visitPanes(visit)
        }
    }

    fileprivate func pane(_ id: UUID) -> (tabs: [Tab], selected: UUID)? {
        switch self {
        case let .pane(paneID, tabs, selected): return paneID == id ? (tabs, selected) : nil
        case let .split(_, _, _, first, second): return first.pane(id) ?? second.pane(id)
        }
    }

    @discardableResult
    fileprivate mutating func updateFollowers(of leader: UUID, _ update: (inout Tab) -> Void) -> Bool {
        switch self {
        case let .pane(id, tabs, selected):
            guard id != leader,
                  let start = tabs.firstIndex(where: { $0.kind == .reader && $0.follow == leader }) else { return false }
            var updated = tabs
            for index in start..<updated.endIndex where updated[index].kind == .reader && updated[index].follow == leader {
                update(&updated[index])
            }
            self = .pane(id: id, tabs: updated, selected: selected)
        case .split(let id, let vertical, let ratio, var first, var second):
            let changedFirst = first.updateFollowers(of: leader, update)
            let changedSecond = second.updateFollowers(of: leader, update)
            guard changedFirst || changedSecond else { return false }
            self = .split(id: id, vertical: vertical, ratio: ratio, first: first, second: second)
        }
        return true
    }

    @discardableResult
    fileprivate mutating func update(_ transform: (Layout) -> Layout?) -> Bool {
        if let replacement = transform(self) {
            self = replacement
            return true
        }
        guard case let .split(id, vertical, ratio, left, right) = self else { return false }
        var first = left
        if first.update(transform) {
            self = .split(id: id, vertical: vertical, ratio: ratio, first: first, second: right)
            return true
        }
        var second = right
        if second.update(transform) {
            self = .split(id: id, vertical: vertical, ratio: ratio, first: left, second: second)
            return true
        }
        return false
    }
}

struct WorkspaceTab: Codable {
    var layout: Layout
    var active: UUID

    init(_ tab: Tab) {
        var pane = tab
        pane.follow = nil
        active = UUID()
        layout = .pane(id: active, tabs: [pane], selected: pane.id)
    }

    var panes: [Tab] {
        var result: [Tab] = []
        layout.visitPanes { _, tabs in result.append(contentsOf: tabs) }
        return result
    }

    var current: Tab {
        let pane = layout.pane(active)!
        return pane.tabs.first { $0.id == pane.selected }!
    }
}

struct Desk: Codable {
    var groups: [WorkspaceTab]
    private var index: Int
    var layout: Layout {
        get { groups[index].layout }
        set { groups[index].layout = newValue }
    }
    var active: UUID {
        get { groups[index].active }
        set { groups[index].active = newValue }
    }
    var frame: String
    private var isSidebarHidden: Bool?

    var sidebarVisible: Bool {
        get { !(isSidebarHidden ?? false) }
        set { isSidebarHidden = newValue ? nil : true }
    }

    init(document: String) {
        self.init(tab: Tab(document: document))
    }

    init(tab: Tab) { self.init(group: WorkspaceTab(tab)) }

    init(group: WorkspaceTab) {
        groups = [group]
        index = 0
        frame = ""
    }

    private enum CodingKeys: CodingKey { case groups, index, frame, isSidebarHidden }

    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        frame = try values.decode(String.self, forKey: .frame)
        isSidebarHidden = try values.decodeIfPresent(Bool.self, forKey: .isSidebarHidden)
        if let saved = try values.decodeIfPresent([WorkspaceTab].self, forKey: .groups) {
            groups = saved
            index = try values.decode(Int.self, forKey: .index)
            guard groups.indices.contains(index) else {
                throw DecodingError.dataCorruptedError(forKey: .index, in: values, debugDescription: "Missing selected tab")
            }
        } else {
            // Legacy layouts kept extra tabs inside individual leaves.
            var visible = try WorkspaceTab(from: decoder)
            var background: [WorkspaceTab] = []
            func migrate(_ node: Layout) -> Layout {
                switch node {
                case let .pane(id, tabs, selected):
                    guard let current = tabs.first(where: { $0.id == selected }) ?? tabs.first else { return node }
                    background += tabs.filter { $0.id != current.id }.map(WorkspaceTab.init)
                    return .pane(id: id, tabs: [current], selected: current.id)
                case let .split(id, vertical, ratio, left, right):
                    return .split(id: id, vertical: vertical, ratio: ratio, first: migrate(left), second: migrate(right))
                }
            }
            visible.layout = migrate(visible.layout)
            groups = [visible] + background
            index = 0
        }
    }

    var current: Tab { groups[index].current }
    var tabs: [Tab] { groups.flatMap(\.panes) }
    var tabGroups: [[Tab]] {
        groups.map { group in
            var panes = group.panes
            if let i = panes.firstIndex(where: { $0.id == group.current.id }), i != 0 {
                panes.insert(panes.remove(at: i), at: 0)
            }
            return panes
        }
    }

    var canGoBack: Bool { current.kind == .editor && current.canGoBack }
    var canGoForward: Bool { current.kind == .editor && current.canGoForward }

    mutating func navigate(_ document: String) {
        if current.kind == .inbox {
            updateCurrent { pane in
                let pinned = pane.pinned
                pane = Tab(document: document)
                pane.pinned = pinned
            }
            return
        }
        guard current.kind == .editor, current.document != document else { return }
        updateCurrent { $0.navigate(document) }
    }

    mutating func goBack() {
        guard canGoBack else { return }
        updateCurrent { $0.goBack() }
    }

    mutating func goForward() {
        guard canGoForward else { return }
        updateCurrent { $0.goForward() }
    }

    mutating func togglePin() {
        let pinned = !current.pinned
        for pane in groups[index].panes { updateTab(pane.id) { $0.pinned = pinned } }
    }

    mutating func moveTab(_ delta: Int) {
        let target = min(groups.count - 1, max(0, index + delta))
        let group = groups.remove(at: index)
        groups.insert(group, at: target)
        index = target
    }

    private mutating func updateCurrent(_ update: (inout Tab) -> Void) {
        let pane = active
        layout.update { node in
            guard case let .pane(id, tabs, selected) = node, id == pane,
                  let index = tabs.firstIndex(where: { $0.id == selected }) else { return nil }
            var updated = tabs
            update(&updated[index])
            return .pane(id: id, tabs: updated, selected: updated[index].id)
        }
    }

    mutating func select(_ tab: UUID) {
        for i in groups.indices {
            var target: UUID?
            groups[i].layout.visitPanes { id, tabs in
                if tabs.contains(where: { $0.id == tab }) { target = id }
            }
            if let target {
                index = i
                active = target
                return
            }
        }
    }

    mutating func add(_ tab: Tab) { addGroup(WorkspaceTab(tab)) }

    mutating func addGroup(_ group: WorkspaceTab) {
        groups.append(group)
        index = groups.count - 1
    }

    mutating func takeGroup(_ id: UUID) -> WorkspaceTab? {
        guard groups.count > 1, let i = groups.firstIndex(where: { $0.current.id == id }) else { return nil }
        let removed = groups.remove(at: i)
        if i < index || index == groups.count { index -= 1 }
        return removed
    }

    mutating func split(vertical: Bool, before: Bool = false) {
        var tab = current
        tab.id = UUID()
        tab.follow = nil
        split(vertical: vertical, before: before, tab: tab)
    }

    mutating func present(_ kind: PaneKind, target: Hit? = nil, beside: Bool = false, follow: Bool = false) {
        let leader = current
        let links = beside && follow && kind == .reader && leader.kind != .reader
        var tab = Tab(document: leader.document, kind: kind, target: target ?? (links ? leader.target : nil))
        if links { tab.follow = active }
        if beside {
            split(vertical: true, tab: tab)
        } else {
            add(tab)
        }
    }

    mutating func updatePanel(_ id: UUID, query: String?, target: Hit?) {
        updateTab(id) {
            guard $0.kind != .editor else { return }
            $0.query = query
            $0.target = target
        }
    }

    mutating func preview(_ hit: Hit, from pane: UUID) {
        layout.updateFollowers(of: pane) {
            if $0.objectID != hit.id || $0.target?.revision != hit.revision {
                $0.scroll = 0
            }
            $0.target = hit
        }
    }

    mutating func freeze() {
        guard current.follow != nil else { return }
        updateCurrent { $0.follow = nil }
    }

    private mutating func split(vertical: Bool, before: Bool = false, tab: Tab) {
        var tab = tab
        tab.pinned = current.pinned
        let pane = active
        let newPane = UUID()
        layout.update { node in
            guard node.paneID == pane else { return nil }
            let new = Layout.pane(id: newPane, tabs: [tab], selected: tab.id)
            return .split(id: UUID(), vertical: vertical, ratio: 0.5,
                          first: before ? new : node, second: before ? node : new)
        }
        active = newPane
    }

    mutating func focusNext(_ delta: Int) {
        var panes: [UUID] = []
        layout.visitPanes { id, _ in panes.append(id) }
        if let index = panes.firstIndex(of: active) {
            active = panes[Self.wrap(index, delta, count: panes.count)]
        }
    }

    mutating func nextTab(_ delta: Int) {
        index = Self.wrap(index, delta, count: groups.count)
    }

    mutating func remove() -> Tab? {
        if case .pane = layout { return takeGroup(current.id)?.current }
        let pane = active
        var removed: Tab?
        var nextPane = pane
        layout.update { node in
            switch node {
            case .pane: return nil
            case let .split(_, _, _, first, second):
                if case let .pane(id, tabs, _) = first, id == pane, tabs.count == 1 {
                    removed = tabs[0]
                    nextPane = second.firstPaneID
                    return second
                }
                if case let .pane(id, tabs, _) = second, id == pane, tabs.count == 1 {
                    removed = tabs[0]
                    nextPane = first.lastPaneID
                    return first
                }
                return nil
            }
        }
        active = nextPane
        if nextPane != pane {
            layout.updateFollowers(of: pane) { $0.follow = nil }
        }
        return removed
    }

    mutating func forget(_ document: String, fallback: String) {
        let prior = current.id
        for tab in tabs {
            if tab.kind != .inbox && tab.objectID == document && tab.target?.revision == nil {
                select(tab.id)
                if remove() == nil { updateCurrent { $0 = Tab(document: fallback) } }
            } else {
                select(tab.id)
                updateTab(tab.id) {
                    if $0.document == document { $0.document = fallback }
                    $0.pruneHistory { $0 == document }
                }
            }
        }
        select(prior)
    }

    mutating func resize(_ delta: CGFloat) {
        let pane = active
        layout.update { node in
            guard case let .split(id, vertical, ratio, first, second) = node else { return nil }
            let adjustment: CGFloat
            if first.paneID == pane { adjustment = delta }
            else if second.paneID == pane { adjustment = -delta }
            else { return nil }
            return .split(id: id, vertical: vertical, ratio: Self.clamp(ratio + adjustment), first: first, second: second)
        }
    }

    mutating func ratio(_ id: UUID, _ value: CGFloat) {
        layout.update { node in
            guard case let .split(splitID, vertical, _, first, second) = node, splitID == id else { return nil }
            return .split(id: id, vertical: vertical, ratio: Self.clamp(value), first: first, second: second)
        }
    }

    mutating func position(_ tab: UUID, _ selection: NSRange, _ scroll: CGFloat) {
        updateTab(tab) {
            $0.selection = selection
            $0.scroll = scroll
        }
    }

    private mutating func updateTab(_ tab: UUID, _ update: (inout Tab) -> Void) {
        layout.update { node in
            guard case let .pane(id, tabs, selected) = node,
                  let index = tabs.firstIndex(where: { $0.id == tab }) else { return nil }
            var updated = tabs
            update(&updated[index])
            return .pane(id: id, tabs: updated, selected: selected)
        }
    }

    private static func wrap(_ index: Int, _ delta: Int, count: Int) -> Int {
        let next = (index + delta % count) % count
        return next < 0 ? next + count : next
    }

    private static func clamp(_ ratio: CGFloat) -> CGFloat {
        min(0.85, max(0.15, ratio))
    }
}
