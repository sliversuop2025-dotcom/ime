import UIKit

/// 颜色，和 Android 的 res/values(-night)/colors.xml 一致。
struct Theme {
    static let panel = dynamic(0xE4E4E6, 0x1F1F21)
    static let key = dynamic(0xF5F5F6, 0x3A3A3D)
    static let keyPressed = dynamic(0xD4D4D8, 0x55555A)
    static let keyShadow = UIColor { traits in
        UIColor(white: 0, alpha: traits.userInterfaceStyle == .dark ? 0.4 : 0.13)
    }
    static let text = dynamic(0x1A1A1A, 0xEDEDEF)
    static let textSecondary = dynamic(0x6E6E73, 0x9C9CA2)
    static let divider = dynamic(0xDCDCDF, 0x4A4A4E)
    static let segment = dynamic(0xD6D6D9, 0x2C2C2F)
    static let accent = dynamic(0x3B7FF6, 0x4A8AF8)
    static let accentPressed = dynamic(0x2F68CC, 0x3A6FCB)
    static let onAccent = UIColor.white

    static let pageBackground = dynamic(0xF1F1F3, 0x000000)
    static let card = dynamic(0xFFFFFF, 0x1C1C1E)
    static let pageText = dynamic(0x1A1A1A, 0xEDEDEF)
    static let pageTextSecondary = dynamic(0x8A8A8F, 0x8E8E93)
    static let pageDivider = dynamic(0xEDEDEF, 0x2C2C2E)
    static let controlOff = dynamic(0xDEDEE2, 0x48484C)
    static let tintBlue = rgb(0x3B7FF6)
    static let tintGreen = rgb(0x34B26B)
    static let tintOrange = rgb(0xF29A2E)
    static let tintGray = rgb(0x8A8A8F)

    private init() {}

    private static func rgb(_ value: UInt32) -> UIColor {
        UIColor(red: CGFloat((value >> 16) & 0xFF) / 255,
                green: CGFloat((value >> 8) & 0xFF) / 255,
                blue: CGFloat(value & 0xFF) / 255,
                alpha: 1)
    }

    private static func dynamic(_ light: UInt32, _ dark: UInt32) -> UIColor {
        let lightColor = rgb(light)
        let darkColor = rgb(dark)
        return UIColor { $0.userInterfaceStyle == .dark ? darkColor : lightColor }
    }
}
