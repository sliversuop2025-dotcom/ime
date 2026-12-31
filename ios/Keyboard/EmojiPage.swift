import UIKit

/// 表情页。第一个分类是最近用过的。
final class EmojiPage: Page {
    private static let icons = [
        "clock", "face.smiling", "person", "pawprint", "fork.knife", "soccerball", "car", "lightbulb", "heart"]
    private static let emoji: [String] = [
        "",
        "😀 😃 😄 😁 😆 😅 🤣 😂 🙂 🙃 🫠 😉 😊 😇 🥰 😍 🤩 😘 😗 ☺️ 😚 😙 🥲 😋 😛 😜 🤪 😝 🤑 🤗 "
            + "🤭 🫢 🫣 🤫 🤔 🫡 🤐 🤨 😐 😑 😶 🫥 😏 😒 🙄 😬 😮‍💨 🤥 😌 😔 😪 🤤 😴 😷 🤒 🤕 🤢 🤮 "
            + "🤧 🥵 🥶 🥴 😵 🤯 🤠 🥳 🥸 😎 🤓 🧐 😕 🫤 😟 🙁 ☹️ 😮 😯 😲 😳 🥺 🥹 😦 😧 😨 😰 😥 "
            + "😢 😭 😱 😖 😣 😞 😓 😩 😫 🥱 😤 😡 😠 🤬 😈 👿 💀 💩 🤡 👻 👽 🤖",
        "👋 🤚 🖐️ ✋ 🖖 🫱 🫲 👌 🤌 🤏 ✌️ 🤞 🫰 🤟 🤘 🤙 👈 👉 👆 🖕 👇 ☝️ 🫵 👍 👎 ✊ 👊 🤛 🤜 👏 "
            + "🙌 🫶 👐 🤲 🤝 🙏 ✍️ 💅 🤳 💪 🦾 🦵 🦶 👂 👃 🧠 🫀 🫁 🦷 👀 👁️ 👅 👄 👶 🧒 👦 👧 "
            + "🧑 👨 👩 🧓 👴 👵 🙍 🙎 🙅 🙆 💁 🙋 🧏 🙇 🤦 🤷 🏃 🚶 💃 🕺",
        "🐶 🐱 🐭 🐹 🐰 🦊 🐻 🐼 🐨 🐯 🦁 🐮 🐷 🐸 🐵 🙈 🙉 🙊 🐔 🐧 🐦 🐤 🦆 🦅 🦉 🦇 🐺 🐗 🐴 "
            + "🦄 🐝 🐛 🦋 🐌 🐞 🐜 🐢 🐍 🦎 🐙 🦑 🦐 🦀 🐡 🐠 🐟 🐬 🐳 🐋 🦈 🐊 🐅 🐆 🦓 🐘 🦒 "
            + "🌵 🎄 🌲 🌳 🌴 🌱 🌿 ☘️ 🍀 🎍 🌷 🌹 🥀 🌺 🌸 🌼 🌻 🌞 🌝 🌚 🌙 ⭐ 🌟 ✨ ⚡ 🔥 🌈 "
            + "☀️ ⛅ ☁️ 🌧️ ⛈️ ❄️ ☃️ 💧 🌊",
        "🍏 🍎 🍐 🍊 🍋 🍌 🍉 🍇 🍓 🫐 🍈 🍒 🍑 🥭 🍍 🥥 🥝 🍅 🍆 🥑 🥦 🥬 🥒 🌶️ 🌽 🥕 🧄 🧅 "
            + "🥔 🍠 🥐 🍞 🥖 🧀 🥚 🍳 🥓 🥩 🍗 🍖 🌭 🍔 🍟 🍕 🥪 🌮 🌯 🥗 🍝 🍜 🍲 🍛 🍣 🍱 🥟 "
            + "🍤 🍙 🍚 🍘 🍥 🥮 🍢 🍡 🍧 🍨 🍦 🥧 🧁 🍰 🎂 🍮 🍭 🍬 🍫 🍿 🍩 🍪 ☕ 🍵 🧋 🥤 🍺 "
            + "🍻 🥂 🍷 🥃 🍸 🍹",
        "⚽ 🏀 🏈 ⚾ 🥎 🎾 🏐 🏉 🥏 🎱 🏓 🏸 🏒 🏑 🥍 🏏 🪃 🥅 ⛳ 🏹 🎣 🤿 🥊 🥋 🎽 🛹 🛼 🛷 ⛸️ "
            + "🥌 🎿 ⛷️ 🏂 🏆 🥇 🥈 🥉 🏅 🎖️ 🎗️ 🎫 🎟️ 🎪 🎭 🎨 🎬 🎤 🎧 🎼 🎹 🥁 🎷 🎺 🎸 🪕 🎻 🎲 "
            + "♟️ 🎯 🎳 🎮 🎰 🧩 🎉 🎊 🎈 🎁 🧧",
        "🚗 🚕 🚙 🚌 🚎 🏎️ 🚓 🚑 🚒 🚐 🛻 🚚 🚛 🚜 🛴 🚲 🛵 🏍️ 🚨 🚔 🚍 🚘 🚖 🚡 🚠 🚟 🚃 🚋 🚞 "
            + "🚝 🚄 🚅 🚈 🚂 🚆 🚇 🚊 🚉 ✈️ 🛫 🛬 🛩️ 💺 🛰️ 🚀 🛸 🚁 🛶 ⛵ 🚤 🛥️ 🛳️ ⛴️ 🚢 ⚓ ⛽ 🚧 "
            + "🚦 🚥 🗺️ 🗿 🗽 🗼 🏰 🏯 🏟️ 🎡 🎢 🎠 ⛲ ⛱️ 🏖️ 🏝️ 🏜️ 🌋 ⛰️ 🏔️ 🗻 🏕️ ⛺ 🏠 🏡 🏢 🏥 🏦 🏫",
        "⌚ 📱 💻 ⌨️ 🖥️ 🖨️ 🖱️ 🕹️ 💽 💾 💿 📷 📸 📹 🎥 📞 ☎️ 📟 📠 📺 📻 🎙️ ⏱️ ⏰ ⌛ ⏳ 📡 🔋 🔌 "
            + "💡 🔦 🕯️ 🧯 💸 💵 💴 💶 💷 💰 💳 💎 ⚖️ 🔧 🔨 ⚒️ 🛠️ ⛏️ 🔩 ⚙️ 🧱 ⛓️ 🧲 🔫 💣 🔪 🗡️ 🛡️ "
            + "📦 📫 📮 📝 💼 📁 📂 📅 📆 📇 📈 📉 📊 📋 📌 📍 📎 📏 📐 ✂️ 🔒 🔓 🔑 📚 📖",
        "❤️ 🧡 💛 💚 💙 💜 🖤 🤍 🤎 💔 ❣️ 💕 💞 💓 💗 💖 💘 💝 💟 ✅ ❌ ❗ ❓ ‼️ ⁉️ 💯 🔔 🔕 ♻️ ⚠️ "
            + "🚫 ⛔ 📵 🔞 🅰️ 🅱️ 🆎 🅾️ 🆘 🆗 🆙 🆒 🆕 🆓 0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟",
    ]
    private static let columns = 7

    private unowned let root: KeyboardRootView
    private let container = LinearView.column()
    private let grid = ListScrollView()
    private var tabs: [FlatButton] = []

    var view: UIView { container }

    init(root: KeyboardRootView) {
        self.root = root
        let keys = root.keys
        container.add(header(), length: keys.tall(52))
        grid.sidePadding = 6
        container.add(grid, weight: 1)
        container.add(tabBar(), length: keys.tall(46))
        show(Prefs.shared.recentEmoji.isEmpty ? 1 : 0)
    }

    private func header() -> UIView {
        let header = CanvasView()
        let back = FlatButton(color: .clear) { [unowned root] in root.showMain() }
        back.symbol("chevron.left", size: 16)
        back.accessibilityLabel = "返回"
        let name = Keys.text("Emoji", size: 17)
        let underline = UIView()
        underline.backgroundColor = Theme.text
        underline.layer.cornerRadius = 1
        for view in [back, name, underline] {
            header.addSubview(view)
        }
        header.arrange = { bounds in
            back.frame = CGRect(x: 0, y: 0, width: 52, height: bounds.height)
            let size = name.intrinsicContentSize
            let top = (bounds.height - size.height - 8.5) / 2
            let width = max(40, size.width)
            name.frame = CGRect(x: 52, y: top, width: width, height: size.height)
            underline.frame = CGRect(x: 52 + (width - 40) / 2, y: name.frame.maxY + 6, width: 40, height: 2.5)
        }
        return header
    }

    private func tabBar() -> UIView {
        let keys = root.keys
        let bar = CanvasView()
        let scroll = ButtonScrollView()
        for (index, icon) in EmojiPage.icons.enumerated() {
            let tab = FlatButton(color: .clear, radius: 19) { [weak self] in
                self?.root.keys.feedback.press()
                self?.show(index)
            }
            tab.symbol(icon, size: 18, color: Theme.textSecondary)
            tabs.append(tab)
            scroll.addSubview(tab)
        }
        let delete = keys.key(2, 3) { [unowned root] in root.actions?.type("backspace") }
        delete.repeats = true
        delete.colors(face: .clear, pressed: Theme.keyPressed)
        keys.icon(delete, "delete.left.fill", size: 19)
        delete.accessibilityLabel = "删除"
        bar.addSubview(scroll)
        bar.addSubview(delete)
        let tabs = self.tabs
        bar.arrange = { bounds in
            let height = keys.tall(40)
            delete.frame = CGRect(x: bounds.width - 52, y: (bounds.height - height) / 2, width: 52, height: height)
            scroll.frame = CGRect(x: 0, y: 0, width: bounds.width - 52, height: bounds.height)
            let tabHeight = keys.tall(38)
            for (index, tab) in tabs.enumerated() {
                tab.frame = CGRect(x: CGFloat(index) * 50, y: (bounds.height - tabHeight) / 2,
                                   width: 50, height: tabHeight)
            }
            scroll.contentSize = CGSize(width: CGFloat(tabs.count) * 50, height: bounds.height)
        }
        return bar
    }

    private func show(_ index: Int) {
        let keys = root.keys
        for (i, tab) in tabs.enumerated() {
            tab.color = i == index ? Theme.segment : .clear
        }
        grid.clear()
        let values = index == 0 ? Prefs.shared.recentEmoji
            : EmojiPage.emoji[index].split(separator: " ").map(String.init)
        for start in stride(from: 0, to: values.count, by: EmojiPage.columns) {
            let row = LinearView.row()
            for i in start..<start + EmojiPage.columns {
                guard i < values.count else {
                    row.add(UIView(), weight: 1)
                    continue
                }
                let value = values[i]
                let cell = FlatButton(color: .clear, radius: Keys.radius) { [unowned root] in
                    root.keys.feedback.press()
                    root.actions?.commit(value)
                    Prefs.shared.rememberEmoji(value)
                }
                cell.text(value, size: 27)
                row.add(cell, weight: 1)
            }
            grid.add(row, height: keys.tall(47))
        }
    }

    func update() {
        // 停在当前分类，避免最近使用在眼前跳动。
    }
}
