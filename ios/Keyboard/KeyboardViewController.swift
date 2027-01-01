import UIKit

/// 键盘扩展：负责引擎调用和上屏，界面在 `KeyboardRootView`。引擎和候选数据都来自 core。
final class KeyboardViewController: UIInputViewController, KeyboardActions {
    private let prefs = Prefs.shared
    private let engine = Engine.shared
    private var keyboard: KeyboardRootView?
    private var heightConstraint: NSLayoutConstraint?
    /// 键盘界面按这些设置搭建，变了就重建。
    private var built = ""
    /// 邮箱框、网址框等临时用英文键盘，不改用户的设置。
    private var forceEnglish = false
    private var numeric = false
    private var document: UUID?
    /// 最后一次上屏后光标前的文字，用来认出用户自己挪了光标。
    private var anchor = ""
    /// 已经发给引擎、还没回来的按键数。
    private var pending = 0

    override func loadView() {
        let input = KeyboardInputView(frame: .zero, inputViewStyle: .keyboard)
        // 自己提供高度，系统才不会把键盘压成 0。
        input.allowsSelfSizing = true
        view = input
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        startEngine()
        TypingStatsReader.shared.start(directory: FileManager.default.urls(
            for: .applicationSupportDirectory, in: .userDomainMask)[0])
        // iOS 27 上键盘扩展不一定走到 viewWillAppear，界面要在这里就搭好。
        configure()
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        applyHeight()
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        refresh()
    }

    override func viewIsAppearing(_ animated: Bool) {
        super.viewIsAppearing(animated)
        refresh()
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        // 系统的屏幕边缘手势会让两侧按键的按下反应变慢。
        view.window?.gestureRecognizers?.forEach { $0.delaysTouchesBegan = false }
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        engine.reset()
        keyboard?.showIdle()
        keyboard?.showMain()
    }

    override func textDidChange(_ textInput: UITextInput?) {
        super.textDidChange(textInput)
        guard let keyboard else { return }
        if currentDocument() != document {
            configure()
            return
        }
        keyboard.setEnterLabel(enterLabel())
        // 用户自己挪了光标，之前的拼音作废。
        if (keyboard.composing || keyboard.associating) && pending == 0 && contextBeforeCursor() != anchor {
            engine.reset()
            keyboard.showIdle()
        }
    }

    // MARK: 配置

    private func startEngine() {
        engine.start { [weak self] ok in
            guard let self else { return }
            keyboard?.showStatus(ok ? "" : engine.failure ?? "模型加载失败")
            if ok && prefs.takeClearRequest() {
                engine.clearHistory()
            }
        }
    }

    private func refresh() {
        engine.setLearning(prefs.learning)
        engine.setFuzzy(prefs.fuzzy)
        engine.setJournal(prefs.journal)
        configure()
    }

    /// 换了输入框或键盘重新弹出时，按输入框的要求和设置摆好键盘。
    private func configure() {
        let traits = textDocumentProxy
        let keyboardType = traits.keyboardType ?? .default
        forceEnglish = (traits.isSecureTextEntry ?? false) || keyboardType == .emailAddress || keyboardType == .URL
        numeric = keyboardType == .numberPad || keyboardType == .decimalPad || keyboardType == .phonePad
            || keyboardType == .asciiCapableNumberPad || keyboardType == .numbersAndPunctuation
        engine.reset()
        let identifier = currentDocument()
        if identifier != document {
            // 换了地方打字，丢掉上文免得带过去。
            document = identifier
            engine.clearContext()
        }
        if engine.isReady && prefs.takeClearRequest() {
            engine.clearHistory()
        }
        syncLayout()
        applyAppearance()
        rebuildIfNeeded()
        guard let keyboard else { return }
        keyboard.showIdle()
        keyboard.setLayout(effectiveLayout)
        if numeric {
            keyboard.showPage(KeyboardRootView.pageNumpad)
        }
        keyboard.setEnterLabel(enterLabel())
        anchor = contextBeforeCursor()
        if !engine.isReady {
            keyboard.showStatus(engine.failure ?? "正在加载模型…")
            startEngine()
        }
    }

    private func applyAppearance() {
        var style = prefs.interfaceStyle
        if style == .unspecified && textDocumentProxy.keyboardAppearance == .dark {
            style = .dark
        }
        view.overrideUserInterfaceStyle = style
    }

    private func rebuildIfNeeded() {
        let signature = "\(prefs.height)-\(prefs.popup)-\(prefs.sound)-\(needsInputModeSwitchKey)"
        if keyboard != nil && signature == built {
            return
        }
        built = signature
        keyboard?.removeFromSuperview()
        let next = KeyboardRootView(actions: self, switcher: needsInputModeSwitchKey ? self : nil,
                                    layout: effectiveLayout)
        next.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(next)
        NSLayoutConstraint.activate([
            next.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            next.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            next.topAnchor.constraint(equalTo: view.topAnchor),
            next.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        keyboard = next
        applyHeight()
    }

    /// 把键盘高度告诉系统。约束用 required，避免被系统的 0 高度盖掉。
    private func applyHeight() {
        guard let keyboard else { return }
        if let heightConstraint {
            if heightConstraint.constant != keyboard.totalHeight {
                heightConstraint.constant = keyboard.totalHeight
            }
            return
        }
        let height = view.heightAnchor.constraint(equalToConstant: keyboard.totalHeight)
        height.isActive = true
        heightConstraint = height
    }

    private var effectiveLayout: Int {
        forceEnglish ? Prefs.layoutEnglish : prefs.layout
    }

    /// 让引擎的九宫格、英文模式和当前键盘一致。
    private func syncLayout() {
        engine.setT9(effectiveLayout == Prefs.layoutNine)
        engine.setEnglish(effectiveLayout == Prefs.layoutEnglish)
    }

    // MARK: KeyboardActions

    func type(_ key: String) {
        if key.isEmpty {
            return
        }
        // 强制英文的输入框字母直接上屏，不做联想和补全。
        if forceEnglish {
            handleDirect(key)
            return
        }
        if !engine.isReady {
            // 九宫格数字没有引擎就解不出字，加载完之前忽略。
            if effectiveLayout != Prefs.layoutNine || Int(key) == nil {
                handleDirect(key)
            }
            return
        }
        pending += 1
        engine.key(key, context: contextBeforeCursor(), settled: { [weak self] reply in
            self?.keyboard?.settle(reply)
        }) { [weak self] reply, latest in
            guard let self else { return }
            pending -= 1
            apply(key, reply, latest: latest)
        }
    }

    func commit(_ text: String) {
        // 走引擎队列，保证排在还没处理完的按键后面。
        engine.commitAll { [weak self] composed in
            guard let self else { return }
            if let composed, !composed.isEmpty {
                textDocumentProxy.insertText(composed)
            }
            textDocumentProxy.insertText(text)
            anchor = contextBeforeCursor()
            if let keyboard, keyboard.composing || keyboard.associating {
                keyboard.showIdle()
            }
        }
    }

    func pickCandidate(_ index: Int, text: String) {
        engine.select(index, text: text) { [weak self] reply, latest in
            self?.apply("", reply, latest: latest)
        }
    }

    func pickSyllable(_ syllable: String) {
        engine.pickSyllable(syllable) { [weak self] reply, latest in
            self?.apply("", reply, latest: latest)
        }
    }

    func clearComposing() {
        // 用户自己点的重输，和收尾时的重置分开。
        engine.key("escape", context: contextBeforeCursor()) { [weak self] _, _ in
            self?.keyboard?.showIdle()
        }
    }

    func selectLayout(_ layout: Int) {
        if (layout == Prefs.layoutEnglish) != (effectiveLayout == Prefs.layoutEnglish) {
            // 中英切换前把打了一半的拼音或单词原样上屏。
            engine.key("auto:enter", context: contextBeforeCursor()) { [weak self] reply, _ in
                self?.insert(reply?.commit)
            }
        }
        forceEnglish = false
        prefs.setLayout(layout)
        syncLayout()
        keyboard?.showIdle()
        keyboard?.setLayout(layout)
    }

    func hideKeyboard() {
        dismissKeyboard()
    }

    // MARK: 上屏

    private func apply(_ key: String, _ reply: Reply?, latest: Bool) {
        guard let reply else {
            handleDirect(key)
            return
        }
        insert(reply.commit)
        // 组合中输入非标点时，引擎会把首选和该字符一起放进 commit，handled 仍为 false。
        if !reply.handled && (reply.commit ?? "").isEmpty {
            handleDirect(key)
        }
        anchor = contextBeforeCursor()
        guard latest, let keyboard else { return }
        if reply.composing || reply.associating {
            keyboard.showReply(reply)
        } else {
            keyboard.showIdle()
        }
    }

    private func insert(_ text: String?) {
        guard let text, !text.isEmpty else { return }
        textDocumentProxy.insertText(text)
        anchor = contextBeforeCursor()
    }

    private func handleDirect(_ key: String) {
        if key.isEmpty {
            return
        }
        if key == "backspace" {
            textDocumentProxy.deleteBackward()
        } else if key == "enter" {
            textDocumentProxy.insertText("\n")
        } else if key == "space" {
            textDocumentProxy.insertText(" ")
        } else if key.count == 1 {
            let chinese = effectiveLayout != Prefs.layoutEnglish ? Punct.chinese(key) : nil
            textDocumentProxy.insertText(chinese ?? key)
        }
        anchor = contextBeforeCursor()
    }

    /// UIKit 把 `documentIdentifier` 标成非空，iOS 27 在输入会话接上之前会返回 nil，
    /// Swift 直接读取会 SIGTRAP。走 Objective-C 取值，空值按可选处理。
    private func currentDocument() -> UUID? {
        let proxy: AnyObject = textDocumentProxy
        let getter = NSSelectorFromString("documentIdentifier")
        guard proxy.responds(to: getter) else { return nil }
        return proxy.perform(getter)?.takeUnretainedValue() as? UUID
    }

    private func contextBeforeCursor() -> String {
        String((textDocumentProxy.documentContextBeforeInput ?? "").suffix(64))
    }

    private func enterLabel() -> String {
        switch textDocumentProxy.returnKeyType ?? .default {
        case .search, .google, .yahoo: return "搜索"
        case .send: return "发送"
        case .go: return "前往"
        case .next: return "下一步"
        case .done: return "完成"
        case .join: return "加入"
        case .route: return "路线"
        case .continue: return "继续"
        default: return "换行"
        }
    }
}
