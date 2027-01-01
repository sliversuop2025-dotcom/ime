package local.xiaozhi.ime;

import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import org.apache.commons.collections4.CollectionUtils;

import java.util.ArrayList;
import java.util.List;

/** 展开后的候选：全部/单字切换，九宫格时左侧可选音节。 */
final class ExpandedPage implements Page {
    private static final int COLUMNS = 5;

    private final KeyboardRoot root;
    private final FrameLayout view;
    private final TextView preedit;
    private final TextView all;
    private final TextView single;
    private final SideList side;
    private final LinearLayout grid;
    private final ScrollView scroll;
    private boolean singleOnly;
    private List<EngineCandidate> shownCandidates;
    private List<String> shownSyllables;

    ExpandedPage(KeyboardRoot root) {
        this.root = root;
        Keys keys = root.keys();
        Palette palette = keys.palette;
        view = new FrameLayout(palette.context);

        preedit = palette.text("", 12, palette.color(R.color.ime_text));
        FrameLayout.LayoutParams top = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        top.setMargins(palette.dp(16), palette.tall(2), 0, 0);
        preedit.setIncludeFontPadding(false);
        view.addView(preedit, top);

        LinearLayout segment = keys.row();
        segment.setBackground(palette.rounded(palette.color(R.color.ime_segment), 13));
        segment.setPadding(palette.dp(2), palette.dp(2), palette.dp(2), palette.dp(2));
        all = tab("全部", false);
        single = tab("单字", true);
        segment.addView(all, Keys.wide(1));
        segment.addView(single, Keys.wide(1));
        FrameLayout.LayoutParams middle = new FrameLayout.LayoutParams(
                palette.dp(128), palette.tall(28), Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        middle.topMargin = palette.tall(17);
        view.addView(segment, middle);

        ImageView collapse = palette.icon("ion_ios_arrow_up", palette.color(R.color.ime_text), 16);
        collapse.setContentDescription("收起");
        collapse.setOnClickListener(v -> root.showMain());
        FrameLayout.LayoutParams end = new FrameLayout.LayoutParams(
                palette.dp(52), palette.tall(32), Gravity.TOP | Gravity.END);
        end.topMargin = palette.tall(16);
        view.addView(collapse, end);

        LinearLayout body = keys.row();
        body.setPadding(palette.dp(5), 0, palette.dp(5), palette.tall(5));
        boolean nine = root.layout() == Prefs.LAYOUT_NINE;
        side = new SideList(keys, 2.75f, 3, palette.tall(50));
        if (nine) {
            body.addView(side.view, Keys.wide(59.7f));
        }
        FrameLayout panel = new FrameLayout(palette.context);
        panel.setBackground(palette.rounded(palette.color(R.color.ime_key), Keys.RADIUS));
        panel.setClipToOutline(true);
        scroll = new ScrollView(palette.context);
        scroll.setVerticalScrollBarEnabled(false);
        grid = keys.column();
        // 留出右下角删除键的位置。
        grid.setPadding(0, 0, 0, palette.tall(40));
        scroll.addView(grid);
        panel.addView(scroll, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        KeyView delete = keys.key(1, 1, () -> root.actions().type("backspace")).repeating();
        keys.icon(delete, "gmd_backspace", 22);
        delete.setContentDescription("删除");
        panel.addView(delete, new FrameLayout.LayoutParams(
                palette.dp(58), palette.tall(40), Gravity.BOTTOM | Gravity.END));
        LinearLayout.LayoutParams params = Keys.wide(290.3f);
        params.setMargins(palette.dp(2.75f), palette.tall(3), palette.dp(2.75f), 0);
        body.addView(panel, params);
        FrameLayout.LayoutParams rest = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
        rest.topMargin = palette.tall(KeyboardRoot.HEADER_DP);
        view.addView(body, rest);
        styleTabs();
        update();
    }

    private TextView tab(String name, boolean only) {
        Palette palette = root.keys().palette;
        TextView tab = palette.text(name, 13, palette.color(R.color.ime_text));
        tab.setOnClickListener(v -> {
            root.keys().feedback.press(v);
            singleOnly = only;
            styleTabs();
            shownCandidates = null;
            update();
        });
        return tab;
    }

    private void styleTabs() {
        Palette palette = root.keys().palette;
        all.setBackground(singleOnly ? null : palette.rounded(palette.color(R.color.ime_key), 12));
        single.setBackground(singleOnly ? palette.rounded(palette.color(R.color.ime_key), 12) : null);
    }

    @Override
    public View view() {
        return view;
    }

    @Override
    public void update() {
        preedit.setText(root.preedit());
        List<String> syllables = root.syllables();
        if (!syllables.equals(shownSyllables)) {
            shownSyllables = syllables;
            side.show(syllables, 14, -1, index -> root.actions().pickSyllable(syllables.get(index)));
        }
        List<EngineCandidate> candidates = root.candidates();
        if (candidates == shownCandidates) {
            return;
        }
        shownCandidates = candidates;
        grid.removeAllViews();
        scroll.scrollTo(0, 0);
        List<Integer> row = new ArrayList<>();
        int used = 0;
        for (int i = 0; i < candidates.size(); i++) {
            String text = candidates.get(i).text;
            if (singleOnly && text.codePointCount(0, text.length()) != 1) {
                continue;
            }
            int span = span(text);
            if (used + span > COLUMNS) {
                addRow(candidates, row, used);
                row.clear();
                used = 0;
            }
            row.add(i);
            used += span;
        }
        if (CollectionUtils.isNotEmpty(row)) {
            // 最后一行不拉伸，用空白补齐。
            addRow(candidates, row, COLUMNS);
        }
    }

    private static int span(String text) {
        int length = text.codePointCount(0, text.length());
        if (length <= 2) {
            return 1;
        }
        if (length <= 4) {
            return 2;
        }
        return length <= 8 ? 3 : COLUMNS;
    }

    private void addRow(List<EngineCandidate> candidates, List<Integer> indexes, int total) {
        Keys keys = root.keys();
        Palette palette = keys.palette;
        LinearLayout row = keys.row();
        row.setWeightSum(total);
        for (int index : indexes) {
            String text = candidates.get(index).text;
            TextView cell = palette.text(text, 18, palette.color(R.color.ime_text));
            cell.setEllipsize(android.text.TextUtils.TruncateAt.START);
            cell.setBackground(palette.flat(palette.color(R.color.ime_key), 0));
            cell.setOnClickListener(v -> {
                keys.feedback.press(v);
                root.actions().pickCandidate(index, text);
            });
            Keys.add(row, cell, span(text));
        }
        grid.addView(row, Keys.high(palette.tall(40)));
        View line = new View(palette.context);
        line.setBackgroundColor(palette.color(R.color.ime_divider));
        grid.addView(line, Keys.high(Math.max(1, palette.dp(0.5f))));
    }
}
