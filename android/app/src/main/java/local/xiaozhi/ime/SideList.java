package local.xiaozhi.ime;

import android.util.TypedValue;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import org.apache.commons.collections4.CollectionUtils;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;

/** 左侧的圆角竖列：标点、可选音节、运算符、符号分类。内容多时可以上下滑。 */
final class SideList {
    final FrameLayout view;
    private final Keys keys;
    private final LinearLayout items;
    private final ScrollView scroll;
    private final int itemHeight;
    private final List<Row> rows = new ArrayList<>();

    SideList(Keys keys, float insetH, float insetV, int itemHeight) {
        this.keys = keys;
        this.itemHeight = itemHeight;
        Palette palette = keys.palette;
        view = new FrameLayout(palette.context);
        view.setPadding(palette.dp(insetH), palette.tall(insetV), palette.dp(insetH), palette.tall(insetV));
        scroll = new ScrollView(palette.context);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.setOverScrollMode(View.OVER_SCROLL_NEVER);
        scroll.setBackground(palette.rounded(palette.color(R.color.ime_key), Keys.RADIUS));
        scroll.setClipToOutline(true);
        items = keys.column();
        scroll.addView(items, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        view.addView(scroll, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
    }

    /** 九宫格每个键都会换一批读法，列表项和分隔线复用，不重建。 */
    void show(List<String> values, float sp, int selected, Consumer<Integer> pick) {
        scroll.scrollTo(0, 0);
        int count = CollectionUtils.size(values);
        while (rows.size() < count) {
            addRow();
        }
        Palette palette = keys.palette;
        for (int i = 0; i < rows.size(); i++) {
            Row row = rows.get(i);
            boolean used = i < count;
            row.item.setVisibility(used ? View.VISIBLE : View.GONE);
            row.line.setVisibility(used && i > 0 ? View.VISIBLE : View.GONE);
            if (!used) {
                continue;
            }
            final int index = i;
            boolean on = i == selected;
            if (!values.get(i).contentEquals(row.item.getText())) {
                row.item.setText(values.get(i));
            }
            row.item.setTextSize(TypedValue.COMPLEX_UNIT_DIP, sp);
            if (row.on == null || row.on != on) {
                row.on = on;
                row.item.setTextColor(palette.color(on ? R.color.ime_on_accent : R.color.ime_text));
                row.item.setBackground(palette.flat(palette.color(on ? R.color.ime_accent : R.color.ime_key), 0));
            }
            row.item.setOnClickListener(v -> {
                keys.feedback.press(v);
                pick.accept(index);
            });
        }
    }

    /** 分隔线在列表项上面，第一项的不显示。 */
    private void addRow() {
        Palette palette = keys.palette;
        Row row = new Row(new View(palette.context), palette.text("", 14, palette.color(R.color.ime_text)));
        row.line.setBackgroundColor(palette.color(R.color.ime_divider));
        LinearLayout.LayoutParams params = Keys.high(Math.max(1, palette.dp(0.5f)));
        params.setMarginStart(palette.dp(8));
        params.setMarginEnd(palette.dp(8));
        items.addView(row.line, params);
        items.addView(row.item, Keys.high(itemHeight));
        rows.add(row);
    }

    private static final class Row {
        final View line;
        final TextView item;
        /** 当前样式是不是选中，空表示还没设过。 */
        Boolean on;

        Row(View line, TextView item) {
            this.line = line;
            this.item = item;
        }
    }
}
