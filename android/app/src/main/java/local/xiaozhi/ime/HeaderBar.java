package local.xiaozhi.ime;

import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.apache.commons.collections4.CollectionUtils;
import org.apache.commons.lang3.StringUtils;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.function.IntConsumer;

/** 键盘顶部：工具栏、拼音和候选、123 页的符号条、加载提示。 */
final class HeaderBar {
    private static final List<String> NUMBER_STRIP = Arrays.asList(
            "?", "-", "。", ":", "=", "+", ".", "@", "#", "%", "*", "_", "~", "/", "¥", "&");
    private static final List<String> AT_STRIP = Arrays.asList(
            "@", "#", ".", "/", ":", "_", "-", "~", "*", "&", "%", "+", "=", "¥");

    /** 候选格的最小宽度，用来估一屏最多能放几个。 */
    private static final int CELL_DP = 44;

    final FrameLayout view;
    private final KeyboardRoot root;
    private final FrameLayout toolbar;
    private final FrameLayout typing;
    private final TextView preedit;
    private final LinearLayout chips;
    private final HorizontalScrollView chipScroll;
    private final ImageView action;
    private final TextView status;

    /** 候选条里的格子，换候选时复用。 */
    private final List<TextView> cells = new ArrayList<>();
    private List<String> values = Collections.emptyList();
    private IntConsumer pick = index -> { };
    private int highlighted = -1;
    /** 前多少个已经放进候选条，其余等滑到附近再放。 */
    private int bound;
    /** 每次放多少个，保证横屏也能铺满一屏还有多。 */
    private final int batch;
    private String shownAction;
    private int shownAlign;
    private boolean touched;

    HeaderBar(KeyboardRoot root) {
        this.root = root;
        Keys keys = root.keys();
        Palette palette = keys.palette;
        batch = palette.context.getResources().getDisplayMetrics().widthPixels / palette.dp(CELL_DP) + 8;
        view = new FrameLayout(palette.context);

        toolbar = new FrameLayout(palette.context);
        toolbar.addView(round("ion_ios_briefcase_outline", "工具箱", 17,
                        () -> root.openOverlay(KeyboardRoot.OVERLAY_TOOLBOX)),
                place(Gravity.START, 15));
        toolbar.addView(round("gmd_sentiment_satisfied", "表情", 22,
                        () -> root.openOverlay(KeyboardRoot.OVERLAY_EMOJI)),
                place(Gravity.END, 59));
        toolbar.addView(round("ion_ios_arrow_down", "收起键盘", 14, () -> root.actions().hideKeyboard()),
                place(Gravity.END, 16));
        view.addView(toolbar);

        typing = new FrameLayout(palette.context) {
            @Override
            public boolean dispatchTouchEvent(MotionEvent event) {
                int kind = event.getActionMasked();
                if (kind == MotionEvent.ACTION_DOWN) {
                    touched = true;
                }
                boolean handled = super.dispatchTouchEvent(event);
                if (kind == MotionEvent.ACTION_UP || kind == MotionEvent.ACTION_CANCEL) {
                    touched = false;
                    // 点击也是排队触发的，排在它后面，选中的还是手指按着的那个词。
                    post(root::showHeld);
                }
                return handled;
            }
        };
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
        chipScroll.setOnScrollChangeListener((v, x, y, oldX, oldY) -> {
            if (bound < values.size() && x + 2 * chipScroll.getWidth() > chips.getWidth()) {
                bindMore();
            }
        });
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

    private View round(String icon, String name, float size, Runnable tap) {
        Palette palette = root.keys().palette;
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

    /** 手指正按在候选栏上。 */
    boolean touched() {
        return touched;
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
        List<String> texts = new ArrayList<>(CollectionUtils.size(candidates));
        for (EngineCandidate candidate : CollectionUtils.emptyIfNull(candidates)) {
            texts.add(candidate.text);
        }
        fill(texts, highlight, index -> root.actions().pickCandidate(index, texts.get(index)));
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

    private void showStrip(List<String> symbols, Runnable close) {
        only(typing);
        align(Gravity.CENTER_VERTICAL);
        preedit.setText(StringUtils.EMPTY);
        fill(symbols, -1, index -> root.actions().commit(symbols.get(index)));
        setAction("ion_ios_close_empty", "关闭", close);
    }

    /** 换一批内容。候选常有近百个，先放一屏多，滑动时再补，每个键才不会卡住界面。 */
    private void fill(List<String> next, int highlight, IntConsumer action) {
        values = next;
        highlighted = highlight;
        pick = action;
        // 回到开头会触发滑动监听，先标成放完，免得多放一批。
        bound = next.size();
        chipScroll.scrollTo(0, 0);
        bound = 0;
        bindMore();
        for (int i = bound; i < cells.size(); i++) {
            cells.get(i).setVisibility(View.GONE);
        }
    }

    private void bindMore() {
        int end = Math.min(values.size(), Math.max(bound + batch, highlighted + 1));
        for (; bound < end; bound++) {
            if (bound == cells.size()) {
                TextView cell = chip(bound);
                cells.add(cell);
                chips.addView(cell);
            }
            TextView cell = cells.get(bound);
            String text = values.get(bound);
            if (!text.contentEquals(cell.getText())) {
                cell.setText(text);
            }
            style(cell, bound == highlighted);
            cell.setVisibility(View.VISIBLE);
        }
    }

    /** 有拼音时候选靠下给它让位置，纯符号条则上下居中。 */
    private void align(int vertical) {
        if (shownAlign == vertical) {
            return;
        }
        shownAlign = vertical;
        ((FrameLayout.LayoutParams) chipScroll.getLayoutParams()).gravity = vertical;
        ((FrameLayout.LayoutParams) action.getLayoutParams()).gravity = vertical | Gravity.END;
        typing.requestLayout();
    }

    private void setAction(String icon, String name, Runnable tap) {
        Palette palette = root.keys().palette;
        if (!icon.equals(shownAction)) {
            shownAction = icon;
            action.setImageDrawable(Icons.of(palette.context, icon, palette.color(R.color.ime_text), 16));
        }
        action.setContentDescription(name);
        action.setOnClickListener(v -> {
            root.keys().feedback.press(v);
            tap.run();
        });
    }

    private TextView chip(int index) {
        Keys keys = root.keys();
        Palette palette = keys.palette;
        TextView chip = palette.text("", 19, palette.color(R.color.ime_text));
        chip.setMinWidth(palette.dp(CELL_DP));
        chip.setPadding(palette.dp(10), 0, palette.dp(10), 0);
        chip.setOnClickListener(v -> {
            keys.feedback.press(v);
            pick.accept(index);
        });
        chip.setLayoutParams(new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.MATCH_PARENT));
        return chip;
    }

    /** 高亮没变就不重建背景。tag 记着当前样式。 */
    private void style(TextView chip, boolean on) {
        if (Boolean.valueOf(on).equals(chip.getTag())) {
            return;
        }
        chip.setTag(on);
        Palette palette = root.keys().palette;
        chip.setTextColor(palette.color(on ? R.color.ime_accent : R.color.ime_text));
        chip.setBackground(palette.flat(on ? palette.color(R.color.ime_key) : 0, 7));
    }
}
