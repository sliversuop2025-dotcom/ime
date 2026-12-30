package local.xiaozhi.ime;

import android.view.View;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.Arrays;
import java.util.List;

/** 分类符号页。锁住时连续输入，否则输入一个就回到主键盘。 */
final class SymbolsPage implements Page {
    private static final List<String> CATEGORIES = Arrays.asList("常用", "中文", "英文", "括号");
    private static final String[][] SYMBOLS = {
            {"，", "。", "？", "！", "：", "；", "、", "…", "～", "@", "#", "¥",
                    "“", "”", "（", "）", "《", "》", "%", "&"},
            {"，", "。", "？", "！", "～", "、", "：", "#", "；", "%", "*", "——",
                    "……", "&", "·", "¥", "（", "）", "“", "”", "‘", "’", "《", "》", "【", "】", "「", "」"},
            {",", ".", "?", "!", ":", ";", "\"", "'", "(", ")", "@", "#", "$", "%", "&", "*",
                    "-", "+", "=", "/", "\\", "_", "|", "^", "`", "~", "<", ">", "[", "]", "{", "}"},
            {"（", "）", "【", "】", "《", "》", "「", "」", "『", "』", "〈", "〉", "〔", "〕",
                    "(", ")", "[", "]", "{", "}", "<", ">"},
    };
    private static final int COLUMNS = 4;

    private final KeyboardRoot root;
    private final LinearLayout view;
    private final SideList side;
    private final LinearLayout grid;
    private final ScrollView scroll;
    private final KeyView lock;
    private boolean locked;
    private int category = 1;

    SymbolsPage(KeyboardRoot root) {
        this.root = root;
        Keys keys = root.keys();
        Palette palette = keys.palette;

        view = keys.row();
        view.setPadding(palette.dp(5), palette.tall(5), palette.dp(5), palette.tall(5));

        LinearLayout left = keys.column();
        lock = keys.key(2.75f, 3, this::toggleLock);
        keys.icon(lock, "gmd_lock_open", 24);
        lock.setContentDescription("锁定符号页");
        left.addView(lock, Keys.high(palette.tall(56)));
        side = new SideList(keys, 2.75f, 3, palette.tall(34));
        left.addView(side.view, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        left.addView(keys.text("返回", 16, 2.75f, 3, root::showMain), Keys.high(palette.tall(56)));
        Keys.add(view, left, 59.7f);

        scroll = new ScrollView(palette.context);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.setBackground(palette.rounded(palette.color(R.color.ime_key), Keys.RADIUS));
        scroll.setClipToOutline(true);
        grid = keys.column();
        scroll.addView(grid);
        LinearLayout.LayoutParams params = Keys.wide(290.3f);
        params.setMargins(palette.dp(2.75f), palette.tall(3), palette.dp(2.75f), palette.tall(3));
        view.addView(scroll, params);
        showCategory(category);
    }

    private void toggleLock() {
        locked = !locked;
        lock.removeAllViews();
        root.keys().icon(lock, locked ? "gmd_lock" : "gmd_lock_open", 22);
    }

    private void showCategory(int index) {
        category = index;
        Keys keys = root.keys();
        Palette palette = keys.palette;
        side.show(CATEGORIES, 16, index, this::showCategory);
        grid.removeAllViews();
        scroll.scrollTo(0, 0);
        String[] values = SYMBOLS[index];
        for (int start = 0; start < values.length; start += COLUMNS) {
            LinearLayout row = keys.row();
            for (int i = start; i < start + COLUMNS; i++) {
                String value = i < values.length ? values[i] : "";
                TextView cell = palette.text(value, 19, palette.color(R.color.ime_text));
                if (i < values.length) {
                    cell.setBackground(palette.flat(palette.color(R.color.ime_key), 0));
                    cell.setOnClickListener(v -> pick(v, value));
                }
                Keys.add(row, cell, 1);
            }
            grid.addView(row, Keys.high(palette.tall(49)));
            View line = new View(palette.context);
            line.setBackgroundColor(palette.color(R.color.ime_divider));
            grid.addView(line, Keys.high(Math.max(1, palette.dp(0.5f))));
        }
    }

    private void pick(View cell, String value) {
        root.keys().feedback.press(cell);
        root.actions().commit(value);
        if (!locked) {
            root.showMain();
        }
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    public void update() {
        // 内容与组合状态无关。
    }
}
