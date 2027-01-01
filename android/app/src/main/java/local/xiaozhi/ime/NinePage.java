package local.xiaozhi.ime;

import android.view.View;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.apache.commons.collections4.CollectionUtils;

import java.util.Arrays;
import java.util.List;

/** 拼音九宫格。 */
final class NinePage implements Page {
    private static final List<String> PUNCTUATION = Arrays.asList("，", "。", "？", "！", "、", "：", "…", "～");
    private static final String[][] LETTERS = {
            {"@#", "ABC", "DEF"},
            {"GHI", "JKL", "MNO"},
            {"PQRS", "TUV", "WXYZ"},
    };
    private static final float INSET_H = 2.75f;
    private static final float INSET_V = 3f;

    private final KeyboardRoot root;
    private final LinearLayout view;
    private final SideList side;
    private final TextView first;
    private final EnterKey enter;
    private List<String> shown;

    NinePage(KeyboardRoot root) {
        this.root = root;
        Keys keys = root.keys();
        Palette palette = keys.palette;
        KeyboardActions actions = root.actions();
        int rowHeight = palette.tall(KeyboardRoot.ROW_DP);

        view = keys.row();

        LinearLayout left = keys.column();
        side = new SideList(keys, INSET_H, INSET_V, (rowHeight * 3 - palette.tall(INSET_V) * 2) / 4);
        left.addView(side.view, Keys.high(rowHeight * 3));
        left.addView(keys.text("符号", 16, INSET_H, INSET_V, () -> root.openOverlay(KeyboardRoot.OVERLAY_SYMBOLS)),
                Keys.high(rowHeight));
        Keys.add(view, left, 59.7f);

        LinearLayout middle = keys.column();
        TextView firstLabel = null;
        for (int r = 0; r < LETTERS.length; r++) {
            LinearLayout row = keys.row();
            for (int c = 0; c < LETTERS[r].length; c++) {
                int digit = r * 3 + c + 1;
                KeyView key = keys.key(INSET_H, INSET_V, () -> {
                    if (digit == 1) {
                        pressFirst();
                    } else {
                        actions.type(String.valueOf(digit));
                    }
                });
                if (digit != 1) {
                    key.immediate();
                }
                TextView label = keys.label(key, LETTERS[r][c], 18);
                key.setContentDescription(LETTERS[r][c]);
                if (digit == 1) {
                    firstLabel = label;
                }
                Keys.add(row, key, 1);
            }
            middle.addView(row, Keys.high(rowHeight));
        }
        first = firstLabel;

        LinearLayout bottom = keys.row();
        Keys.add(bottom, keys.text("123", 16, INSET_H, INSET_V, () -> root.showPage(KeyboardRoot.PAGE_NUMPAD)), 45.5f);
        Keys.add(bottom, keys.text("空格", 14, INSET_H, INSET_V, () -> actions.type("space")).immediate(), 141.5f);
        Keys.add(bottom, keys.pair("拼", "英", INSET_H, INSET_V,
                () -> actions.selectLayout(Prefs.LAYOUT_ENGLISH)), 44.5f);
        middle.addView(bottom, Keys.high(rowHeight));
        Keys.add(view, middle, 230.7f);

        LinearLayout right = keys.column();
        KeyView delete = keys.key(INSET_H, INSET_V, () -> actions.type("backspace")).repeating().immediate();
        keys.icon(delete, "gmd_backspace", 22);
        delete.setContentDescription("删除");
        right.addView(delete, Keys.high(rowHeight));
        right.addView(keys.text("重输", 16, INSET_H, INSET_V, actions::clearComposing), Keys.high(rowHeight));
        enter = new EnterKey(keys, INSET_H, INSET_V, () -> actions.type("enter"));
        right.addView(enter.view, Keys.high(rowHeight * 2));
        Keys.add(view, right, 59.7f);
    }

    private void pressFirst() {
        if (root.composing()) {
            root.actions().type("'");
        } else {
            root.openSymbolStrip();
        }
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    public void update() {
        boolean composing = root.composing();
        first.setText(composing ? "分词" : "@#");
        enter.update(composing, root.enterLabel());
        List<String> syllables = root.syllables();
        boolean choosing = composing && CollectionUtils.isNotEmpty(syllables);
        List<String> next = choosing ? syllables : PUNCTUATION;
        if (next.equals(shown)) {
            return;
        }
        shown = next;
        side.show(next, choosing ? 14 : 18, -1, index -> {
            if (choosing) {
                root.actions().pickSyllable(next.get(index));
            } else {
                root.actions().commit(next.get(index));
            }
        });
    }
}
