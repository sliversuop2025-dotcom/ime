import Cocoa
import InputMethodKit

/// 简单候选窗：拼音在上，候选横排，高亮当前项。
final class CandidatePanel {
    private let panel: NSPanel
    private let preedit = NSTextField(labelWithString: "")
    private let line = NSTextField(labelWithString: "")

    init() {
        panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 420, height: 56),
            styleMask: [.nonactivatingPanel, .borderless],
            backing: .buffered,
            defer: false
        )
        panel.isFloatingPanel = true
        panel.level = .popUpMenu
        panel.backgroundColor = NSColor.windowBackgroundColor
        panel.hasShadow = true
        panel.isOpaque = false
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]

        preedit.font = NSFont.systemFont(ofSize: 12)
        preedit.textColor = .secondaryLabelColor
        line.font = NSFont.systemFont(ofSize: 16)
        let stack = NSStackView(views: [preedit, line])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 2
        stack.edgeInsets = NSEdgeInsets(top: 6, left: 8, bottom: 6, right: 8)
        panel.contentView = stack
    }

    func show(_ reply: EngineReply, near client: IMKTextInput) {
        guard reply.composing, !reply.candidates.isEmpty else {
            hide()
            return
        }
        preedit.stringValue = reply.preedit
        let parts = reply.candidates.enumerated().map { i, c -> String in
            let mark = c.source == "user" ? "*" : ""
            let item = "\(i + 1).\(c.text)\(mark)"
            return i == reply.highlight ? "[\(item)]" : item
        }
        line.stringValue = parts.joined(separator: "  ") + "  \(reply.page + 1)/\(reply.pages)"
        panel.layoutIfNeeded()
        let size = panel.contentView?.fittingSize ?? NSSize(width: 420, height: 56)
        panel.setContentSize(NSSize(width: max(280, size.width + 8), height: max(52, size.height)))

        var rect = NSRect.zero
        client.attributes(forCharacterIndex: 0, lineHeightRectangle: &rect)
        var origin = rect.origin
        origin.y -= panel.frame.height + 4
        if origin.x == 0 && origin.y == -panel.frame.height - 4 {
            origin = NSEvent.mouseLocation
            origin.y -= panel.frame.height + 12
        }
        panel.setFrameOrigin(origin)
        panel.orderFront(nil)
    }

    func hide() {
        panel.orderOut(nil)
    }
}
