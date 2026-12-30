package local.xiaozhi.ime;

import android.content.Context;
import android.media.AudioManager;
import android.view.HapticFeedbackConstants;
import android.view.View;

/** 按键震动和声音。 */
final class Feedback {
    private final Prefs prefs;
    private final AudioManager audio;

    Feedback(Context context) {
        this.prefs = Prefs.of(context);
        this.audio = context.getSystemService(AudioManager.class);
    }

    void press(View view) {
        // 每次现读开关，改完下一下按键就生效，不用重建键盘。
        if (prefs.vibrate()) {
            view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP,
                    HapticFeedbackConstants.FLAG_IGNORE_VIEW_SETTING);
        }
        if (prefs.sound() && audio != null) {
            audio.playSoundEffect(AudioManager.FX_KEYPRESS_STANDARD, -1f);
        }
    }
}
