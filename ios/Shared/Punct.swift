import Foundation

/// 中文键盘下直接上屏时的标点对应。
struct Punct {
    private static let map: [String: String] = [
        ",": "，", ".": "。", "?": "？", "!": "！", ";": "；", ":": "：",
        "(": "（", ")": "）", "\\": "、", "<": "《", ">": "》",
    ]

    private init() {}

    static func chinese(_ key: String) -> String? {
        map[key]
    }
}
