import AppKit
import Foundation

/// 生成菜单栏图标和应用图标。菜单栏图标是镂空模板图，应用图标是朱红底白字。

let root = URL(fileURLWithPath: CommandLine.arguments.count > 1
    ? CommandLine.arguments[1]
    : FileManager.default.currentDirectoryPath)

func font(_ name: String, _ size: CGFloat) -> NSFont {
    NSFont(name: name, size: size) ?? NSFont.systemFont(ofSize: size, weight: .semibold)
}

func drawCentered(_ text: String, font: NSFont, color: NSColor, in rect: NSRect, dy: CGFloat = 0) {
    let attrs: [NSAttributedString.Key: Any] = [
        .font: font,
        .foregroundColor: color,
    ]
    let str = NSAttributedString(string: text, attributes: attrs)
    let size = str.size()
    let origin = NSPoint(
        x: rect.midX - size.width / 2,
        y: rect.midY - size.height / 2 + dy
    )
    str.draw(at: origin)
}

/// 菜单栏图标是模板图：系统只看透明度、自己上色。
/// 中文是实心底块、字镂空；英文是空心边框、字实心。
func writeMenuPDF(to url: URL, outlined: Bool) {
    let data = NSMutableData()
    var mediaBox = CGRect(x: 0, y: 0, width: 22, height: 16)
    guard let consumer = CGDataConsumer(data: data as CFMutableData),
          let ctx = CGContext(consumer: consumer, mediaBox: &mediaBox, nil) else {
        fputs("无法创建菜单栏 PDF\n", stderr)
        exit(1)
    }

    // 空心版多一圈边框，字缩小一点，免得贴边。
    let face = font("PingFangSC-Semibold", outlined ? 11 : 12) as CTFont
    let characters = Array("智".utf16)
    var glyphs = [CGGlyph](repeating: 0, count: characters.count)
    guard CTFontGetGlyphsForCharacters(face, characters, &glyphs, characters.count),
          let glyph = CTFontCreatePathForGlyph(face, glyphs[0], nil) else {
        fputs("无法取得字形\n", stderr)
        exit(1)
    }
    let bounds = glyph.boundingBoxOfPath
    var center = CGAffineTransform(translationX: mediaBox.midX - bounds.midX, y: mediaBox.midY - bounds.midY)
    let badge = CGPath(roundedRect: mediaBox.insetBy(dx: 0.5, dy: 0.5), cornerWidth: 4, cornerHeight: 4, transform: nil)

    let centered = glyph.copy(using: &center)!
    ctx.beginPDFPage(nil)
    ctx.setFillColor(CGColor(gray: 0, alpha: 1))
    if outlined {
        let line: CGFloat = 1.2
        let border = CGPath(roundedRect: mediaBox.insetBy(dx: 0.5 + line / 2, dy: 0.5 + line / 2),
                            cornerWidth: 3.5, cornerHeight: 3.5, transform: nil)
        ctx.addPath(border)
        ctx.setStrokeColor(CGColor(gray: 0, alpha: 1))
        ctx.setLineWidth(line)
        ctx.strokePath()
        ctx.addPath(centered)
        ctx.fillPath()
    } else {
        ctx.addPath(badge.subtracting(centered))
        ctx.fillPath(using: .evenOdd)
    }
    ctx.endPDFPage()
    ctx.closePDF()
    try! data.write(to: url)
}

func appIconImage(size: CGFloat) -> NSImage {
    let image = NSImage(size: NSSize(width: size, height: size))
    image.lockFocus()
    guard let ctx = NSGraphicsContext.current?.cgContext else {
        image.unlockFocus()
        return image
    }

    let inset = size * 0.06
    let rect = NSRect(x: inset, y: inset, width: size - inset * 2, height: size - inset * 2)
    let radius = rect.width * 0.223
    let path = NSBezierPath(roundedRect: rect, xRadius: radius, yRadius: radius)
    path.addClip()

    let colors = [
        NSColor(calibratedRed: 0.78, green: 0.22, blue: 0.18, alpha: 1).cgColor,
        NSColor(calibratedRed: 0.55, green: 0.12, blue: 0.12, alpha: 1).cgColor,
    ] as CFArray
    let gradient = CGGradient(
        colorsSpace: CGColorSpaceCreateDeviceRGB(),
        colors: colors,
        locations: [0, 1]
    )!
    ctx.drawLinearGradient(
        gradient,
        start: CGPoint(x: rect.midX, y: rect.maxY),
        end: CGPoint(x: rect.midX, y: rect.minY),
        options: []
    )

    let highlight = NSBezierPath(roundedRect: rect.insetBy(dx: size * 0.018, dy: size * 0.018),
                                 xRadius: radius * 0.92, yRadius: radius * 0.92)
    NSColor(calibratedWhite: 1, alpha: 0.10).setStroke()
    highlight.lineWidth = max(1, size * 0.012)
    highlight.stroke()

    drawCentered(
        "智",
        font: font("STSongti-SC-Black", size * 0.52),
        color: NSColor(calibratedRed: 0.99, green: 0.95, blue: 0.90, alpha: 1),
        in: rect,
        dy: -size * 0.012
    )

    image.unlockFocus()
    return image
}

func writePNG(_ image: NSImage, to url: URL) {
    guard let tiff = image.tiffRepresentation,
          let rep = NSBitmapImageRep(data: tiff),
          let png = rep.representation(using: .png, properties: [:]) else {
        fputs("无法写出 \(url.path)\n", stderr)
        exit(1)
    }
    try! png.write(to: url)
}

/// Android 自适应图标的前景层：108dp 画布，透明底，字落在中间的安全区内。
/// 直接画进位图，避免 Retina 屏把像素尺寸放大一倍。
func writeAndroidForeground(px: Int, to url: URL) {
    guard let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
    ) else {
        fputs("无法创建位图\n", stderr)
        exit(1)
    }
    let size = CGFloat(px)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    drawCentered(
        "智",
        font: font("STSongti-SC-Black", size * 0.39),
        color: NSColor(calibratedRed: 0.99, green: 0.95, blue: 0.90, alpha: 1),
        in: NSRect(x: 0, y: 0, width: size, height: size),
        dy: -size * 0.008
    )
    NSGraphicsContext.restoreGraphicsState()
    guard let png = rep.representation(using: .png, properties: [:]) else {
        fputs("无法写出 \(url.path)\n", stderr)
        exit(1)
    }
    try! png.write(to: url)
}

// 用法：swift make_icons.swift --android <res 目录>
if CommandLine.arguments.count > 2 && CommandLine.arguments[1] == "--android" {
    let res = URL(fileURLWithPath: CommandLine.arguments[2])
    let densities: [(String, Int)] = [
        ("mipmap-mdpi", 108),
        ("mipmap-hdpi", 162),
        ("mipmap-xhdpi", 216),
        ("mipmap-xxhdpi", 324),
        ("mipmap-xxxhdpi", 432),
    ]
    for (folder, px) in densities {
        let dir = res.appendingPathComponent(folder)
        try! FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        writeAndroidForeground(px: px, to: dir.appendingPathComponent("ic_launcher_foreground.png"))
    }
    print("wrote \(res.path)")
    exit(0)
}

let pdfURL = root.appendingPathComponent("xiaozhi.pdf")
writeMenuPDF(to: pdfURL, outlined: false)
let englishPDFURL = root.appendingPathComponent("xiaozhi_en.pdf")
writeMenuPDF(to: englishPDFURL, outlined: true)

let iconset = root.appendingPathComponent("AppIcon.iconset")
try? FileManager.default.removeItem(at: iconset)
try! FileManager.default.createDirectory(at: iconset, withIntermediateDirectories: true)

let sizes: [(String, Int)] = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
]
for (name, px) in sizes {
    let img = appIconImage(size: CGFloat(px))
    writePNG(img, to: iconset.appendingPathComponent(name))
}

print("wrote \(pdfURL.path)")
print("wrote \(englishPDFURL.path)")
print("wrote \(iconset.path)")
