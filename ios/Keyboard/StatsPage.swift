import UIKit

/// 工具箱里的打字统计。
final class StatsPage: Page {
    private unowned let root: KeyboardRootView
    private let container = LinearView.column()

    var view: UIView { container }

    init(root: KeyboardRootView) {
        self.root = root
        container.add(header(), length: root.keys.tall(64))
        container.add(body(), weight: 1)
    }

    private func header() -> UIView {
        let header = CanvasView()
        let back = FlatButton(color: .clear) { [unowned root] in
            root.openOverlay(KeyboardRootView.overlayToolbox)
        }
        back.symbol("chevron.left", size: 16)
        back.accessibilityLabel = "返回"
        let title = Keys.text("统计", size: 17)
        title.textAlignment = .left
        header.addSubview(back)
        header.addSubview(title)
        header.arrange = { bounds in
            back.frame = CGRect(x: 0, y: 0, width: 52, height: bounds.height)
            title.frame = CGRect(x: 52, y: 0, width: bounds.width - 52, height: bounds.height)
        }
        return header
    }

    private func body() -> UIView {
        let stats = TypingStatsReader.shared.snapshot()
        let panel = UIView()
        if stats.totalChars == 0 {
            let empty = Keys.text("暂无记录", size: 15, color: Theme.textSecondary)
            empty.translatesAutoresizingMaskIntoConstraints = false
            panel.addSubview(empty)
            NSLayoutConstraint.activate([
                empty.centerXAnchor.constraint(equalTo: panel.centerXAnchor),
                empty.centerYAnchor.constraint(equalTo: panel.centerYAnchor),
            ])
            return panel
        }
        let list = LinearView.column()
        list.padding = UIEdgeInsets(top: root.keys.tall(4), left: 16, bottom: root.keys.tall(12), right: 16)
        list.add(row("今日", TypingStats.formatChars(stats.todayChars), "字"), weight: 1)
        list.add(row("总计", TypingStats.formatChars(stats.totalChars), "字"), weight: 1)
        list.add(row("最快", "\(stats.fastest)", "字/分"), weight: 1)
        list.translatesAutoresizingMaskIntoConstraints = false
        panel.addSubview(list)
        NSLayoutConstraint.activate([
            list.leadingAnchor.constraint(equalTo: panel.leadingAnchor),
            list.trailingAnchor.constraint(equalTo: panel.trailingAnchor),
            list.topAnchor.constraint(equalTo: panel.topAnchor),
            list.bottomAnchor.constraint(equalTo: panel.bottomAnchor),
        ])
        return panel
    }

    private func row(_ title: String, _ value: String, _ unit: String) -> UIView {
        let card = UIView()
        card.backgroundColor = Theme.key
        card.layer.cornerRadius = Keys.radius
        let name = Keys.text(title, size: 15, color: Theme.textSecondary)
        name.textAlignment = .left
        let number = Keys.text(value + " " + unit, size: 17)
        number.textAlignment = .right
        name.translatesAutoresizingMaskIntoConstraints = false
        number.translatesAutoresizingMaskIntoConstraints = false
        card.addSubview(name)
        card.addSubview(number)
        NSLayoutConstraint.activate([
            name.leadingAnchor.constraint(equalTo: card.leadingAnchor, constant: 16),
            name.centerYAnchor.constraint(equalTo: card.centerYAnchor),
            number.trailingAnchor.constraint(equalTo: card.trailingAnchor, constant: -16),
            number.centerYAnchor.constraint(equalTo: card.centerYAnchor),
            number.leadingAnchor.constraint(greaterThanOrEqualTo: name.trailingAnchor, constant: 12),
        ])
        let wrap = UIView()
        card.translatesAutoresizingMaskIntoConstraints = false
        wrap.addSubview(card)
        NSLayoutConstraint.activate([
            card.leadingAnchor.constraint(equalTo: wrap.leadingAnchor),
            card.trailingAnchor.constraint(equalTo: wrap.trailingAnchor),
            card.topAnchor.constraint(equalTo: wrap.topAnchor, constant: 4),
            card.bottomAnchor.constraint(equalTo: wrap.bottomAnchor, constant: -4),
        ])
        return wrap
    }

    func update() {
        // 静态页面。
    }
}
