package local.xiaozhi.ime;

import android.content.res.ColorStateList;
import android.content.Context;
import android.content.res.Configuration;
import android.os.Bundle;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import androidx.appcompat.app.AppCompatActivity;
import androidx.appcompat.app.AppCompatDelegate;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import androidx.core.view.WindowInsetsControllerCompat;

import com.google.android.material.materialswitch.MaterialSwitch;

import org.apache.commons.lang3.StringUtils;

import java.util.function.Consumer;

/** 设置页的公共部分：浅灰底、标题栏、白色圆角分组卡片和行。 */
abstract class SettingsScreen extends AppCompatActivity {
    Prefs prefs;
    private LinearLayout content;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        prefs = Prefs.of(this);
        applyAppearance();
        super.onCreate(savedInstanceState);

        LinearLayout root = column();
        root.setBackgroundColor(getColor(R.color.page_bg));
        String title = title(this);
        if (StringUtils.isNotEmpty(title)) {
            root.addView(toolbar(title));
        }
        ScrollView scroll = new ScrollView(this);
        content = column();
        content.setPadding(dp(16), dp(8), dp(16), dp(24));
        scroll.addView(content);
        root.addView(scroll, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        setContentView(root);

        // 系统栏和键盘都让开，试打框才不会被自己的键盘挡住。
        ViewCompat.setOnApplyWindowInsetsListener(root, (view, insets) -> {
            Insets bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() | WindowInsetsCompat.Type.ime());
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            return WindowInsetsCompat.CONSUMED;
        });
        WindowInsetsControllerCompat bars = WindowCompat.getInsetsController(getWindow(), root);
        int mode = getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
        boolean light = mode != Configuration.UI_MODE_NIGHT_YES;
        bars.setAppearanceLightStatusBars(light);
        bars.setAppearanceLightNavigationBars(light);
    }

    /** 标题栏文字，返回空串表示不要标题栏。 */
    abstract String title(Context context);

    LinearLayout content() {
        return content;
    }

    void applyAppearance() {
        int appearance = prefs.appearance();
        int mode = AppCompatDelegate.MODE_NIGHT_FOLLOW_SYSTEM;
        if (appearance == Prefs.APPEARANCE_LIGHT) {
            mode = AppCompatDelegate.MODE_NIGHT_NO;
        } else if (appearance == Prefs.APPEARANCE_DARK) {
            mode = AppCompatDelegate.MODE_NIGHT_YES;
        }
        getDelegate().setLocalNightMode(mode);
    }

    private View toolbar(String title) {
        LinearLayout bar = new LinearLayout(this);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(dp(12), dp(8), dp(16), dp(8));
        ImageView back = icon("ion_ios_arrow_back", getColor(R.color.page_text), 18);
        back.setBackground(rounded(getColor(R.color.card_bg), 22));
        back.setContentDescription("返回");
        back.setOnClickListener(v -> finish());
        bar.addView(back, new LinearLayout.LayoutParams(dp(44), dp(44)));
        TextView name = text(title, 20, R.color.page_text);
        name.setTypeface(android.graphics.Typeface.DEFAULT_BOLD);
        LinearLayout.LayoutParams params = wrap();
        params.setMarginStart(dp(12));
        bar.addView(name, params);
        return bar;
    }

    int dp(float value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    LinearLayout column() {
        LinearLayout column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        return column;
    }

    static LinearLayout.LayoutParams wrap() {
        return new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
    }

    static LinearLayout.LayoutParams fill() {
        return new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
    }

    android.graphics.drawable.GradientDrawable rounded(int color, float radiusDp) {
        android.graphics.drawable.GradientDrawable shape = new android.graphics.drawable.GradientDrawable();
        shape.setColor(color);
        shape.setCornerRadius(dp(radiusDp));
        return shape;
    }

    TextView text(CharSequence value, float sp, int colorRes) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        view.setTextColor(getColor(colorRes));
        return view;
    }

    ImageView icon(String name, int color, float sizeDp) {
        ImageView view = new ImageView(this);
        view.setImageDrawable(Icons.of(this, name, color, sizeDp));
        view.setScaleType(ImageView.ScaleType.CENTER);
        return view;
    }

    /** 彩色方底白图标。 */
    View badge(String name, int colorRes) {
        ImageView view = icon(name, getColor(android.R.color.white), 21);
        view.setBackground(rounded(getColor(colorRes), 9));
        view.setLayoutParams(new LinearLayout.LayoutParams(dp(32), dp(32)));
        return view;
    }

    void section(String title) {
        TextView view = text(title, 13, R.color.page_text_secondary);
        view.setPadding(dp(20), dp(8), dp(20), dp(8));
        content.addView(view);
    }

    LinearLayout card() {
        LinearLayout card = column();
        card.setBackground(rounded(getColor(R.color.card_bg), 24));
        card.setClipToOutline(true);
        LinearLayout.LayoutParams params = fill();
        params.bottomMargin = dp(12);
        content.addView(card, params);
        return card;
    }

    /** 卡片里的一行：图标、标题和说明、右侧控件。 */
    LinearLayout row(LinearLayout card, View leading, String title, String subtitle, View trailing,
                     Runnable onClick) {
        if (card.getChildCount() > 0) {
            View line = new View(this);
            line.setBackgroundColor(getColor(R.color.page_divider));
            LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, Math.max(1, dp(0.7f)));
            params.setMarginStart(dp(leading == null ? 20 : 64));
            params.setMarginEnd(dp(20));
            card.addView(line, params);
        }
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(20), dp(14), dp(20), dp(14));
        row.setMinimumHeight(dp(60));
        if (leading != null) {
            row.addView(leading);
        }
        LinearLayout words = column();
        words.addView(text(title, 16, R.color.page_text));
        if (StringUtils.isNotEmpty(subtitle)) {
            TextView detail = text(subtitle, 13, R.color.page_text_secondary);
            detail.setEllipsize(TextUtils.TruncateAt.END);
            detail.setPadding(0, dp(2), 0, 0);
            words.addView(detail);
        }
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1);
        params.setMarginStart(dp(leading == null ? 0 : 12));
        params.setMarginEnd(dp(12));
        row.addView(words, params);
        if (trailing != null) {
            row.addView(trailing);
        }
        if (onClick != null) {
            TypedValue ripple = new TypedValue();
            getTheme().resolveAttribute(android.R.attr.selectableItemBackground, ripple, true);
            row.setBackgroundResource(ripple.resourceId);
            row.setOnClickListener(v -> onClick.run());
        }
        card.addView(row, fill());
        return row;
    }

    View chevron() {
        return icon("ion_ios_arrow_right", getColor(R.color.page_text_secondary), 13);
    }

    MaterialSwitch switchRow(LinearLayout card, String title, String subtitle, boolean checked,
                             Consumer<Boolean> change) {
        MaterialSwitch toggle = new MaterialSwitch(this);
        toggle.setChecked(checked);
        // 和系统开关一样：白色滑块，关闭时灰底，没有描边。
        int[][] states = {{android.R.attr.state_checked}, {}};
        toggle.setThumbTintList(ColorStateList.valueOf(getColor(android.R.color.white)));
        toggle.setTrackTintList(new ColorStateList(states,
                new int[]{getColor(R.color.tint_blue), getColor(R.color.control_off)}));
        toggle.setTrackDecorationTintList(ColorStateList.valueOf(getColor(android.R.color.transparent)));
        toggle.setOnCheckedChangeListener((button, on) -> change.accept(on));
        row(card, null, title, subtitle, toggle, toggle::toggle);
        return toggle;
    }
}
