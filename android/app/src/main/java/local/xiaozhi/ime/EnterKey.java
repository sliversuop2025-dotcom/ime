package local.xiaozhi.ime;

import android.widget.TextView;

/** 回车键：平时蓝底显示编辑框要求的动作，输入拼音时变成“确定”。 */
final class EnterKey {
    final KeyView view;
    private final Keys keys;
    private final TextView label;
    private final float insetH;
    private final float insetV;

    EnterKey(Keys keys, float insetH, float insetV, Runnable tap) {
        this.keys = keys;
        this.insetH = insetH;
        this.insetV = insetV;
        view = keys.key(insetH, insetV, tap);
        label = keys.label(view, "", 17);
    }

    void update(boolean composing, String action) {
        boolean accent = !composing;
        keys.face(view, insetH, insetV, insetH, insetV, accent);
        label.setText(composing ? "确定" : action);
        label.setTextColor(keys.palette.color(accent ? R.color.ime_on_accent : R.color.ime_text));
        view.setContentDescription(label.getText());
    }
}
