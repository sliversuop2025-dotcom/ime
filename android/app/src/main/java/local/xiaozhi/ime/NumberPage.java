package local.xiaozhi.ime;

import android.view.View;
import android.widget.LinearLayout;

/** 26 键的 123 页：数字一行、常用符号两行。 */
final class NumberPage implements Page {
    private static final String[] DIGITS = {"1", "2", "3", "4", "5", "6", "7", "8", "9", "0"};
    private static final String[] SYMBOLS = {"-", "/", ":", "~", "(", ")", "…", "@", "“", "”"};
    private static final String[] MARKS = {"。", "，", "、", "？", "！", "."};
    private static final float INSET_H = 2.5f;
    private static final float INSET_V = 5f;

    private final KeyboardRoot root;
    private final LinearLayout view;
    private final EnterKey enter;

    NumberPage(KeyboardRoot root) {
        this.root = root;
        Keys keys = root.keys();
        Palette palette = keys.palette;
        KeyboardActions actions = root.actions();
        int rowHeight = palette.tall(KeyboardRoot.ROW_DP);

        view = keys.column();
        view.addView(commitRow(DIGITS, 21), Keys.high(rowHeight));
        view.addView(commitRow(SYMBOLS, 19), Keys.high(rowHeight));

        LinearLayout third = keys.row();
        KeyView more = keys.text("更多", 16, INSET_H, INSET_V,
                () -> root.openOverlay(KeyboardRoot.OVERLAY_SYMBOLS));
        keys.face(more, INSET_H, INSET_V, 7.5f, INSET_V, false);
        Keys.add(third, more, 52.5f);
        for (String mark : MARKS) {
            Keys.add(third, keys.text(mark, 19, INSET_H, INSET_V, () -> actions.commit(mark)), 245f / MARKS.length);
        }
        KeyView delete = keys.key(INSET_H, INSET_V, () -> actions.type("backspace")).repeating();
        keys.face(delete, 7.5f, INSET_V, INSET_H, INSET_V, false);
        keys.icon(delete, "gmd_backspace", 22);
        delete.setContentDescription("删除");
        Keys.add(third, delete, 52.5f);
        view.addView(third, Keys.high(rowHeight));

        LinearLayout bottom = keys.row();
        KeyView back = keys.key(INSET_H, INSET_V, root::showMain);
        keys.face(back, INSET_H, INSET_V, INSET_H, INSET_V, true);
        back.addView(palette.icon("gmd_arrow_back", palette.color(R.color.ime_on_accent), 24));
        back.setContentDescription("返回");
        Keys.add(bottom, back, 65);
        Keys.add(bottom, keys.text("123", 17, INSET_H, INSET_V,
                () -> root.showPage(KeyboardRoot.PAGE_NUMPAD)), 41);
        Keys.add(bottom, keys.text("空格", 14, INSET_H, INSET_V, () -> actions.type("space")).immediate(), 137);
        KeyView emoji = keys.key(INSET_H, INSET_V, () -> root.openOverlay(KeyboardRoot.OVERLAY_EMOJI));
        keys.icon(emoji, "gmd_sentiment_satisfied", 22);
        emoji.setContentDescription("表情");
        Keys.add(bottom, emoji, 40);
        enter = new EnterKey(keys, INSET_H, INSET_V, () -> actions.type("enter"));
        Keys.add(bottom, enter.view, 67);
        view.addView(bottom, Keys.high(rowHeight));
    }

    private LinearLayout commitRow(String[] values, float sp) {
        Keys keys = root.keys();
        LinearLayout row = keys.row();
        for (String value : values) {
            Keys.add(row, keys.text(value, sp, INSET_H, INSET_V, () -> root.actions().commit(value)), 35);
        }
        return row;
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    public void update() {
        enter.update(root.composing(), root.enterLabel());
    }
}
