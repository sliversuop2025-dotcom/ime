import Foundation

/// 从输入日志汇总出来的打字统计。
struct TypingStats {
    var todayChars = 0
    var totalChars = 0
    /// 任意一分钟内上屏最多的字数，不算英文模式。
    var fastest = 0

    /// 一万字起改成 xx万，整万不带小数。
    static func formatChars(_ n: Int) -> String {
        guard n >= 10_000 else { return "\(n)" }
        let tenths = (n + 500) / 1_000
        if tenths % 10 == 0 { return "\(tenths / 10)万" }
        return "\(tenths / 10).\(tenths % 10)万"
    }
}

/// 读 `events.jsonl` 和轮换后的 `events.1.jsonl`。启动时后台扫一遍，之后只读新增部分。
/// 日志轮换会丢掉旧数据，所以每天的字数和最快速度另存一份。
final class TypingStatsReader {
    static let shared = TypingStatsReader()

    private static let daysKey = "statsDays"
    private static let fastestKey = "statsFastest"
    private static let speedWindow = 60

    private let queue = DispatchQueue(label: "xiaozhi.stats")
    private var directory: URL?
    private var files: [String: FileCursor] = [:]
    /// 现有日志里每天的字数。
    private var days: [String: Int] = [:]
    /// 最近一分钟内的上屏，用来算速度。
    private var recent: [(ts: Int, chars: Int)] = []
    private var savedDays = UserDefaults.standard.dictionary(forKey: daysKey) as? [String: Int] ?? [:]
    private var fastest = UserDefaults.standard.integer(forKey: fastestKey)

    private struct FileCursor {
        var inode: UInt64
        var offset: UInt64
        var pending = Data()
    }

    func start(directory: URL) {
        queue.async {
            self.directory = directory
            self.reloadIfNeeded()
        }
    }

    /// 打开工具箱时调用：补上新增日志，再按今天汇总。
    func snapshot() -> TypingStats {
        queue.sync {
            if directory == nil {
                directory = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            }
            reloadIfNeeded()
            return summarize()
        }
    }

    private func reloadIfNeeded() {
        guard let directory else { return }
        let names = ["events.1.jsonl", "events.jsonl"]
        var rotated = false
        for name in names {
            let url = directory.appendingPathComponent(name)
            guard let mark = fileMark(url) else {
                if files[name] != nil { rotated = true }
                continue
            }
            if let cursor = files[name], cursor.inode != mark.inode || mark.size < cursor.offset {
                rotated = true
            }
        }
        if rotated {
            files.removeAll()
            days.removeAll()
            recent.removeAll()
        }
        for name in names {
            ingest(directory.appendingPathComponent(name), name: name)
        }
        save()
    }

    private func save() {
        savedDays.merge(days, uniquingKeysWith: max)
        UserDefaults.standard.set(savedDays, forKey: Self.daysKey)
        UserDefaults.standard.set(fastest, forKey: Self.fastestKey)
    }

    private func ingest(_ url: URL, name: String) {
        guard let mark = fileMark(url) else {
            files[name] = nil
            return
        }
        var cursor = files[name] ?? FileCursor(inode: mark.inode, offset: 0)
        if cursor.inode != mark.inode || mark.size < cursor.offset {
            cursor = FileCursor(inode: mark.inode, offset: 0)
        }
        guard mark.size > cursor.offset, let handle = try? FileHandle(forReadingFrom: url) else {
            files[name] = cursor
            return
        }
        defer { try? handle.close() }
        do {
            try handle.seek(toOffset: cursor.offset)
            let chunk = handle.readDataToEndOfFile()
            cursor.offset = mark.size
            cursor.pending.append(chunk)
            consumeLines(&cursor)
            files[name] = cursor
        } catch {
            files[name] = cursor
        }
    }

    private func consumeLines(_ cursor: inout FileCursor) {
        while let range = cursor.pending.range(of: Data([0x0A])) {
            let line = cursor.pending.subdata(in: cursor.pending.startIndex..<range.lowerBound)
            cursor.pending.removeSubrange(cursor.pending.startIndex..<range.upperBound)
            if let event = parse(line) {
                add(event)
            }
        }
    }

    private func parse(_ line: Data) -> [String: Any]? {
        guard !line.isEmpty else { return nil }
        return (try? JSONSerialization.jsonObject(with: line)) as? [String: Any]
    }

    private func add(_ event: [String: Any]) {
        let type = event["type"] as? String ?? ""
        guard type == "commit" || type == "assoc", let ts = intValue(event["ts"]) else { return }
        let chars = Self.charCount(event["text"] as? String ?? "")
        days[Self.dayKey(Date(timeIntervalSince1970: TimeInterval(ts))), default: 0] += chars
        guard event["layout"] as? String != "english" else { return }
        recent.removeAll { $0.ts <= ts - Self.speedWindow }
        recent.append((ts, chars))
        fastest = max(fastest, recent.reduce(0) { $0 + $1.chars })
    }

    private func summarize() -> TypingStats {
        TypingStats(
            todayChars: savedDays[Self.dayKey(Date())] ?? 0,
            totalChars: savedDays.values.reduce(0, +),
            fastest: fastest
        )
    }

    private func fileMark(_ url: URL) -> (inode: UInt64, size: UInt64)? {
        guard let values = try? url.resourceValues(forKeys: [.fileSizeKey, .fileResourceIdentifierKey]),
              let size = values.fileSize else { return nil }
        let inode = ((try? FileManager.default.attributesOfItem(atPath: url.path)[.systemFileNumber]) as? NSNumber)?.uint64Value ?? 0
        return (inode, UInt64(size))
    }

    private func intValue(_ value: Any?) -> Int? {
        if let n = value as? Int { return n }
        if let n = value as? Int64 { return Int(n) }
        if let n = value as? Double { return Int(n) }
        if let n = value as? NSNumber { return n.intValue }
        return nil
    }

    private static func dayKey(_ date: Date) -> String {
        let parts = Calendar.current.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", parts.year ?? 0, parts.month ?? 0, parts.day ?? 0)
    }

    /// 不计空格和标点。
    private static func charCount(_ text: String) -> Int {
        text.unicodeScalars.filter { CharacterSet.letters.contains($0) || CharacterSet.decimalDigits.contains($0) }.count
    }
}
