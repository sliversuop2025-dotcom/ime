import UIKit

/// 左侧的圆角竖列：标点、可选音节、运算符、符号分类。内容多时可以上下滑。
final class SideList: UIView {
    private let keys: Keys
    private let insets: UIEdgeInsets
    private let list = ListScrollView()
    var itemHeight: CGFloat

    init(keys: Keys, insetH: CGFloat, insetV: CGFloat, itemHeight: CGFloat) {
        self.keys = keys
        self.itemHeight = itemHeight
        insets = UIEdgeInsets(top: keys.tall(insetV), left: insetH, bottom: keys.tall(insetV), right: insetH)
        super.init(frame: .zero)
        list.backgroundColor = Theme.key
        list.layer.cornerRadius = Keys.radius
        list.bounces = false
        addSubview(list)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    func show(_ values: [String], size: CGFloat, selected: Int, pick: @escaping (Int) -> Void) {
        list.clear()
        let feedback = keys.feedback
        for (index, value) in values.enumerated() {
            let on = index == selected
            let item = FlatButton(color: on ? Theme.accent : Theme.key) {
                feedback.press()
                pick(index)
            }
            item.text(value, size: size, color: on ? Theme.onAccent : Theme.text)
            list.add(item, height: itemHeight)
            if index < values.count - 1 {
                list.divider(margin: 8)
            }
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        list.frame = bounds.inset(by: insets)
    }
}
