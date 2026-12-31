import UIKit

/// 键盘的根输入视图，声明它才能播放系统的按键音。
final class KeyboardInputView: UIInputView, UIInputViewAudioFeedback {
    var enableInputClicksWhenVisible: Bool { true }
}

/// 按键反馈。没有“完全访问”时系统不允许键盘震动，只有声音。
final class Feedback {
    private let sound: Bool

    init(sound: Bool) {
        self.sound = sound
    }

    func press() {
        if sound {
            UIDevice.current.playInputClick()
        }
    }
}

/// 按权重或固定长度排列子视图，对应 Android 的 LinearLayout。
/// 固定长度的先占位，剩下的空间按权重分。
final class LinearView: UIView {
    private struct Item {
        let view: UIView
        let weight: CGFloat
        let length: CGFloat
        let margins: UIEdgeInsets
    }

    private let horizontal: Bool
    private var items: [Item] = []
    var padding: UIEdgeInsets = .zero
    /// 不足这个总权重时右侧留空。
    var weightSum: CGFloat = 0

    init(horizontal: Bool) {
        self.horizontal = horizontal
        super.init(frame: .zero)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    static func row() -> LinearView { LinearView(horizontal: true) }

    static func column() -> LinearView { LinearView(horizontal: false) }

    func add(_ view: UIView, weight: CGFloat, margins: UIEdgeInsets = .zero) {
        items.append(Item(view: view, weight: weight, length: 0, margins: margins))
        addSubview(view)
    }

    func add(_ view: UIView, length: CGFloat) {
        items.append(Item(view: view, weight: 0, length: length, margins: .zero))
        addSubview(view)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let area = bounds.inset(by: padding)
        let total = horizontal ? area.width : area.height
        let fixed = items.reduce(0) { $0 + $1.length }
        let weights = max(items.reduce(0) { $0 + $1.weight }, weightSum)
        let free = max(0, total - fixed)
        var offset: CGFloat = 0
        for item in items {
            let size = item.weight > 0 ? free * item.weight / weights : item.length
            let slot = horizontal
                ? CGRect(x: area.minX + offset, y: area.minY, width: size, height: area.height)
                : CGRect(x: area.minX, y: area.minY + offset, width: area.width, height: size)
            item.view.frame = slot.inset(by: item.margins)
            offset += size
        }
    }
}

/// 子视图位置由一个闭包决定，对应 Android 里按 gravity 摆放的 FrameLayout。
final class CanvasView: UIView {
    var arrange: ((CGRect) -> Void)?

    override func layoutSubviews() {
        super.layoutSubviews()
        arrange?(bounds)
    }
}

/// 扁平按钮：按下时换底色，用在候选、网格和工具栏上。
final class FlatButton: UIButton {
    /// 没按下时的底色，选中状态靠改它来显示。
    var color: UIColor {
        didSet { backgroundColor = color }
    }

    init(color: UIColor, radius: CGFloat = 0, tap: @escaping () -> Void) {
        self.color = color
        super.init(frame: .zero)
        backgroundColor = color
        layer.cornerRadius = radius
        addAction(UIAction { _ in tap() }, for: .touchUpInside)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    override var isHighlighted: Bool {
        didSet { backgroundColor = isHighlighted ? Theme.keyPressed : color }
    }

    func text(_ value: String, size: CGFloat, color: UIColor = Theme.text) {
        setTitle(value, for: .normal)
        setTitleColor(color, for: .normal)
        titleLabel?.font = .systemFont(ofSize: size, weight: .medium)
    }

    func symbol(_ name: String, size: CGFloat, color: UIColor = Theme.text) {
        setImage(Keys.symbol(name, size: size), for: .normal)
        tintColor = color
    }
}

/// 从按钮上开始滑动也能滚动，并去掉系统在滚动边缘加的模糊。
class ButtonScrollView: UIScrollView {
    override init(frame: CGRect) {
        super.init(frame: frame)
        showsVerticalScrollIndicator = false
        showsHorizontalScrollIndicator = false
        contentInsetAdjustmentBehavior = .never
        if #available(iOS 26.0, *) {
            topEdgeEffect.isHidden = true
            leftEdgeEffect.isHidden = true
            bottomEdgeEffect.isHidden = true
            rightEdgeEffect.isHidden = true
        }
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    override func touchesShouldCancel(in view: UIView) -> Bool {
        true
    }
}

/// 竖向排列固定高度的行。
final class ListScrollView: ButtonScrollView {
    private var rows: [(view: UIView, height: CGFloat, margin: CGFloat)] = []
    var bottomPadding: CGFloat = 0
    var sidePadding: CGFloat = 0

    func add(_ view: UIView, height: CGFloat, margin: CGFloat = 0) {
        rows.append((view, height, margin))
        addSubview(view)
        setNeedsLayout()
    }

    func divider(margin: CGFloat = 0) {
        let line = UIView()
        line.backgroundColor = Theme.divider
        add(line, height: 0.5, margin: margin)
    }

    func clear() {
        rows.forEach { $0.view.removeFromSuperview() }
        rows = []
        contentOffset = .zero
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        var y: CGFloat = 0
        for row in rows {
            let inset = sidePadding + row.margin
            row.view.frame = CGRect(x: inset, y: y, width: bounds.width - inset * 2, height: row.height)
            y += row.height
        }
        let size = CGSize(width: bounds.width, height: y + bottomPadding)
        if contentSize != size {
            contentSize = size
        }
    }
}
