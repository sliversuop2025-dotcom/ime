import Foundation
import UIKit

/// 设置项。应用写在 App Group 里，键盘没有“完全访问”时只能读；
/// 键盘自己改的内容写在扩展本地。布局两边都能改，按时间戳取后改的。
final class Prefs {
    static let shared = Prefs()

    static let group = "group.local.xiaozhi.ime"

    static let layoutNine = 0
    static let layoutQwerty = 1
    static let layoutEnglish = 2

    static let heightLow = 0
    static let heightMedium = 1
    static let heightHigh = 2

    static let appearanceSystem = 0
    static let appearanceLight = 1
    static let appearanceDark = 2

    private static let layoutKey = "layout"
    private static let chineseLayoutKey = "chinese_layout"
    private static let stampSuffix = "_at"
    /// 键盘本地的键另起名字，读共享区时不会读到本地的值。
    private static let localPrefix = "local_"
    private static let maxRecentEmoji = 28

    private let common: UserDefaults
    private let local = UserDefaults.standard
    private let isKeyboard = Bundle.main.bundlePath.hasSuffix(".appex")

    private init() {
        common = UserDefaults(suiteName: Prefs.group) ?? .standard
    }

    // MARK: 布局

    var layout: Int { latest(Prefs.layoutKey) ?? Prefs.layoutNine }

    /// 中文键盘里最近用的那个，英文切回中文时用。
    var chineseLayout: Int { latest(Prefs.chineseLayoutKey) ?? Prefs.layoutNine }

    func setLayout(_ layout: Int) {
        write(Prefs.layoutKey, layout)
        if layout != Prefs.layoutEnglish {
            write(Prefs.chineseLayoutKey, layout)
        }
    }

    /// 应用写共享区，键盘只能写本地。
    private func write(_ key: String, _ value: Int) {
        let store = isKeyboard ? local : common
        let name = isKeyboard ? Prefs.localPrefix + key : key
        store.set(value, forKey: name)
        store.set(Date().timeIntervalSince1970, forKey: name + Prefs.stampSuffix)
    }

    private func latest(_ key: String) -> Int? {
        let mine = Prefs.localPrefix + key
        if local.double(forKey: mine + Prefs.stampSuffix) > common.double(forKey: key + Prefs.stampSuffix) {
            return local.object(forKey: mine) as? Int
        }
        return common.object(forKey: key) as? Int
    }

    // MARK: 应用里的开关

    var height: Int {
        get { common.object(forKey: "height") as? Int ?? Prefs.heightMedium }
        set { common.set(newValue, forKey: "height") }
    }

    var heightScale: CGFloat {
        if height == Prefs.heightLow {
            return 0.9
        }
        return height == Prefs.heightHigh ? 1.1 : 1
    }

    var sound: Bool {
        get { common.object(forKey: "sound") as? Bool ?? false }
        set { common.set(newValue, forKey: "sound") }
    }

    var popup: Bool {
        get { common.object(forKey: "popup") as? Bool ?? true }
        set { common.set(newValue, forKey: "popup") }
    }

    var appearance: Int {
        get { common.integer(forKey: "appearance") }
        set { common.set(newValue, forKey: "appearance") }
    }

    var interfaceStyle: UIUserInterfaceStyle {
        if appearance == Prefs.appearanceLight {
            return .light
        }
        return appearance == Prefs.appearanceDark ? .dark : .unspecified
    }

    var learning: Bool {
        get { common.object(forKey: "learning") as? Bool ?? true }
        set { common.set(newValue, forKey: "learning") }
    }

    var journal: Bool {
        get { common.object(forKey: "journal") as? Bool ?? true }
        set { common.set(newValue, forKey: "journal") }
    }

    /// 打开的模糊音，按位组合，见 pime.h。
    var fuzzy: Int {
        get { common.integer(forKey: "fuzzy") }
        set { common.set(newValue, forKey: "fuzzy") }
    }

    // MARK: 清空记录

    /// 记录在键盘扩展的沙盒里，应用只能留个请求，键盘下次弹出时执行。
    func requestClear() {
        common.set(Date().timeIntervalSince1970, forKey: "clear_requested_at")
    }

    /// 有还没执行的清空请求时返回 true，并记为已处理。只在键盘里调用。
    func takeClearRequest() -> Bool {
        let requested = common.double(forKey: "clear_requested_at")
        guard requested > local.double(forKey: "clear_done_at") else { return false }
        local.set(requested, forKey: "clear_done_at")
        return true
    }

    // MARK: 最近表情

    var recentEmoji: [String] {
        local.stringArray(forKey: "recent_emoji") ?? []
    }

    func rememberEmoji(_ value: String) {
        var recent = recentEmoji.filter { $0 != value }
        recent.insert(value, at: 0)
        local.set(Array(recent.prefix(Prefs.maxRecentEmoji)), forKey: "recent_emoji")
    }
}
