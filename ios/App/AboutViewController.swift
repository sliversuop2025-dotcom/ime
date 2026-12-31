import UIKit

/// 版本、模型来源和许可、数据去向。
final class AboutViewController: SettingsScreen {
    override var screenTitle: String { "关于" }

    override func viewDidLoad() {
        super.viewDidLoad()
        // 模型打包在键盘扩展里。
        let dictionary = Bundle.main.builtInPlugInsURL?
            .appendingPathComponent("XiaozhiKeyboard.appex/models/ice.bin")
        let songyan = dictionary.map { FileManager.default.fileExists(atPath: $0.path) } ?? false
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""

        let about = card()
        row(about, leading: nil, title: "版本", trailing: value(version))
        row(about, leading: nil, title: "模型",
            subtitle: songyan ? "Songyan LM 18M + 雾凇词库" : "知意 Feather E25M（zhiyi-zhen-feather-E25M）")
        row(about, leading: nil, title: "模型许可", trailing: value(songyan ? "GPL-3.0" : "Apache-2.0"))

        row(card(), leading: badge("checkmark.shield", color: Theme.tintGreen), title: "数据只在本机",
            subtitle: "键盘没有开启“完全访问”，系统不允许它联网。打字内容在手机上处理，个人记录和输入日志只存在本机。")
    }

    private func value(_ text: String) -> UILabel {
        label(text, size: 14, color: Theme.pageTextSecondary)
    }
}
