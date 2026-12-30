package local.xiaozhi.ime;

import android.content.Context;
import android.content.res.AssetManager;

import org.apache.commons.lang3.StringUtils;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;

public final class ModelInstaller {
    private static final String[] FILES = {
            "laya.feather.onnx",
            "tokenizer.json",
            "tokenizer.candidates.json",
            "unified_vocab.json"
    };

    private ModelInstaller() {
    }

    public static File modelDir(Context context) {
        return new File(context.getFilesDir(), "models");
    }

    public static File historyFile(Context context) {
        return new File(context.getFilesDir(), "history.sqlite");
    }

    public static boolean install(Context context) {
        File dir = modelDir(context);
        if (!dir.exists() && !dir.mkdirs()) {
            return false;
        }
        AssetManager assets = context.getAssets();
        for (String name : FILES) {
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
