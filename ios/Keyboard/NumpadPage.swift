import UIKit

/// 九宫格数字键盘。
final class NumpadPage: Page {
    private static let operators = ["%", "+", "-", "×", "÷", "=", "/", "*", "(", ")", ",", ":", "#", "¥"]
    private static let insetH: CGFloat = 2.75
    private static let insetV: CGFloat = 3

    private unowned let root: KeyboardRootView
    private let container = LinearView.row()
    private var enter: EnterKey?

    var view: UIView { container }

    init(root: KeyboardRootView) {
        self.root = root
        let rowHeight = root.keys.tall(KeyboardRootView.rowHeight)
        buildLeft(rowHeight)
        buildMiddle(rowHeight)
        buildRight(rowHeight)
    }

    private func buildLeft(_ rowHeight: CGFloat) {
        let keys = root.keys
        let h = NumpadPage.insetH
        let v = NumpadPage.insetV
        let left = LinearView.column()
        let side = SideList(keys: keys, insetH: h, insetV: v, itemHeight: (rowHeight * 3 - keys.tall(v) * 2) / 4)
        side.show(NumpadPage.operators, size: 19, selected: -1) { [unowned root] index in
            root.actions?.commit(NumpadPage.operators[index])
        }
        left.add(side, length: rowHeight * 3)
        left.add(keys.text("符号", size: 16, h, v) { [unowned root] in
            root.openOverlay(KeyboardRootView.overlaySymbols)
        }, length: rowHeight)
        container.add(left, weight: 59.7)
    }

    private func buildMiddle(_ rowHeight: CGFloat) {
        let keys = root.keys
        let h = NumpadPage.insetH
        let v = NumpadPage.insetV
        let middle = LinearView.column()
        for r in 0..<3 {
            let row = LinearView.row()
            for c in 1...3 {
                let digit = String(r * 3 + c)
                row.add(keys.text(digit, size: 22, h, v) { [unowned root] in root.actions?.commit(digit) },
                        weight: 1)
            }
            middle.add(row, length: rowHeight)
        }
        let bottom = LinearView.row()
        bottom.add(keys.text("返回", size: 16, h, v) { [unowned root] in root.showMain() }, weight: 1)
        bottom.add(keys.text("0", size: 22, h, v) { [unowned root] in root.actions?.commit("0") }, weight: 1)
        let space = keys.key(h, v) { [unowned root] in root.actions?.type("space") }
        keys.icon(space, "space", size: 19)
        space.accessibilityLabel = "空格"
        bottom.add(space, weight: 1)
        middle.add(bottom, length: rowHeight)
        container.add(middle, weight: 230.7)
    }

    private func buildRight(_ rowHeight: CGFloat) {
        let keys = root.keys
        let h = NumpadPage.insetH
        let v = NumpadPage.insetV
        let right = LinearView.column()
        let delete = keys.key(h, v) { [unowned root] in root.actions?.type("backspace") }
        delete.repeats = true
        keys.icon(delete, "delete.left.fill", size: 19)
        delete.accessibilityLabel = "删除"
        right.add(delete, length: rowHeight)
        right.add(keys.text(".", size: 22, h, v) { [unowned root] in root.actions?.commit(".") }, length: rowHeight)
        right.add(keys.text("@", size: 20, h, v) { [unowned root] in root.actions?.commit("@") }, length: rowHeight)
        let enter = EnterKey(keys: keys, insetH: h, insetV: v) { [unowned root] in
            root.actions?.type("enter")
        }
        right.add(enter.view, length: rowHeight)
        self.enter = enter
        container.add(right, weight: 59.7)
    }

    func update() {
        enter?.update(composing: root.composing, action: root.enterLabel)
    }
}
