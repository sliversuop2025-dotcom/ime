package local.xiaozhi.ime;

import android.content.Context;
import android.net.Uri;
import android.os.Bundle;
import android.widget.LinearLayout;
import android.widget.Toast;

import androidx.activity.result.ActivityResultLauncher;
import androidx.activity.result.contract.ActivityResultContracts;

import com.google.android.material.dialog.MaterialAlertDialogBuilder;

import org.apache.commons.collections4.CollectionUtils;

import java.io.File;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.file.Files;
import java.util.List;

/** 输入与记录：是否记住常用词和输入日志，导出日志，清空个人记录。 */
public final class RecordsActivity extends SettingsScreen {
    private final ActivityResultLauncher<String> saveJournal = registerForActivityResult(
            new ActivityResultContracts.CreateDocument("application/octet-stream"), this::export);

    @Override
    String title(Context context) {
        return "输入与记录";
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        LinearLayout learning = card();
        switchRow(learning, "记住常用词", "按你的选择调整候选顺序，只记在本机", prefs.learning(), on -> {
            prefs.putBoolean(Prefs.LEARNING, on);
            EngineHost.shared().setLearning(on);
        });
        LinearLayout journal = card();
        switchRow(journal, "记录输入日志", "打了什么、选了什么和前面最多 16 个字，只存本机", prefs.journal(), on -> {
            prefs.putBoolean(Prefs.JOURNAL, on);
            EngineHost.shared().setJournal(on);
        });
        row(journal, null, "导出输入日志", "存成文件，用来分析和改进算法", chevron(), this::chooseTarget);
        LinearLayout records = card();
        LinearLayout row = row(records, null, "清空个人记录", "删掉所有记住的词、搭配和输入日志", null, this::confirm);
        row.setContentDescription("清空个人记录");
        EngineHost.shared().start(this, null);
    }

    private void chooseTarget() {
        if (CollectionUtils.isEmpty(ModelInstaller.journalFiles(this))) {
            toast("还没有输入日志");
            return;
        }
        saveJournal.launch("xiaozhi-events.jsonl");
    }

    private void export(Uri target) {
        if (target == null) {
            return;
        }
        Context app = getApplicationContext();
        new Thread(() -> {
            boolean ok = write(app, target);
            runOnUiThread(() -> toast(ok ? "已导出输入日志" : "导出失败"));
        }).start();
    }

    /** 旧文件在前，按时间顺序接起来。 */
    private static boolean write(Context context, Uri target) {
        List<File> files = ModelInstaller.journalFiles(context);
        try (OutputStream out = context.getContentResolver().openOutputStream(target, "wt")) {
            if (out == null) {
                return false;
            }
            for (File file : files) {
                Files.copy(file.toPath(), out);
            }
            return true;
        } catch (IOException e) {
            return false;
        }
    }

    private void toast(String message) {
        Toast.makeText(this, message, Toast.LENGTH_SHORT).show();
    }

    private void confirm() {
        new MaterialAlertDialogBuilder(this)
                .setTitle("清空个人记录？")
                .setMessage("记住的词、搭配和输入日志会全部删除，无法恢复。")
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
            EngineHost.shared().clearHistory(() -> toast("已清空个人记录"));
        });
    }
}
