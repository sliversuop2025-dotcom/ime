package local.xiaozhi.ime;

import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

/** 工具箱里的打字统计。 */
final class StatsPage implements Page {
    private final KeyboardRoot root;
    private final LinearLayout view;

    StatsPage(KeyboardRoot root) {
        this.root = root;
        view = root.keys().column();
        Palette palette = root.keys().palette;
        view.addView(header(), Keys.high(palette.tall(64)));
        view.addView(body(), new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
    }

    private View header() {
        Palette palette = root.keys().palette;
        LinearLayout header = root.keys().row();
        header.setGravity(Gravity.CENTER_VERTICAL);
        ImageView back = palette.icon("ion_ios_arrow_back", palette.color(R.color.ime_text), 17);
        back.setContentDescription("返回");
        back.setOnClickListener(v -> root.openOverlay(KeyboardRoot.OVERLAY_TOOLBOX));
        header.addView(back, new LinearLayout.LayoutParams(palette.dp(52), ViewGroup.LayoutParams.MATCH_PARENT));
        TextView title = palette.text("统计", 17, palette.color(R.color.ime_text));
        title.setGravity(Gravity.CENTER_VERTICAL);
        header.addView(title, Keys.wide(1));
        return header;
    }

    private View body() {
        Palette palette = root.keys().palette;
        TypingStats stats = TypingStatsReader.SHARED.snapshot(palette.context);
        if (stats.totalChars == 0) {
            TextView empty = palette.text("暂无记录", 15, palette.color(R.color.ime_text_secondary));
            empty.setGravity(Gravity.CENTER);
            return empty;
        }
        LinearLayout list = root.keys().column();
        list.setPadding(palette.dp(16), palette.tall(4), palette.dp(16), palette.tall(12));
        list.addView(row("今日", TypingStats.formatChars(stats.todayChars), "字"),
                new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        list.addView(row("总计", TypingStats.formatChars(stats.totalChars), "字"),
                new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        list.addView(row("最快", String.valueOf(stats.fastest), "字/分"),
                new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        return list;
    }

    private View row(String title, String value, String unit) {
        Palette palette = root.keys().palette;
        LinearLayout card = root.keys().row();
        card.setGravity(Gravity.CENTER_VERTICAL);
        card.setBackground(palette.rounded(palette.color(R.color.ime_key), Keys.RADIUS));
        card.setPadding(palette.dp(16), 0, palette.dp(16), 0);
        TextView name = palette.text(title, 15, palette.color(R.color.ime_text_secondary));
        name.setGravity(Gravity.CENTER_VERTICAL | Gravity.START);
        TextView number = palette.text(value + " " + unit, 17, palette.color(R.color.ime_text));
        number.setGravity(Gravity.CENTER_VERTICAL | Gravity.END);
        card.addView(name, Keys.wide(1));
        card.addView(number, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.MATCH_PARENT));
        LinearLayout wrap = root.keys().column();
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
        params.topMargin = palette.tall(4);
        params.bottomMargin = palette.tall(4);
        wrap.addView(card, params);
        return wrap;
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    public void update() {
        // 静态页面。
    }
}
