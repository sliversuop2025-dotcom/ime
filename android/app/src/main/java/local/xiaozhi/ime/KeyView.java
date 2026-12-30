package local.xiaozhi.ime;

import android.annotation.SuppressLint;
import android.view.MotionEvent;
import android.widget.FrameLayout;

import org.apache.commons.lang3.StringUtils;

/** 一个按键：点按、长按、按住连发，按下时可以弹出放大的字符。 */
@SuppressLint("ViewConstructor")
final class KeyView extends FrameLayout {
    interface Bubble {
        void show(KeyView key, String text);

        void hide();
    }

    private static final long LONG_PRESS_MS = 350L;
    private static final long REPEAT_DELAY_MS = 400L;
    private static final long REPEAT_MS = 55L;

    private final Feedback feedback;
    private Runnable tap;
    private Runnable longPress;
    private boolean repeat;
    private String bubbleText;
    private Bubble bubble;
    private boolean longFired;

    private final Runnable longRunner = new Runnable() {
        @Override
        public void run() {
            longFired = true;
            if (repeat) {
                if (tap != null) {
                    tap.run();
                }
                postDelayed(this, REPEAT_MS);
            } else if (longPress != null) {
                feedback.press(KeyView.this);
                longPress.run();
                hideBubble();
            }
        }
    };

    KeyView(Palette palette, Feedback feedback) {
        super(palette.context);
        this.feedback = feedback;
        setClickable(true);
        setHapticFeedbackEnabled(true);
    }

    KeyView onTap(Runnable action) {
        this.tap = action;
        return this;
    }

    KeyView onLongPress(Runnable action) {
        this.longPress = action;
        return this;
    }

    KeyView repeating() {
        this.repeat = true;
        return this;
    }

    void bubble(Bubble target, String text) {
        this.bubble = target;
        this.bubbleText = text;
    }

    @SuppressLint("ClickableViewAccessibility")
    @Override
    public boolean onTouchEvent(MotionEvent event) {
        int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            setPressed(true);
            longFired = false;
            feedback.press(this);
            if (bubble != null && StringUtils.isNotEmpty(bubbleText)) {
                bubble.show(this, bubbleText);
            }
            if (repeat) {
                postDelayed(longRunner, REPEAT_DELAY_MS);
            } else if (longPress != null) {
                postDelayed(longRunner, LONG_PRESS_MS);
            }
            return true;
        }
        if (action == MotionEvent.ACTION_UP) {
            boolean fired = longFired;
            release();
            if (!fired) {
                performClick();
            }
            return true;
        }
        if (action == MotionEvent.ACTION_CANCEL) {
            release();
            return true;
        }
        return true;
    }

    @Override
    public boolean performClick() {
        super.performClick();
        if (tap != null) {
            tap.run();
        }
        return true;
    }

    private void release() {
        setPressed(false);
        removeCallbacks(longRunner);
        hideBubble();
    }

    private void hideBubble() {
        if (bubble != null) {
            bubble.hide();
        }
    }

    @Override
    protected void onDetachedFromWindow() {
        release();
        super.onDetachedFromWindow();
    }
}
