import UIKit

/// 键盘顶部：工具栏、拼音和候选、123 页的符号条、加载提示。
final class HeaderBar: UIView {
    private static let numberStrip = [
        "?", "-", "。", ":", "=", "+", ".", "@", "#", "%", "*", "_", "~", "/", "¥", "&"]
    private static let atStrip = [
        "@", "#", ".", "/", ":", "_", "-", "~", "*", "&", "%", "+", "=", "¥"]

    private unowned let root: KeyboardRootView
    private let toolbar = CanvasView()
    private let typing = CanvasView()
    private let preedit = Keys.text("", size: 12)
    private let chipScroll = ChipScrollView()
    private let status = Keys.text("", size: 14, color: Theme.textSecondary)
    private var action: FlatButton?
    /// 候选条里的格子，换候选时复用。前 `bound` 个正在用，其余隐藏。
    private var chips: [FlatButton] = []
    private var bound = 0
    private var values: [String] = []
    private var highlighted = -1
    private var pick: (Int) -> Void = { _ in }
    /// 已经摆好位置的格子总宽。
    private var chipsWidth: CGFloat = 0
    /// 有拼音时候选靠下给它让位置，纯符号条则上下居中。
    private var stripCentered = false

    init(root: KeyboardRootView) {
        self.root = root
        super.init(frame: .zero)
        buildToolbar()
        buildTyping()
        for view in [toolbar, typing, status] {
            addSubview(view)
        }
        showToolbar()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    private func buildToolbar() {
        let toolbox = round("briefcase", "工具箱") { [unowned root] in
            root.openOverlay(KeyboardRootView.overlayToolbox)
        }
        let emoji = round("face.smiling", "表情") { [unowned root] in
            root.openOverlay(KeyboardRootView.overlayEmoji)
        }
        let hide = round("chevron.down", "收起键盘") { [unowned root] in
            root.actions?.hideKeyboard()
        }
        for button in [toolbox, emoji, hide] {
            toolbar.addSubview(button)
        }
        toolbar.arrange = { bounds in
            let y = (bounds.height - 32) / 2
            toolbox.frame = CGRect(x: 15, y: y, width: 32, height: 32)
            emoji.frame = CGRect(x: bounds.width - 59 - 32, y: y, width: 32, height: 32)
            hide.frame = CGRect(x: bounds.width - 16 - 32, y: y, width: 32, height: 32)
        }
    }

    private func round(_ icon: String, _ name: String, tap: @escaping () -> Void) -> FlatButton {
        let feedback = root.keys.feedback
        let button = FlatButton(color: Theme.key, radius: 16) {
            feedback.press()
            tap()
        }
        button.symbol(icon, size: icon.hasPrefix("chevron") ? 13 : 17)
        button.accessibilityLabel = name
        button.layer.shadowOpacity = 0.12
        button.layer.shadowOffset = CGSize(width: 0, height: 1)
        button.layer.shadowRadius = 1
        return button
    }

    private func buildTyping() {
        preedit.textAlignment = .left
        typing.addSubview(preedit)
        typing.addSubview(chipScroll)
        chipScroll.delegate = self
        chipScroll.released = { [unowned root] in root.showHeld() }
        typing.arrange = { [unowned self] bounds in
            layoutTyping(bounds)
        }
    }

    private func layoutTyping(_ bounds: CGRect) {
        let keys = root.keys
        preedit.frame = CGRect(x: 16, y: keys.tall(2), width: bounds.width - 32, height: 14)
        let height = keys.tall(32)
        let y = stripCentered ? (bounds.height - height) / 2 : bounds.height - height
        chipScroll.frame = CGRect(x: 8, y: y, width: bounds.width - 58, height: height)
        action?.frame = CGRect(x: bounds.width - 50, y: y, width: 50, height: height)
        placeChips(from: 0)
        bindMore()
    }

    /// 从第几个格子开始重新摆位置。
    private func placeChips(from first: Int) {
        let height = chipScroll.bounds.height
        var x = first == 0 ? 0 : chipsWidth
        for chip in chips[first..<bound] {
            let width = max(44, chip.intrinsicContentSize.width + 20)
            chip.frame = CGRect(x: x, y: 0, width: width, height: height)
            x += width
        }
        chipsWidth = x
        chipScroll.contentSize = CGSize(width: x, height: height)
    }

    /// 候选可能有几百个，只放到可见范围外一屏，滑动时再补，每个键才不会卡住界面。
    private func bindMore() {
        let first = bound
        let goal = chipScroll.contentOffset.x + 2 * chipScroll.bounds.width
        while bound < values.count && chipsWidth < goal {
            let from = bound
            bound = min(values.count, bound + 8)
            for index in from..<bound {
                if index == chips.count {
                    let chip = chip(index)
                    chips.append(chip)
                    chipScroll.addSubview(chip)
                }
                let on = index == highlighted
                chips[index].color = on ? Theme.key : .clear
                chips[index].text(values[index], size: 19, color: on ? Theme.accent : Theme.text)
                chips[index].isHidden = false
            }
            placeChips(from: from)
        }
        if first == 0 {
            chips[bound...].forEach { $0.isHidden = true }
        }
    }

    /// 手指正按在候选栏上。
    var touched: Bool {
        chipScroll.touched
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        toolbar.frame = bounds
        typing.frame = bounds
        status.frame = bounds
    }

    private func only(_ shown: UIView) {
        for view in [toolbar, typing, status] {
            view.isHidden = view !== shown
        }
    }

    func showToolbar() {
        only(toolbar)
    }

    func showStatus(_ message: String) {
        status.text = message
        only(status)
    }

    func showCandidates(_ spelling: String, _ candidates: [Candidate], highlight: Int) {
        only(typing)
        stripCentered = false
        preedit.text = spelling
        let texts = candidates.map(\.text)
        setChips(texts, highlight: highlight) { [unowned root] index in
            root.actions?.pickCandidate(index, text: texts[index])
        }
        if root.associating {
            // 联想占着工具栏的位置，给一个关掉的按钮。
            setAction("xmark", "关闭联想") { [unowned root] in root.actions?.clearComposing() }
            return
        }
        setAction("chevron.down", "展开候选") { [unowned root] in
            root.openOverlay(KeyboardRootView.overlayExpanded)
        }
    }

    /// 26 键 123 页顶部的符号条，右侧是关闭。
    func showNumberStrip() {
        showStrip(HeaderBar.numberStrip) { [unowned root] in root.showMain() }
    }

    /// 九宫格“@#”弹出的符号。
    func showAtStrip() {
        showStrip(HeaderBar.atStrip) { [unowned self] in showToolbar() }
    }

    private func showStrip(_ values: [String], close: @escaping () -> Void) {
        only(typing)
        stripCentered = true
        preedit.text = ""
        setChips(values, highlight: -1) { [unowned root] index in root.actions?.commit(values[index]) }
        setAction("xmark", "关闭", tap: close)
    }

    private func setChips(_ next: [String], highlight: Int, tap: @escaping (Int) -> Void) {
        values = next
        highlighted = highlight
        pick = tap
        bound = 0
        chipsWidth = 0
        chipScroll.contentOffset = .zero
        // 第一次显示时还没有宽度，等排版时再放。
        bindMore()
        typing.setNeedsLayout()
    }

    private func setAction(_ icon: String, _ name: String, tap: @escaping () -> Void) {
        action?.removeFromSuperview()
        let feedback = root.keys.feedback
        let button = FlatButton(color: .clear, radius: Keys.radius) {
            feedback.press()
            tap()
        }
        button.symbol(icon, size: 14)
        button.accessibilityLabel = name
        typing.addSubview(button)
        action = button
        typing.setNeedsLayout()
    }

    private func chip(_ index: Int) -> FlatButton {
        let feedback = root.keys.feedback
        return FlatButton(color: .clear, radius: 7) { [unowned self] in
            feedback.press()
            pick(index)
        }
    }
}

extension HeaderBar: UIScrollViewDelegate {
    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        bindMore()
    }
}

/// 候选条，知道手指是不是正按在上面。
final class ChipScrollView: ButtonScrollView {
    private(set) var touched = false
    private var presses = 0
    /// 手指离开之后调用，这时点击已经处理完。
    var released: (() -> Void)?

    override init(frame: CGRect) {
        super.init(frame: frame)
        let watcher = TouchWatcher { [weak self] down in
            guard let self else { return }
            presses += 1
            if down {
                touched = true
                return
            }
            // 滚动视图会晚一点才把点击交给按钮，等它处理完再放开。
            let press = presses
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { [weak self] in
                guard let self, press == presses else { return }
                touched = false
                released?()
            }
        }
        addGestureRecognizer(watcher)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not used")
    }
}

/// 只旁观触摸，不参与识别，也不影响按钮和滚动。
private final class TouchWatcher: UIGestureRecognizer {
    private let changed: (Bool) -> Void

    init(_ changed: @escaping (Bool) -> Void) {
        self.changed = changed
        super.init(target: nil, action: nil)
        cancelsTouchesInView = false
        delaysTouchesEnded = false
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        changed(true)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        state = .failed
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
        state = .failed
    }

    override func reset() {
        super.reset()
        changed(false)
    }

    override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }

    override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }
}
