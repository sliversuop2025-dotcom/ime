package local.xiaozhi.ime;

import android.os.Looper;
import android.os.Handler;
import android.database.ContentObserver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;
import android.provider.Settings;
import android.view.Gravity;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import com.google.android.material.button.MaterialButton;

import org.apache.commons.collections4.CollectionUtils;
import org.apache.commons.lang3.StringUtils;
import org.apache.commons.lang3.Strings;

import java.util.List;

/** 首页：启用引导、试打框和各项设置入口。 */
public final class SettingsActivity extends SettingsScreen {
    private LinearLayout guide;
    private int appearance;

    @Override
    String title(Context context) {
        return "";
    }

    /** 选择框里切换后，系统设置写入可能晚于窗口焦点返回。 */
    private final ContentObserver inputMethodObserver = new ContentObserver(new Handler(Looper.getMainLooper())) {
        @Override
        public void onChange(boolean selfChange) {
            refreshGuide();
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        appearance = prefs.appearance();
        EngineHost.shared().start(this, null);
        header();
        guide = card();
        tryBox();
        entries();
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (appearance != prefs.appearance()) {
            appearance = prefs.appearance();
            applyAppearance();
        }
        getContentResolver().registerContentObserver(
                Settings.Secure.getUriFor(Settings.Secure.DEFAULT_INPUT_METHOD), false, inputMethodObserver);
        refreshGuide();
    }

    @Override
    protected void onPause() {
        getContentResolver().unregisterContentObserver(inputMethodObserver);
        super.onPause();
    }

    /** 输入法选择框关闭时页面不会重新 resume，靠窗口焦点刷新。 */
    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            refreshGuide();
        }
    }

    private void header() {
        LinearLayout header = new LinearLayout(this);
        header.setGravity(Gravity.CENTER_VERTICAL);
        header.setPadding(dp(4), dp(32), dp(4), dp(24));
        ImageView logo = new ImageView(this);
        logo.setImageResource(R.mipmap.ic_launcher);
        header.addView(logo, new LinearLayout.LayoutParams(dp(56), dp(56)));
        TextView name = text("小智输入法", 28, R.color.page_text);
        name.setTypeface(android.graphics.Typeface.DEFAULT_BOLD);
        LinearLayout.LayoutParams params = wrap();
        params.setMarginStart(dp(14));
        header.addView(name, params);
        content().addView(header);
    }

    private boolean enabled() {
        InputMethodManager manager = getSystemService(InputMethodManager.class);
        if (manager == null) {
            return false;
        }
        List<InputMethodInfo> list = manager.getEnabledInputMethodList();
        if (CollectionUtils.isEmpty(list)) {
            return false;
        }
        return list.stream().anyMatch(info -> Strings.CS.equals(info.getPackageName(), getPackageName()));
    }

    private boolean selected() {
        String current = Settings.Secure.getString(getContentResolver(), Settings.Secure.DEFAULT_INPUT_METHOD);
        ComponentName component = StringUtils.isEmpty(current) ? null : ComponentName.unflattenFromString(current);
        return component != null && Strings.CS.equals(component.getPackageName(), getPackageName());
    }

    private void refreshGuide() {
        if (guide == null) {
            return;
        }
        boolean enabled = enabled();
        boolean selected = enabled && selected();
        guide.removeAllViews();
        if (selected) {
            row(guide, badge("gmd_check", R.color.tint_green), "小智正在使用", "两步设置都完成了", null, null);
            return;
        }
        step(1, enabled, "启用小智", "在系统的输入法列表里打开“小智”",
                "去启用", () -> startActivity(new Intent(Settings.ACTION_INPUT_METHOD_SETTINGS)));
        step(2, false, "切换到小智", "设为当前输入法", "去切换", enabled ? () -> {
            InputMethodManager manager = getSystemService(InputMethodManager.class);
            if (manager != null) {
                manager.showInputMethodPicker();
            }
        } : null);
    }

    private void step(int number, boolean done, String title, String detail, String action, Runnable run) {
        View mark;
        if (done) {
            mark = badge("gmd_check", R.color.tint_green);
        } else {
            TextView digit = text(String.valueOf(number), 15, R.color.ime_on_accent);
            digit.setGravity(Gravity.CENTER);
            digit.setBackground(rounded(getColor(R.color.tint_blue), 16));
            digit.setLayoutParams(new LinearLayout.LayoutParams(dp(32), dp(32)));
            mark = digit;
        }
        MaterialButton button = null;
        if (!done) {
            button = new MaterialButton(this);
            button.setText(action);
            button.setEnabled(run != null);
            if (run != null) {
                button.setOnClickListener(v -> run.run());
            }
        }
        row(guide, mark, title, detail, button, null);
    }

    private void tryBox() {
        LinearLayout box = card();
        EditText input = new EditText(this);
        input.setHint("在这里试试打字");
        input.setTextColor(getColor(R.color.page_text));
        input.setHintTextColor(getColor(R.color.page_text_secondary));
        input.setBackground(null);
        input.setPadding(dp(20), dp(18), dp(20), dp(18));
        input.setMinLines(2);
        input.setGravity(Gravity.TOP);
        input.setInputType(android.text.InputType.TYPE_CLASS_TEXT
                | android.text.InputType.TYPE_TEXT_FLAG_MULTI_LINE);
        input.setImeOptions(EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        box.addView(input, fill());
    }

    private void entries() {
        LinearLayout card = card();
        row(card, badge("gmd_keyboard", R.color.tint_blue), "键盘", "布局、高度、按键效果、外观", chevron(),
                () -> startActivity(new Intent(this, KeyboardSettingsActivity.class)));
        row(card, badge("gmd_history", R.color.tint_orange), "输入与记录", "常用词记忆、输入日志、清空记录", chevron(),
                () -> startActivity(new Intent(this, RecordsActivity.class)));
        row(card, badge("gmd_info", R.color.tint_gray), "关于", "版本、模型、隐私", chevron(),
                () -> startActivity(new Intent(this, AboutActivity.class)));
    }
}
