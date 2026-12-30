import Cocoa
import InputMethodKit

@objc(PinyinIMEInputController)
final class PinyinIMEInputController: IMKInputController {
    /// 所有应用共用一个中英状态。
    private static var chinese = true
    /// 单独按住 Shift 超过这个时间就不算切换。
    private static let shiftTapLimit: TimeInterval = 0.5
    private var shiftPressedAt: TimeInterval?

    override func recognizedEvents(_ sender: Any!) -> Int {
        Int(NSEvent.EventTypeMask.keyDown.rawValue | NSEvent.EventTypeMask.flagsChanged.rawValue)
    }

    override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        if let client = sender as? IMKTextInput {
            EngineHost.shared.activate(bundle: client.bundleIdentifier())
        }
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event, let client = sender as? IMKTextInput else { return false }
        if event.type == .flagsChanged {
            handleShift(event, client: client)
            // 修饰键始终放给应用，否则应用可能以为 Shift 还按着。
            return false
        }
        guard event.type == .keyDown else { return false }

        // 按过别的键，这次 Shift 就不算单独按下。英文模式下也要记，否则打大写字母会切回中文。
        shiftPressedAt = nil
        EngineHost.shared.modeHint.hide()

        if !Self.chinese {
            return false
        }

        // 带 Cmd、Ctrl、Option 的是应用快捷键；大写字母直接交给应用。
        if !event.modifierFlags.intersection([.command, .control, .option]).isEmpty {
            return false
        }
        if let first = event.characters?.first, first.isUppercase {
            return false
        }

        let context = contextBeforeCursor(client)
        if let reply = dispatch(event, context: context) {
            if reply.handled {
                apply(reply, client: client)
            }
            return reply.handled
        }
        return false
    }

    override func composedString(_ sender: Any!) -> Any! {
        // 组合串由引擎快照提供；这里返回空，避免和 marked text 重复。
        ""
    }

    override func commitComposition(_ sender: Any!) {
        guard let client = sender as? IMKTextInput else { return }
        if let reply = EngineHost.shared.key("enter", context: nil), let text = reply.commit, !text.isEmpty {
            client.insertText(text, replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
        }
        EngineHost.shared.reset()
        client.setMarkedText("", selectionRange: NSRange(location: 0, length: 0), replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
    }

    override func menu() -> NSMenu! {
        let menu = NSMenu()
        let clear = NSMenuItem(title: "清空个人记录", action: #selector(clearHistory), keyEquivalent: "")
        clear.target = self
        menu.addItem(clear)
        return menu
    }

    @objc private func clearHistory() {
        EngineHost.shared.clearHistory()
    }

    /// 单独按一下左或右 Shift 切换中英文。和别的键、鼠标组合，或按住太久都不算。
    private func handleShift(_ event: NSEvent, client: IMKTextInput) {
        let flags = event.modifierFlags.intersection([.shift, .command, .control, .option])
        let isShift = event.keyCode == 56 || event.keyCode == 60
        if isShift && flags == .shift {
            shiftPressedAt = event.timestamp
            return
        }
        defer { shiftPressedAt = nil }
        guard isShift, flags.isEmpty, let pressedAt = shiftPressedAt else { return }
        let held = event.timestamp - pressedAt
        let clicked = CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: .leftMouseDown) < held
        if held < Self.shiftTapLimit && !clicked {
            toggleLanguage(client)
        }
    }

    private func toggleLanguage(_ client: IMKTextInput) {
        // 打到一半的拼音原样上屏，当英文用。
        if let reply = EngineHost.shared.key("enter", context: nil), reply.handled {
            apply(reply, client: client)
        }
        Self.chinese.toggle()
        EngineHost.shared.modeStatus.show(chinese: Self.chinese)
        EngineHost.shared.modeHint.show(Self.chinese ? "中" : "英", near: client)
    }

    private func dispatch(_ event: NSEvent, context: String?) -> EngineReply? {
        let key = event.keyCode
        // 方向键、翻页、退格、回车、Esc、空格。
        switch key {
        case 51: return EngineHost.shared.key("backspace", context: context)
        case 36, 76: return EngineHost.shared.key("enter", context: context)
        case 53: return EngineHost.shared.key("escape", context: context)
        case 49: return EngineHost.shared.key("space", context: context)
        case 123: return EngineHost.shared.key("left", context: context)
        case 124: return EngineHost.shared.key("right", context: context)
        case 116: return EngineHost.shared.key("pageup", context: context)
        case 121: return EngineHost.shared.key("pagedown", context: context)
        case 125: return EngineHost.shared.key("down", context: context)
        case 126: return EngineHost.shared.key("up", context: context)
        case 117: // forward delete：删除高亮候选的个人记录
            return EngineHost.shared.key("delete", context: context)
        default:
            break
        }
        guard let chars = event.charactersIgnoringModifiers, let ch = chars.first else { return nil }
        if ch.isLetter || ch == "'" || ch.isNumber || ".,?!;:()\\<>".contains(ch) {
            return EngineHost.shared.key(String(ch).lowercased(), context: context)
        }
        return nil
    }

    private func apply(_ reply: EngineReply, client: IMKTextInput) {
        if let text = reply.commit, !text.isEmpty {
            client.insertText(text, replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
        }
        if reply.composing {
            // 传纯文本时系统会画成底色加粗下划线，这里指定成一条强调色细线。
            let accent = NSColor.controlAccentColor.usingColorSpace(.sRGB) ?? .systemBlue
            let marked = NSAttributedString(string: reply.preedit, attributes: [
                .underlineStyle: NSUnderlineStyle.single.rawValue,
                .underlineColor: accent,
                .markedClauseSegment: 0
            ])
            client.setMarkedText(
                marked,
                selectionRange: NSRange(location: marked.length, length: 0),
                replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
            )
            EngineHost.shared.panel.onKey = { [weak self] key in
                guard let self, let reply = EngineHost.shared.key(key, context: nil), reply.handled else { return }
                self.apply(reply, client: client)
            }
            EngineHost.shared.panel.show(reply, near: client)
        } else {
            client.setMarkedText("", selectionRange: NSRange(location: 0, length: 0), replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
            EngineHost.shared.panel.hide()
        }
    }

    private func contextBeforeCursor(_ client: IMKTextInput) -> String? {
        let selected = client.selectedRange()
        guard selected.location != NSNotFound, selected.location > 0 else { return "" }
        let start = max(0, selected.location - 64)
        let range = NSRange(location: start, length: selected.location - start)
        return client.attributedSubstring(from: range)?.string
    }
}
