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
    private let chipScroll = ButtonScrollView()
    private let status = Keys.text("", size: 14, color: Theme.textSecondary)
    private var action: FlatButton?
    private var chips: [UIView] = []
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
        var x: CGFloat = 0
        for chip in chips {
            let width = max(44, chip.intrinsicContentSize.width + 20)
            chip.frame = CGRect(x: x, y: 0, width: width, height: height)
            x += width
        }
        chipScroll.contentSize = CGSize(width: x, height: height)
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
        setChips(candidates.enumerated().map { index, candidate in
            chip(candidate.text, highlighted: index == highlight) { [unowned root] in
                root.actions?.pickCandidate(index)
            }
        })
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
        setChips(values.map { value in
            chip(value, highlighted: false) { [unowned root] in root.actions?.commit(value) }
        })
        setAction("xmark", "关闭", tap: close)
    }

    private func setChips(_ next: [UIView]) {
        chips.forEach { $0.removeFromSuperview() }
        chips = next
        chips.forEach { chipScroll.addSubview($0) }
        chipScroll.contentOffset = .zero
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

    private func chip(_ text: String, highlighted: Bool, tap: @escaping () -> Void) -> UIView {
        let feedback = root.keys.feedback
        let chip = FlatButton(color: highlighted ? Theme.key : .clear, radius: 7) {
            feedback.press()
            tap()
        }
        chip.text(text, size: 19, color: highlighted ? Theme.accent : Theme.text)
        return chip
    }
}
