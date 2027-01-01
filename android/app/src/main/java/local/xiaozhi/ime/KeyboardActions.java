package local.xiaozhi.ime;

/** 键盘界面向输入法服务发出的操作。 */
interface KeyboardActions {
    /** 打字键：字母、九宫格数字、分隔符、backspace、enter、space、逗号句号。 */
    void type(String key);

    /** 手指按下了这个键但还不确定算不算数，先算好结果。 */
    void prepare(String key);

    /** 直接上屏的内容（符号、数字、表情）。正在组合时先上屏首选。 */
    void commit(String text);

    /** 选用户点到的候选，text 是他看到的文字。 */
    void pickCandidate(int index, String text);

    void pickSyllable(String syllable);

    /** 清掉当前输入的拼音。 */
    void clearComposing();

    void selectLayout(int layout);

    void hideKeyboard();

    void openSettings();
}
