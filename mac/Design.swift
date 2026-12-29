import AppKit

extension WorkspaceColors {
    static let selection = NSColor(name: nil) { appearance in
        var fill = NSColor.clear
        appearance.performAsCurrentDrawingAppearance {
            let opacity: CGFloat = isDark(appearance) ? 0.20 : 0.12
            fill = accent.usingColorSpace(.sRGB)?.withAlphaComponent(opacity) ?? accent
        }
        return fill
    }

    static let hover = neutral(light: 0, dark: 1, alpha: 0.07)
    static let muted = neutral(light: 0.35, dark: 0.72, alpha: 1, increasedContrast: 0.10)
    static let line = neutral(light: 0, dark: 1, alpha: 0.14, increasedContrast: 0.16)

    private static func isDark(_ appearance: NSAppearance) -> Bool {
        appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
    }

    private static func neutral(light: CGFloat, dark: CGFloat, alpha: CGFloat,
                                increasedContrast: CGFloat = 0) -> NSColor {
        NSColor(name: nil) { appearance in
            let darkMode = isDark(appearance)
            let match = appearance.bestMatch(from: [.accessibilityHighContrastAqua,
                                                     .accessibilityHighContrastDarkAqua, .aqua, .darkAqua])
            let extra = match == .accessibilityHighContrastAqua || match == .accessibilityHighContrastDarkAqua
                ? increasedContrast : 0
            let white = darkMode ? min(1, dark + extra) : max(0, light - extra)
            return NSColor(srgbRed: white, green: white, blue: white, alpha: min(1, alpha + extra))
        }
    }
}

@MainActor
final class GlyphButton: NSButton {
    private let command: Action?
    private let invoke: () -> Void
    private var glyphLabel = ""
    private var hoverArea: NSTrackingArea?
    private var hovered = false

    init(_ symbol: String, label: String, command: Action? = nil, invoke: @escaping () -> Void) {
        self.command = command
        self.invoke = invoke
        super.init(frame: NSRect(x: 0, y: 0, width: 28, height: 28))
        setButtonType(.momentaryChange)
        isBordered = false
        imagePosition = .imageOnly
        imageScaling = .scaleNone
        focusRingType = .default
        contentTintColor = WorkspaceColors.muted
        setContentHuggingPriority(.required, for: .horizontal)
        setContentHuggingPriority(.required, for: .vertical)
        setContentCompressionResistancePriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .vertical)
        target = self
        action = #selector(pressed(_:))
        setSymbol(symbol, label: label)
    }

    required init?(coder: NSCoder) { nil }

    override var intrinsicContentSize: NSSize { NSSize(width: 28, height: 28) }
    override var alignmentRectInsets: NSEdgeInsets { NSEdgeInsets() }

    func setSymbol(_ symbol: String, label: String) {
        glyphLabel = label
        image = NSImage(systemSymbolName: symbol, accessibilityDescription: label)?
            .withSymbolConfiguration(.init(pointSize: 13, weight: .regular))
        setAccessibilityLabel(label)
        refreshToolTip()
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let hoverArea { removeTrackingArea(hoverArea) }
        let area = NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
                                  owner: self, userInfo: nil)
        addTrackingArea(area)
        hoverArea = area
        refreshHover()
    }

    func refreshHover() {
        setHovered(!isHiddenOrHasHiddenAncestor && window.map {
            visibleRect.contains(convert($0.mouseLocationOutsideOfEventStream, from: nil))
        } == true)
    }

    override func mouseEntered(with event: NSEvent) { refreshHover() }
    override func mouseExited(with event: NSEvent) { setHovered(false) }

    override func draw(_ dirtyRect: NSRect) {
        if isEnabled && (hovered || cell?.isHighlighted == true) {
            let fill = NSBezierPath(roundedRect: bounds, xRadius: 6, yRadius: 6)
            WorkspaceColors.hover.setFill()
            fill.fill()
            if cell?.isHighlighted == true { fill.fill() }
        }
        super.draw(dirtyRect)
    }

    override var focusRingMaskBounds: NSRect { bounds }

    override func drawFocusRingMask() {
        NSColor.black.setFill()
        NSBezierPath(roundedRect: bounds, xRadius: 6, yRadius: 6).fill()
    }

    private func setHovered(_ value: Bool) {
        if value { refreshToolTip() }
        guard hovered != value else { return }
        hovered = value
        needsDisplay = true
    }

    private func refreshToolTip() {
        let text = command.map { "\(glyphLabel) (\(Shortcuts.shared.label($0)))" } ?? glyphLabel
        if toolTip != text { toolTip = text }
    }

    @objc private func pressed(_ sender: Any?) { invoke() }
}

@MainActor
func readingInset(_ width: CGFloat) -> CGFloat {
    max(min(32, width * 0.065), floor((width - 640) / 2))
}
