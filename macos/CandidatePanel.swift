import Carbon
import Cocoa
import InputMethodKit

/// 候选窗：默认一行胶囊条，可展开成网格。拼音直接显示在应用里，这里不重复。
final class CandidatePanel {
    private let panel: NSPanel
    private let background = NSVisualEffectView()
    private let candidateView = CandidateView()

    /// 鼠标点选或点箭头时，把按键名交回输入控制器。
    var onKey: ((String) -> Void)? {
        get { candidateView.onKey }
        set { candidateView.onKey = newValue }
    }

    init() {
        panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 420, height: 34),
            styleMask: [.nonactivatingPanel, .borderless],
            backing: .buffered,
            defer: false
        )
        panel.isFloatingPanel = true
        panel.level = .popUpMenu
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.isOpaque = false
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]

        background.material = .popover
        background.blendingMode = .behindWindow
        background.state = .active
        candidateView.autoresizingMask = [.width, .height]
        background.addSubview(candidateView)
        panel.contentView = background
    }

    func show(_ reply: EngineReply, near client: IMKTextInput) {
        guard reply.composing, !reply.candidates.isEmpty else {
            hide()
            return
        }
        let size = candidateView.update(reply)
        panel.setContentSize(size)
        candidateView.frame = NSRect(origin: .zero, size: size)
        background.maskImage = Self.roundedMask(radius: reply.expanded ? 14 : size.height / 2)
        // 第一个候选字和应用里的拼音左对齐。
        panel.setFrameOrigin(Self.origin(for: size, client: client, leading: candidateView.textLeading))
        panel.invalidateShadow()
        panel.orderFront(nil)
    }

    func hide() {
        panel.orderOut(nil)
    }

    /// 放在输入行下方；下面放不下就翻到上方，左右不超出屏幕。
    fileprivate static func origin(for size: NSSize, client: IMKTextInput, leading: CGFloat = 8) -> NSPoint {
        var line = NSRect.zero
        client.attributes(forCharacterIndex: 0, lineHeightRectangle: &line)
        if line.origin == .zero {
            line.origin = NSEvent.mouseLocation
        }
        var origin = NSPoint(x: line.minX - leading, y: line.minY - size.height - 6)
        let screen = NSScreen.screens.first { $0.frame.contains(line.origin) } ?? NSScreen.main
        guard let visible = screen?.visibleFrame else { return origin }
        if origin.y < visible.minY {
            origin.y = line.maxY + 6
        }
        origin.x = max(visible.minX + 4, min(origin.x, visible.maxX - size.width - 4))
        return origin
    }

    fileprivate static func roundedMask(radius: CGFloat) -> NSImage {
        let edge = radius * 2 + 1
        let image = NSImage(size: NSSize(width: edge, height: edge), flipped: false) { rect in
            NSColor.black.setFill()
            NSBezierPath(roundedRect: rect, xRadius: radius, yRadius: radius).fill()
            return true
        }
        image.capInsets = NSEdgeInsets(top: radius, left: radius, bottom: radius, right: radius)
        image.resizingMode = .stretch
        return image
    }
}

/// 切换中英文时在光标旁闪一下当前模式。
final class ModeHint {
    private let panel: NSPanel
    private let label = NSTextField(labelWithString: "")
    private var hideWork: DispatchWorkItem?
    private let size = NSSize(width: 30, height: 30)

    init() {
        panel = NSPanel(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.nonactivatingPanel, .borderless],
            backing: .buffered,
            defer: false
        )
        panel.level = .popUpMenu
        panel.backgroundColor = .clear
        panel.isOpaque = false
        panel.hidesOnDeactivate = false
        panel.ignoresMouseEvents = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]

        let background = NSVisualEffectView(frame: NSRect(origin: .zero, size: size))
        background.material = .popover
        background.state = .active
        background.maskImage = CandidatePanel.roundedMask(radius: 8)
        label.font = .systemFont(ofSize: 16)
        label.alignment = .center
        label.frame = NSRect(x: 0, y: 5, width: size.width, height: 20)
        background.addSubview(label)
        panel.contentView = background
    }

    func show(_ text: String, near client: IMKTextInput) {
        hideWork?.cancel()
        label.stringValue = text
        panel.setFrameOrigin(CandidatePanel.origin(for: size, client: client))
        panel.orderFront(nil)
        let work = DispatchWorkItem { [weak self] in self?.hide() }
        hideWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8, execute: work)
    }

    func hide() {
        hideWork?.cancel()
        panel.orderOut(nil)
    }
}

/// 菜单栏里的中英标识，只在当前输入法是小智时显示。
final class ModeStatusItem: NSObject {
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)

    override init() {
        super.init()
        show(chinese: true)
        // 本进程常年在后台，通知要立即送达。
        DistributedNotificationCenter.default().addObserver(
            self,
            selector: #selector(inputSourceChanged),
            name: Notification.Name(kTISNotifySelectedKeyboardInputSourceChanged as String),
            object: nil,
            suspensionBehavior: .deliverImmediately
        )
        inputSourceChanged()
    }

    func show(chinese: Bool) {
        item.button?.title = chinese ? "中" : "英"
    }

    @objc private func inputSourceChanged() {
        let source = TISCopyCurrentKeyboardInputSource().takeRetainedValue()
        guard let pointer = TISGetInputSourceProperty(source, kTISPropertyInputSourceID),
              let bundle = Bundle.main.bundleIdentifier else {
            item.isVisible = false
            return
        }
        let id = Unmanaged<CFString>.fromOpaque(pointer).takeUnretainedValue() as String
        item.isVisible = id.hasPrefix(bundle)
    }
}

/// 自己画候选项，并记下每块的位置供鼠标点选。
private final class CandidateView: NSView {
    private struct Cell {
        let frame: NSRect
        let text: String
        /// 只有当前行标数字。
        let number: Int?
        let selected: Bool
        let learned: Bool
        let key: String
    }

    var onKey: ((String) -> Void)?
    private var cells: [Cell] = []
    private var chevron = NSRect.zero
    private var divider = NSRect.zero
    private var scroller = NSRect.zero
    private var expanded = false

    private let textFont = NSFont.systemFont(ofSize: 16)
    private let numberFont = NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .regular)
    /// 毛玻璃里的 labelColor 会发灰，这里固定成接近纯黑（深色模式接近纯白）。
    private let labelColor = NSColor(name: nil) { appearance in
        NSColor(white: appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? 0.95 : 0.13, alpha: 1)
    }

    private let inset: CGFloat = 2
    private let rowHeight: CGFloat = 24
    private let rowGap: CGFloat = 3
    private let columnWidth: CGFloat = 64
    private let columns = 7
    private let gridRows = 5
    /// 候选文字相对格子左边的偏移，前面留给数字。
    private let textOffset: CGFloat = 15
    private let textTrailing: CGFloat = 7

    /// 第一个候选字到候选窗左边的距离。
    var textLeading: CGFloat { inset + textOffset }

    /// 数字加文字再加右边距，也就是高亮胶囊的宽度。
    private func pillWidth(_ text: String) -> CGFloat {
        textOffset + ceil((text as NSString).size(withAttributes: [.font: textFont]).width) + textTrailing
    }

    override var isFlipped: Bool { true }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    /// 按最新结果排版，返回候选窗需要的大小。
    func update(_ reply: EngineReply) -> NSSize {
        expanded = reply.expanded
        cells = []
        scroller = .zero
        let size = expanded ? layoutGrid(reply) : layoutBar(reply)
        needsDisplay = true
        return size
    }

    private func layoutBar(_ reply: EngineReply) -> NSSize {
        var x = inset
        for (i, candidate) in reply.candidates.enumerated() {
            let width = pillWidth(candidate.text)
            cells.append(cell(candidate, frame: NSRect(x: x, y: inset, width: width, height: rowHeight),
                              row: reply.page, index: i, reply: reply))
            x += width + 4
        }
        let height = rowHeight + inset * 2
        if reply.pages > 1 {
            divider = NSRect(x: x + 2, y: 7, width: 1, height: height - 14)
            chevron = NSRect(x: divider.maxX + 1, y: inset, width: 26, height: rowHeight)
            x = chevron.maxX
        } else {
            divider = .zero
            chevron = .zero
        }
        return NSSize(width: x + inset, height: height)
    }

    private func layoutGrid(_ reply: EngineReply) -> NSSize {
        let pad = inset + 4
        for (r, row) in reply.grid.enumerated() {
            var column = 0
            let y = pad + CGFloat(r) * (rowHeight + rowGap)
            for (i, candidate) in row.enumerated() {
                let frame = NSRect(x: pad + CGFloat(column) * columnWidth, y: y,
                                   width: CGFloat(candidate.span) * columnWidth, height: rowHeight)
                cells.append(cell(candidate, frame: frame, row: reply.gridFirst + r, index: i, reply: reply))
                column += candidate.span
            }
        }
        let shown = CGFloat(min(reply.grid.count, gridRows))
        let gridHeight = shown * rowHeight + max(0, shown - 1) * rowGap
        let width = pad + CGFloat(columns) * columnWidth + 30
        chevron = NSRect(x: width - 30, y: pad, width: 26, height: rowHeight)
        divider = .zero
        if reply.pages > reply.grid.count {
            let track = gridHeight - rowHeight - 4
            let length = max(16, track * CGFloat(reply.grid.count) / CGFloat(reply.pages))
            let progress = CGFloat(reply.gridFirst) / CGFloat(reply.pages - reply.grid.count)
            scroller = NSRect(x: width - 19, y: pad + rowHeight + 4 + (track - length) * progress, width: 4, height: length)
        }
        return NSSize(width: width, height: gridHeight + pad * 2)
    }

    private func cell(_ candidate: EngineCandidate, frame: NSRect, row: Int, index: Int, reply: EngineReply) -> Cell {
        let current = row == reply.page
        return Cell(
            frame: frame,
            text: candidate.text,
            number: current ? index + 1 : nil,
            selected: current && index == reply.highlight,
            learned: candidate.source == "user",
            key: "pick:\(row):\(index)"
        )
    }

    override func draw(_ dirtyRect: NSRect) {
        for cell in cells {
            if cell.selected {
                // 胶囊只包住文字，长格子里不铺满整列。
                var pill = cell.frame
                pill.size.width = min(pill.width, pillWidth(cell.text))
                NSColor.controlAccentColor.setFill()
                NSBezierPath(roundedRect: pill, xRadius: rowHeight / 2, yRadius: rowHeight / 2).fill()
            }
            let textColor: NSColor = cell.selected ? .white : labelColor
            let dimColor: NSColor = cell.selected ? NSColor.white.withAlphaComponent(0.85) : .secondaryLabelColor
            if let number = cell.number {
                let attributes: [NSAttributedString.Key: Any] = [.font: numberFont, .foregroundColor: dimColor]
                draw("\(number)", attributes, x: cell.frame.minX + 5, midY: cell.frame.midY + 1)
            }
            let attributes: [NSAttributedString.Key: Any] = [.font: textFont, .foregroundColor: textColor]
            let textWidth = draw(cell.text, attributes, x: cell.frame.minX + textOffset, midY: cell.frame.midY)
            if cell.learned {
                dimColor.setFill()
                NSBezierPath(ovalIn: NSRect(x: cell.frame.minX + textOffset + textWidth + 2, y: cell.frame.minY + 5, width: 3, height: 3)).fill()
            }
        }
        NSColor.separatorColor.setFill()
        divider.fill()
        if !scroller.isEmpty {
            NSColor.tertiaryLabelColor.setFill()
            NSBezierPath(roundedRect: scroller, xRadius: 2, yRadius: 2).fill()
        }
        drawChevron()
    }

    @discardableResult
    private func draw(_ text: String, _ attributes: [NSAttributedString.Key: Any], x: CGFloat, midY: CGFloat) -> CGFloat {
        let string = text as NSString
        let size = string.size(withAttributes: attributes)
        string.draw(at: NSPoint(x: x, y: midY - size.height / 2), withAttributes: attributes)
        return ceil(size.width)
    }

    private func drawChevron() {
        guard !chevron.isEmpty else { return }
        let configuration = NSImage.SymbolConfiguration(pointSize: 12, weight: .semibold)
            .applying(NSImage.SymbolConfiguration(paletteColors: [.tertiaryLabelColor]))
        guard let image = NSImage(systemSymbolName: expanded ? "chevron.up" : "chevron.down", accessibilityDescription: "展开候选")?
            .withSymbolConfiguration(configuration) else { return }
        let size = image.size
        let target = NSRect(x: chevron.midX - size.width / 2, y: chevron.midY - size.height / 2, width: size.width, height: size.height)
        image.draw(in: target, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
    }

    override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        if chevron.contains(point) {
            onKey?("expand")
        } else if let cell = cells.first(where: { $0.frame.contains(point) }) {
            onKey?(cell.key)
        }
    }
}
