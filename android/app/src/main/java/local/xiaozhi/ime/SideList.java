package local.xiaozhi.ime;

import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import org.apache.commons.collections4.CollectionUtils;

import java.util.List;
import java.util.function.Consumer;

/** 左侧的圆角竖列：标点、可选音节、运算符、符号分类。内容多时可以上下滑。 */
final class SideList {
    final FrameLayout view;
    private final Keys keys;
    private final LinearLayout items;
    private final ScrollView scroll;
    private final int itemHeight;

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

    void show(List<String> values, float sp, int selected, Consumer<Integer> pick) {
        items.removeAllViews();
        scroll.scrollTo(0, 0);
        if (CollectionUtils.isEmpty(values)) {
            return;
        }
        Palette palette = keys.palette;
        for (int i = 0; i < values.size(); i++) {
            final int index = i;
            boolean on = i == selected;
            TextView item = palette.text(values.get(i), sp,
                    palette.color(on ? R.color.ime_on_accent : R.color.ime_text));
            item.setBackground(palette.flat(palette.color(on ? R.color.ime_accent : R.color.ime_key), 0));
            item.setOnClickListener(v -> {
                keys.feedback.press(v);
                pick.accept(index);
            });
            items.addView(item, Keys.high(itemHeight));
            if (i < values.size() - 1) {
                View line = new View(palette.context);
                line.setBackgroundColor(palette.color(R.color.ime_divider));
                LinearLayout.LayoutParams params = Keys.high(Math.max(1, palette.dp(0.5f)));
                params.setMarginStart(palette.dp(8));
                params.setMarginEnd(palette.dp(8));
                items.addView(line, params);
            }
        }
    }
}
