package local.xiaozhi.ime;

import android.view.View;
import android.widget.LinearLayout;

import java.util.Arrays;
import java.util.List;

/** 九宫格数字键盘。 */
final class NumpadPage implements Page {
    private static final List<String> OPERATORS =
            Arrays.asList("%", "+", "-", "×", "÷", "=", "/", "*", "(", ")", ",", ":", "#", "¥");
    private static final float INSET_H = 2.75f;
    private static final float INSET_V = 3f;

    private final KeyboardRoot root;
    private final LinearLayout view;
    private final EnterKey enter;

    NumpadPage(KeyboardRoot root) {
        this.root = root;
        Keys keys = root.keys();
        Palette palette = keys.palette;
        KeyboardActions actions = root.actions();
        int rowHeight = palette.tall(KeyboardRoot.ROW_DP);

        view = keys.row();

        LinearLayout left = keys.column();
        SideList side = new SideList(keys, INSET_H, INSET_V, (rowHeight * 3 - palette.tall(INSET_V) * 2) / 4);
        side.show(OPERATORS, 19, -1, index -> actions.commit(OPERATORS.get(index)));
        left.addView(side.view, Keys.high(rowHeight * 3));
        left.addView(keys.text("符号", 16, INSET_H, INSET_V, () -> root.openOverlay(KeyboardRoot.OVERLAY_SYMBOLS)),
                Keys.high(rowHeight));
        Keys.add(view, left, 59.7f);

        LinearLayout middle = keys.column();
        for (int r = 0; r < 3; r++) {
            LinearLayout row = keys.row();
            for (int c = 1; c <= 3; c++) {
                String digit = String.valueOf(r * 3 + c);
                Keys.add(row, keys.text(digit, 22, INSET_H, INSET_V, () -> actions.commit(digit)), 1);
            }
            middle.addView(row, Keys.high(rowHeight));
        }
        LinearLayout bottom = keys.row();
        Keys.add(bottom, keys.text("返回", 16, INSET_H, INSET_V, root::showMain), 1);
        Keys.add(bottom, keys.text("0", 22, INSET_H, INSET_V, () -> actions.commit("0")), 1);
        KeyView space = keys.key(INSET_H, INSET_V, () -> actions.type("space"));
        keys.icon(space, "gmd_space_bar", 24);
        space.setContentDescription("空格");
        Keys.add(bottom, space, 1);
        middle.addView(bottom, Keys.high(rowHeight));
        Keys.add(view, middle, 230.7f);

        LinearLayout right = keys.column();
        KeyView delete = keys.key(INSET_H, INSET_V, () -> actions.type("backspace")).repeating();
        keys.icon(delete, "gmd_backspace", 22);
        delete.setContentDescription("删除");
        right.addView(delete, Keys.high(rowHeight));
        right.addView(keys.text(".", 22, INSET_H, INSET_V, () -> actions.commit(".")), Keys.high(rowHeight));
        right.addView(keys.text("@", 20, INSET_H, INSET_V, () -> actions.commit("@")), Keys.high(rowHeight));
        enter = new EnterKey(keys, INSET_H, INSET_V, () -> actions.type("enter"));
        right.addView(enter.view, Keys.high(rowHeight));
        Keys.add(view, right, 59.7f);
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
