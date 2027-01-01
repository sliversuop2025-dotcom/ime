import UIKit

/// 26 键的 123 页：数字一行、常用符号两行。
final class NumberPage: Page {
    private static let digits = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]
    private static let symbols = ["-", "/", ":", "~", "(", ")", "…", "@", "“", "”"]
    private static let marks = ["。", "，", "、", "？", "！", "."]
    private static let insetH: CGFloat = 2.5
    private static let insetV: CGFloat = 5

    private unowned let root: KeyboardRootView
    private let container = LinearView.column()
    private var enter: EnterKey?

    var view: UIView { container }

    init(root: KeyboardRootView) {
        self.root = root
        let keys = root.keys
        let rowHeight = keys.tall(KeyboardRootView.rowHeight)

        container.add(commitRow(NumberPage.digits, size: 21), length: rowHeight)
        container.add(commitRow(NumberPage.symbols, size: 19), length: rowHeight)
        buildThird(rowHeight)
        buildBottom(rowHeight)
    }

    private func buildThird(_ rowHeight: CGFloat) {
        let keys = root.keys
        let h = NumberPage.insetH
        let v = NumberPage.insetV
        let third = LinearView.row()
        let more = keys.text("更多", size: 16, h, v) { [unowned root] in
            root.openOverlay(KeyboardRootView.overlaySymbols)
        }
        keys.face(more, h, v, 7.5, v, accent: false)
        third.add(more, weight: 52.5)
        for mark in NumberPage.marks {
            third.add(keys.text(mark, size: 19, h, v) { [unowned root] in root.actions?.commit(mark) },
                      weight: 245 / CGFloat(NumberPage.marks.count))
        }
        let delete = keys.key(h, v) { [unowned root] in root.actions?.type("backspace") }
        delete.repeats = true
        keys.face(delete, 7.5, v, h, v, accent: false)
        keys.icon(delete, "delete.left.fill", size: 19)
        delete.accessibilityLabel = "删除"
        third.add(delete, weight: 52.5)
        container.add(third, length: rowHeight)
    }

    private func buildBottom(_ rowHeight: CGFloat) {
        let keys = root.keys
        let h = NumberPage.insetH
        let v = NumberPage.insetV
        let bottom = LinearView.row()
        let back = keys.key(h, v) { [unowned root] in root.showMain() }
        keys.face(back, h, v, h, v, accent: true)
        keys.icon(back, "arrow.left", size: 19, color: Theme.onAccent)
        back.accessibilityLabel = "返回"
        bottom.add(back, weight: 65)
        let globe = root.switcher.map { keys.globe($0, h, v) }
        if let globe {
            bottom.add(globe, weight: 40)
        }
        bottom.add(keys.text("123", size: 17, h, v) { [unowned root] in
            root.showPage(KeyboardRootView.pageNumpad)
        }, weight: 41)
        let space = keys.text("空格", size: 14, h, v) { [unowned root] in root.actions?.type("space") }
        space.immediate = true
        bottom.add(space, weight: globe == nil ? 137 : 97)
        let emoji = keys.key(h, v) { [unowned root] in root.openOverlay(KeyboardRootView.overlayEmoji) }
        keys.icon(emoji, "face.smiling", size: 19)
        emoji.accessibilityLabel = "表情"
        bottom.add(emoji, weight: 40)
        let enter = EnterKey(keys: keys, insetH: h, insetV: v) { [unowned root] in
            root.actions?.type("enter")
        }
        bottom.add(enter.view, weight: 67)
        self.enter = enter
        container.add(bottom, length: rowHeight)
    }

    private func commitRow(_ values: [String], size: CGFloat) -> UIView {
        let keys = root.keys
        let row = LinearView.row()
        for value in values {
            row.add(keys.text(value, size: size, NumberPage.insetH, NumberPage.insetV) { [unowned root] in
                root.actions?.commit(value)
            }, weight: 35)
        }
        return row
    }

    func update() {
        enter?.update(composing: root.composing, action: root.enterLabel)
    }
}
