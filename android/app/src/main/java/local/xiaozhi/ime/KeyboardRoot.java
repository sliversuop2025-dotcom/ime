package local.xiaozhi.ime;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Rect;
import android.os.Build;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.apache.commons.lang3.StringUtils;

import java.util.Collections;
import java.util.List;
import java.util.regex.Pattern;

/** 整个键盘面板：顶部栏、按键页、占满面板的浮层和按键气泡。 */
@SuppressLint("ViewConstructor")
final class KeyboardRoot extends FrameLayout implements KeyView.Bubble {
    static final int PAGE_NINE = 0;
    static final int PAGE_QWERTY = 1;
    static final int PAGE_ENGLISH = 2;
    static final int PAGE_NUMBERS = 3;
    static final int PAGE_NUMPAD = 4;

    static final int OVERLAY_NONE = -1;
    static final int OVERLAY_SYMBOLS = 0;
    static final int OVERLAY_EMOJI = 1;
    static final int OVERLAY_TOOLBOX = 2;
    static final int OVERLAY_LAYOUTS = 3;
    static final int OVERLAY_EXPANDED = 4;
    static final int OVERLAY_STATS = 5;

    static final float ROW_DP = 51.3f;
    static final float HEADER_DP = 48f;
    private static final float BODY_DP = 210f;
    private static final Pattern AFTER_HAN = Pattern.compile("(?<=\\p{IsHan})'");

    private final KeyboardActions actions;
    private final Palette palette;
    private final Keys keys;
    private final boolean popup;
    private final LinearLayout main;
    private final FrameLayout body;
    private final FrameLayout overlayHost;
    private final TextView bubbleView;
    private final HeaderBar header;
    private final Page[] pages = new Page[5];

    private Page overlay;
    private int overlayKind = OVERLAY_NONE;
    private int page = PAGE_NINE;
    private int layout;

    private boolean composing;
    /** 上屏后联想的词占着候选栏，没有预编辑文字。 */
    private boolean associating;
    private String preedit = StringUtils.EMPTY;
    private String status = StringUtils.EMPTY;
    private String enterLabel = "换行";
    private List<EngineCandidate> candidates = Collections.emptyList();
    private List<String> syllables = Collections.emptyList();
    private int highlight;
    /** 手指按在候选栏上时到的定稿，等抬起再换。 */
    private EngineReply held;

    KeyboardRoot(Context base, KeyboardActions actions, int layout) {
        super(Palette.of(base).context);
        this.actions = actions;
        this.palette = Palette.of(base);
        this.keys = new Keys(palette, new Feedback(palette.context));
        this.popup = Prefs.of(base).popup();
        this.layout = layout;

        setBackgroundColor(palette.color(R.color.ime_panel));
        setMotionEventSplittingEnabled(true);

        int height = palette.tall(HEADER_DP + BODY_DP);
        main = keys.column();
        header = new HeaderBar(this);
        main.addView(header.view, Keys.high(palette.tall(HEADER_DP)));
        body = new FrameLayout(palette.context);
        body.setPadding(palette.dp(5), 0, palette.dp(5), 0);
        main.addView(body, Keys.high(palette.tall(BODY_DP)));
        addView(main, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, height));

        overlayHost = new FrameLayout(palette.context);
        overlayHost.setVisibility(GONE);
        addView(overlayHost, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, height));

        bubbleView = palette.text("", 28, palette.color(R.color.ime_text));
        bubbleView.setBackground(palette.rounded(palette.color(R.color.ime_key), 10));
        bubbleView.setElevation(palette.dp(6));
        bubbleView.setVisibility(GONE);
        addView(bubbleView, new LayoutParams(palette.dp(44), palette.tall(50), Gravity.TOP | Gravity.START));

        // 系统导航栏盖在面板底部，按键让到它上面。
        setOnApplyWindowInsetsListener((view, insets) -> {
            int bottom = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R
                    ? insets.getInsets(WindowInsets.Type.systemBars()).bottom
                    : insets.getSystemWindowInsetBottom();
            view.setPadding(0, 0, 0, bottom);
            return insets;
        });
        showMain();
    }

    Keys keys() {
        return keys;
    }

    KeyboardActions actions() {
        return actions;
    }

    boolean composing() {
        return composing;
    }

    boolean associating() {
        return associating;
    }

    String preedit() {
        return preedit;
    }

    List<EngineCandidate> candidates() {
        return candidates;
    }

    List<String> syllables() {
        return syllables;
    }

    String enterLabel() {
        return enterLabel;
    }

    int layout() {
        return layout;
    }

    int chineseLayout() {
        return Prefs.of(palette.context).chineseLayout();
    }

    KeyView.Bubble bubble() {
        return popup ? this : null;
    }

    void setLayout(int next) {
        layout = next;
        showMain();
    }

    private int mainPage() {
        if (layout == Prefs.LAYOUT_QWERTY) {
            return PAGE_QWERTY;
        }
        return layout == Prefs.LAYOUT_ENGLISH ? PAGE_ENGLISH : PAGE_NINE;
    }

    /** 关掉浮层，回到当前布局的主键盘。 */
    void showMain() {
        closeOverlay();
        showPage(mainPage());
    }

    void showPage(int next) {
        closeOverlay();
        page = next;
        if (pages[next] == null) {
            pages[next] = build(next);
        }
        body.removeAllViews();
        body.addView(pages[next].view(), new LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        pages[next].update();
        refreshHeader();
    }

    private Page build(int which) {
        if (which == PAGE_QWERTY) {
            return new QwertyPage(this, false);
        }
        if (which == PAGE_ENGLISH) {
            return new QwertyPage(this, true);
        }
        if (which == PAGE_NUMBERS) {
            return new NumberPage(this);
        }
        return which == PAGE_NUMPAD ? new NumpadPage(this) : new NinePage(this);
    }

    void openOverlay(int kind) {
        Page next;
        if (kind == OVERLAY_SYMBOLS) {
            next = new SymbolsPage(this);
        } else if (kind == OVERLAY_EMOJI) {
            next = new EmojiPage(this);
        } else if (kind == OVERLAY_EXPANDED) {
            next = new ExpandedPage(this);
        } else if (kind == OVERLAY_STATS) {
            next = new StatsPage(this);
        } else {
            next = new ToolboxPage(this, kind == OVERLAY_LAYOUTS);
        }
        overlay = next;
        overlayKind = kind;
        overlayHost.removeAllViews();
        overlayHost.addView(next.view(), new LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        overlayHost.setVisibility(VISIBLE);
        main.setVisibility(INVISIBLE);
        hide();
    }

    private void closeOverlay() {
        overlay = null;
        overlayKind = OVERLAY_NONE;
        overlayHost.removeAllViews();
        overlayHost.setVisibility(GONE);
        main.setVisibility(VISIBLE);
    }

    void openSymbolStrip() {
        header.showAtStrip();
    }

    void setEnterLabel(String label) {
        enterLabel = StringUtils.defaultIfBlank(label, "换行");
        refreshPages();
    }

    void showStatus(String message) {
        status = StringUtils.defaultString(message);
        refreshHeader();
    }

    /** 草稿之后的定稿。手指已经按在候选栏上时先不换，免得点错。 */
    void settle(EngineReply reply) {
        if (header.touched()) {
            held = reply;
            return;
        }
        showReply(reply);
    }

    /** 手指离开候选栏，补上刚才没换的定稿。 */
    void showHeld() {
        if (held != null) {
            showReply(held);
        }
    }

    void showReply(EngineReply reply) {
        held = null;
        // 展开的候选铺满整个面板，草稿不上，等定稿一次换好。
        if (reply.draft && overlayKind == OVERLAY_EXPANDED) {
            return;
        }
        composing = reply.composing;
        associating = reply.associating;
        // 按样板显示成 ni'hao；已经选定的汉字后面不加撇号。
        preedit = StringUtils.defaultString(reply.preedit).replace(' ', '\'');
        preedit = AFTER_HAN.matcher(preedit).replaceAll("");
        candidates = reply.all;
        syllables = reply.syllables;
        highlight = reply.highlight;
        if (!composing && overlayKind == OVERLAY_EXPANDED) {
            showMain();
            return;
        }
        refreshHeader();
        refreshPages();
    }

    void showIdle() {
        held = null;
        composing = false;
        associating = false;
        preedit = StringUtils.EMPTY;
        candidates = Collections.emptyList();
        syllables = Collections.emptyList();
        highlight = 0;
        if (overlayKind == OVERLAY_EXPANDED) {
            showMain();
            return;
        }
        refreshHeader();
        refreshPages();
    }

    private void refreshHeader() {
        if (composing || associating) {
            header.showCandidates(preedit, candidates, highlight);
        } else if (StringUtils.isNotEmpty(status)) {
            header.showStatus(status);
        } else if (page == PAGE_NUMBERS) {
            header.showNumberStrip();
        } else {
            header.showToolbar();
        }
    }

    private void refreshPages() {
        if (pages[page] != null) {
            pages[page].update();
        }
        if (overlay != null) {
            overlay.update();
        }
    }

    @Override
    public void show(KeyView key, String text) {
        Rect bounds = new Rect(0, 0, key.getWidth(), key.getHeight());
        offsetDescendantRectToMyCoords(key, bounds);
        bubbleView.setText(text);
        LayoutParams params = (LayoutParams) bubbleView.getLayoutParams();
        int x = bounds.centerX() - params.width / 2;
        bubbleView.setTranslationX(Math.max(0, Math.min(x, getWidth() - params.width)));
        bubbleView.setTranslationY(Math.max(0, bounds.top - params.height + palette.dp(4)));
        bubbleView.setVisibility(View.VISIBLE);
    }

    @Override
    public void hide() {
        bubbleView.setVisibility(GONE);
    }
}
