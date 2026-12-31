import UIKit

/// 各个页面共用的按键构造。
final class Keys {
    static let radius: CGFloat = 7

    /// 键盘高度设置带来的纵向缩放。
    let scale: CGFloat
    let feedback: Feedback

    init(scale: CGFloat, feedback: Feedback) {
        self.scale = scale
        self.feedback = feedback
    }

    /// 纵向尺寸，跟随键盘高度设置。
    func tall(_ value: CGFloat) -> CGFloat {
        (value * scale).rounded()
    }

    /// 普通按键。`insetH`、`insetV` 是按键面和触摸区域之间的间隙。
    func key(_ insetH: CGFloat, _ insetV: CGFloat, _ tap: @escaping () -> Void) -> KeyView {
        let key = KeyView(feedback: feedback)
        key.onTap = tap
        face(key, insetH, insetV, insetH, insetV, accent: false)
        return key
    }

    func face(_ key: KeyView, _ left: CGFloat, _ top: CGFloat, _ right: CGFloat, _ bottom: CGFloat, accent: Bool) {
        key.colors(face: accent ? Theme.accent : Theme.key,
                   pressed: accent ? Theme.accentPressed : Theme.keyPressed)
        key.insets = UIEdgeInsets(top: tall(top), left: left, bottom: tall(bottom), right: right)
    }

    @discardableResult
    func label(_ key: KeyView, _ value: String, size: CGFloat) -> UILabel {
        let view = Keys.text(value, size: size)
        fill(key, view)
        return view
    }

    @discardableResult
    func icon(_ key: KeyView, _ name: String, size: CGFloat, color: UIColor = Theme.text) -> UIImageView {
        let view = Keys.icon(name, size: size, color: color)
        fill(key, view)
        return view
    }

    private func fill(_ key: KeyView, _ view: UIView) {
        view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        key.content.addSubview(view)
        key.setNeedsLayout()
    }

    func text(_ value: String, size: CGFloat, _ insetH: CGFloat, _ insetV: CGFloat,
              _ tap: @escaping () -> Void) -> KeyView {
        let view = key(insetH, insetV, tap)
        label(view, value, size: size)
        view.accessibilityLabel = value
        return view
    }

    /// 右上大、左下小的两行字，如“拼/英”和“。/，”。
    func pair(_ main: String, _ sub: String, _ insetH: CGFloat, _ insetV: CGFloat,
              _ tap: @escaping () -> Void) -> KeyView {
        let view = key(insetH, insetV, tap)
        let box = UIView(frame: CGRect(x: 0, y: 0, width: 27, height: 27))
        let big = Keys.text(main, size: 15)
        big.sizeToFit()
        big.frame.origin = .zero
        let small = Keys.text(sub, size: 11, color: Theme.textSecondary)
        small.sizeToFit()
        small.frame.origin = CGPoint(x: box.bounds.width - small.bounds.width,
                                     y: box.bounds.height - small.bounds.height)
        box.addSubview(big)
        box.addSubview(small)
        view.content.addSubview(box)
        view.accessibilityLabel = main + sub
        return view
    }

    /// 系统要求显示切换输入法的键时用。长按弹出输入法列表。
    func globe(_ controller: UIInputViewController, _ insetH: CGFloat, _ insetV: CGFloat) -> KeyView {
        let view = key(insetH, insetV) {}
        icon(view, "globe", size: 19)
        let button = UIButton(type: .custom)
        button.accessibilityLabel = "切换输入法"
        button.addTarget(controller, action: #selector(UIInputViewController.handleInputModeList(from:with:)),
                         for: .allTouchEvents)
        button.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(button)
        view.isAccessibilityElement = false
        return view
    }

    static func text(_ value: String, size: CGFloat, color: UIColor = Theme.text) -> UILabel {
        let label = UILabel()
        label.text = value
        // 常规字重在手机键盘上偏细，按键改用中等字重。
        label.font = .systemFont(ofSize: size, weight: .medium)
        label.textColor = color
        label.textAlignment = .center
        return label
    }

    static func symbol(_ name: String, size: CGFloat) -> UIImage? {
        UIImage(systemName: name, withConfiguration: UIImage.SymbolConfiguration(pointSize: size, weight: .medium))
    }

    static func icon(_ name: String, size: CGFloat, color: UIColor) -> UIImageView {
        let view = UIImageView(image: symbol(name, size: size))
        view.tintColor = color
        view.contentMode = .center
        return view
    }
}
