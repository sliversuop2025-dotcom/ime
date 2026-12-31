import UIKit

/// 输入与记录：是否记住常用词和输入日志，清空个人记录。
final class RecordsViewController: SettingsScreen {
    override var screenTitle: String { "输入与记录" }

    override func viewDidLoad() {
        super.viewDidLoad()
        switchRow(card(), title: "记住常用词", subtitle: "按你的选择调整候选顺序，只记在本机",
                  on: prefs.learning) { [weak self] on in
            self?.prefs.learning = on
        }
        switchRow(card(), title: "记录输入日志", subtitle: "打了什么、选了什么和前面最多 16 个字，只存本机",
                  on: prefs.journal) { [weak self] on in
            self?.prefs.journal = on
        }
        row(card(), leading: nil, title: "清空个人记录",
            subtitle: "删掉所有记住的词、搭配和输入日志，下次弹出键盘时执行") { [weak self] in
            self?.confirm()
        }
    }

    private func confirm() {
        let alert = UIAlertController(title: "清空个人记录？",
                                      message: "记住的词、搭配和输入日志会全部删除，无法恢复。",
                                      preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "取消", style: .cancel))
        alert.addAction(UIAlertAction(title: "清空", style: .destructive) { [weak self] _ in
            self?.clear()
        })
        present(alert, animated: true)
    }

    private func clear() {
        prefs.requestClear()
        let done = UIAlertController(title: "已安排清空", message: "下次弹出小智键盘时删除记录。",
                                     preferredStyle: .alert)
        done.addAction(UIAlertAction(title: "好", style: .default))
        present(done, animated: true)
    }
}
