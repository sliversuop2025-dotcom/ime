package local.xiaozhi.ime;

import android.os.SystemClock;
import android.view.View;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** 拼音 26 键和英文 26 键。 */
final class QwertyPage implements Page {
    private static final String[] ROWS = {"qwertyuiop", "asdfghjkl", "zxcvbnm"};
    private static final float INSET_H = 2.5f;
    private static final float INSET_V = 5f;
    private static final long DOUBLE_TAP_MS = 300L;
    private static final int SHIFT_OFF = 0;
    private static final int SHIFT_ONCE = 1;
    private static final int SHIFT_LOCK = 2;

    private final KeyboardRoot root;
    private final boolean english;
    private final LinearLayout view;
    private final List<TextView> letters = new ArrayList<>();
    private final List<KeyView> letterKeys = new ArrayList<>();
    private final ImageView shiftIcon;
    private final TextView separatorLabel;
    private final EnterKey enter;
    private int shift = SHIFT_OFF;
    private long shiftTappedAt;

    QwertyPage(KeyboardRoot root, boolean english) {
        this.root = root;
        this.english = english;
        Keys keys = root.keys();
        Palette palette = keys.palette;
        KeyboardActions actions = root.actions();
        int rowHeight = palette.tall(KeyboardRoot.ROW_DP);

        view = keys.column();
        for (int r = 0; r < 2; r++) {
            LinearLayout row = keys.row();
            if (r == 1) {
                Keys.add(row, new View(palette.context), 17.5f);
            }
            addLetters(row, ROWS[r]);
            if (r == 1) {
                Keys.add(row, new View(palette.context), 17.5f);
            }
            view.addView(row, Keys.high(rowHeight));
        }

        LinearLayout third = keys.row();
        KeyView shiftKey = keys.key(INSET_H, INSET_V, this::tapShift);
        keys.face(shiftKey, INSET_H, INSET_V, 7.5f, INSET_V, false);
        shiftIcon = keys.icon(shiftKey, "gmd_keyboard_capslock", 24);
        separatorLabel = keys.label(shiftKey, "分词", 15);
        separatorLabel.setVisibility(View.GONE);
        shiftKey.setContentDescription("大写");
        Keys.add(third, shiftKey, 52.5f);
        addLetters(third, ROWS[2]);
        KeyView delete = keys.key(INSET_H, INSET_V, () -> actions.type("backspace")).repeating().immediate();
        keys.face(delete, 7.5f, INSET_V, INSET_H, INSET_V, false);
        keys.icon(delete, "gmd_backspace", 22);
        delete.setContentDescription("删除");
        Keys.add(third, delete, 52.5f);
        view.addView(third, Keys.high(rowHeight));

        LinearLayout bottom = keys.row();
        Keys.add(bottom, keys.text("123", 17, INSET_H, INSET_V,
                () -> root.showPage(KeyboardRoot.PAGE_NUMBERS)), 65);
        KeyView comma = keys.pair("。", "，", INSET_H, INSET_V, () -> actions.type(","))
                .onLongPress(() -> actions.type("."));
        if (english) {
            comma.removeAllViews();
            keys.label(comma, ",", 18);
        }
        Keys.add(bottom, comma, 41);
        Keys.add(bottom, keys.text(english ? "space" : "空格", 14, INSET_H, INSET_V,
                () -> actions.type("space")).immediate(), 137);
        Keys.add(bottom, keys.pair(english ? "英" : "拼", english ? "拼" : "英", INSET_H, INSET_V,
                () -> actions.selectLayout(english ? root.chineseLayout() : Prefs.LAYOUT_ENGLISH)), 40);
        enter = new EnterKey(keys, INSET_H, INSET_V, () -> actions.type("enter"));
        Keys.add(bottom, enter.view, 67);
        view.addView(bottom, Keys.high(rowHeight));
        refreshCase();
    }

    private void addLetters(LinearLayout row, String text) {
        Keys keys = root.keys();
        for (int i = 0; i < text.length(); i++) {
            String letter = String.valueOf(text.charAt(i));
            KeyView key = keys.key(INSET_H, INSET_V, () -> tapLetter(letter)).immediate()
                    .onWait(() -> {
                        if (!english && shift == SHIFT_OFF) {
                            root.actions().prepare(letter);
                        }
                    });
            letters.add(keys.label(key, letter, 21));
            letterKeys.add(key);
            Keys.add(row, key, 35);
        }
    }

    private void tapLetter(String letter) {
        boolean upper = shift != SHIFT_OFF;
        if (english) {
            root.actions().type(upper ? letter.toUpperCase(Locale.ROOT) : letter);
        } else if (upper) {
            root.actions().commit(letter.toUpperCase(Locale.ROOT));
        } else {
            root.actions().type(letter);
        }
        if (shift == SHIFT_ONCE) {
            shift = SHIFT_OFF;
            refreshCase();
        }
    }

    private void tapShift() {
        if (!english && root.composing()) {
            root.actions().type("'");
            return;
        }
        long now = SystemClock.uptimeMillis();
        if (shift == SHIFT_ONCE && now - shiftTappedAt < DOUBLE_TAP_MS) {
            shift = SHIFT_LOCK;
        } else {
            shift = shift == SHIFT_OFF ? SHIFT_ONCE : SHIFT_OFF;
        }
        shiftTappedAt = now;
        refreshCase();
    }

    private void refreshCase() {
        Palette palette = root.keys().palette;
        String order = ROWS[0] + ROWS[1] + ROWS[2];
        for (int i = 0; i < letters.size(); i++) {
            String letter = String.valueOf(order.charAt(i));
            // 中文键盘的键帽一直是大写，英文键盘跟随 shift。
            String shown = !english || shift != SHIFT_OFF ? letter.toUpperCase(Locale.ROOT) : letter;
            letters.get(i).setText(shown);
            letterKeys.get(i).setContentDescription(shown);
            letterKeys.get(i).bubble(root.bubble(), shown);
        }
        String icon = shift == SHIFT_LOCK ? "gmd_keyboard_capslock" : "gmd_arrow_upward";
        int tint = palette.color(shift == SHIFT_OFF ? R.color.ime_text : R.color.ime_accent);
        shiftIcon.setImageDrawable(Icons.of(palette.context, icon, tint, 24));
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    public void update() {
        boolean composing = !english && root.composing();
        separatorLabel.setVisibility(composing ? View.VISIBLE : View.GONE);
        shiftIcon.setVisibility(composing ? View.GONE : View.VISIBLE);
        // 英文键盘打到一半时回车同样只上屏单词。
        enter.update(root.composing(), root.enterLabel());
    }
}
