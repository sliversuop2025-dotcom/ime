package local.xiaozhi.ime;

import android.content.Context;
import android.content.res.AssetManager;

import org.apache.commons.lang3.ArrayUtils;
import org.apache.commons.lang3.StringUtils;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

public final class ModelInstaller {
    private ModelInstaller() {
    }

    public static File modelDir(Context context) {
        return new File(context.getFilesDir(), "models");
    }

    public static File historyFile(Context context) {
        return new File(context.getFilesDir(), "history.sqlite");
    }

    /** 引擎写在记录文件旁边的输入日志，旧的在前，只返回已经有内容的。 */
    static List<File> journalFiles(Context context) {
        List<File> files = new ArrayList<>(2);
        for (String name : new String[]{"events.1.jsonl", "events.jsonl"}) {
            File file = new File(context.getFilesDir(), name);
            if (file.length() > 0) {
                files.add(file);
            }
        }
        return files;
    }

    public static boolean install(Context context) {
        File dir = modelDir(context);
        if (!dir.exists() && !dir.mkdirs()) {
            return false;
        }
        AssetManager assets = context.getAssets();
        String[] names;
        try {
            names = assets.list("models");
        } catch (IOException e) {
            return false;
        }
        if (ArrayUtils.isEmpty(names)) {
            return false;
        }
        removeOthers(dir, names);
        for (String name : names) {
            if (StringUtils.isBlank(name)) {
                continue;
            }
            File dest = new File(dir, name);
            if (dest.exists() && dest.length() > 0) {
                continue;
            }
            if (!copyAsset(assets, "models/" + name, dest)) {
                return false;
            }
        }
        return true;
    }

    /** 删掉安装包里没有的旧模型文件，引擎按目录内容决定用哪套模型。 */
    private static void removeOthers(File dir, String[] names) {
        File[] files = dir.listFiles();
        if (ArrayUtils.isEmpty(files)) {
            return;
        }
        for (File file : files) {
            if (!ArrayUtils.contains(names, file.getName())) {
                file.delete();
            }
        }
    }

    private static boolean copyAsset(AssetManager assets, String assetPath, File dest) {
        File tmp = new File(dest.getAbsolutePath() + ".tmp");
        try (InputStream in = assets.open(assetPath);
             OutputStream out = new FileOutputStream(tmp)) {
            byte[] buf = new byte[64 * 1024];
            int n;
            while ((n = in.read(buf)) > 0) {
                out.write(buf, 0, n);
            }
            out.flush();
        } catch (Exception e) {
            tmp.delete();
            return false;
        }
        if (dest.exists() && !dest.delete()) {
            tmp.delete();
            return false;
        }
        return tmp.renameTo(dest);
    }
}
