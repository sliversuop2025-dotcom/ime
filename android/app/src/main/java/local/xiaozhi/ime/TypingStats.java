package local.xiaozhi.ime;

import android.content.Context;
import android.content.SharedPreferences;
import android.system.Os;
import android.system.StructStat;

import org.apache.commons.collections4.MapUtils;
import org.apache.commons.lang3.StringUtils;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.RandomAccessFile;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Calendar;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** 从输入日志汇总出来的打字统计。 */
final class TypingStats {
    int todayChars;
    int totalChars;
    /** 任意一分钟内上屏最多的字数，不算英文模式。 */
    int fastest;

    /** 一万字起改成 xx万，整万不带小数。 */
    static String formatChars(int n) {
        if (n < 10_000) {
            return String.valueOf(n);
        }
        int tenths = (n + 500) / 1_000;
        if (tenths % 10 == 0) {
            return (tenths / 10) + "万";
        }
        return (tenths / 10) + "." + (tenths % 10) + "万";
    }
}

/** 读 `events.jsonl` 和轮换后的 `events.1.jsonl`。启动时后台扫一遍，之后只读新增部分。 */
final class TypingStatsReader {
    static final TypingStatsReader SHARED = new TypingStatsReader();

    private static final String DAYS_KEY = "statsDays";
    private static final String FASTEST_KEY = "statsFastest";
    private static final int SPEED_WINDOW = 60;
    private static final String[] FILES = {"events.1.jsonl", "events.jsonl"};

    private final ExecutorService queue = Executors.newSingleThreadExecutor(task -> new Thread(task, "xiaozhi-stats"));
    private File directory;
    private SharedPreferences store;
    private final Map<String, FileCursor> files = new HashMap<>();
    /** 现有日志里每天的字数。 */
    private final Map<String, Integer> days = new HashMap<>();
    /** 最近一分钟内的上屏，用来算速度。 */
    private final List<Recent> recent = new ArrayList<>();
    private final Map<String, Integer> savedDays = new HashMap<>();
    private int fastest;
    private boolean loaded;

    private static final class FileCursor {
        long inode;
        long offset;
        final ByteArrayOutputStream pending = new ByteArrayOutputStream();
    }

    private static final class Recent {
        final int ts;
        final int chars;

        Recent(int ts, int chars) {
            this.ts = ts;
            this.chars = chars;
        }
    }

    private TypingStatsReader() {
    }

    void start(Context context) {
        Context app = context.getApplicationContext();
        queue.execute(() -> {
            bind(app);
            reloadIfNeeded();
        });
    }

    /** 打开工具箱时调用：补上新增日志，再按今天汇总。 */
    TypingStats snapshot(Context context) {
        Context app = context.getApplicationContext();
        try {
            return queue.submit(() -> {
                bind(app);
                reloadIfNeeded();
                return summarize();
            }).get();
        } catch (Exception e) {
            return new TypingStats();
        }
    }

    private void bind(Context app) {
        directory = app.getFilesDir();
        store = Prefs.of(app).store();
        if (!loaded) {
            loadSaved();
            loaded = true;
        }
    }

    private void loadSaved() {
        fastest = store.getInt(FASTEST_KEY, 0);
        String raw = store.getString(DAYS_KEY, "");
        if (StringUtils.isEmpty(raw)) {
            return;
        }
        try {
            JSONObject obj = new JSONObject(raw);
            Iterator<String> keys = obj.keys();
            while (keys.hasNext()) {
                String key = keys.next();
                savedDays.put(key, obj.optInt(key));
            }
        } catch (Exception ignored) {
            savedDays.clear();
        }
    }

    private void reloadIfNeeded() {
        if (directory == null) {
            return;
        }
        boolean rotated = false;
        for (String name : FILES) {
            File file = new File(directory, name);
            FileMark mark = fileMark(file);
            FileCursor cursor = files.get(name);
            if (mark == null) {
                if (cursor != null) {
                    rotated = true;
                }
                continue;
            }
            if (cursor != null && (cursor.inode != mark.inode || mark.size < cursor.offset)) {
                rotated = true;
            }
        }
        if (rotated) {
            files.clear();
            days.clear();
            recent.clear();
        }
        for (String name : FILES) {
            ingest(new File(directory, name), name);
        }
        save();
    }

    private void save() {
        if (store == null) {
            return;
        }
        for (Map.Entry<String, Integer> entry : days.entrySet()) {
            Integer old = savedDays.get(entry.getKey());
            savedDays.put(entry.getKey(), old == null ? entry.getValue() : Math.max(old, entry.getValue()));
        }
        JSONObject obj = new JSONObject();
        try {
            for (Map.Entry<String, Integer> entry : savedDays.entrySet()) {
                obj.put(entry.getKey(), entry.getValue());
            }
        } catch (Exception ignored) {
            return;
        }
        store.edit().putString(DAYS_KEY, obj.toString()).putInt(FASTEST_KEY, fastest).apply();
    }

    private void ingest(File file, String name) {
        FileMark mark = fileMark(file);
        if (mark == null) {
            files.remove(name);
            return;
        }
        FileCursor cursor = files.get(name);
        if (cursor == null || cursor.inode != mark.inode || mark.size < cursor.offset) {
            cursor = new FileCursor();
            cursor.inode = mark.inode;
        }
        if (mark.size <= cursor.offset) {
            files.put(name, cursor);
            return;
        }
        try (RandomAccessFile raf = new RandomAccessFile(file, "r")) {
            raf.seek(cursor.offset);
            byte[] chunk = new byte[(int) (mark.size - cursor.offset)];
            raf.readFully(chunk);
            cursor.offset = mark.size;
            cursor.pending.write(chunk);
            consumeLines(cursor);
            files.put(name, cursor);
        } catch (Exception e) {
            files.put(name, cursor);
        }
    }

    private void consumeLines(FileCursor cursor) {
        byte[] data = cursor.pending.toByteArray();
        int start = 0;
        for (int i = 0; i < data.length; i++) {
            if (data[i] != '\n') {
                continue;
            }
            String line = new String(data, start, i - start, StandardCharsets.UTF_8);
            add(parse(line));
            start = i + 1;
        }
        cursor.pending.reset();
        if (start < data.length) {
            cursor.pending.write(data, start, data.length - start);
        }
    }

    private JSONObject parse(String line) {
        if (StringUtils.isBlank(line)) {
            return null;
        }
        try {
            return new JSONObject(line);
        } catch (Exception e) {
            return null;
        }
    }

    private void add(JSONObject event) {
        if (event == null) {
            return;
        }
        String type = event.optString("type", "");
        if (!StringUtils.equalsAny(type, "commit", "assoc") || !event.has("ts")) {
            return;
        }
        int ts = event.optInt("ts");
        int chars = charCount(event.optString("text", ""));
        String day = dayKey(ts);
        days.put(day, MapUtils.getIntValue(days, day) + chars);
        if (StringUtils.equals(event.optString("layout", ""), "english")) {
            return;
        }
        recent.removeIf(item -> item.ts <= ts - SPEED_WINDOW);
        recent.add(new Recent(ts, chars));
        int sum = 0;
        for (Recent item : recent) {
            sum += item.chars;
        }
        fastest = Math.max(fastest, sum);
    }

    private TypingStats summarize() {
        TypingStats stats = new TypingStats();
        stats.todayChars = MapUtils.getIntValue(savedDays, dayKey((int) (System.currentTimeMillis() / 1000)));
        int total = 0;
        for (Integer value : savedDays.values()) {
            if (value != null) {
                total += value;
            }
        }
        stats.totalChars = total;
        stats.fastest = fastest;
        return stats;
    }

    private static final class FileMark {
        final long inode;
        final long size;

        FileMark(long inode, long size) {
            this.inode = inode;
            this.size = size;
        }
    }

    private static FileMark fileMark(File file) {
        if (file == null || !file.isFile()) {
            return null;
        }
        try {
            StructStat stat = Os.stat(file.getAbsolutePath());
            return new FileMark(stat.st_ino, stat.st_size);
        } catch (Exception e) {
            return new FileMark(0, file.length());
        }
    }

    private static String dayKey(int ts) {
        Calendar calendar = Calendar.getInstance();
        calendar.setTimeInMillis(ts * 1000L);
        return String.format(Locale.US, "%04d-%02d-%02d",
                calendar.get(Calendar.YEAR), calendar.get(Calendar.MONTH) + 1, calendar.get(Calendar.DAY_OF_MONTH));
    }

    /** 不计空格和标点。 */
    private static int charCount(String text) {
        if (StringUtils.isEmpty(text)) {
            return 0;
        }
        int count = 0;
        for (int i = 0; i < text.length(); ) {
            int cp = text.codePointAt(i);
            if (Character.isLetter(cp) || Character.isDigit(cp)) {
                count++;
            }
            i += Character.charCount(cp);
        }
        return count;
    }
}
