package local.xiaozhi.ime;

import android.content.Context;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.TextView;

import com.google.android.material.dialog.MaterialAlertDialogBuilder;
import com.google.android.material.slider.Slider;

/** 键盘设置：默认布局、高度、按键效果和外观。改动写入后键盘立即跟随。 */
public final class KeyboardSettingsActivity extends SettingsScreen {
    private static final String[] APPEARANCES = {"跟随系统", "浅色", "深色"};
    private static final String[] HEIGHTS = {"矮", "默认", "高"};

    /** 和 core/include/pime.h 里的位一一对应。 */
    private static final String[] SOUNDS = {"z = zh", "c = ch", "s = sh", "n = l", "f = h", "r = l",
            "an = ang", "en = eng", "in = ing", "ian = iang", "uan = uang"};

    private LinearLayout choices;

    @Override
    String title(Context context) {
        return "键盘";
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        layoutCard();
        heightCard();
        sounds();
        effects();
        appearance();
    }

    private void layoutCard() {
        LinearLayout card = card();
        TextView heading = text("默认布局", 16, R.color.page_text);
        heading.setPadding(dp(20), dp(16), dp(20), dp(4));
        card.addView(heading);
        choices = new LinearLayout(this);
        choices.setPadding(dp(14), dp(8), dp(14), dp(14));
        card.addView(choices, fill());
        showChoices();
    }

    private void showChoices() {
        choices.removeAllViews();
        int current = prefs.chineseLayout();
        choice("拼音9键", Prefs.LAYOUT_NINE, current == Prefs.LAYOUT_NINE, new int[]{5, 5, 5, 4});
        choice("拼音26键", Prefs.LAYOUT_QWERTY, current == Prefs.LAYOUT_QWERTY, new int[]{10, 9, 9, 5});
    }

    /** 一个带缩略图的单选项，缩略图按每行键数画出来。 */
    private void choice(String name, int layout, boolean selected, int[] rows) {
        LinearLayout option = column();
        option.setPadding(dp(6), 0, dp(6), 0);
        LinearLayout preview = column();
        GradientDrawable frame = rounded(getColor(R.color.ime_panel), 12);
        frame.setStroke(dp(2), selected ? getColor(R.color.tint_blue) : getColor(R.color.ime_panel));
        preview.setBackground(frame);
        preview.setPadding(dp(8), dp(10), dp(8), dp(8));
        for (int count : rows) {
            LinearLayout line = new LinearLayout(this);
            line.setGravity(Gravity.CENTER_HORIZONTAL);
            for (int i = 0; i < count; i++) {
                View key = new View(this);
                key.setBackground(rounded(getColor(R.color.ime_key), 3));
                LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(0, dp(16), 1);
                params.setMargins(dp(1.5f), dp(2), dp(1.5f), dp(2));
                line.addView(key, params);
            }
            preview.addView(line, fill());
        }
        option.addView(preview, fill());
        TextView label = text((selected ? "● " : "○ ") + name, 15,
                selected ? R.color.tint_blue : R.color.page_text_secondary);
        label.setGravity(Gravity.CENTER);
        label.setPadding(0, dp(10), 0, 0);
        option.addView(label, fill());
        option.setContentDescription(name);
        option.setOnClickListener(v -> {
            prefs.setLayout(layout);
            showChoices();
        });
        choices.addView(option, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
    }

    private void heightCard() {
        LinearLayout card = card();
        TextView value = text(HEIGHTS[prefs.height()], 14, R.color.page_text_secondary);
        row(card, null, "键盘高度", null, value, null);
        Slider slider = new Slider(this);
        slider.setValueFrom(Prefs.HEIGHT_LOW);
        slider.setValueTo(Prefs.HEIGHT_HIGH);
        slider.setStepSize(1);
        slider.setValue(prefs.height());
        slider.setLabelBehavior(com.google.android.material.slider.LabelFormatter.LABEL_GONE);
        slider.setContentDescription("键盘高度");
        slider.addOnChangeListener((view, position, fromUser) -> {
            int height = Math.round(position);
            value.setText(HEIGHTS[height]);
            prefs.putInt(Prefs.HEIGHT, height);
        });
        LinearLayout.LayoutParams params = fill();
        params.setMargins(dp(10), 0, dp(10), dp(8));
        card.addView(slider, params);
    }

    private void sounds() {
        section("输入");
        LinearLayout card = card();
        TextView value = text(soundsSummary(), 14, R.color.page_text_secondary);
        LinearLayout trailing = new LinearLayout(this);
        trailing.setGravity(Gravity.CENTER_VERTICAL);
        trailing.addView(value);
        trailing.addView(chevron());
        row(card, null, "模糊音", "分不清的音当成同一个，只对 26 键全拼有效", trailing, () -> {
            boolean[] checked = new boolean[SOUNDS.length];
            for (int i = 0; i < SOUNDS.length; i++) {
                checked[i] = (prefs.fuzzy() & 1 << i) != 0;
            }
            new MaterialAlertDialogBuilder(this)
                    .setTitle("模糊音")
                    .setMultiChoiceItems(SOUNDS, checked, (dialog, which, on) -> {
                        int flags = prefs.fuzzy();
                        prefs.putInt(Prefs.FUZZY, on ? flags | 1 << which : flags & ~(1 << which));
                        value.setText(soundsSummary());
                    })
                    .setPositiveButton("完成", null)
                    .show();
        });
    }

    private String soundsSummary() {
        int count = Integer.bitCount(prefs.fuzzy());
        return count == 0 ? "关" : count + " 项";
    }

    private void effects() {
        section("按键效果");
        LinearLayout card = card();
        switchRow(card, "按键震动", null, prefs.vibrate(), on -> prefs.putBoolean(Prefs.VIBRATE, on));
        switchRow(card, "按键声音", "跟随系统的按键音量", prefs.sound(),
                on -> prefs.putBoolean(Prefs.SOUND, on));
        switchRow(card, "26 键按键气泡", "按下字母时在上方放大显示", prefs.popup(),
                on -> prefs.putBoolean(Prefs.POPUP, on));
    }

    private void appearance() {
        section("显示");
        LinearLayout card = card();
        TextView value = text(APPEARANCES[prefs.appearance()], 14, R.color.page_text_secondary);
        LinearLayout trailing = new LinearLayout(this);
        trailing.setGravity(Gravity.CENTER_VERTICAL);
        trailing.addView(value);
        trailing.addView(chevron());
        row(card, null, "夜间模式", null, trailing, () -> new MaterialAlertDialogBuilder(this)
                .setTitle("夜间模式")
                .setSingleChoiceItems(APPEARANCES, prefs.appearance(), (dialog, which) -> {
                    dialog.dismiss();
                    prefs.putInt(Prefs.APPEARANCE, which);
                    value.setText(APPEARANCES[which]);
                    applyAppearance();
                })
                .show());
    }
}
