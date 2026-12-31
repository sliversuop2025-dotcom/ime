import UIKit

/// 分类符号页。锁住时连续输入，否则输入一个就回到主键盘。
final class SymbolsPage: Page {
    private static let categories = ["常用", "中文", "英文", "括号"]
    private static let symbols: [[String]] = [
        ["，", "。", "？", "！", "：", "；", "、", "…", "～", "@", "#", "¥",
         "“", "”", "（", "）", "《", "》", "%", "&"],
        ["，", "。", "？", "！", "～", "、", "：", "#", "；", "%", "*", "——",
         "……", "&", "·", "¥", "（", "）", "“", "”", "‘", "’", "《", "》", "【", "】", "「", "」"],
        [",", ".", "?", "!", ":", ";", "\"", "'", "(", ")", "@", "#", "$", "%", "&", "*",
         "-", "+", "=", "/", "\\", "_", "|", "^", "`", "~", "<", ">", "[", "]", "{", "}"],
        ["（", "）", "【", "】", "《", "》", "「", "」", "『", "』", "〈", "〉", "〔", "〕",
         "(", ")", "[", "]", "{", "}", "<", ">"],
    ]
    private static let columns = 4

    private unowned let root: KeyboardRootView
    private let container = LinearView.row()
    private let side: SideList
    private let grid = ListScrollView()
    private var lockIcon: UIImageView?
    private var locked = false

    var view: UIView { container }

    init(root: KeyboardRootView) {
        self.root = root
        let keys = root.keys
        side = SideList(keys: keys, insetH: 2.75, insetV: 3, itemHeight: keys.tall(34))
        container.padding = UIEdgeInsets(top: keys.tall(5), left: 5, bottom: keys.tall(5), right: 5)

        let left = LinearView.column()
        let lock = keys.key(2.75, 3) { [weak self] in self?.toggleLock() }
        lockIcon = keys.icon(lock, "lock.open.fill", size: 19)
        lock.accessibilityLabel = "锁定符号页"
        left.add(lock, length: keys.tall(56))
        left.add(side, weight: 1)
        left.add(keys.text("返回", size: 16, 2.75, 3) { [unowned root] in root.showMain() }, length: keys.tall(56))
        container.add(left, weight: 59.7)

        grid.backgroundColor = Theme.key
        grid.layer.cornerRadius = Keys.radius
        container.add(grid, weight: 290.3,
                      margins: UIEdgeInsets(top: keys.tall(3), left: 2.75, bottom: keys.tall(3), right: 2.75))
        showCategory(1)
    }

    private func toggleLock() {
        locked.toggle()
        lockIcon?.image = Keys.symbol(locked ? "lock.fill" : "lock.open.fill", size: 19)
    }

    private func showCategory(_ index: Int) {
        let keys = root.keys
        side.show(SymbolsPage.categories, size: 16, selected: index) { [weak self] next in
            self?.showCategory(next)
        }
        grid.clear()
        let values = SymbolsPage.symbols[index]
        for start in stride(from: 0, to: values.count, by: SymbolsPage.columns) {
            let row = LinearView.row()
            for i in start..<start + SymbolsPage.columns {
                guard i < values.count else {
                    row.add(UIView(), weight: 1)
                    continue
                }
                let value = values[i]
                let cell = FlatButton(color: Theme.key) { [weak self] in self?.pick(value) }
                cell.text(value, size: 19)
                row.add(cell, weight: 1)
            }
            grid.add(row, height: keys.tall(49))
            grid.divider()
        }
    }

    private func pick(_ value: String) {
        root.keys.feedback.press()
        root.actions?.commit(value)
        if !locked {
            root.showMain()
        }
    }

    func update() {
        // 内容与组合状态无关。
    }
}
