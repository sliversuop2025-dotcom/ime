package local.xiaozhi.ime;

import android.view.View;
import android.view.ViewGroup;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import org.apache.commons.lang3.StringUtils;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** 表情页。第一个分类是最近用过的。 */
final class EmojiPage implements Page {
    private static final String[] ICONS = {
            "gmd_history", "gmd_sentiment_satisfied", "gmd_emoji_people", "gmd_pets",
            "gmd_emoji_food_beverage", "gmd_sports_soccer", "gmd_emoji_transportation",
            "gmd_emoji_objects", "gmd_emoji_symbols"};
    private static final String[] EMOJI = {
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
                    + "🚫 ⛔ 📵 🔞 🅰️ 🅱️ 🆎 🅾️ 🆘 🆗 🆙 🆒 🆕 🆓 0️⃣ 1️⃣ 2️⃣ 3️⃣ 4️⃣ 5️⃣ 6️⃣ 7️⃣ 8️⃣ 9️⃣ 🔟"};
    private static final int COLUMNS = 7;
    private static final int MAX_RECENT = 28;

    private final KeyboardRoot root;
    private final LinearLayout view;
    private final LinearLayout grid;
    private final ScrollView scroll;
    private final List<ImageView> tabs = new ArrayList<>();
    private int category = 1;

    EmojiPage(KeyboardRoot root) {
        this.root = root;
        Keys keys = root.keys();
        Palette palette = keys.palette;

        view = keys.column();
        view.addView(header(), Keys.high(palette.tall(52)));

        scroll = new ScrollView(palette.context);
        scroll.setVerticalScrollBarEnabled(false);
        grid = keys.column();
        grid.setPadding(palette.dp(6), 0, palette.dp(6), 0);
        scroll.addView(grid);
        view.addView(scroll, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));

        LinearLayout bar = keys.row();
        HorizontalScrollView tabScroll = new HorizontalScrollView(palette.context);
        tabScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout tabRow = keys.row();
        for (int i = 0; i < ICONS.length; i++) {
            final int index = i;
            ImageView tab = palette.icon(ICONS[i], palette.color(R.color.ime_text_secondary), 22);
            tab.setOnClickListener(v -> {
                keys.feedback.press(v);
                show(index);
            });
            tabs.add(tab);
            tabRow.addView(tab, new LinearLayout.LayoutParams(palette.dp(50), palette.tall(38)));
        }
        tabScroll.addView(tabRow);
        bar.addView(tabScroll, Keys.wide(1));
        KeyView delete = keys.key(2, 3, () -> root.actions().type("backspace")).repeating();
        delete.setBackground(palette.flat(palette.color(R.color.ime_panel), 8));
        keys.icon(delete, "gmd_backspace", 22);
        delete.setContentDescription("删除");
        bar.addView(delete, new LinearLayout.LayoutParams(palette.dp(52), palette.tall(40)));
        view.addView(bar, Keys.high(palette.tall(46)));

        show(StringUtils.isBlank(Prefs.of(palette.context).recentEmoji()) ? 1 : 0);
    }

    private View header() {
        Keys keys = root.keys();
        Palette palette = keys.palette;
        LinearLayout header = keys.row();
        header.setGravity(android.view.Gravity.CENTER_VERTICAL);
        ImageView back = palette.icon("ion_ios_arrow_back", palette.color(R.color.ime_text), 17);
        back.setContentDescription("返回");
        back.setOnClickListener(v -> root.showMain());
        header.addView(back, new LinearLayout.LayoutParams(palette.dp(52), ViewGroup.LayoutParams.MATCH_PARENT));
        LinearLayout title = keys.column();
        title.setGravity(android.view.Gravity.CENTER_HORIZONTAL);
        TextView name = palette.text("Emoji", 17, palette.color(R.color.ime_text));
        title.addView(name, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        View underline = new View(palette.context);
        underline.setBackground(palette.rounded(palette.color(R.color.ime_text), 1));
        LinearLayout.LayoutParams line = new LinearLayout.LayoutParams(palette.dp(40), palette.dp(2.5f));
        line.topMargin = palette.dp(6);
        title.addView(underline, line);
        header.addView(title);
        return header;
    }

    private void show(int index) {
        category = index;
        Keys keys = root.keys();
        Palette palette = keys.palette;
        for (int i = 0; i < tabs.size(); i++) {
            tabs.get(i).setBackground(i == index
                    ? palette.rounded(palette.color(R.color.ime_segment), 19) : null);
        }
        grid.removeAllViews();
        scroll.scrollTo(0, 0);
        String text = index == 0 ? Prefs.of(palette.context).recentEmoji() : EMOJI[index];
        String[] values = StringUtils.split(text, ' ');
        for (int start = 0; start < values.length; start += COLUMNS) {
            LinearLayout row = keys.row();
            for (int i = start; i < start + COLUMNS; i++) {
                String value = i < values.length ? values[i] : "";
                TextView cell = palette.text(value, 27, palette.color(R.color.ime_text));
                if (i < values.length) {
                    cell.setOnClickListener(v -> {
                        keys.feedback.press(v);
                        root.actions().commit(value);
                        remember(value);
                    });
                }
                Keys.add(row, cell, 1);
            }
            grid.addView(row, Keys.high(palette.tall(47)));
        }
    }

    private void remember(String value) {
        Prefs prefs = Prefs.of(root.keys().palette.context);
        List<String> recent = new ArrayList<>(Arrays.asList(StringUtils.split(prefs.recentEmoji(), ' ')));
        recent.remove(value);
        recent.add(0, value);
        prefs.putString(Prefs.RECENT_EMOJI,
                StringUtils.join(recent.subList(0, Math.min(MAX_RECENT, recent.size())), ' '));
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    public void update() {
        // 停在当前分类，避免最近使用在眼前跳动。
    }
}
