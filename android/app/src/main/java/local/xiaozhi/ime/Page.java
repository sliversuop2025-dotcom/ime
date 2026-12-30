package local.xiaozhi.ime;

import android.view.View;

/** 键盘里的一页。 */
interface Page {
    View view();

    /** 组合状态或回车键文字变化后刷新。 */
    void update();
}
