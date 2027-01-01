import Cocoa
import InputMethodKit

@objc(PinyinIMEAppDelegate)
final class PinyinIMEAppDelegate: NSObject, NSApplicationDelegate {
    var server: IMKServer?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let name = Bundle.main.infoDictionary?["InputMethodConnectionName"] as? String
        server = IMKServer(name: name, bundleIdentifier: Bundle.main.bundleIdentifier)
        EngineHost.shared.start()
    }
}

/// 整个输入法进程共用一个引擎。模型加载放在启动时。
final class EngineHost {
    static let shared = EngineHost()
    private(set) var engine: UnsafeMutableRawPointer?
    let panel = CandidatePanel()
    let modeHint = ModeHint()
    private var clientBundle: String?

    /// 和 core/include/pime.h 里的位一一对应。
    static let sounds = ["z = zh", "c = ch", "s = sh", "n = l", "f = h", "r = l",
                         "an = ang", "en = eng", "in = ing", "ian = iang", "uan = uang"]

    /// 打开的模糊音，按位组合，存在偏好设置里。
    var fuzzy: Int {
        get { UserDefaults.standard.integer(forKey: "fuzzy") }
        set {
            UserDefaults.standard.set(newValue, forKey: "fuzzy")
            if let engine { pime_set_fuzzy(engine, UInt32(newValue)) }
        }
    }

    /// 切到另一个应用时丢掉上文，免得带到别处。
    func activate(bundle: String?) {
        guard bundle != clientBundle else { return }
        clientBundle = bundle
        guard let engine else { return }
        pime_clear_context(engine)
    }

    private var support: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("PinyinIME", isDirectory: true)
    }

    func start() {
        guard engine == nil else { return }
        let model = Bundle.main.resourceURL!.appendingPathComponent("models").path
        try? FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let history = support.appendingPathComponent("history.sqlite").path
        engine = model.withCString { m in
            history.withCString { h in
                pime_open(m, h, 4)
            }
        }
        if let engine {
            // 上屏后不推荐下一个词。
            pime_set_association(engine, false)
            pime_set_hardware_keyboard(engine, true)
            pime_set_fuzzy(engine, UInt32(fuzzy))
        }
        TypingStatsReader.shared.start(directory: support)
    }

    func setEnglish(_ on: Bool) {
        guard let engine else { return }
        pime_set_english(engine, on)
        panel.hide()
    }

    func key(_ name: String, context: String?) -> EngineReply? {
        guard let engine else { return nil }
        let raw: UnsafeMutablePointer<CChar>? = name.withCString { k in
            if let context {
                return context.withCString { c in pime_key(engine, k, c) }
            }
            return pime_key(engine, k, nil)
        }
        return decode(raw)
    }

    func reset() {
        guard let engine else { return }
        _ = decode(pime_reset(engine))
        panel.hide()
    }

    private func decode(_ raw: UnsafeMutablePointer<CChar>?) -> EngineReply? {
        guard let raw else { return nil }
        defer { pime_string_free(raw) }
        let data = Data(bytes: raw, count: strlen(raw))
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try? decoder.decode(EngineReply.self, from: data)
    }
}

struct EngineReply: Decodable {
    var handled: Bool
    var commit: String?
    var preedit: String
    var candidates: [EngineCandidate]
    var page: Int
    var pages: Int
    var highlight: Int
    var composing: Bool
    var learning: Bool
    var expanded: Bool
    var grid: [[EngineCandidate]]
    var gridFirst: Int
}

struct EngineCandidate: Decodable {
    var text: String
    var units: Int
    var source: String
    var span: Int
}
