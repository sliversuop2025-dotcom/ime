package local.xiaozhi.ime;

import android.content.Intent;
import android.content.SharedPreferences;
import android.inputmethodservice.InputMethodService;
import android.os.Build;
import android.text.InputType;
import android.view.KeyEvent;
import android.view.View;
import android.view.Window;
import android.view.WindowInsetsController;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;

import org.apache.commons.lang3.StringUtils;
import org.apache.commons.lang3.Strings;

public final class PimeInputMethodService extends InputMethodService
        implements KeyboardActions, SharedPreferences.OnSharedPreferenceChangeListener {

    private Prefs prefs;
    private KeyboardRoot keyboard;
    /** 密码框、邮箱框等临时用英文键盘，不改用户的设置。 */
    private boolean forceEnglish;
    private boolean numeric;
    /** 输入框要求不做个性化学习，这里面打的字既不记也不学。 */
    private boolean privateField;
    /** 当前输入框所属的应用。 */
    private String clientPackage;

    @Override
    public void onCreate() {
        super.onCreate();
        prefs = Prefs.of(this);
        prefs.store().registerOnSharedPreferenceChangeListener(this);
        applyRecording();
        syncLayout();
        EngineHost.shared().start(this, this::onEngineReady);
        TypingStatsReader.SHARED.start(this);
    }

    @Override
    public void onDestroy() {
        prefs.store().unregisterOnSharedPreferenceChangeListener(this);
        super.onDestroy();
    }

    private void onEngineReady(boolean ok) {
        if (keyboard != null) {
            keyboard.showStatus(ok ? StringUtils.EMPTY : getString(R.string.load_failed));
        }
    }

    @Override
    public View onCreateInputView() {
        keyboard = new KeyboardRoot(this, this, effectiveLayout());
        if (!EngineHost.shared().isReady()) {
            keyboard.showStatus(getString(
                    EngineHost.shared().isFailed() ? R.string.load_failed : R.string.loading));
            EngineHost.shared().start(this, this::onEngineReady);
        }
        return keyboard;
    }

    @Override
    public void onStartInput(EditorInfo attribute, boolean restarting) {
        super.onStartInput(attribute, restarting);
        forceEnglish = wantsEnglish(attribute);
        numeric = wantsNumbers(attribute);
        boolean wasPrivate = privateField;
        privateField = wantsPrivacy(attribute);
        EngineHost.shared().reset(null);
        applyRecording();
        // 进出不许学习的输入框时丢掉上文和改动跟踪，里面打的字不带到别处。
        if (wasPrivate != privateField) {
            EngineHost.shared().clearContext();
        }
        clearContextOnSwitch(attribute);
        syncLayout();
        EngineHost.shared().setFuzzy(prefs.fuzzy());
    }

    /** 切到另一个应用时丢掉上文，免得带到别处。 */
    private void clearContextOnSwitch(EditorInfo info) {
        String current = info == null ? null : info.packageName;
        if (Strings.CS.equals(current, clientPackage)) {
            return;
        }
        clientPackage = current;
        EngineHost.shared().clearContext();
    }

    @Override
    public void onStartInputView(EditorInfo info, boolean restarting) {
        super.onStartInputView(info, restarting);
        if (keyboard == null) {
            return;
        }
        keyboard.showIdle();
        keyboard.setLayout(effectiveLayout());
        if (numeric) {
            keyboard.showPage(KeyboardRoot.PAGE_NUMPAD);
        }
        keyboard.setEnterLabel(enterLabel(info));
        styleNavigationBar();
    }

    @Override
    public void onFinishInputView(boolean finishingInput) {
        if (keyboard != null) {
            keyboard.showMain();
        }
        super.onFinishInputView(finishingInput);
    }

    @Override
    public void onFinishInput() {
        EngineHost.shared().reset(null);
        if (keyboard != null) {
            keyboard.showIdle();
        }
        super.onFinishInput();
    }

    @Override
    public boolean onEvaluateFullscreenMode() {
        return false;
    }

    @Override
    public void onSharedPreferenceChanged(SharedPreferences store, String key) {
        if (Strings.CS.equalsAny(key, Prefs.HEIGHT, Prefs.POPUP, Prefs.APPEARANCE)) {
            setInputView(onCreateInputView());
        } else if (Strings.CS.equalsAny(key, Prefs.LEARNING, Prefs.JOURNAL)) {
            applyRecording();
        } else if (Strings.CS.equals(key, Prefs.FUZZY)) {
            EngineHost.shared().setFuzzy(prefs.fuzzy());
        } else if (Strings.CS.equals(key, Prefs.LAYOUT)) {
            syncLayout();
            if (keyboard != null && keyboard.layout() != effectiveLayout()) {
                keyboard.showIdle();
                keyboard.setLayout(effectiveLayout());
            }
        }
    }

    private void applyRecording() {
        EngineHost.shared().setLearning(prefs.learning() && !privateField);
        EngineHost.shared().setJournal(prefs.journal() && !privateField);
    }

    private int effectiveLayout() {
        return forceEnglish ? Prefs.LAYOUT_ENGLISH : prefs.layout();
    }

    /** 密码框、邮箱框等强制英文时字母直接上屏，不做联想和补全。 */
    private boolean engineInUse() {
        return !forceEnglish;
    }

    private boolean chineseLayoutInUse() {
        return effectiveLayout() != Prefs.LAYOUT_ENGLISH;
    }

    /** 让引擎的九宫格、英文模式和当前键盘一致。 */
    private void syncLayout() {
        EngineHost.shared().setT9(effectiveLayout() == Prefs.LAYOUT_NINE);
        EngineHost.shared().setEnglish(effectiveLayout() == Prefs.LAYOUT_ENGLISH);
    }

    @Override
    public void type(String key) {
        if (StringUtils.isEmpty(key)) {
            return;
        }
        if (!engineInUse()) {
            handleDirect(key);
            return;
        }
        if (!EngineHost.shared().isReady()) {
            // 九宫格数字没有引擎就解不出字，加载完之前忽略。
            if (effectiveLayout() != Prefs.LAYOUT_NINE || !StringUtils.isNumeric(key)) {
                handleDirect(key);
            }
            return;
        }
        EngineHost.shared().key(key, typingContext(), new EngineHost.ReplyCallback() {
            @Override
            public void onReply(EngineReply reply, boolean latest) {
                applyEngine(key, reply, latest);
            }

            @Override
            public void onSettled(EngineReply reply) {
                if (keyboard != null) {
                    keyboard.settle(reply);
                }
            }
        });
    }

    /** 组合中引擎沿用开头那次的上文，不必每个键都跨进程去读，目标应用卡顿时尤其慢。 */
    private String typingContext() {
        return keyboard != null && keyboard.composing() ? null : contextBeforeCursor();
    }

    @Override
    public void prepare(String key) {
        if (engineInUse() && EngineHost.shared().isReady()) {
            EngineHost.shared().prepare(key, typingContext());
        }
    }

    @Override
    public void commit(String text) {
        // 走引擎队列，保证排在还没处理完的按键后面。
        EngineHost.shared().commitAll(pending -> {
            InputConnection ic = getCurrentInputConnection();
            if (ic == null) {
                return;
            }
            if (StringUtils.isNotEmpty(pending)) {
                ic.commitText(pending, 1);
            }
            ic.commitText(text, 1);
            if (keyboard != null && (keyboard.composing() || keyboard.associating())) {
                keyboard.showIdle();
            }
        });
    }

    @Override
    public void pickCandidate(int index, String text) {
        EngineHost.shared().select(index, text, (reply, latest) -> applyEngine(StringUtils.EMPTY, reply, latest));
    }

    @Override
    public void pickSyllable(String syllable) {
        EngineHost.shared().pickSyllable(syllable, (reply, latest) -> applyEngine(StringUtils.EMPTY, reply, latest));
    }

    @Override
    public void clearComposing() {
        // 用户自己点的重输，和输入法收尾时的重置分开。
        EngineHost.shared().key("escape", contextBeforeCursor(), (reply, latest) -> {
            if (keyboard != null) {
                keyboard.showIdle();
            }
        });
    }

    @Override
    public void selectLayout(int layout) {
        if ((layout == Prefs.LAYOUT_ENGLISH) != (effectiveLayout() == Prefs.LAYOUT_ENGLISH)) {
            // 中英切换前把打了一半的拼音或单词原样上屏。
            EngineHost.shared().key("auto:enter", contextBeforeCursor(), (reply, latest) -> {
                InputConnection ic = getCurrentInputConnection();
                if (ic != null && reply != null && reply.hasCommit()) {
                    ic.commitText(reply.commit, 1);
                }
            });
        }
        forceEnglish = false;
        boolean same = prefs.layout() == layout;
        prefs.setLayout(layout);
        if (same) {
            syncLayout();
        }
        if (keyboard != null) {
            keyboard.showIdle();
            keyboard.setLayout(layout);
        }
    }

    @Override
    public void hideKeyboard() {
        requestHideSelf(0);
    }

    @Override
    public void openSettings() {
        requestHideSelf(0);
        startActivity(new Intent(this, SettingsActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }

    private void applyEngine(String key, EngineReply reply, boolean latest) {
        InputConnection ic = getCurrentInputConnection();
        if (ic == null) {
            return;
        }
        if (reply == null) {
            handleDirect(key);
            return;
        }
        if (reply.hasCommit()) {
            ic.commitText(reply.commit, 1);
        }
        // 组合中输入非标点时，引擎会把首选和该字符一起放进 commit，handled 仍为 false。
        if (!reply.handled && !reply.hasCommit()) {
            handleDirect(key);
        }
        if (!latest || keyboard == null) {
            return;
        }
        if (reply.composing || reply.associating) {
            keyboard.showReply(reply);
            return;
        }
        keyboard.showIdle();
    }

    private void handleDirect(String key) {
        InputConnection ic = getCurrentInputConnection();
        if (ic == null || StringUtils.isEmpty(key)) {
            return;
        }
        if ("backspace".equals(key)) {
            // 走按键事件：有选中文字时整段删除，表情等代理对也不会删坏。
            sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL);
            return;
        }
        if ("enter".equals(key)) {
            // 有编辑动作时执行动作，否则在多行框里换行。
            sendKeyChar('\n');
            return;
        }
        if ("space".equals(key)) {
            ic.commitText(" ", 1);
            return;
        }
        if (key.length() == 1) {
            if (chineseLayoutInUse()) {
                String mapped = Punct.chinese(key.charAt(0));
                if (StringUtils.isNotEmpty(mapped)) {
                    ic.commitText(mapped, 1);
                    return;
                }
            }
            ic.commitText(key, 1);
        }
    }

    private void styleNavigationBar() {
        Window window = getWindow() == null ? null : getWindow().getWindow();
        if (window == null) {
            return;
        }
        Palette palette = Palette.of(this);
        setNavigationBarColor(window, palette.color(R.color.ime_panel));
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                int light = WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                controller.setSystemBarsAppearance(palette.isDark() ? 0 : light, light);
            }
        }
    }

    /** Android 15 起这个设置无效，导航栏本身透明；旧系统仍然需要。 */
    @SuppressWarnings("deprecation")
    private static void setNavigationBarColor(Window window, int color) {
        window.setNavigationBarColor(color);
    }

    private String contextBeforeCursor() {
        InputConnection ic = getCurrentInputConnection();
        if (ic == null) {
            return StringUtils.EMPTY;
        }
        CharSequence before = ic.getTextBeforeCursor(64, 0);
        return before == null ? StringUtils.EMPTY : before.toString();
    }

    private static String enterLabel(EditorInfo info) {
        if (info == null || (info.imeOptions & EditorInfo.IME_FLAG_NO_ENTER_ACTION) != 0) {
            return "换行";
        }
        if (info.actionLabel != null && StringUtils.isNotBlank(info.actionLabel.toString())) {
            return info.actionLabel.toString();
        }
        int action = info.imeOptions & EditorInfo.IME_MASK_ACTION;
        if (action == EditorInfo.IME_ACTION_SEARCH) {
            return "搜索";
        }
        if (action == EditorInfo.IME_ACTION_SEND) {
            return "发送";
        }
        if (action == EditorInfo.IME_ACTION_GO) {
            return "前往";
        }
        if (action == EditorInfo.IME_ACTION_NEXT) {
            return "下一步";
        }
        return action == EditorInfo.IME_ACTION_DONE ? "完成" : "换行";
    }

    private static boolean wantsEnglish(EditorInfo info) {
        if (info == null) {
            return false;
        }
        int klass = info.inputType & InputType.TYPE_MASK_CLASS;
        int variation = info.inputType & InputType.TYPE_MASK_VARIATION;
        if (klass != InputType.TYPE_CLASS_TEXT) {
            return false;
        }
        return variation == InputType.TYPE_TEXT_VARIATION_PASSWORD
                || variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
                || variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD
                || variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
                || variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS
                || variation == InputType.TYPE_TEXT_VARIATION_URI;
    }

    private static boolean wantsPrivacy(EditorInfo info) {
        return info != null && (info.imeOptions & EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING) != 0;
    }

    private static boolean wantsNumbers(EditorInfo info) {
        if (info == null) {
            return false;
        }
        int klass = info.inputType & InputType.TYPE_MASK_CLASS;
        return klass == InputType.TYPE_CLASS_NUMBER
                || klass == InputType.TYPE_CLASS_PHONE
                || klass == InputType.TYPE_CLASS_DATETIME;
    }
}
