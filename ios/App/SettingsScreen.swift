import UIKit

/// 卡片里可点按的一行。右侧是控件时，点控件归控件，点别处归整行。
final class RowControl: UIControl {
    weak var accessory: UIControl?

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        guard let hit = super.hitTest(point, with: event) else { return nil }
        if let accessory, hit.isDescendant(of: accessory) {
            return hit
        }
        return self
    }

    override var isHighlighted: Bool {
        didSet {
            backgroundColor = isHighlighted && allControlEvents.contains(.touchUpInside) ? Theme.pageDivider : .clear
        }
    }
}

/// 设置页的公共部分：浅灰底、标题栏、白色圆角分组卡片和行。
class SettingsScreen: UIViewController {
    let prefs = Prefs.shared
    let content = UIStackView()

    /// 标题栏文字，空串表示不要标题栏。
    var screenTitle: String { "" }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = Theme.pageBackground

        let scroll = UIScrollView()
        scroll.keyboardDismissMode = .onDrag
        content.axis = .vertical
        content.spacing = 12
        content.isLayoutMarginsRelativeArrangement = true
        content.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 8, leading: 16, bottom: 24, trailing: 16)
        content.translatesAutoresizingMaskIntoConstraints = false
        scroll.addSubview(content)

        let root = UIStackView()
        root.axis = .vertical
        if !screenTitle.isEmpty {
            root.addArrangedSubview(titleBar(screenTitle))
        }
        root.addArrangedSubview(scroll)
        root.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(root)

        NSLayoutConstraint.activate([
            root.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor),
            root.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor),
            root.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
            // 键盘弹出时让开，试打框才不会被自己的键盘挡住。
            root.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor),
            content.leadingAnchor.constraint(equalTo: scroll.contentLayoutGuide.leadingAnchor),
            content.trailingAnchor.constraint(equalTo: scroll.contentLayoutGuide.trailingAnchor),
            content.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor),
            content.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor),
            content.widthAnchor.constraint(equalTo: scroll.frameLayoutGuide.widthAnchor),
        ])
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        applyAppearance()
    }

    func applyAppearance() {
        view.window?.overrideUserInterfaceStyle = prefs.interfaceStyle
    }

    private func titleBar(_ title: String) -> UIView {
        let back = UIButton(type: .system)
        back.setImage(symbol("chevron.left", size: 17), for: .normal)
        back.tintColor = Theme.pageText
        back.backgroundColor = Theme.card
        back.layer.cornerRadius = 22
        back.accessibilityLabel = "返回"
        back.addAction(UIAction { [weak self] _ in
            self?.navigationController?.popViewController(animated: true)
        }, for: .touchUpInside)
        size(back, width: 44, height: 44)

        let name = label(title, size: 20, color: Theme.pageText)
        name.font = .boldSystemFont(ofSize: 20)

        let bar = UIStackView(arrangedSubviews: [back, name])
        bar.alignment = .center
        bar.spacing = 12
        bar.isLayoutMarginsRelativeArrangement = true
        bar.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 8, leading: 12, bottom: 8, trailing: 16)
        return bar
    }

    // MARK: 构件

    func size(_ view: UIView, width: CGFloat, height: CGFloat) {
        view.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            view.widthAnchor.constraint(equalToConstant: width),
            view.heightAnchor.constraint(equalToConstant: height),
        ])
    }

    func symbol(_ name: String, size: CGFloat) -> UIImage? {
        UIImage(systemName: name, withConfiguration: UIImage.SymbolConfiguration(pointSize: size, weight: .medium))
    }

    func label(_ text: String, size: CGFloat, color: UIColor) -> UILabel {
        let label = UILabel()
        label.text = text
        label.font = .systemFont(ofSize: size)
        label.textColor = color
        label.numberOfLines = 0
        return label
    }

    /// 彩色方底白图标。
    func badge(_ name: String, color: UIColor) -> UIView {
        let view = UIImageView(image: symbol(name, size: 16))
        view.tintColor = .white
        view.contentMode = .center
        view.backgroundColor = color
        view.layer.cornerRadius = 9
        size(view, width: 32, height: 32)
        return view
    }

    func chevron() -> UIView {
        let view = UIImageView(image: symbol("chevron.right", size: 13))
        view.tintColor = Theme.pageTextSecondary
        view.setContentHuggingPriority(.required, for: .horizontal)
        return view
    }

    func section(_ title: String) {
        let text = label(title, size: 13, color: Theme.pageTextSecondary)
        let box = UIStackView(arrangedSubviews: [text])
        box.isLayoutMarginsRelativeArrangement = true
        box.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 8, leading: 20, bottom: 0, trailing: 20)
        content.addArrangedSubview(box)
    }

    @discardableResult
    func card() -> UIStackView {
        let card = UIStackView()
        card.axis = .vertical
        card.backgroundColor = Theme.card
        card.layer.cornerRadius = 24
        card.clipsToBounds = true
        content.addArrangedSubview(card)
        return card
    }

    /// 卡片里的一行：图标、标题和说明、右侧控件。
    @discardableResult
    func row(_ card: UIStackView, leading: UIView?, title: String, subtitle: String? = nil,
             trailing: UIView? = nil, tap: (() -> Void)? = nil) -> RowControl {
        if !card.arrangedSubviews.isEmpty {
            card.addArrangedSubview(divider(leading: leading == nil ? 20 : 64))
        }
        let words = UIStackView(arrangedSubviews: [label(title, size: 16, color: Theme.pageText)])
        words.axis = .vertical
        words.spacing = 2
        if let subtitle, !subtitle.isEmpty {
            words.addArrangedSubview(label(subtitle, size: 13, color: Theme.pageTextSecondary))
        }
        // 多出来的宽度都给文字，右侧控件保持原样大小。
        words.arrangedSubviews.forEach { $0.setContentHuggingPriority(.defaultLow - 1, for: .horizontal) }

        let line = UIStackView()
        line.alignment = .center
        line.spacing = 12
        if let leading {
            line.addArrangedSubview(leading)
        }
        line.addArrangedSubview(words)
        if let trailing {
            trailing.setContentHuggingPriority(.required, for: .horizontal)
            trailing.setContentCompressionResistancePriority(.required, for: .horizontal)
            line.addArrangedSubview(trailing)
        }
        line.translatesAutoresizingMaskIntoConstraints = false

        let row = RowControl()
        row.accessory = trailing as? UIControl
        row.addSubview(line)
        if let tap {
            row.addAction(UIAction { _ in tap() }, for: .touchUpInside)
        }
        NSLayoutConstraint.activate([
            line.leadingAnchor.constraint(equalTo: row.leadingAnchor, constant: 20),
            line.trailingAnchor.constraint(equalTo: row.trailingAnchor, constant: -20),
            line.centerYAnchor.constraint(equalTo: row.centerYAnchor),
            line.topAnchor.constraint(greaterThanOrEqualTo: row.topAnchor, constant: 14),
            row.heightAnchor.constraint(greaterThanOrEqualToConstant: 60),
        ])
        let compact = row.heightAnchor.constraint(equalToConstant: 60)
        compact.priority = .defaultLow
        compact.isActive = true
        card.addArrangedSubview(row)
        return row
    }

    private func divider(leading: CGFloat) -> UIView {
        let line = UIView()
        line.backgroundColor = Theme.pageDivider
        line.translatesAutoresizingMaskIntoConstraints = false
        let box = UIView()
        box.addSubview(line)
        NSLayoutConstraint.activate([
            line.leadingAnchor.constraint(equalTo: box.leadingAnchor, constant: leading),
            line.trailingAnchor.constraint(equalTo: box.trailingAnchor, constant: -20),
            line.topAnchor.constraint(equalTo: box.topAnchor),
            line.bottomAnchor.constraint(equalTo: box.bottomAnchor),
            line.heightAnchor.constraint(equalToConstant: 0.7),
        ])
        return box
    }

    func switchRow(_ card: UIStackView, title: String, subtitle: String? = nil, on: Bool,
                   change: @escaping (Bool) -> Void) {
        let toggle = UISwitch()
        toggle.isOn = on
        toggle.onTintColor = Theme.tintBlue
        toggle.accessibilityLabel = title
        toggle.addAction(UIAction { [weak toggle] _ in
            change(toggle?.isOn ?? false)
        }, for: .valueChanged)
        row(card, leading: nil, title: title, subtitle: subtitle, trailing: toggle) { [weak toggle] in
            guard let toggle else { return }
            toggle.setOn(!toggle.isOn, animated: true)
            change(toggle.isOn)
        }
    }
}
