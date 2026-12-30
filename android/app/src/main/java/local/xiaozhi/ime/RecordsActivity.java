package local.xiaozhi.ime;

import android.content.Context;
import android.os.Bundle;
import android.widget.LinearLayout;
import android.widget.Toast;

import com.google.android.material.dialog.MaterialAlertDialogBuilder;

/** 输入与记录：是否记住常用词，清空个人记录。 */
public final class RecordsActivity extends SettingsScreen {
    @Override
    String title(Context context) {
        return "输入与记录";
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        LinearLayout learning = card();
        switchRow(learning, "记住常用词", "选过的词以后排得更靠前，只记在本机", prefs.learning(), on -> {
            prefs.putBoolean(Prefs.LEARNING, on);
            EngineHost.shared().setLearning(on);
        });
        LinearLayout records = card();
        LinearLayout row = row(records, null, "清空个人记录", "删掉所有记住的词和搭配", null, this::confirm);
        row.setContentDescription("清空个人记录");
        EngineHost.shared().start(this, null);
    }

    private void confirm() {
        new MaterialAlertDialogBuilder(this)
                .setTitle("清空个人记录？")
                .setMessage("记住的词和搭配会全部删除，无法恢复。")
                .setNegativeButton("取消", null)
                .setPositiveButton("清空", (dialog, which) -> clear())
                .show();
    }

    private void clear() {
        // 引擎没加载完时记录文件还没打开，等它好了再清。
        EngineHost.shared().start(this, ok -> {
            if (!ok) {
                Toast.makeText(this, R.string.load_failed, Toast.LENGTH_SHORT).show();
                return;
            }
            EngineHost.shared().clearHistory(
                    () -> Toast.makeText(this, "已清空个人记录", Toast.LENGTH_SHORT).show());
        });
    }
}
