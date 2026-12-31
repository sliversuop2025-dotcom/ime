package local.xiaozhi.ime;

import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.apache.commons.collections4.CollectionUtils;
import org.apache.commons.lang3.StringUtils;

import java.util.Arrays;
import java.util.List;
import org.apache.commons.lang3.Strings;

/** 键盘顶部：工具栏、拼音和候选、123 页的符号条、加载提示。 */
final class HeaderBar {
    private static final List<String> NUMBER_STRIP = Arrays.asList(
            "?", "-", "。", ":", "=", "+", ".", "@", "#", "%", "*", "_", "~", "/", "¥", "&");
    private static final List<String> AT_STRIP = Arrays.asList(
            "@", "#", ".", "/", ":", "_", "-", "~", "*", "&", "%", "+", "=", "¥");

    final FrameLayout view;
    private final KeyboardRoot root;
    private final FrameLayout toolbar;
    private final FrameLayout typing;
    private final TextView preedit;
    private final LinearLayout chips;
    private final HorizontalScrollView chipScroll;
    private final ImageView action;
    private final TextView status;

    HeaderBar(KeyboardRoot root) {
        this.root = root;
        Keys keys = root.keys();
        Palette palette = keys.palette;
        view = new FrameLayout(palette.context);

        toolbar = new FrameLayout(palette.context);
        toolbar.addView(round("gmd_work_outline", "工具箱", () -> root.openOverlay(KeyboardRoot.OVERLAY_TOOLBOX)),
                place(Gravity.START, 15));
        toolbar.addView(round("gmd_sentiment_satisfied", "表情", () -> root.openOverlay(KeyboardRoot.OVERLAY_EMOJI)),
                place(Gravity.END, 59));
        toolbar.addView(round("ion_ios_arrow_down", "收起键盘", () -> root.actions().hideKeyboard()),
                place(Gravity.END, 16));
        view.addView(toolbar);

        typing = new FrameLayout(palette.context);
        preedit = palette.text("", 12, palette.color(R.color.ime_text));
        FrameLayout.LayoutParams top = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        top.setMargins(palette.dp(16), palette.tall(2), 0, 0);
        // 顶部栏很矮，去掉字体自带留白，免得拼音和首选的底色叠在一起。
        preedit.setIncludeFontPadding(false);
        typing.addView(preedit, top);
        chipScroll = new HorizontalScrollView(palette.context);
        chipScroll.setHorizontalScrollBarEnabled(false);
        chips = keys.row();
        chips.setGravity(Gravity.CENTER_VERTICAL);
        chipScroll.addView(chips, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.MATCH_PARENT));
        FrameLayout.LayoutParams strip = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, palette.tall(32), Gravity.BOTTOM);
        strip.setMargins(palette.dp(8), 0, palette.dp(50), 0);
        typing.addView(chipScroll, strip);
        action = palette.icon("ion_ios_arrow_down", palette.color(R.color.ime_text), 16);
        FrameLayout.LayoutParams end = new FrameLayout.LayoutParams(
                palette.dp(50), palette.tall(32), Gravity.BOTTOM | Gravity.END);
        typing.addView(action, end);
        view.addView(typing);

        status = palette.text("", 14, palette.color(R.color.ime_text_secondary));
        view.addView(status);
        showToolbar();
    }

    private View round(String icon, String name, Runnable tap) {
        Palette palette = root.keys().palette;
        // 细线箭头和 Material 图框的尺寸含义不同，见 Icons。
        float size = Strings.CS.startsWith(icon, "ion_") ? 14 : 22;
        ImageView button = palette.icon(icon, palette.color(R.color.ime_text), size);
        button.setBackground(palette.flat(palette.color(R.color.ime_key), 16));
        button.setElevation(palette.dp(1));
        button.setContentDescription(name);
        button.setOnClickListener(v -> {
            root.keys().feedback.press(v);
            tap.run();
        });
        return button;
    }

    private FrameLayout.LayoutParams place(int side, float margin) {
        Palette palette = root.keys().palette;
        FrameLayout.LayoutParams params = new FrameLayout.LayoutParams(
                palette.dp(32), palette.dp(32), side | Gravity.CENTER_VERTICAL);
        params.setMarginStart(palette.dp(margin));
        params.setMarginEnd(palette.dp(margin));
        return params;
    }

    private void only(View shown) {
        toolbar.setVisibility(shown == toolbar ? View.VISIBLE : View.GONE);
        typing.setVisibility(shown == typing ? View.VISIBLE : View.GONE);
        status.setVisibility(shown == status ? View.VISIBLE : View.GONE);
    }

    void showToolbar() {
        only(toolbar);
    }

    void showStatus(String message) {
        status.setText(message);
        only(status);
    }

    void showCandidates(String spelling, List<EngineCandidate> candidates, int highlight) {
        only(typing);
        align(Gravity.BOTTOM);
        preedit.setText(spelling);
        chips.removeAllViews();
        chipScroll.scrollTo(0, 0);
        if (CollectionUtils.isNotEmpty(candidates)) {
            for (int i = 0; i < candidates.size(); i++) {
                final int index = i;
                chips.addView(chip(candidates.get(i).text, i == highlight,
                        () -> root.actions().pickCandidate(index)));
            }
        }
        if (root.associating()) {
            // 联想占着工具栏的位置，给一个关掉的按钮。
            setAction("ion_ios_close_empty", "关闭联想", root.actions()::clearComposing);
            return;
        }
        setAction("ion_ios_arrow_down", "展开候选",
                () -> root.openOverlay(KeyboardRoot.OVERLAY_EXPANDED));
    }

    /** 26 键 123 页顶部的符号条，右侧是关闭。 */
    void showNumberStrip() {
        showStrip(NUMBER_STRIP, root::showMain);
    }

    /** 九宫格“@#”弹出的符号。 */
    void showAtStrip() {
        showStrip(AT_STRIP, this::showToolbar);
    }

    private void showStrip(List<String> values, Runnable close) {
        only(typing);
        align(Gravity.CENTER_VERTICAL);
        preedit.setText(StringUtils.EMPTY);
        chips.removeAllViews();
        chipScroll.scrollTo(0, 0);
        for (String value : values) {
            chips.addView(chip(value, false, () -> root.actions().commit(value)));
        }
        setAction("ion_ios_close_empty", "关闭", close);
    }

    /** 有拼音时候选靠下给它让位置，纯符号条则上下居中。 */
    private void align(int vertical) {
        ((FrameLayout.LayoutParams) chipScroll.getLayoutParams()).gravity = vertical;
        ((FrameLayout.LayoutParams) action.getLayoutParams()).gravity = vertical | Gravity.END;
        typing.requestLayout();
    }

    private void setAction(String icon, String name, Runnable tap) {
        Palette palette = root.keys().palette;
        action.setImageDrawable(Icons.of(palette.context, icon, palette.color(R.color.ime_text), 16));
        action.setContentDescription(name);
        action.setOnClickListener(v -> {
            root.keys().feedback.press(v);
            tap.run();
        });
    }

    private TextView chip(String text, boolean highlighted, Runnable tap) {
        Keys keys = root.keys();
        Palette palette = keys.palette;
        TextView chip = palette.text(text, 19,
                palette.color(highlighted ? R.color.ime_accent : R.color.ime_text));
        chip.setMinWidth(palette.dp(44));
        chip.setPadding(palette.dp(10), 0, palette.dp(10), 0);
        chip.setBackground(palette.flat(highlighted ? palette.color(R.color.ime_key) : 0, 7));
        chip.setOnClickListener(v -> {
            keys.feedback.press(v);
            tap.run();
        });
        chip.setLayoutParams(new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.MATCH_PARENT));
        return chip;
    }
}
