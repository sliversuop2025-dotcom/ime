import UIKit

/// 按键气泡。
protocol KeyBubble: AnyObject {
    func show(_ key: KeyView, text: String)
    func hide()
}

/// 一个按键：点按、长按、按住连发，按下时可以弹出放大的字符。
/// 按键面和触摸区域之间留 `insets` 的间隙，间隙部分仍然响应触摸。
final class KeyView: UIView {
    private static let longPressDelay = 0.35
    private static let repeatDelay = 0.4
    private static let repeatInterval = 0.055
    private static let shadowHeight: CGFloat = 1.2

    /// 按键上的文字和图标放在这里，范围和按键面一致。
    let content = UIView()
    private let face = UIView()
    private let shadow = UIView()
    private let feedback: Feedback

    var insets: UIEdgeInsets = .zero {
        didSet { setNeedsLayout() }
    }
    private var faceColor = Theme.key
    private var pressedColor = Theme.keyPressed
    var onTap: (() -> Void)?
    var onLongPress: (() -> Void)?
    var repeats = false
    /// 按下时就触发，不等手指抬起。只给没有长按动作的键用。
    var immediate = false

    private weak var bubble: KeyBubble?
    private var bubbleText = ""
    private var timer: DispatchWorkItem?
    private var longFired = false
    private weak var tracking: UITouch?

    init(feedback: Feedback) {
        self.feedback = feedback
        super.init(frame: .zero)
        for view in [shadow, face] {
            view.layer.cornerRadius = Keys.radius
            view.isUserInteractionEnabled = false
            addSubview(view)
        }
        content.isUserInteractionEnabled = false
        addSubview(content)
        colors(face: Theme.key, pressed: Theme.keyPressed)
        isAccessibilityElement = true
        accessibilityTraits = .keyboardKey
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    func colors(face color: UIColor, pressed: UIColor) {
        faceColor = color
        pressedColor = pressed
        face.backgroundColor = tracking == nil ? color : pressed
        shadow.backgroundColor = Theme.keyShadow
        shadow.isHidden = color == .clear
    }

    func showBubble(_ target: KeyBubble?, text: String) {
        bubble = target
        bubbleText = text
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let area = bounds.inset(by: insets)
        shadow.frame = area.inset(by: UIEdgeInsets(top: KeyView.shadowHeight, left: 0, bottom: 0, right: 0))
        face.frame = area.inset(by: UIEdgeInsets(top: 0, left: 0, bottom: KeyView.shadowHeight, right: 0))
        content.frame = area
        content.subviews.forEach { child in
            if child.autoresizingMask.isEmpty {
                child.center = CGPoint(x: area.width / 2, y: area.height / 2)
            } else {
                child.frame = content.bounds
            }
        }
    }

    // MARK: 触摸

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard tracking == nil, let touch = touches.first else { return }
        tracking = touch
        longFired = false
        face.backgroundColor = pressedColor
        feedback.press()
        if !bubbleText.isEmpty {
            bubble?.show(self, text: bubbleText)
        }
        if repeats {
            schedule(KeyView.repeatDelay)
        } else if onLongPress != nil {
            schedule(KeyView.longPressDelay)
        }
        if immediate {
            onTap?()
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let tracking, touches.contains(tracking) else { return }
        let fired = longFired || immediate
        release()
        if !fired {
            onTap?()
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let tracking, touches.contains(tracking) else { return }
        release()
    }

    override func accessibilityActivate() -> Bool {
        onTap?()
        return true
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window == nil {
            release()
        }
    }

    private func schedule(_ delay: Double) {
        let work = DispatchWorkItem { [weak self] in self?.holdFired() }
        timer = work
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work)
    }

    private func holdFired() {
        longFired = true
        if repeats {
            onTap?()
            schedule(KeyView.repeatInterval)
        } else if let onLongPress {
            feedback.press()
            onLongPress()
            bubble?.hide()
        }
    }

    private func release() {
        tracking = nil
        face.backgroundColor = faceColor
        timer?.cancel()
        timer = nil
        bubble?.hide()
    }
}
