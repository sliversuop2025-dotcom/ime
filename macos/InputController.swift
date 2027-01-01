import Cocoa
import InputMethodKit

@objc(PinyinIMEInputController)
final class PinyinIMEInputController: IMKInputController {
    /// 所有应用共用一个中英状态。
    private static var chinese = true
    /// Info.plist 里的两个输入模式，菜单栏图标跟着当前模式走。
    private static let chineseMode = "local.xiaozhi.inputmethod.xiaozhi.pinyin"
    private static let englishMode = "local.xiaozhi.inputmethod.xiaozhi.english"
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

        // 带 Cmd、Ctrl、Option 的是应用快捷键。
        if !event.modifierFlags.intersection([.command, .control, .option]).isEmpty {
            return false
        }

        let context = contextBeforeCursor(client)
        if let reply = dispatch(event, context: context) {
            if reply.handled {
                apply(reply, client: client)
            } else if !reply.composing {
                EngineHost.shared.panel.hide()
            }
            return reply.handled
        }
        return false
    }

    /// 从菜单栏或系统快捷键切换模式时，系统从这里通知过来。
    override func setValue(_ value: Any!, forTag tag: Int, client sender: Any!) {
        if let mode = value as? String, mode == Self.chineseMode || mode == Self.englishMode,
           let client = sender as? IMKTextInput {
            setChinese(mode == Self.chineseMode, client: client)
        }
        super.setValue(value, forTag: tag, client: sender)
    }

    override func composedString(_ sender: Any!) -> Any! {
        // 组合串由引擎快照提供；这里返回空，避免和 marked text 重复。
        ""
    }

    override func commitComposition(_ sender: Any!) {
        guard let client = sender as? IMKTextInput else { return }
        if let reply = EngineHost.shared.key("auto:enter", context: nil), let text = reply.commit, !text.isEmpty {
            client.insertText(text, replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
        }
        EngineHost.shared.reset()
        client.setMarkedText("", selectionRange: NSRange(location: 0, length: 0), replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
    }

    override func menu() -> NSMenu! {
        let menu = NSMenu()
        menu.addItem(statsItem())
        menu.addItem(fuzzyItem())
        return menu
    }

    private func fuzzyItem() -> NSMenuItem {
        let submenu = NSMenu()
        let flags = EngineHost.shared.fuzzy
        for (index, name) in EngineHost.sounds.enumerated() {
            let item = NSMenuItem(title: name, action: #selector(toggleFuzzy(_:)), keyEquivalent: "")
            item.target = self
            item.tag = index
            item.state = flags & (1 << index) != 0 ? .on : .off
            submenu.addItem(item)
        }
        let item = NSMenuItem(title: "模糊音", action: nil, keyEquivalent: "")
        item.submenu = submenu
        return item
    }

    /// 输入法菜单的点击由系统转发，参数是一个字典，菜单项在里面。
    @objc private func toggleFuzzy(_ sender: Any?) {
        let forwarded = (sender as? [AnyHashable: Any])?[kIMKCommandMenuItemName] as? NSMenuItem
        guard let item = forwarded ?? sender as? NSMenuItem else { return }
        EngineHost.shared.fuzzy ^= 1 << item.tag
    }

    private func statsItem() -> NSMenuItem {
        let stats = TypingStatsReader.shared.snapshot()
        let title = stats.totalChars > 0
            ? "今日 \(stats.todayChars) 字 · 总计 \(Self.formatChars(stats.totalChars)) 字 · 最快 \(stats.fastest) 字/分"
            : "暂无记录"
        // 禁用的菜单项会变灰，所以保持启用，挂一个什么都不做的动作。
        let item = NSMenuItem(title: title, action: #selector(ignoreClick), keyEquivalent: "")
        item.target = self
        return item
    }

    @objc private func ignoreClick() {}

    /// 一万字起改成 xx万，整万不带小数。
    private static func formatChars(_ n: Int) -> String {
        guard n >= 10_000 else { return "\(n)" }
        let tenths = (n + 500) / 1_000
        if tenths % 10 == 0 { return "\(tenths / 10)万" }
        return "\(tenths / 10).\(tenths % 10)万"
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
        setChinese(!Self.chinese, client: client)
        client.selectMode(Self.chinese ? Self.chineseMode : Self.englishMode)
        EngineHost.shared.modeHint.show(Self.chinese ? "中" : "英", near: client)
    }

    private func setChinese(_ on: Bool, client: IMKTextInput) {
        guard Self.chinese != on else { return }
        // 打到一半的拼音或单词原样上屏。
        if let reply = EngineHost.shared.key("auto:enter", context: nil), reply.handled {
            apply(reply, client: client)
        }
        Self.chinese = on
        EngineHost.shared.setEnglish(!on)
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
        // 可见字符都交给引擎，保留 Shift 和大写锁定打出的大小写。漏给应用的话会和没上屏的拼音混在一起。
        guard let typed = event.characters?.first, typed.isASCII,
              typed.isLetter || typed.isNumber || typed.isPunctuation || typed.isSymbol else { return nil }
        return EngineHost.shared.key(String(typed), context: context)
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
            showPanel(reply, client: client)
        } else {
            client.setMarkedText("", selectionRange: NSRange(location: 0, length: 0), replacementRange: NSRange(location: NSNotFound, length: NSNotFound))
            EngineHost.shared.panel.hide()
        }
    }

    private func showPanel(_ reply: EngineReply, client: IMKTextInput) {
        EngineHost.shared.panel.onKey = { [weak self] key in
            guard let self, let reply = EngineHost.shared.key(key, context: nil), reply.handled else { return }
            self.apply(reply, client: client)
        }
        EngineHost.shared.panel.show(reply, near: client)
    }

    private func contextBeforeCursor(_ client: IMKTextInput) -> String? {
        let selected = client.selectedRange()
        guard selected.location != NSNotFound, selected.location > 0 else { return "" }
        let start = max(0, selected.location - 64)
        let range = NSRange(location: start, length: selected.location - start)
        return client.attributedSubstring(from: range)?.string
    }
}
