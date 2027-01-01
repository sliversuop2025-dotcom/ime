package local.xiaozhi.ime;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import android.os.Process;

import org.apache.commons.lang3.StringUtils;

import java.io.File;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicInteger;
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

        /** 刚才给的是草稿，这是算完的候选。只用来刷新界面。 */
        default void onSettled(EngineReply reply) {
        }
    }

    private static final EngineHost SHARED = new EngineHost();
    private static final int MAX_SELECTIONS = 32;

    /** 候选等着这个线程算完才能显示，优先级和界面绘制一致，免得被后台任务挤掉。 */
    private final ExecutorService executor = Executors.newSingleThreadExecutor(task -> new Thread(() -> {
        Process.setThreadPriority(Process.THREAD_PRIORITY_DISPLAY);
        task.run();
    }, "pime-engine"));
    private final Handler main = new Handler(Looper.getMainLooper());
    /** 已经发给引擎线程、还没开始处理的按键数。 */
    private final AtomicInteger queuedKeys = new AtomicInteger();

    private Context appContext;
    private volatile long handle;
    private volatile boolean starting;
    private volatile boolean ready;
    private volatile boolean failed;
    private volatile boolean t9;
    private volatile boolean english;
    private volatile boolean learning = true;
    private volatile boolean journal = true;
    private volatile int fuzzy;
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

    public void setEnglish(boolean on) {
        if (english == on) {
            return;
        }
        english = on;
        generation++;
        executor.execute(() -> {
            if (handle != 0) {
                PimeNative.nativeSetEnglish(handle, on);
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

    /** 打开哪些模糊音，按位组合。 */
    public void setFuzzy(int flags) {
        fuzzy = flags;
        executor.execute(() -> {
            if (handle != 0) {
                PimeNative.nativeSetFuzzy(handle, flags);
            }
        });
    }

    public void setJournal(boolean on) {
        journal = on;
        executor.execute(() -> {
            if (handle != 0) {
                PimeNative.nativeSetJournal(handle, on);
            }
        });
    }

    public void key(String key, String context, ReplyCallback callback) {
        queuedKeys.incrementAndGet();
        final int token = ++generation;
        executor.execute(() -> {
            // 引擎没就绪时也要减掉计数，否则以后一直以为后面还有按键。
            boolean more = queuedKeys.decrementAndGet() > 0;
            EngineReply reply = isReady() ? EngineReply.parse(PimeNative.nativeDraft(handle, key, context, more)) : null;
            deliver(reply, token, callback);
            // 后面又有按键时这份定稿没人看，直接处理下一个键。
            if (reply == null || !reply.draft || queuedKeys.get() > 0) {
                return;
            }
            EngineReply settled = EngineReply.parse(PimeNative.nativeSettle(handle));
            main.post(() -> {
                if (callback != null && settled != null && token == generation) {
                    callback.onSettled(settled);
                }
            });
        });
    }

    /** 手指按在屏幕边缘的键上、还不知道是不是返回手势时，先把结果算好，抬起时马上能用。 */
    public void prepare(String key, String context) {
        executor.execute(() -> {
            if (isReady() && queuedKeys.get() == 0) {
                PimeNative.nativePrepare(handle, key, context);
            }
        });
    }

    public void select(int index, String text, ReplyCallback callback) {
        call(engine -> PimeNative.nativeSelect(engine, index, text), callback);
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
                EngineReply reply = EngineReply.parse(PimeNative.nativeKey(handle, StringUtils.EMPTY, null, false));
                if (english && reply != null && reply.composing) {
                    // 英文按打过的原样上屏，空格会选候选并多带一个空格。
                    reply = EngineReply.parse(PimeNative.nativeKey(handle, "auto:enter", null, false));
                    if (reply != null && reply.hasCommit()) {
                        text = reply.commit;
                    }
                }
                for (int i = 0; i < MAX_SELECTIONS && reply != null && reply.composing; i++) {
                    reply = EngineReply.parse(PimeNative.nativeKey(handle, "auto:space", null, false));
                    if (reply != null && reply.hasCommit()) {
                        text = reply.commit;
                    }
                }
                // 接下来直接上屏别的文字：联想作废，删字的跟踪也断开。
                if (reply != null && !reply.composing) {
                    PimeNative.nativeKey(handle, "auto:escape", null, false);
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
            deliver(reply, token, callback);
        });
    }

    private void deliver(EngineReply reply, int token, ReplyCallback callback) {
        main.post(() -> {
            if (callback != null) {
                callback.onReply(reply, token == generation);
            }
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
        // 只对 Feather 有效；Songyan 的线程数在 core/build.rs 里定。4 个线程反而更慢、偶尔卡顿，用 2 个。
        int threads = Math.max(1, Math.min(2, Runtime.getRuntime().availableProcessors()));
        long opened = PimeNative.nativeOpen(model.getAbsolutePath(), history.getAbsolutePath(), threads);
        if (opened != 0) {
            PimeNative.nativeSetT9(opened, t9);
            PimeNative.nativeSetEnglish(opened, english);
            PimeNative.nativeSetLearning(opened, learning);
            PimeNative.nativeSetJournal(opened, journal);
            PimeNative.nativeSetFuzzy(opened, fuzzy);
        }
        handle = opened;
        return opened != 0;
    }
}
