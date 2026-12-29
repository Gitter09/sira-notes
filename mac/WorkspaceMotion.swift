import AppKit
import QuartzCore

@MainActor
final class WorkspaceMotion {
    private indirect enum Structure: Equatable {
        case pane(UUID)
        case split(Bool, Structure, Structure)
        case zoom(UUID)

        init(_ layout: Layout) {
            switch layout {
            case let .pane(id, _, _): self = .pane(id)
            case let .split(_, vertical, _, first, second):
                self = .split(vertical, Structure(first), Structure(second))
            }
        }
    }

    private let animationKey = "workspace-pane-transition"
    private var previous: Structure?
    private var structureChanged = false
    private var previousDividers: [CGFloat] = []
    private var previousSize: CGSize = .zero

    func begin(in container: NSView, desk: Desk, zoomed: Bool) {
        container.wantsLayer = true
        container.layer?.removeAnimation(forKey: animationKey)
        let structure = zoomed ? Structure.zoom(desk.active) : Structure(desk.layout)
        let oldStructure = previous
        previous = structure
        structureChanged = false
        previousDividers.removeAll(keepingCapacity: true)
        guard let oldStructure, canAnimate(in: container) else { return }
        structureChanged = oldStructure != structure
        if !structureChanged, case .split = structure {
            // Divider drags update the Desk without rebuilding. Compare against the
            // actual onscreen positions, not ratios from the previous render.
            previousSize = container.bounds.size
            collectDividers(in: container.subviews.first, into: &previousDividers)
        }
    }

    func end(in container: NSView) {
        defer {
            structureChanged = false
            previousDividers.removeAll(keepingCapacity: true)
        }
        guard canAnimate(in: container), let layer = container.layer else { return }
        if !structureChanged {
            guard !previousDividers.isEmpty, previousSize == container.bounds.size else { return }
            var dividers: [CGFloat] = []
            collectDividers(in: container.subviews.first, into: &dividers)
            guard zip(previousDividers, dividers).contains(where: { abs($0.0 - $0.1) > 0.5 }) else { return }
        }
        let transition = CATransition()
        transition.type = .fade
        transition.duration = 0.14
        transition.timingFunction = CAMediaTimingFunction(name: .easeOut)
        layer.add(transition, forKey: animationKey)
    }

    private func canAnimate(in container: NSView) -> Bool {
        guard let window = container.window, window.isVisible, !window.isMiniaturized,
              !container.isHiddenOrHasHiddenAncestor, !container.inLiveResize,
              !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { return false }
        return NSApp?.currentEvent?.type != .leftMouseDragged
    }

    private func collectDividers(in view: NSView?, into positions: inout [CGFloat]) {
        guard let split = view as? NSSplitView else { return }
        let panes = split.arrangedSubviews
        guard panes.count == 2 else { return }
        let first = panes[0].frame
        positions.append(split.isVertical ? first.width : first.height)
        for pane in panes { collectDividers(in: pane, into: &positions) }
    }
}
