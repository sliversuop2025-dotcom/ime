package local.xiaozhi.ime;

import android.content.Context;
import android.content.SharedPreferences;

import org.apache.commons.lang3.StringUtils;

/** 设置项。键盘和设置页读写同一份，改动立即生效。 */
final class Prefs {
    static final int LAYOUT_NINE = 0;
    static final int LAYOUT_QWERTY = 1;
    static final int LAYOUT_ENGLISH = 2;

    static final int HEIGHT_LOW = 0;
    static final int HEIGHT_MEDIUM = 1;
    static final int HEIGHT_HIGH = 2;

    static final int APPEARANCE_SYSTEM = 0;
    static final int APPEARANCE_LIGHT = 1;
    static final int APPEARANCE_DARK = 2;

    static final String LAYOUT = "layout";
    static final String CHINESE_LAYOUT = "chinese_layout";
    static final String HEIGHT = "height";
    static final String VIBRATE = "vibrate";
    static final String SOUND = "sound";
    static final String POPUP = "popup";
    static final String APPEARANCE = "appearance";
    static final String LEARNING = "learning";
    static final String JOURNAL = "journal";
    static final String FUZZY = "fuzzy";
    static final String RECENT_EMOJI = "recent_emoji";

    private final SharedPreferences store;

    private Prefs(SharedPreferences store) {
        this.store = store;
    }

    static Prefs of(Context context) {
        return new Prefs(context.getApplicationContext().getSharedPreferences("xiaozhi", Context.MODE_PRIVATE));
    }

    SharedPreferences store() {
        return store;
    }

    int layout() {
        return store.getInt(LAYOUT, LAYOUT_NINE);
    }

    /** 中文键盘里最近用的那个，英文切回中文时用。 */
    int chineseLayout() {
        return store.getInt(CHINESE_LAYOUT, LAYOUT_NINE);
    }

    void setLayout(int layout) {
        SharedPreferences.Editor editor = store.edit().putInt(LAYOUT, layout);
        if (layout != LAYOUT_ENGLISH) {
            editor.putInt(CHINESE_LAYOUT, layout);
        }
        editor.apply();
    }

    int height() {
        return store.getInt(HEIGHT, HEIGHT_MEDIUM);
    }

    float heightScale() {
        int height = height();
        if (height == HEIGHT_LOW) {
            return 0.9f;
        }
        return height == HEIGHT_HIGH ? 1.1f : 1f;
    }

    boolean vibrate() {
        return store.getBoolean(VIBRATE, true);
    }

    boolean sound() {
        return store.getBoolean(SOUND, false);
    }

    boolean popup() {
        return store.getBoolean(POPUP, true);
    }

    int appearance() {
        return store.getInt(APPEARANCE, APPEARANCE_SYSTEM);
    }

    boolean learning() {
        return store.getBoolean(LEARNING, true);
    }

    boolean journal() {
        return store.getBoolean(JOURNAL, true);
    }

    /** 打开的模糊音，按位组合。 */
    int fuzzy() {
        return store.getInt(FUZZY, 0);
    }

    String recentEmoji() {
        return StringUtils.defaultString(store.getString(RECENT_EMOJI, ""));
    }

    void putInt(String key, int value) {
        store.edit().putInt(key, value).apply();
    }

    void putBoolean(String key, boolean value) {
        store.edit().putBoolean(key, value).apply();
    }

    void putString(String key, String value) {
        store.edit().putString(key, value).apply();
    }
}
