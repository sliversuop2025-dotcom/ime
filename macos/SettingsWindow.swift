import Cocoa
import SwiftUI

/// 设置窗口，从输入法菜单打开。
final class SettingsWindowController: NSWindowController {
    static let shared = SettingsWindowController()

    private let model = FuzzyModel()

    private init() {
        let window = NSWindow(contentViewController: NSHostingController(rootView: SettingsView(model: model)))
        window.title = "小智设置"
        window.styleMask = [.titled, .closable]
        window.isReleasedWhenClosed = false
        super.init(window: window)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func show() {
        model.reload()
        if window?.isVisible != true { window?.center() }
        // 输入法是后台进程，不激活的话窗口会压在当前应用下面。
        NSApp.activate(ignoringOtherApps: true)
        window?.makeKeyAndOrderFront(nil)
    }
}

private struct FuzzySound: Identifiable {
    /// 和 core/include/pime.h 里的位一一对应。
    let id: Int
    let from: String
    let to: String
    let example: String

    var mask: Int { 1 << id }

    static let initials = [
        FuzzySound(id: 0, from: "z", to: "zh", example: "打 zong 可出“中”"),
        FuzzySound(id: 1, from: "c", to: "ch", example: "打 ci 可出“吃”"),
        FuzzySound(id: 2, from: "s", to: "sh", example: "打 si 可出“是”"),
        FuzzySound(id: 3, from: "n", to: "l", example: "打 nan 可出“蓝”"),
        FuzzySound(id: 4, from: "f", to: "h", example: "打 fu 可出“湖”"),
        FuzzySound(id: 5, from: "r", to: "l", example: "打 le 可出“热”"),
    ]

    static let finals = [
        FuzzySound(id: 6, from: "an", to: "ang", example: "打 fan 可出“方”"),
        FuzzySound(id: 7, from: "en", to: "eng", example: "打 fen 可出“风”"),
        FuzzySound(id: 8, from: "in", to: "ing", example: "打 xin 可出“星”"),
        FuzzySound(id: 9, from: "ian", to: "iang", example: "打 xian 可出“想”"),
        FuzzySound(id: 10, from: "uan", to: "uang", example: "打 huan 可出“黄”"),
    ]
}

private final class FuzzyModel: ObservableObject {
    @Published private(set) var flags = EngineHost.shared.fuzzy

    func reload() {
        flags = EngineHost.shared.fuzzy
    }

    func isOn(_ sound: FuzzySound) -> Bool {
        flags & sound.mask != 0
    }

    func toggle(_ sound: FuzzySound) {
        save(flags ^ sound.mask)
    }

    func set(_ sounds: [FuzzySound], on: Bool) {
        let mask = sounds.reduce(0) { $0 | $1.mask }
        save(on ? flags | mask : flags & ~mask)
    }

    private func save(_ value: Int) {
        EngineHost.shared.fuzzy = value
        flags = value
    }
}

private struct SettingsView: View {
    @ObservedObject var model: FuzzyModel

    var body: some View {
        VStack(alignment: .leading, spacing: 22) {
            header
            SoundGroup(title: "声母", sounds: FuzzySound.initials, model: model)
            SoundGroup(title: "韵母", sounds: FuzzySound.finals, model: model)
            Divider()
            footer
        }
        .padding(24)
        .frame(width: 600)
        .fixedSize(horizontal: false, vertical: true)
    }

    private var header: some View {
        HStack(spacing: 14) {
            Image(systemName: "waveform")
                .font(.system(size: 22, weight: .semibold))
                .foregroundStyle(.white)
                .frame(width: 46, height: 46)
                .background(Color.accentColor.gradient, in: RoundedRectangle(cornerRadius: 11, style: .continuous))
            VStack(alignment: .leading, spacing: 3) {
                Text("模糊音").font(.title2.weight(.semibold))
                Text("分不清的音当成同一个，点卡片开启或关闭")
                    .foregroundStyle(.secondary)
            }
            Spacer()
            let count = (FuzzySound.initials + FuzzySound.finals).filter(model.isOn).count
            Text(count == 0 ? "未开启" : "已开启 \(count) 项")
                .font(.callout.monospacedDigit())
                .foregroundStyle(count == 0 ? Color.secondary : Color.accentColor)
        }
    }

    private var footer: some View {
        HStack {
            Label("改动立即生效，只对全拼有效；读音完全正确的词仍然优先", systemImage: "info.circle")
                .font(.caption)
                .foregroundStyle(.secondary)
            Spacer()
            Button("完成") { NSApp.keyWindow?.close() }
                .keyboardShortcut(.cancelAction)
        }
    }
}

private struct SoundGroup: View {
    let title: String
    let sounds: [FuzzySound]
    @ObservedObject var model: FuzzyModel

    private let columns = Array(repeating: GridItem(.flexible(), spacing: 10), count: 3)

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(title).font(.headline)
                Spacer()
                let allOn = sounds.allSatisfy(model.isOn)
                Button(allOn ? "全部关闭" : "全部开启") { model.set(sounds, on: !allOn) }
                    .buttonStyle(.link)
            }
            LazyVGrid(columns: columns, spacing: 10) {
                ForEach(sounds) { sound in
                    SoundCard(sound: sound, isOn: model.isOn(sound)) { model.toggle(sound) }
                }
            }
        }
    }
}

private struct SoundCard: View {
    let sound: FuzzySound
    let isOn: Bool
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 10, style: .continuous)
        Button(action: action) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 6) {
                    Text(sound.from)
                    Image(systemName: "arrow.left.arrow.right")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Text(sound.to)
                    Spacer()
                    Image(systemName: isOn ? "checkmark.circle.fill" : "circle")
                        .foregroundStyle(isOn ? Color.accentColor : Color.secondary.opacity(0.5))
                }
                .font(.system(size: 17, weight: .medium, design: .rounded))
                .lineLimit(1)
                Text(sound.example)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .padding(12)
            .background(isOn ? Color.accentColor.opacity(hovering ? 0.18 : 0.11)
                             : Color.primary.opacity(hovering ? 0.09 : 0.045), in: shape)
            .overlay(shape.strokeBorder(isOn ? Color.accentColor.opacity(0.7) : Color.primary.opacity(0.08)))
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .animation(.easeOut(duration: 0.15), value: isOn)
        .animation(.easeOut(duration: 0.1), value: hovering)
        .accessibilityLabel("\(sound.from) 和 \(sound.to) 不分")
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}
