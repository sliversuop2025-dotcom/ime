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

    public static native String nativeKey(long handle, String key, String context);

    public static native String nativeReset(long handle);

    /** 丢掉记住的上文，切换应用时调用。 */
    public static native void nativeClearContext(long handle);

    public static native void nativeClearHistory(long handle);

    /** 按序号选词，序号对应返回结果里的 all。 */
    public static native String nativeSelect(long handle, int index);

    /** 九宫格里把开头的数字确定为这个音节。 */
    public static native String nativePickSyllable(long handle, String syllable);

    public static native void nativeSetT9(long handle, boolean on);

    public static native void nativeSetLearning(long handle, boolean on);
}
