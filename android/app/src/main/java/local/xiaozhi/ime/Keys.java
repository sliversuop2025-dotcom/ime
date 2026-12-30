package local.xiaozhi.ime;

import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

/** 各个页面共用的按键构造。 */
final class Keys {
    static final float RADIUS = 7f;

    final Palette palette;
    final Feedback feedback;

    Keys(Palette palette, Feedback feedback) {
        this.palette = palette;
        this.feedback = feedback;
    }

    /** 普通按键。`insetH`、`insetV` 是按键面和触摸区域之间的间隙（dp）。 */
    KeyView key(float insetH, float insetV, Runnable tap) {
        KeyView key = new KeyView(palette, feedback).onTap(tap);
        face(key, insetH, insetV, insetH, insetV, false);
        return key;
    }

    void face(KeyView key, float left, float top, float right, float bottom, boolean accent) {
        int face = palette.color(accent ? R.color.ime_accent : R.color.ime_key);
        int pressed = palette.color(accent ? R.color.ime_accent_pressed : R.color.ime_key_pressed);
        key.setBackground(palette.key(face, pressed, RADIUS,
                palette.dp(left), palette.tall(top), palette.dp(right), palette.tall(bottom)));
    }

    TextView label(KeyView key, CharSequence value, float sp) {
        TextView view = palette.text(value, sp, palette.color(R.color.ime_text));
        key.addView(view, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER));
        return view;
    }

    ImageView icon(KeyView key, String name, float sizeDp) {
        ImageView view = palette.icon(name, palette.color(R.color.ime_text), sizeDp);
        key.addView(view, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        return view;
    }

    KeyView text(CharSequence value, float sp, float insetH, float insetV, Runnable tap) {
        KeyView key = key(insetH, insetV, tap);
        label(key, value, sp);
        key.setContentDescription(value);
        return key;
    }

    /** 右上大、左下小的两行字，如“拼/英”和“。/，”。 */
    KeyView pair(String main, String sub, float insetH, float insetV, Runnable tap) {
        KeyView key = key(insetH, insetV, tap);
        TextView big = palette.text(main, 15, palette.color(R.color.ime_text));
        TextView small = palette.text(sub, 11, palette.color(R.color.ime_text_secondary));
        FrameLayout box = new FrameLayout(palette.context);
        box.addView(big, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP | Gravity.START));
        box.addView(small, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.END));
        key.addView(box, new FrameLayout.LayoutParams(palette.dp(27), palette.dp(27), Gravity.CENTER));
        key.setContentDescription(main + sub);
        return key;
    }

    LinearLayout row() {
        LinearLayout row = new LinearLayout(palette.context);
        row.setOrientation(LinearLayout.HORIZONTAL);
        return row;
    }

    LinearLayout column() {
        LinearLayout column = new LinearLayout(palette.context);
        column.setOrientation(LinearLayout.VERTICAL);
        return column;
    }

    static LinearLayout.LayoutParams wide(float weight) {
        return new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, weight);
    }

    static LinearLayout.LayoutParams high(int height) {
        return new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, height);
    }

    static void add(LinearLayout row, View view, float weight) {
        row.addView(view, wide(weight));
    }
}
