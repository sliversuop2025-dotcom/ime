package local.xiaozhi.ime;

import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Bundle;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.File;

/** 版本、模型来源和许可、数据去向。 */
public final class AboutActivity extends SettingsScreen {
    @Override
    String title(Context context) {
        return "关于";
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        LinearLayout about = card();
        row(about, null, "版本", null, value(version()), null);
        boolean songyan = new File(ModelInstaller.modelDir(this), "ice.bin").exists();
        row(about, null, "模型", songyan ? "Songyan LM 18M + 雾凇词库" : "知意 Feather E25M（zhiyi-zhen-feather-E25M）", null, null);
        row(about, null, "模型许可", null, value(songyan ? "GPL-3.0" : "Apache-2.0"), null);

        LinearLayout privacy = card();
        row(privacy, badge("gmd_shield", R.color.tint_green), "数据只在本机",
                "应用没有联网权限。打字内容在手机上处理，个人记录和输入日志只存在本机。", null, null);
    }

    private TextView value(String text) {
        return text(text, 14, R.color.page_text_secondary);
    }

    private String version() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (PackageManager.NameNotFoundException e) {
            return "";
        }
    }
}
