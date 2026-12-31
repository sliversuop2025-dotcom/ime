package local.xiaozhi.ime;

public final class PimeNative {
    static {
        System.loadLibrary("c++_shared");
        System.loadLibrary("pime_core");
    }

    private PimeNative() {
    }

    public static native long nativeOpen(String modelDir, String historyPath, int threads);

    public static native void nativeClose(long handle);

    /** more 为 true 表示后面还有按键在排队：打字和退格只记按键，返回的候选不可用。 */
    public static native String nativeKey(long handle, String key, String context, boolean more);

    public static native String nativeReset(long handle);

    /** 丢掉记住的上文，切换应用时调用。 */
    public static native void nativeClearContext(long handle);

    public static native void nativeClearHistory(long handle);

    /** 按序号选词，序号对应返回结果里的 all。 */
    public static native String nativeSelect(long handle, int index);

    /** 九宫格里把开头的数字确定为这个音节。 */
    public static native String nativePickSyllable(long handle, String syllable);

    public static native void nativeSetT9(long handle, boolean on);

    /** 英文键盘模式：字母组成单词并给出补全。 */
    public static native void nativeSetEnglish(long handle, boolean on);

    public static native void nativeSetLearning(long handle, boolean on);

    /** 开关输入日志。 */
    public static native void nativeSetJournal(long handle, boolean on);
}
