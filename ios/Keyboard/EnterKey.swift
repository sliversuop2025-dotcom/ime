import UIKit

/// 回车键：平时蓝底显示编辑框要求的动作，输入拼音时变成“确定”。
final class EnterKey {
    let view: KeyView
    private let keys: Keys
    private let label: UILabel
    private let insetH: CGFloat
    private let insetV: CGFloat

    init(keys: Keys, insetH: CGFloat, insetV: CGFloat, tap: @escaping () -> Void) {
        self.keys = keys
        self.insetH = insetH
        self.insetV = insetV
        view = keys.key(insetH, insetV, tap)
        label = keys.label(view, "", size: 17)
    }

    func update(composing: Bool, action: String) {
        let accent = !composing
        keys.face(view, insetH, insetV, insetH, insetV, accent: accent)
        label.text = composing ? "确定" : action
        label.textColor = accent ? Theme.onAccent : Theme.text
        view.accessibilityLabel = label.text
    }
}
