import UIKit

/// 拼音九宫格。
final class NinePage: Page {
    private static let punctuation = ["，", "。", "？", "！", "、", "：", "…", "～"]
    private static let letters = [
        ["@#", "ABC", "DEF"],
        ["GHI", "JKL", "MNO"],
        ["PQRS", "TUV", "WXYZ"],
    ]
    private static let insetH: CGFloat = 2.75
    private static let insetV: CGFloat = 3

    private unowned let root: KeyboardRootView
    private let container = LinearView.row()
    private let side: SideList
    private var first: UILabel?
    private var enter: EnterKey?
    private var shown: [String]?

    var view: UIView { container }

    init(root: KeyboardRootView) {
        self.root = root
        let keys = root.keys
        let rowHeight = keys.tall(KeyboardRootView.rowHeight)
        side = SideList(keys: keys, insetH: NinePage.insetH, insetV: NinePage.insetV,
                        itemHeight: (rowHeight * 3 - keys.tall(NinePage.insetV) * 2) / 4)
        buildLeft(rowHeight)
        buildMiddle(rowHeight)
        buildRight(rowHeight)
    }

    private func buildLeft(_ rowHeight: CGFloat) {
        let keys = root.keys
        let left = LinearView.column()
        left.add(side, length: rowHeight * 3)
        left.add(keys.text("符号", size: 16, NinePage.insetH, NinePage.insetV) { [unowned root] in
            root.openOverlay(KeyboardRootView.overlaySymbols)
        }, length: rowHeight)
        container.add(left, weight: 59.7)
    }

    private func buildMiddle(_ rowHeight: CGFloat) {
        let keys = root.keys
        let middle = LinearView.column()
        for (r, letters) in NinePage.letters.enumerated() {
            let row = LinearView.row()
            for (c, text) in letters.enumerated() {
                let digit = r * 3 + c + 1
                let key = keys.key(NinePage.insetH, NinePage.insetV) { [weak self] in
                    self?.press(digit)
                }
                key.immediate = digit != 1
                let label = keys.label(key, text, size: 18)
                key.accessibilityLabel = text
                if digit == 1 {
                    first = label
                }
                row.add(key, weight: 1)
            }
            middle.add(row, length: rowHeight)
        }

        let bottom = LinearView.row()
        let globe = root.switcher.map { keys.globe($0, NinePage.insetH, NinePage.insetV) }
        bottom.add(keys.text("123", size: 16, NinePage.insetH, NinePage.insetV) { [unowned root] in
            root.showPage(KeyboardRootView.pageNumpad)
        }, weight: 45.5)
        if let globe {
            bottom.add(globe, weight: 44)
        }
        let space = keys.text("空格", size: 14, NinePage.insetH, NinePage.insetV) { [unowned root] in
            root.actions?.type("space")
        }
        space.immediate = true
        bottom.add(space, weight: globe == nil ? 141.5 : 97.5)
        bottom.add(keys.pair("拼", "英", NinePage.insetH, NinePage.insetV) { [unowned root] in
            root.actions?.selectLayout(Prefs.layoutEnglish)
        }, weight: 44.5)
        middle.add(bottom, length: rowHeight)
        container.add(middle, weight: 230.7)
    }

    private func buildRight(_ rowHeight: CGFloat) {
        let keys = root.keys
        let right = LinearView.column()
        let delete = keys.key(NinePage.insetH, NinePage.insetV) { [unowned root] in
            root.actions?.type("backspace")
        }
        delete.repeats = true
        delete.immediate = true
        keys.icon(delete, "delete.left.fill", size: 19)
        delete.accessibilityLabel = "删除"
        right.add(delete, length: rowHeight)
        right.add(keys.text("重输", size: 16, NinePage.insetH, NinePage.insetV) { [unowned root] in
            root.actions?.clearComposing()
        }, length: rowHeight)
        let enter = EnterKey(keys: keys, insetH: NinePage.insetH, insetV: NinePage.insetV) { [unowned root] in
            root.actions?.type("enter")
        }
        right.add(enter.view, length: rowHeight * 2)
        self.enter = enter
        container.add(right, weight: 59.7)
    }

    private func press(_ digit: Int) {
        if digit != 1 {
            root.actions?.type(String(digit))
        } else if root.composing {
            root.actions?.type("'")
        } else {
            root.openSymbolStrip()
        }
    }

    func update() {
        let composing = root.composing
        first?.text = composing ? "分词" : "@#"
        enter?.update(composing: composing, action: root.enterLabel)
        let syllables = root.syllables
        let choosing = composing && !syllables.isEmpty
        let next = choosing ? syllables : NinePage.punctuation
        if next == shown {
            return
        }
        shown = next
        side.show(next, size: choosing ? 14 : 18, selected: -1) { [unowned root] index in
            if choosing {
                root.actions?.pickSyllable(next[index])
            } else {
                root.actions?.commit(next[index])
            }
        }
    }
}
