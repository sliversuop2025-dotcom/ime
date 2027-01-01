import UIKit

/// 展开后的候选：全部/单字切换，九宫格时左侧可选音节。
final class ExpandedPage: Page {
    private static let columns = 5

    private unowned let root: KeyboardRootView
    private let container = CanvasView()
    private let preedit = Keys.text("", size: 12)
    private let side: SideList
    private let grid = ListScrollView()
    private var all: FlatButton?
    private var single: FlatButton?
    private var singleOnly = false
    private var shownCandidates: [Candidate]?
    private var shownSyllables: [String]?

    var view: UIView { container }

    init(root: KeyboardRootView) {
        self.root = root
        let keys = root.keys
        side = SideList(keys: keys, insetH: 2.75, insetV: 3, itemHeight: keys.tall(50))
        build()
        styleTabs()
        update()
    }

    private func build() {
        let keys = root.keys
        preedit.textAlignment = .left

        let segment = LinearView.row()
        segment.backgroundColor = Theme.segment
        segment.layer.cornerRadius = 13
        segment.padding = UIEdgeInsets(top: 2, left: 2, bottom: 2, right: 2)
        let all = tab("全部", only: false)
        let single = tab("单字", only: true)
        segment.add(all, weight: 1)
        segment.add(single, weight: 1)
        self.all = all
        self.single = single

        let collapse = FlatButton(color: .clear) { [unowned root] in root.showMain() }
        collapse.symbol("chevron.up", size: 14)
        collapse.accessibilityLabel = "收起"

        let body = LinearView.row()
        body.padding = UIEdgeInsets(top: 0, left: 5, bottom: keys.tall(5), right: 5)
        if root.layout == Prefs.layoutNine {
            body.add(side, weight: 59.7)
        }
        body.add(panel(), weight: 290.3,
                 margins: UIEdgeInsets(top: keys.tall(3), left: 2.75, bottom: 0, right: 2.75))

        for view in [preedit, segment, collapse, body] {
            container.addSubview(view)
        }
        let preedit = self.preedit
        container.arrange = { bounds in
            preedit.frame = CGRect(x: 16, y: keys.tall(2), width: bounds.width - 32, height: 14)
            segment.frame = CGRect(x: (bounds.width - 128) / 2, y: keys.tall(17), width: 128, height: keys.tall(28))
            collapse.frame = CGRect(x: bounds.width - 52, y: keys.tall(16), width: 52, height: keys.tall(32))
            let top = keys.tall(KeyboardRootView.headerHeight)
            body.frame = CGRect(x: 0, y: top, width: bounds.width, height: bounds.height - top)
        }
    }

    private func panel() -> UIView {
        let keys = root.keys
        let panel = CanvasView()
        panel.backgroundColor = Theme.key
        panel.layer.cornerRadius = Keys.radius
        panel.clipsToBounds = true
        // 留出右下角删除键的位置。
        grid.bottomPadding = keys.tall(40)
        panel.addSubview(grid)
        let delete = keys.key(1, 1) { [unowned root] in root.actions?.type("backspace") }
        delete.repeats = true
        keys.icon(delete, "delete.left.fill", size: 19)
        delete.accessibilityLabel = "删除"
        panel.addSubview(delete)
        let grid = self.grid
        panel.arrange = { bounds in
            grid.frame = bounds
            let height = keys.tall(40)
            delete.frame = CGRect(x: bounds.width - 58, y: bounds.height - height, width: 58, height: height)
        }
        return panel
    }

    private func tab(_ name: String, only: Bool) -> FlatButton {
        let tab = FlatButton(color: .clear, radius: 12) { [weak self] in
            guard let self else { return }
            root.keys.feedback.press()
            singleOnly = only
            styleTabs()
            shownCandidates = nil
            update()
        }
        tab.text(name, size: 13)
        return tab
    }

    private func styleTabs() {
        all?.color = singleOnly ? .clear : Theme.key
        single?.color = singleOnly ? Theme.key : .clear
    }

    func update() {
        preedit.text = root.preedit
        let syllables = root.syllables
        if syllables != shownSyllables {
            shownSyllables = syllables
            side.show(syllables, size: 14, selected: -1) { [unowned root] index in
                root.actions?.pickSyllable(syllables[index])
            }
        }
        let candidates = root.candidates
        if candidates == shownCandidates {
            return
        }
        shownCandidates = candidates
        fillGrid(candidates)
    }

    private func fillGrid(_ candidates: [Candidate]) {
        grid.clear()
        var row: [Int] = []
        var used = 0
        for (index, candidate) in candidates.enumerated() {
            if singleOnly && candidate.text.unicodeScalars.count != 1 {
                continue
            }
            let span = ExpandedPage.span(candidate.text)
            if used + span > ExpandedPage.columns {
                addRow(candidates, row, total: used)
                row = []
                used = 0
            }
            row.append(index)
            used += span
        }
        if !row.isEmpty {
            // 最后一行不拉伸，用空白补齐。
            addRow(candidates, row, total: ExpandedPage.columns)
        }
    }

    private static func span(_ text: String) -> Int {
        let length = text.unicodeScalars.count
        if length <= 2 {
            return 1
        }
        if length <= 4 {
            return 2
        }
        return length <= 8 ? 3 : columns
    }

    private func addRow(_ candidates: [Candidate], _ indexes: [Int], total: Int) {
        let row = LinearView.row()
        row.weightSum = CGFloat(total)
        for index in indexes {
            let text = candidates[index].text
            let cell = FlatButton(color: Theme.key) { [unowned root] in
                root.keys.feedback.press()
                root.actions?.pickCandidate(index, text: text)
            }
            cell.text(text, size: 18)
            cell.titleLabel?.lineBreakMode = .byTruncatingHead
            row.add(cell, weight: CGFloat(ExpandedPage.span(text)))
        }
        grid.add(row, height: root.keys.tall(40))
        grid.divider()
    }
}
