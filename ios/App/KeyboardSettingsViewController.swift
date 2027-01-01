import UIKit

/// 键盘设置：默认布局、高度、按键效果和外观。键盘下次弹出时生效。
final class KeyboardSettingsViewController: SettingsScreen {
    private static let appearances = ["跟随系统", "浅色", "深色"]
    private static let heights = ["矮", "默认", "高"]

    private let choices = UIStackView()
    private var soundsValue: UILabel?

    override var screenTitle: String { "键盘" }

    override func viewDidLoad() {
        super.viewDidLoad()
        layoutCard()
        heightCard()
        sounds()
        effects()
        appearance()
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        let count = prefs.fuzzy.nonzeroBitCount
        soundsValue?.text = count == 0 ? "关" : "\(count) 项"
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        // 缩略图的边框色画在图层上，深浅色切换后要重画。
        showChoices()
    }

    private func layoutCard() {
        let card = card()
        let heading = label("默认布局", size: 16, color: Theme.pageText)
        let headingBox = UIStackView(arrangedSubviews: [heading])
        headingBox.isLayoutMarginsRelativeArrangement = true
        headingBox.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 16, leading: 20, bottom: 4, trailing: 20)
        card.addArrangedSubview(headingBox)

        choices.distribution = .fillEqually
        choices.alignment = .top
        choices.spacing = 12
        choices.isLayoutMarginsRelativeArrangement = true
        choices.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 8, leading: 20, bottom: 14, trailing: 20)
        card.addArrangedSubview(choices)
        showChoices()
    }

    private func showChoices() {
        choices.arrangedSubviews.forEach { $0.removeFromSuperview() }
        let current = prefs.chineseLayout
        choice("拼音9键", Prefs.layoutNine, selected: current == Prefs.layoutNine, rows: [5, 5, 5, 4])
        choice("拼音26键", Prefs.layoutQwerty, selected: current == Prefs.layoutQwerty, rows: [10, 9, 9, 5])
    }

    /// 一个带缩略图的单选项，缩略图按每行键数画出来。
    private func choice(_ name: String, _ layout: Int, selected: Bool, rows: [Int]) {
        let preview = UIStackView()
        preview.axis = .vertical
        preview.spacing = 4
        preview.backgroundColor = Theme.panel
        preview.layer.cornerRadius = 12
        preview.layer.borderWidth = 2
        preview.layer.borderColor = (selected ? Theme.tintBlue : Theme.panel)
            .resolvedColor(with: traitCollection).cgColor
        preview.isLayoutMarginsRelativeArrangement = true
        preview.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 12, leading: 8, bottom: 10, trailing: 8)
        for count in rows {
            let line = UIStackView()
            line.distribution = .fillEqually
            line.spacing = 3
            for _ in 0..<count {
                let key = UIView()
                key.backgroundColor = Theme.key
                key.layer.cornerRadius = 3
                key.heightAnchor.constraint(equalToConstant: 16).isActive = true
                line.addArrangedSubview(key)
            }
            preview.addArrangedSubview(line)
        }

        let color = selected ? Theme.tintBlue : Theme.pageTextSecondary
        let mark = UIImageView(image: symbol(selected ? "largecircle.fill.circle" : "circle", size: 14))
        mark.tintColor = color
        let title = UIStackView(arrangedSubviews: [mark, label(name, size: 15, color: color)])
        title.spacing = 4
        title.alignment = .center

        let option = UIStackView(arrangedSubviews: [preview, title])
        option.axis = .vertical
        option.alignment = .center
        option.spacing = 10
        option.isUserInteractionEnabled = false
        option.translatesAutoresizingMaskIntoConstraints = false

        let control = UIControl()
        control.isAccessibilityElement = true
        control.accessibilityLabel = name
        control.accessibilityTraits = selected ? [.button, .selected] : .button
        control.addSubview(option)
        control.addAction(UIAction { [weak self] _ in
            self?.prefs.setLayout(layout)
            self?.showChoices()
        }, for: .touchUpInside)
        NSLayoutConstraint.activate([
            option.leadingAnchor.constraint(equalTo: control.leadingAnchor),
            option.trailingAnchor.constraint(equalTo: control.trailingAnchor),
            option.topAnchor.constraint(equalTo: control.topAnchor),
            option.bottomAnchor.constraint(equalTo: control.bottomAnchor),
            preview.widthAnchor.constraint(equalTo: option.widthAnchor),
        ])
        choices.addArrangedSubview(control)
    }

    private func heightCard() {
        let card = card()
        let value = label(KeyboardSettingsViewController.heights[prefs.height], size: 14,
                          color: Theme.pageTextSecondary)
        row(card, leading: nil, title: "键盘高度", trailing: value)

        let slider = UISlider()
        slider.minimumValue = Float(Prefs.heightLow)
        slider.maximumValue = Float(Prefs.heightHigh)
        slider.value = Float(prefs.height)
        slider.minimumTrackTintColor = Theme.tintBlue
        slider.accessibilityLabel = "键盘高度"
        slider.addAction(UIAction { [weak self, weak slider] _ in
            guard let self, let slider else { return }
            let height = Int(slider.value.rounded())
            slider.value = Float(height)
            value.text = KeyboardSettingsViewController.heights[height]
            prefs.height = height
        }, for: .valueChanged)
        let box = UIStackView(arrangedSubviews: [slider])
        box.isLayoutMarginsRelativeArrangement = true
        box.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 0, leading: 20, bottom: 14, trailing: 20)
        card.addArrangedSubview(box)
    }

    private func sounds() {
        section("输入")
        let card = card()
        let value = label("关", size: 14, color: Theme.pageTextSecondary)
        soundsValue = value
        let trailing = UIStackView(arrangedSubviews: [value, chevron()])
        trailing.spacing = 8
        trailing.alignment = .center
        row(card, leading: nil, title: "模糊音", subtitle: "分不清的音当成同一个，只对 26 键全拼有效",
            trailing: trailing) { [weak self] in
            self?.navigationController?.pushViewController(FuzzySettingsViewController(), animated: true)
        }
    }

    private func effects() {
        section("按键效果")
        let card = card()
        switchRow(card, title: "按键声音", subtitle: "同时需要打开系统的键盘点按声音", on: prefs.sound) { [weak self] on in
            self?.prefs.sound = on
        }
        switchRow(card, title: "26 键按键气泡", subtitle: "按下字母时在上方放大显示", on: prefs.popup) { [weak self] on in
            self?.prefs.popup = on
        }
    }

    private func appearance() {
        section("显示")
        let card = card()
        let value = label(KeyboardSettingsViewController.appearances[prefs.appearance], size: 14,
                          color: Theme.pageTextSecondary)
        let trailing = UIStackView(arrangedSubviews: [value, chevron()])
        trailing.spacing = 8
        trailing.alignment = .center
        row(card, leading: nil, title: "夜间模式", trailing: trailing) { [weak self] in
            self?.chooseAppearance(value)
        }
    }

    private func chooseAppearance(_ value: UILabel) {
        let sheet = UIAlertController(title: "夜间模式", message: nil, preferredStyle: .actionSheet)
        for (index, name) in KeyboardSettingsViewController.appearances.enumerated() {
            sheet.addAction(UIAlertAction(title: name, style: .default) { [weak self] _ in
                self?.prefs.appearance = index
                value.text = name
                self?.applyAppearance()
            })
        }
        sheet.addAction(UIAlertAction(title: "取消", style: .cancel))
        sheet.popoverPresentationController?.sourceView = value
        present(sheet, animated: true)
    }
}

/// 模糊音开关，每一类单独开。
final class FuzzySettingsViewController: SettingsScreen {
    /// 和 pime.h 里的位一一对应。
    private static let sounds = ["z = zh", "c = ch", "s = sh", "n = l", "f = h", "r = l",
                                 "an = ang", "en = eng", "in = ing", "ian = iang", "uan = uang"]

    override var screenTitle: String { "模糊音" }

    override func viewDidLoad() {
        super.viewDidLoad()
        let card = card()
        for (index, name) in FuzzySettingsViewController.sounds.enumerated() {
            let flag = 1 << index
            switchRow(card, title: name, on: prefs.fuzzy & flag != 0) { [weak self] on in
                guard let self else { return }
                prefs.fuzzy = on ? prefs.fuzzy | flag : prefs.fuzzy & ~flag
            }
        }
    }
}
