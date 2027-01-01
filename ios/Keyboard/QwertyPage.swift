import UIKit

/// 拼音 26 键和英文 26 键。
final class QwertyPage: Page {
    private static let rows = ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
    private static let insetH: CGFloat = 2.5
    private static let insetV: CGFloat = 5
    private static let doubleTap = 0.3
    private static let shiftOff = 0
    private static let shiftOnce = 1
    private static let shiftLock = 2

    private unowned let root: KeyboardRootView
    private let english: Bool
    private let container = LinearView.column()
    private var letters: [UILabel] = []
    private var letterKeys: [KeyView] = []
    private var shiftIcon: UIImageView?
    private var separatorLabel: UILabel?
    private var enter: EnterKey?
    private var shift = QwertyPage.shiftOff
    private var shiftTappedAt = 0.0

    var view: UIView { container }

    init(root: KeyboardRootView, english: Bool) {
        self.root = root
        self.english = english
        let rowHeight = root.keys.tall(KeyboardRootView.rowHeight)

        for index in 0..<2 {
            let row = LinearView.row()
            if index == 1 {
                row.add(UIView(), weight: 17.5)
            }
            addLetters(row, QwertyPage.rows[index])
            if index == 1 {
                row.add(UIView(), weight: 17.5)
            }
            container.add(row, length: rowHeight)
        }
        buildThird(rowHeight)
        buildBottom(rowHeight)
        refreshCase()
    }

    private func buildThird(_ rowHeight: CGFloat) {
        let keys = root.keys
        let h = QwertyPage.insetH
        let v = QwertyPage.insetV
        let third = LinearView.row()
        let shiftKey = keys.key(h, v) { [weak self] in self?.tapShift() }
        keys.face(shiftKey, h, v, 7.5, v, accent: false)
        shiftIcon = keys.icon(shiftKey, "arrow.up", size: 19)
        let separator = keys.label(shiftKey, "分词", size: 15)
        separator.isHidden = true
        separatorLabel = separator
        shiftKey.accessibilityLabel = "大写"
        third.add(shiftKey, weight: 52.5)
        addLetters(third, QwertyPage.rows[2])
        let delete = keys.key(h, v) { [unowned root] in root.actions?.type("backspace") }
        delete.repeats = true
        delete.immediate = true
        keys.face(delete, 7.5, v, h, v, accent: false)
        keys.icon(delete, "delete.left.fill", size: 19)
        delete.accessibilityLabel = "删除"
        third.add(delete, weight: 52.5)
        container.add(third, length: rowHeight)
    }

    private func buildBottom(_ rowHeight: CGFloat) {
        let keys = root.keys
        let h = QwertyPage.insetH
        let v = QwertyPage.insetV
        let english = self.english
        let bottom = LinearView.row()
        let globe = root.switcher.map { keys.globe($0, h, v) }
        bottom.add(keys.text("123", size: 17, h, v) { [unowned root] in
            root.showPage(KeyboardRootView.pageNumbers)
        }, weight: 65)
        if let globe {
            bottom.add(globe, weight: 40)
        }
        let commaTap: () -> Void = { [unowned root] in root.actions?.type(",") }
        let comma = english
            ? keys.text(",", size: 18, h, v, commaTap)
            : keys.pair("。", "，", h, v, commaTap)
        comma.onLongPress = { [unowned root] in root.actions?.type(".") }
        bottom.add(comma, weight: 41)
        let space = keys.text(english ? "space" : "空格", size: 14, h, v) { [unowned root] in
            root.actions?.type("space")
        }
        space.immediate = true
        bottom.add(space, weight: globe == nil ? 137 : 97)
        bottom.add(keys.pair(english ? "英" : "拼", english ? "拼" : "英", h, v) { [unowned root] in
            root.actions?.selectLayout(english ? root.chineseLayout : Prefs.layoutEnglish)
        }, weight: 40)
        let enter = EnterKey(keys: keys, insetH: h, insetV: v) { [unowned root] in
            root.actions?.type("enter")
        }
        bottom.add(enter.view, weight: 67)
        self.enter = enter
        container.add(bottom, length: rowHeight)
    }

    private func addLetters(_ row: LinearView, _ text: String) {
        let keys = root.keys
        for character in text {
            let letter = String(character)
            let key = keys.key(QwertyPage.insetH, QwertyPage.insetV) { [weak self] in
                self?.tapLetter(letter)
            }
            key.immediate = true
            letters.append(keys.label(key, letter, size: 21))
            letterKeys.append(key)
            row.add(key, weight: 35)
        }
    }

    private func tapLetter(_ letter: String) {
        let upper = shift != QwertyPage.shiftOff
        if english {
            root.actions?.type(upper ? letter.uppercased() : letter)
        } else if upper {
            root.actions?.commit(letter.uppercased())
        } else {
            root.actions?.type(letter)
        }
        if shift == QwertyPage.shiftOnce {
            shift = QwertyPage.shiftOff
            refreshCase()
        }
    }

    private func tapShift() {
        if !english && root.composing {
            root.actions?.type("'")
            return
        }
        let now = CACurrentMediaTime()
        if shift == QwertyPage.shiftOnce && now - shiftTappedAt < QwertyPage.doubleTap {
            shift = QwertyPage.shiftLock
        } else {
            shift = shift == QwertyPage.shiftOff ? QwertyPage.shiftOnce : QwertyPage.shiftOff
        }
        shiftTappedAt = now
        refreshCase()
    }

    private func refreshCase() {
        let order = QwertyPage.rows.joined()
        for (index, character) in order.enumerated() {
            let letter = String(character)
            // 中文键盘的键帽一直是大写，英文键盘跟随 shift。
            let shown = !english || shift != QwertyPage.shiftOff ? letter.uppercased() : letter
            letters[index].text = shown
            letterKeys[index].accessibilityLabel = shown
            letterKeys[index].showBubble(root.bubble, text: shown)
        }
        let icon = shift == QwertyPage.shiftLock ? "capslock" : "arrow.up"
        shiftIcon?.image = Keys.symbol(icon, size: 19)
        shiftIcon?.tintColor = shift == QwertyPage.shiftOff ? Theme.text : Theme.accent
    }

    func update() {
        let composing = !english && root.composing
        separatorLabel?.isHidden = !composing
        shiftIcon?.isHidden = composing
        // 英文键盘打到一半时回车同样只上屏单词。
        enter?.update(composing: root.composing, action: root.enterLabel)
    }
}
