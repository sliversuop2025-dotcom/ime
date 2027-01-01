package local.xiaozhi.ime;

import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

/** 工具箱和键盘选择，两页同一种网格样式。 */
final class ToolboxPage implements Page {
    private static final int COLUMNS = 4;

    private final KeyboardRoot root;
    private final LinearLayout view;
    private final boolean layouts;

    ToolboxPage(KeyboardRoot root, boolean layouts) {
        this.root = root;
        this.layouts = layouts;
        view = root.keys().column();
        Palette palette = root.keys().palette;
        view.addView(header(), Keys.high(palette.tall(64)));
        view.addView(layouts ? layoutTiles() : toolTiles(), Keys.high(palette.tall(76)));
    }

    private View header() {
        Palette palette = root.keys().palette;
        LinearLayout header = root.keys().row();
        header.setGravity(Gravity.CENTER_VERTICAL);
        ImageView back = palette.icon("ion_ios_arrow_back", palette.color(R.color.ime_text), 17);
        back.setContentDescription("返回");
        back.setOnClickListener(v -> {
            if (layouts) {
                root.openOverlay(KeyboardRoot.OVERLAY_TOOLBOX);
            } else {
                root.showMain();
            }
        });
        header.addView(back, new LinearLayout.LayoutParams(palette.dp(52), ViewGroup.LayoutParams.MATCH_PARENT));
        TextView title = palette.text(layouts ? "键盘选择" : "工具箱", 17, palette.color(R.color.ime_text));
        title.setGravity(Gravity.CENTER_VERTICAL);
        header.addView(title, Keys.wide(1));
        if (!layouts) {
            ImageView gear = palette.icon("gmd_settings", palette.color(R.color.ime_text), 25);
            gear.setContentDescription("设置");
            gear.setOnClickListener(v -> root.actions().openSettings());
            header.addView(gear, new LinearLayout.LayoutParams(palette.dp(56), ViewGroup.LayoutParams.MATCH_PARENT));
        }
        return header;
    }

    private View toolTiles() {
        LinearLayout row = tileRow();
        row.addView(tile(iconView("gmd_keyboard", false), "键盘选择", false,
                () -> root.openOverlay(KeyboardRoot.OVERLAY_LAYOUTS)), Keys.wide(1));
        row.addView(tile(iconView("gmd_sentiment_satisfied", false), "表情", false,
                () -> root.openOverlay(KeyboardRoot.OVERLAY_EMOJI)), Keys.wide(1));
        row.addView(vibrateTile(), Keys.wide(1));
        row.addView(tile(iconView("gmd_bar_chart", false), "统计", false,
                () -> root.openOverlay(KeyboardRoot.OVERLAY_STATS)), Keys.wide(1));
        return row;
    }

    /** 开着时高亮；点一下切换，停留在工具箱里。 */
    private View vibrateTile() {
        Prefs prefs = Prefs.of(root.keys().palette.context);
        boolean on = prefs.vibrate();
        return tile(iconView("gmd_vibration", on), on ? "震动：开" : "震动：关", on, () -> {
            prefs.putBoolean(Prefs.VIBRATE, !on);
            root.openOverlay(KeyboardRoot.OVERLAY_TOOLBOX);
        });
    }

    private View layoutTiles() {
        LinearLayout row = tileRow();
        int current = root.layout();
        row.addView(layoutTile("拼", "9", "拼音9键", Prefs.LAYOUT_NINE, current), Keys.wide(1));
        row.addView(layoutTile("拼", "26", "拼音26键", Prefs.LAYOUT_QWERTY, current), Keys.wide(1));
        row.addView(layoutTile("EN", "26", "英文26键", Prefs.LAYOUT_ENGLISH, current), Keys.wide(1));
        fill(row, COLUMNS - 3);
        return row;
    }

    private View layoutTile(String main, String sub, String name, int layout, int current) {
        Palette palette = root.keys().palette;
        boolean selected = layout == current;
        int color = palette.color(selected ? R.color.ime_accent : R.color.ime_text);
        FrameLayout badge = new FrameLayout(palette.context);
        TextView big = palette.text(main, main.length() > 1 ? 11 : 13, color);
        big.setTypeface(android.graphics.Typeface.DEFAULT_BOLD);
        android.graphics.drawable.GradientDrawable frame = palette.rounded(0, 4);
        frame.setStroke(palette.dp(1.6f), color);
        View box = new View(palette.context);
        box.setBackground(frame);
        badge.addView(box, new FrameLayout.LayoutParams(palette.dp(22), palette.dp(20), Gravity.TOP | Gravity.START));
        badge.addView(big, new FrameLayout.LayoutParams(palette.dp(22), palette.dp(20), Gravity.TOP | Gravity.START));
        TextView small = palette.text(sub, 10, color);
        small.setTypeface(android.graphics.Typeface.DEFAULT_BOLD);
        small.setBackgroundColor(palette.color(R.color.ime_key));
        badge.addView(small, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.END));
        return tile(badge, name, selected, () -> root.actions().selectLayout(layout));
    }

    private View iconView(String name, boolean selected) {
        Palette palette = root.keys().palette;
        return palette.icon(name, palette.color(selected ? R.color.ime_accent : R.color.ime_text), 28);
    }

    private LinearLayout tileRow() {
        Palette palette = root.keys().palette;
        LinearLayout row = root.keys().row();
        row.setPadding(palette.dp(12), palette.tall(6), palette.dp(12), palette.tall(6));
        return row;
    }

    private void fill(LinearLayout row, int count) {
        for (int i = 0; i < count; i++) {
            row.addView(new View(root.keys().palette.context), Keys.wide(1));
        }
    }

    private View tile(View icon, String name, boolean selected, Runnable tap) {
        Keys keys = root.keys();
        Palette palette = keys.palette;
        KeyView key = keys.key(9, 0, tap);
        LinearLayout column = keys.column();
        column.setGravity(Gravity.CENTER);
        column.addView(icon, new LinearLayout.LayoutParams(palette.dp(28), palette.dp(26)));
        TextView label = palette.text(name, 11,
                palette.color(selected ? R.color.ime_accent : R.color.ime_text_secondary));
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        params.topMargin = palette.dp(6);
        column.addView(label, params);
        key.addView(column, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        key.setContentDescription(name);
        return key;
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
