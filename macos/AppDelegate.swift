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

    func start() {
        guard engine == nil else { return }
        let model = Bundle.main.resourceURL!.appendingPathComponent("models").path
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("PinyinIME", isDirectory: true)
        try? FileManager.default.createDirectory(at: support, withIntermediateDirectories: true)
        let history = support.appendingPathComponent("history.sqlite").path
        engine = model.withCString { m in
            history.withCString { h in
                pime_open(m, h, 4)
            }
        }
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

    func rerank() -> EngineReply? {
        guard let engine else { return nil }
        return decode(pime_rerank(engine))
    }

    func reset() {
        guard let engine else { return }
        _ = decode(pime_reset(engine))
        panel.hide()
    }

    func clearHistory() {
        guard let engine else { return }
        pime_clear_history(engine)
    }

    private func decode(_ raw: UnsafeMutablePointer<CChar>?) -> EngineReply? {
        guard let raw else { return nil }
        defer { pime_string_free(raw) }
        let data = Data(bytes: raw, count: strlen(raw))
        return try? JSONDecoder().decode(EngineReply.self, from: data)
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
}

struct EngineCandidate: Decodable {
    var text: String
    var units: Int
    var source: String
}
