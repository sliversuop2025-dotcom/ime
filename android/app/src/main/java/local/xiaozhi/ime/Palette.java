package local.xiaozhi.ime;

import android.content.Context;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.InsetDrawable;
import android.graphics.drawable.LayerDrawable;
import android.graphics.drawable.StateListDrawable;
import android.util.TypedValue;
import android.view.Gravity;
import android.widget.ImageView;
import android.widget.TextView;

/** 当前外观下的颜色、尺寸和常用背景。 */
final class Palette {
    final Context context;
    private final float density;
    /** 键盘高度设置带来的纵向缩放。 */
    private final float scale;

    private Palette(Context context, float scale) {
        this.context = context;
        this.density = context.getResources().getDisplayMetrics().density;
        this.scale = scale;
    }

    static Palette of(Context base) {
        Prefs prefs = Prefs.of(base);
        return new Palette(themed(base, prefs.appearance()), prefs.heightScale());
    }

    /** 按外观设置返回强制浅色或深色的上下文。 */
    static Context themed(Context base, int appearance) {
        if (appearance == Prefs.APPEARANCE_SYSTEM) {
            return base;
        }
        Configuration config = new Configuration(base.getResources().getConfiguration());
        int night = appearance == Prefs.APPEARANCE_DARK
                ? Configuration.UI_MODE_NIGHT_YES : Configuration.UI_MODE_NIGHT_NO;
        config.uiMode = (config.uiMode & ~Configuration.UI_MODE_NIGHT_MASK) | night;
        return base.createConfigurationContext(config);
    }

    boolean isDark() {
        int mode = context.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
        return mode == Configuration.UI_MODE_NIGHT_YES;
    }

    int color(int res) {
        return context.getColor(res);
    }

    int dp(float value) {
        return Math.round(value * density);
    }

    /** 纵向尺寸，跟随键盘高度设置。 */
    int tall(float value) {
        return Math.round(value * density * scale);
    }

    GradientDrawable rounded(int color, float radiusDp) {
        GradientDrawable shape = new GradientDrawable();
        shape.setColor(color);
        shape.setCornerRadius(dp(radiusDp));
        return shape;
    }

    private Drawable raised(int face, float radiusDp) {
        LayerDrawable layers = new LayerDrawable(new Drawable[]{
                rounded(color(R.color.ime_key_shadow), radiusDp),
                rounded(face, radiusDp)});
        layers.setLayerInset(0, 0, dp(1.2f), 0, 0);
        layers.setLayerInset(1, 0, 0, 0, dp(1.2f));
        return layers;
    }

    /** 带阴影的圆角按键，四周留出间隙，间隙部分仍然响应触摸。 */
    Drawable key(int face, int pressed, float radiusDp, int left, int top, int right, int bottom) {
        StateListDrawable states = new StateListDrawable();
        states.addState(new int[]{android.R.attr.state_pressed}, raised(pressed, radiusDp));
        states.addState(new int[]{}, raised(face, radiusDp));
        return new InsetDrawable(states, left, top, right, bottom);
    }

    /** 列表项、网格项的按下反馈。 */
    Drawable flat(int normal, float radiusDp) {
        StateListDrawable states = new StateListDrawable();
        states.addState(new int[]{android.R.attr.state_pressed}, rounded(color(R.color.ime_key_pressed), radiusDp));
        states.addState(new int[]{}, rounded(normal, radiusDp));
        return states;
    }

    TextView text(CharSequence value, float sp, int color) {
        TextView view = new TextView(context);
        view.setText(value);
        view.setTextSize(TypedValue.COMPLEX_UNIT_DIP, sp);
        view.setTextColor(ColorStateList.valueOf(color));
        // 常规字重在手机键盘上偏细，按键和候选改用中等字重。
        view.setTypeface(Typeface.create(Typeface.DEFAULT, 500, false));
        view.setGravity(Gravity.CENTER);
        view.setIncludeFontPadding(false);
        view.setSingleLine(true);
        return view;
    }

    ImageView icon(String name, int color, float sizeDp) {
        ImageView view = new ImageView(context);
        view.setImageDrawable(Icons.of(context, name, color, sizeDp));
        view.setScaleType(ImageView.ScaleType.CENTER);
        return view;
    }
}
