import UIKit

/// 工具箱和键盘选择，两页同一种网格样式。
final class ToolboxPage: Page {
    private static let columns = 4

    private unowned let root: KeyboardRootView
    private let container = LinearView.column()
    private let layouts: Bool

    var view: UIView { container }

    init(root: KeyboardRootView, layouts: Bool) {
        self.root = root
        self.layouts = layouts
        container.add(header(), length: root.keys.tall(64))
        container.add(layouts ? layoutTiles() : toolTiles(), length: root.keys.tall(76))
    }

    private func header() -> UIView {
        let header = CanvasView()
        let layouts = self.layouts
        let back = FlatButton(color: .clear) { [unowned root] in
            if layouts {
                root.openOverlay(KeyboardRootView.overlayToolbox)
            } else {
                root.showMain()
            }
        }
        back.symbol("chevron.left", size: 16)
        back.accessibilityLabel = "返回"
        let title = Keys.text(layouts ? "键盘选择" : "工具箱", size: 17)
        title.textAlignment = .left
        header.addSubview(back)
        header.addSubview(title)
        header.arrange = { bounds in
            back.frame = CGRect(x: 0, y: 0, width: 52, height: bounds.height)
            title.frame = CGRect(x: 52, y: 0, width: bounds.width - 52, height: bounds.height)
        }
        return header
    }

    private func toolTiles() -> UIView {
        let row = tileRow()
        row.add(tile(iconView("keyboard", selected: false), "键盘选择", selected: false) { [unowned root] in
            root.openOverlay(KeyboardRootView.overlayLayouts)
        }, weight: 1)
        row.add(tile(iconView("face.smiling", selected: false), "表情", selected: false) { [unowned root] in
            root.openOverlay(KeyboardRootView.overlayEmoji)
        }, weight: 1)
        row.add(tile(iconView("chart.bar", selected: false), "统计", selected: false) { [unowned root] in
            root.openOverlay(KeyboardRootView.overlayStats)
        }, weight: 1)
        return row
    }

    private func layoutTiles() -> UIView {
        let row = tileRow()
        row.add(layoutTile("拼", "9", "拼音9键", Prefs.layoutNine), weight: 1)
        row.add(layoutTile("拼", "26", "拼音26键", Prefs.layoutQwerty), weight: 1)
        row.add(layoutTile("EN", "26", "英文26键", Prefs.layoutEnglish), weight: 1)
        return row
    }

    private func layoutTile(_ main: String, _ sub: String, _ name: String, _ layout: Int) -> UIView {
        let selected = layout == root.layout
        let color = selected ? Theme.accent : Theme.text
        let badge = UIView()
        let box = UIView(frame: CGRect(x: 0, y: 0, width: 22, height: 20))
        box.layer.cornerRadius = 4
        box.layer.borderWidth = 1.6
        box.layer.borderColor = color.resolvedColor(with: root.traitCollection).cgColor
        let big = Keys.text(main, size: main.count > 1 ? 11 : 13, color: color)
        big.font = .boldSystemFont(ofSize: big.font.pointSize)
        big.frame = box.frame
        let small = Keys.text(sub, size: 10, color: color)
        small.font = .boldSystemFont(ofSize: 10)
        small.backgroundColor = Theme.key
        small.sizeToFit()
        small.frame.origin = CGPoint(x: 28 - small.bounds.width, y: 26 - small.bounds.height)
        for view in [box, big, small] {
            badge.addSubview(view)
        }
        return tile(badge, name, selected: selected) { [unowned root] in
            root.actions?.selectLayout(layout)
        }
    }

    private func iconView(_ name: String, selected: Bool) -> UIView {
        Keys.icon(name, size: 22, color: selected ? Theme.accent : Theme.text)
    }

    private func tileRow() -> LinearView {
        let keys = root.keys
        let row = LinearView.row()
        row.padding = UIEdgeInsets(top: keys.tall(6), left: 12, bottom: keys.tall(6), right: 12)
        row.weightSum = CGFloat(ToolboxPage.columns)
        return row
    }

    private func tile(_ icon: UIView, _ name: String, selected: Bool, tap: @escaping () -> Void) -> UIView {
        let key = root.keys.key(9, 0, tap)
        let label = Keys.text(name, size: 11, color: selected ? Theme.accent : Theme.textSecondary)
        label.sizeToFit()
        // 图标在上、名字在下，整体居中。
        let width = max(28, label.bounds.width)
        let column = UIView(frame: CGRect(x: 0, y: 0, width: width, height: 32 + label.bounds.height))
        icon.frame = CGRect(x: (width - 28) / 2, y: 0, width: 28, height: 26)
        label.frame.origin = CGPoint(x: (width - label.bounds.width) / 2, y: 32)
        column.addSubview(icon)
        column.addSubview(label)
        key.content.addSubview(column)
        key.accessibilityLabel = name
        return key
    }

    func update() {
        // 静态页面。
    }
}
