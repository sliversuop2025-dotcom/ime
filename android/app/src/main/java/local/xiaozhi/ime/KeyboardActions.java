package local.xiaozhi.ime;

/** 键盘界面向输入法服务发出的操作。 */
interface KeyboardActions {
    /** 打字键：字母、九宫格数字、分隔符、backspace、enter、space、逗号句号。 */
    void type(String key);

    /** 直接上屏的内容（符号、数字、表情）。正在组合时先上屏首选。 */
    void commit(String text);

    void pickCandidate(int index);

    void pickSyllable(String syllable);

    /** 清掉当前输入的拼音。 */
    void clearComposing();

    void selectLayout(int layout);

    void hideKeyboard();

    void openSettings();
}
