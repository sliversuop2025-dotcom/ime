import Foundation
import os

struct Candidate: Decodable, Equatable {
    let text: String
}

/// 引擎一次按键后的结果，字段和 core/src/ffi.rs 的 `mobile_json` 一致。
struct Reply: Decodable {
    let handled: Bool
    let commit: String?
    let preedit: String
    /// 全部候选，按序号选词。
    let all: [Candidate]
    /// 九宫格时左栏可选的第一个音节。
    let syllables: [String]
    let highlight: Int
    let composing: Bool
    /// 没有预编辑文字，all 是上屏后联想的词。
    let associating: Bool
    /// 候选还没经过打分模型，定稿随后就到。
    let draft: Bool
}

/// 包住 C 接口。引擎不是线程安全的，所有调用都放在同一个队列上，结果回到主线程。
/// 公开方法都在主线程调用。
final class Engine {
    static let shared = Engine()

    private static let maxSelections = 32

    private let queue = DispatchQueue(label: "local.xiaozhi.ime.engine", qos: .userInitiated)
    /// 已经发给引擎队列、还没开始处理的按键数。
    private let queuedKeys = OSAllocatedUnfairLock(initialState: 0)

    // 只在 `queue` 上访问。
    private var handle: UnsafeMutableRawPointer?
    private var queueT9 = false
    private var queueEnglish = false
    private var queueLearning = true
    private var queueJournal = true
    private var queueFuzzy = 0

    // 只在主线程访问。
    private(set) var isReady = false
    private(set) var failure: String?
    private var waiting: [(Bool) -> Void] = []
    private var starting = false
    private var generation = 0
    private var t9 = false
    private var english = false

    private init() {}

    /// 模型在扩展自己的包里，记录写在扩展的沙盒里。
    func start(_ done: @escaping (Bool) -> Void) {
        if isReady {
            done(true)
            return
        }
        waiting.append(done)
        if starting {
            return
        }
        starting = true
        failure = nil
        queue.async {
            let error = self.open()
            DispatchQueue.main.async {
                self.starting = false
                self.isReady = error == nil
                self.failure = error
                let callbacks = self.waiting
                self.waiting = []
                callbacks.forEach { $0(error == nil) }
            }
        }
    }

    private func open() -> String? {
        if handle != nil {
            return nil
        }
        guard let models = Bundle.main.resourceURL?.appendingPathComponent("models").path,
              FileManager.default.fileExists(atPath: models + "/ice.bin")
                || FileManager.default.fileExists(atPath: models + "/laya.feather.onnx") else {
            return "找不到模型文件"
        }
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        try? FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let history = support.appendingPathComponent("history.sqlite").path
        handle = models.withCString { m in
            history.withCString { h in pime_open(m, h, 2) }
        }
        if handle == nil {
            return "模型加载失败"
        }
        pime_set_t9(handle, queueT9)
        pime_set_english(handle, queueEnglish)
        pime_set_learning(handle, queueLearning)
        pime_set_journal(handle, queueJournal)
        pime_set_fuzzy(handle, UInt32(queueFuzzy))
        return nil
    }

    // MARK: 设置

    func setT9(_ on: Bool) {
        if t9 != on {
            t9 = on
            generation += 1
        }
        queue.async {
            self.queueT9 = on
            if let handle = self.handle { pime_set_t9(handle, on) }
        }
    }

    func setEnglish(_ on: Bool) {
        if english != on {
            english = on
            generation += 1
        }
        queue.async {
            self.queueEnglish = on
            if let handle = self.handle { pime_set_english(handle, on) }
        }
    }

    func setLearning(_ on: Bool) {
        queue.async {
            self.queueLearning = on
            if let handle = self.handle { pime_set_learning(handle, on) }
        }
    }

    func setJournal(_ on: Bool) {
        queue.async {
            self.queueJournal = on
            if let handle = self.handle { pime_set_journal(handle, on) }
        }
    }

    /// 打开哪些模糊音，按位组合。
    func setFuzzy(_ flags: Int) {
        queue.async {
            self.queueFuzzy = flags
            if let handle = self.handle { pime_set_fuzzy(handle, UInt32(flags)) }
        }
    }

    // MARK: 输入

    /// `latest` 为 false 时后面还有按键在处理，界面可以不刷新，但上屏文字不能丢。
    /// `reply` 给的是草稿时，算完后再用 `settled` 给一次定稿，只用来刷新界面。
    func key(_ name: String, context: String?, settled: ((Reply) -> Void)? = nil,
             reply: @escaping (Reply?, Bool) -> Void) {
        queuedKeys.withLock { $0 += 1 }
        generation += 1
        let token = generation
        queue.async {
            let more = self.queuedKeys.withLock { count -> Bool in
                count -= 1
                return count > 0
            }
            let first = self.step(name, context: context, more: more, draft: settled != nil)
            self.deliver(first, token, reply)
            // 后面又有按键时这份定稿没人看，直接处理下一个键。
            guard let settled, first?.draft == true, self.queuedKeys.withLock({ $0 }) == 0,
                  let handle = self.handle, let final = self.decode(pime_mobile_settle(handle)) else { return }
            DispatchQueue.main.async {
                if token == self.generation {
                    settled(final)
                }
            }
        }
    }

    /// 选用户点到的词，`text` 是他看到的文字。
    func select(_ index: Int, text: String, reply: @escaping (Reply?, Bool) -> Void) {
        generation += 1
        let token = generation
        queue.async {
            guard let handle = self.handle else { return }
            let result = text.withCString { pime_mobile_select(handle, UInt32(index), $0) }
            self.deliver(self.decode(result), token, reply)
        }
    }

    func pickSyllable(_ syllable: String, reply: @escaping (Reply?, Bool) -> Void) {
        generation += 1
        let token = generation
        queue.async {
            guard let handle = self.handle else { return }
            let result = syllable.withCString { pime_mobile_pick_syllable(handle, $0) }
            self.deliver(self.decode(result), token, reply)
        }
    }

    /// 把正在组合的内容按首选上屏，回调拿到要上屏的文字（没有则为 nil）。
    func commitAll(_ done: @escaping (String?) -> Void) {
        generation += 1
        queue.async {
            var text: String?
            // 空按键只返回当前状态。
            var reply = self.step("", context: nil, more: false)
            if self.queueEnglish && reply?.composing == true {
                // 英文按打过的原样上屏，空格会选候选并多带一个空格。
                reply = self.step("auto:enter", context: nil, more: false)
                text = reply?.commit
            }
            var count = 0
            while count < Engine.maxSelections && reply?.composing == true {
                reply = self.step("auto:space", context: nil, more: false)
                text = reply?.commit ?? text
                count += 1
            }
            // 接下来直接上屏别的文字：联想作废，删字的跟踪也断开。
            if reply?.composing == false {
                _ = self.step("auto:escape", context: nil, more: false)
            }
            DispatchQueue.main.async { done(text) }
        }
    }

    /// 放弃当前输入。
    func reset() {
        generation += 1
        queue.async {
            _ = self.step("auto:escape", context: nil, more: false)
        }
    }

    func clearContext() {
        queue.async {
            if let handle = self.handle { pime_clear_context(handle) }
        }
    }

    func clearHistory() {
        queue.async {
            if let handle = self.handle { pime_clear_history(handle) }
        }
    }

    // MARK: 内部

    private func step(_ name: String, context: String?, more: Bool, draft: Bool = false) -> Reply? {
        guard let handle else { return nil }
        let press = draft ? pime_mobile_draft : pime_mobile_key
        let raw: UnsafeMutablePointer<CChar>? = name.withCString { k in
            if let context {
                return context.withCString { c in press(handle, k, c, more) }
            }
            return press(handle, k, nil, more)
        }
        return decode(raw)
    }

    private func deliver(_ result: Reply?, _ token: Int, _ reply: @escaping (Reply?, Bool) -> Void) {
        DispatchQueue.main.async {
            reply(result, token == self.generation)
        }
    }

    private func decode(_ raw: UnsafeMutablePointer<CChar>?) -> Reply? {
        guard let raw else { return nil }
        defer { pime_string_free(raw) }
        return try? JSONDecoder().decode(Reply.self, from: Data(bytes: raw, count: strlen(raw)))
    }
}
