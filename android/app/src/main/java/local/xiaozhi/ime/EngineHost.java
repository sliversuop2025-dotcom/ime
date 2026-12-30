package local.xiaozhi.ime;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;

import org.apache.commons.lang3.StringUtils;

import java.io.File;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Consumer;
import java.util.function.LongFunction;

/** 引擎放在单独的线程里，所有调用按顺序执行，结果回到主线程。 */
public final class EngineHost {
    public interface ReadyCallback {
        void onReady(boolean ok);
    }

    public interface ReplyCallback {
        /** latest 为 false 时后面还有按键在处理，界面可以不刷新，但上屏文字不能丢。 */
        void onReply(EngineReply reply, boolean latest);
    }

    private static final EngineHost SHARED = new EngineHost();
    private static final int MAX_SELECTIONS = 32;

    private final ExecutorService executor = Executors.newSingleThreadExecutor();
    private final Handler main = new Handler(Looper.getMainLooper());

    private Context appContext;
    private volatile long handle;
    private volatile boolean starting;
    private volatile boolean ready;
    private volatile boolean failed;
    private volatile boolean t9;
    private volatile boolean learning = true;
    private int generation;

    private EngineHost() {
    }

    public static EngineHost shared() {
        return SHARED;
    }

    public boolean isReady() {
        return ready && handle != 0;
    }

    public boolean isFailed() {
        return failed;
    }

    public void start(Context context, ReadyCallback callback) {
        if (context != null) {
            appContext = context.getApplicationContext();
        }
        if (isReady()) {
            if (callback != null) {
                main.post(() -> callback.onReady(true));
            }
            return;
        }
        if (starting) {
            if (callback != null) {
                main.postDelayed(() -> start(appContext, callback), 80);
            }
            return;
        }
        starting = true;
        failed = false;
        executor.execute(() -> {
            boolean ok = openEngine();
            ready = ok;
            failed = !ok;
            starting = false;
            if (callback != null) {
                main.post(() -> callback.onReady(ok));
            }
        });
    }

    public void setT9(boolean on) {
        if (t9 == on) {
            return;
        }
        t9 = on;
        generation++;
        executor.execute(() -> {
            if (handle != 0) {
                PimeNative.nativeSetT9(handle, on);
            }
        });
    }

    public void setLearning(boolean on) {
        learning = on;
        executor.execute(() -> {
            if (handle != 0) {
                PimeNative.nativeSetLearning(handle, on);
            }
        });
    }

    public void key(String key, String context, ReplyCallback callback) {
        call(engine -> PimeNative.nativeKey(engine, key, context), callback);
    }

    public void select(int index, ReplyCallback callback) {
        call(engine -> PimeNative.nativeSelect(engine, index), callback);
    }

    public void pickSyllable(String syllable, ReplyCallback callback) {
        call(engine -> PimeNative.nativePickSyllable(engine, syllable), callback);
    }

    /** 把正在组合的内容按首选上屏，回调拿到要上屏的文字（没有则为 null）。 */
    public void commitAll(Consumer<String> callback) {
        generation++;
        executor.execute(() -> {
            String text = null;
            if (isReady()) {
                // 空按键只返回当前状态。
                EngineReply reply = EngineReply.parse(PimeNative.nativeKey(handle, StringUtils.EMPTY, null));
                for (int i = 0; i < MAX_SELECTIONS && reply != null && reply.composing; i++) {
                    reply = EngineReply.parse(PimeNative.nativeKey(handle, "space", null));
                    if (reply != null && reply.hasCommit()) {
                        text = reply.commit;
                    }
                }
            }
            String result = text;
            main.post(() -> callback.accept(result));
        });
    }

    private void call(LongFunction<String> operation, ReplyCallback callback) {
        final int token = ++generation;
        executor.execute(() -> {
            EngineReply reply = isReady() ? EngineReply.parse(operation.apply(handle)) : null;
            main.post(() -> {
                if (callback != null) {
                    callback.onReply(reply, token == generation);
                }
            });
        });
    }

    public void reset(ReplyCallback callback) {
        call(PimeNative::nativeReset, callback);
    }

    public void clearContext() {
        executor.execute(() -> {
            if (isReady()) {
                PimeNative.nativeClearContext(handle);
            }
        });
    }

    public void clearHistory(Runnable done) {
        executor.execute(() -> {
            if (isReady()) {
                PimeNative.nativeClearHistory(handle);
            }
            if (done != null) {
                main.post(done);
            }
        });
    }

    private boolean openEngine() {
        if (appContext == null) {
            return false;
        }
        if (!ModelInstaller.install(appContext)) {
            return false;
        }
        File model = ModelInstaller.modelDir(appContext);
        File history = ModelInstaller.historyFile(appContext);
        int threads = Math.max(1, Math.min(4, Runtime.getRuntime().availableProcessors()));
        long opened = PimeNative.nativeOpen(model.getAbsolutePath(), history.getAbsolutePath(), threads);
        if (opened != 0) {
            PimeNative.nativeSetT9(opened, t9);
            PimeNative.nativeSetLearning(opened, learning);
        }
        handle = opened;
        return opened != 0;
    }
}
