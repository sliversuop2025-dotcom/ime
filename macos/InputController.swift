import Cocoa
import InputMethodKit

@objc(PinyinIMEInputController)
final class PinyinIMEInputController: IMKInputController {
    private var chinese = true
    private var shiftDown = false
    private var shiftAlone = false
    private var rerankWork: DispatchWorkItem?

    override func recognizedEvents(_ sender: Any!) -> Int {
        Int(NSEvent.EventTypeMask.keyDown.rawValue | NSEvent.EventTypeMask.flagsChanged.rawValue)
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event, let client = sender as? IMKTextInput else { return false }
        if event.type == .flagsChanged {
            return handleShift(event)
        }
        guard event.type == .keyDown else { return false }

        // 按过别的键，这次 Shift 就不算单独按下。英文模式下也要记，否则打大写字母会切回中文。
        shiftAlone = false

        if !chinese {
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

    private func handleShift(_ event: NSEvent) -> Bool {
        let pressed = event.modifierFlags.contains(.shift)
        if pressed {
            shiftDown = true
            shiftAlone = true
            return false
        }
        defer {
            shiftDown = false
            shiftAlone = false
        }
        if shiftDown && shiftAlone {
            chinese.toggle()
            if !chinese {
                EngineHost.shared.reset()
            }
            return true
        }
        return false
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
        case 116, 121: return EngineHost.shared.key("pageup", context: context)
        case 125: return EngineHost.shared.key("pagedown", context: context)
        case 126: return EngineHost.shared.key("pageup", context: context)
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
            let marked = reply.preedit
            client.setMarkedText(
                marked,
                selectionRange: NSRange(location: marked.utf16.count, length: 0),
                replacementRange: NSRange(location: NSNotFound, length: NSNotFound)
            )
            EngineHost.shared.panel.show(reply, near: client)
            scheduleRerank(client)
        } else {
            client.setMarkedText("", selectionRange: NSRange(location: 0, length: 0), replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
            EngineHost.shared.panel.hide()
            rerankWork?.cancel()
        }
    }

    private func scheduleRerank(_ client: IMKTextInput) {
        rerankWork?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self, let reply = EngineHost.shared.rerank(), reply.composing else { return }
            self.apply(reply, client: client)
        }
        rerankWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.18, execute: work)
    }

    private func contextBeforeCursor(_ client: IMKTextInput) -> String? {
        let selected = client.selectedRange()
        guard selected.location != NSNotFound, selected.location > 0 else { return "" }
        let start = max(0, selected.location - 64)
        let range = NSRange(location: start, length: selected.location - start)
        return client.attributedSubstring(from: range)?.string
    }
}
