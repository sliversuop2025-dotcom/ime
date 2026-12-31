import UIKit

/// 首页：启用引导、试打框和各项设置入口。
final class HomeViewController: SettingsScreen, UITextViewDelegate {
    private static let keyboardIdentifier = "local.xiaozhi.ime.keyboard"

    private var guide: UIStackView?
    private let input = UITextView()
    private let placeholder = UILabel()

    override func viewDidLoad() {
        super.viewDidLoad()
        header()
        guide = card()
        tryBox()
        entries()
        NotificationCenter.default.addObserver(self, selector: #selector(refreshGuide),
                                               name: UIApplication.didBecomeActiveNotification, object: nil)
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        refreshGuide()
    }

    private func header() {
        let logo = UIImageView(image: UIImage(named: "Logo"))
        logo.layer.cornerRadius = 13
        logo.clipsToBounds = true
        size(logo, width: 56, height: 56)
        let name = label("小智输入法", size: 28, color: Theme.pageText)
        name.font = .boldSystemFont(ofSize: 28)
        let header = UIStackView(arrangedSubviews: [logo, name])
        header.alignment = .center
        header.spacing = 14
        header.isLayoutMarginsRelativeArrangement = true
        header.directionalLayoutMargins = NSDirectionalEdgeInsets(top: 24, leading: 4, bottom: 12, trailing: 4)
        content.addArrangedSubview(header)
    }

    /// 系统没有公开接口查询键盘是否已启用，读全局设置里的键盘列表。
    private var enabled: Bool {
        let keyboards = UserDefaults.standard.object(forKey: "AppleKeyboards") as? [String] ?? []
        return keyboards.contains(HomeViewController.keyboardIdentifier)
    }

    @objc private func refreshGuide() {
        guard let guide else { return }
        guide.arrangedSubviews.forEach { $0.removeFromSuperview() }
        let enabled = self.enabled
        step(guide, 1, done: enabled, title: "启用小智", detail: "在打开的页面点“键盘”，打开“小智”",
             action: "去启用") {
            if let url = URL(string: UIApplication.openSettingsURLString) {
                UIApplication.shared.open(url)
            }
        }
        step(guide, 2, done: false, title: "切换到小智", detail: "点输入框，长按地球键选择“小智”",
             action: "去试试") { [weak self] in
            self?.input.becomeFirstResponder()
        }
    }

    private func step(_ card: UIStackView, _ number: Int, done: Bool, title: String, detail: String,
                      action: String, run: @escaping () -> Void) {
        let mark: UIView
        if done {
            mark = badge("checkmark", color: Theme.tintGreen)
        } else {
            let digit = label(String(number), size: 15, color: .white)
            digit.textAlignment = .center
            digit.backgroundColor = Theme.tintBlue
            digit.layer.cornerRadius = 16
            digit.clipsToBounds = true
            size(digit, width: 32, height: 32)
            mark = digit
        }
        var button: UIButton?
        if !done {
            var style = UIButton.Configuration.filled()
            style.title = action
            style.cornerStyle = .capsule
            style.baseBackgroundColor = Theme.tintBlue
            let filled = UIButton(configuration: style)
            filled.addAction(UIAction { _ in run() }, for: .touchUpInside)
            button = filled
        }
        row(card, leading: mark, title: title, subtitle: detail, trailing: button)
    }

    private func tryBox() {
        let box = card()
        input.font = .systemFont(ofSize: 16)
        input.textColor = Theme.pageText
        input.backgroundColor = .clear
        input.textContainerInset = UIEdgeInsets(top: 18, left: 15, bottom: 18, right: 15)
        input.delegate = self
        input.heightAnchor.constraint(equalToConstant: 96).isActive = true
        box.addArrangedSubview(input)

        placeholder.text = "在这里试试打字"
        placeholder.font = input.font
        placeholder.textColor = Theme.pageTextSecondary
        placeholder.translatesAutoresizingMaskIntoConstraints = false
        input.addSubview(placeholder)
        NSLayoutConstraint.activate([
            placeholder.leadingAnchor.constraint(equalTo: input.frameLayoutGuide.leadingAnchor, constant: 20),
            placeholder.topAnchor.constraint(equalTo: input.frameLayoutGuide.topAnchor, constant: 18),
        ])
    }

    func textViewDidChange(_ textView: UITextView) {
        placeholder.isHidden = !textView.text.isEmpty
    }

    private func entries() {
        let entries = card()
        row(entries, leading: badge("keyboard", color: Theme.tintBlue), title: "键盘",
            subtitle: "布局、高度、按键效果、外观", trailing: chevron()) { [weak self] in
            self?.push(KeyboardSettingsViewController())
        }
        row(entries, leading: badge("clock.arrow.circlepath", color: Theme.tintOrange), title: "输入与记录",
            subtitle: "常用词记忆、输入日志、清空记录", trailing: chevron()) { [weak self] in
            self?.push(RecordsViewController())
        }
        row(entries, leading: badge("info", color: Theme.tintGray), title: "关于",
            subtitle: "版本、模型、隐私", trailing: chevron()) { [weak self] in
            self?.push(AboutViewController())
        }
    }

    private func push(_ screen: UIViewController) {
        view.endEditing(true)
        navigationController?.pushViewController(screen, animated: true)
    }
}
