import UIKit

/// 按键页面对输入法的操作。
protocol KeyboardActions: AnyObject {
    func type(_ key: String)
    func commit(_ text: String)
    /// 选用户点到的候选，`text` 是他看到的文字。
    func pickCandidate(_ index: Int, text: String)
    func pickSyllable(_ syllable: String)
    func clearComposing()
    func selectLayout(_ layout: Int)
    func hideKeyboard()
}

/// 一个按键页面或浮层。
protocol Page: AnyObject {
    var view: UIView { get }
    func update()
}

/// 整个键盘面板：顶部栏、按键页、占满面板的浮层和按键气泡。
final class KeyboardRootView: UIView, KeyBubble {
    static let pageNine = 0
    static let pageQwerty = 1
    static let pageEnglish = 2
    static let pageNumbers = 3
    static let pageNumpad = 4

    static let overlayNone = -1
    static let overlaySymbols = 0
    static let overlayEmoji = 1
    static let overlayToolbox = 2
    static let overlayLayouts = 3
    static let overlayExpanded = 4
    static let overlayStats = 5

    static let rowHeight: CGFloat = 51.3
    static let headerHeight: CGFloat = 48
    static let bodyHeight: CGFloat = 210

    weak var actions: KeyboardActions?
    /// 系统要求键盘自己提供切换输入法的键时非空。
    private(set) weak var switcher: UIInputViewController?
    let keys: Keys
    let popup: Bool

    private let main = UIView()
    private let body = UIView()
    private let overlayHost = UIView()
    private let bubbleLabel = Keys.text("", size: 28)
    private var header: HeaderBar!
    private var pages: [Int: Page] = [:]

    private var overlay: Page?
    private var overlayKind = KeyboardRootView.overlayNone
    private var page = KeyboardRootView.pageNine
    private(set) var layout: Int

    private(set) var composing = false
    /// 上屏后联想的词占着候选栏，没有预编辑文字。
    private(set) var associating = false
    private(set) var preedit = ""
    private var status = ""
    private(set) var enterLabel = "换行"
    private(set) var candidates: [Candidate] = []
    private(set) var syllables: [String] = []
    private var highlight = 0
    /// 手指按在候选栏上时到的定稿，等抬起再换。
    private var held: Reply?

    init(actions: KeyboardActions, switcher: UIInputViewController?, layout: Int) {
        let prefs = Prefs.shared
        self.actions = actions
        self.switcher = switcher
        self.layout = layout
        keys = Keys(scale: prefs.heightScale, feedback: Feedback(sound: prefs.sound))
        popup = prefs.popup
        super.init(frame: .zero)

        // 完全透明的区域收不到触摸，垫一层几乎看不见的底色。
        backgroundColor = UIColor(white: 0.5, alpha: 0.001)
        header = HeaderBar(root: self)
        main.addSubview(header)
        main.addSubview(body)
        addSubview(main)
        overlayHost.isHidden = true
        addSubview(overlayHost)

        // 底色画在图层上才能跟着圆角走。
        bubbleLabel.layer.cornerRadius = 10
        bubbleLabel.layer.shadowOpacity = 0.25
        bubbleLabel.layer.shadowOffset = CGSize(width: 0, height: 2)
        bubbleLabel.layer.shadowRadius = 4
        bubbleLabel.isHidden = true
        addSubview(bubbleLabel)
        showMain()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    var totalHeight: CGFloat {
        keys.tall(KeyboardRootView.headerHeight + KeyboardRootView.bodyHeight)
    }

    var chineseLayout: Int {
        Prefs.shared.chineseLayout
    }

    var bubble: KeyBubble? {
        popup ? self : nil
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let area = CGRect(x: 0, y: 0, width: bounds.width, height: totalHeight)
        main.frame = area
        overlayHost.frame = area
        header.frame = CGRect(x: 0, y: 0, width: bounds.width, height: keys.tall(KeyboardRootView.headerHeight))
        body.frame = CGRect(x: 5, y: header.frame.maxY, width: max(0, bounds.width - 10),
                            height: keys.tall(KeyboardRootView.bodyHeight))
        body.subviews.forEach { $0.frame = body.bounds }
        overlayHost.subviews.forEach { $0.frame = overlayHost.bounds }
    }

    func setLayout(_ next: Int) {
        layout = next
        showMain()
    }

    private var mainPage: Int {
        if layout == Prefs.layoutQwerty {
            return KeyboardRootView.pageQwerty
        }
        return layout == Prefs.layoutEnglish ? KeyboardRootView.pageEnglish : KeyboardRootView.pageNine
    }

    /// 关掉浮层，回到当前布局的主键盘。
    func showMain() {
        closeOverlay()
        showPage(mainPage)
    }

    func showPage(_ next: Int) {
        closeOverlay()
        page = next
        let target = pages[next] ?? build(next)
        pages[next] = target
        body.subviews.forEach { $0.removeFromSuperview() }
        body.addSubview(target.view)
        setNeedsLayout()
        target.update()
        refreshHeader()
    }

    private func build(_ which: Int) -> Page {
        if which == KeyboardRootView.pageQwerty {
            return QwertyPage(root: self, english: false)
        }
        if which == KeyboardRootView.pageEnglish {
            return QwertyPage(root: self, english: true)
        }
        if which == KeyboardRootView.pageNumbers {
            return NumberPage(root: self)
        }
        return which == KeyboardRootView.pageNumpad ? NumpadPage(root: self) : NinePage(root: self)
    }

    func openOverlay(_ kind: Int) {
        let next: Page
        if kind == KeyboardRootView.overlaySymbols {
            next = SymbolsPage(root: self)
        } else if kind == KeyboardRootView.overlayEmoji {
            next = EmojiPage(root: self)
        } else if kind == KeyboardRootView.overlayExpanded {
            next = ExpandedPage(root: self)
        } else if kind == KeyboardRootView.overlayStats {
            next = StatsPage(root: self)
        } else {
            next = ToolboxPage(root: self, layouts: kind == KeyboardRootView.overlayLayouts)
        }
        overlay = next
        overlayKind = kind
        overlayHost.subviews.forEach { $0.removeFromSuperview() }
        overlayHost.addSubview(next.view)
        overlayHost.isHidden = false
        main.isHidden = true
        setNeedsLayout()
        hide()
    }

    private func closeOverlay() {
        overlay = nil
        overlayKind = KeyboardRootView.overlayNone
        overlayHost.subviews.forEach { $0.removeFromSuperview() }
        overlayHost.isHidden = true
        main.isHidden = false
    }

    func openSymbolStrip() {
        header.showAtStrip()
    }

    func setEnterLabel(_ label: String) {
        enterLabel = label.isEmpty ? "换行" : label
        refreshPages()
    }

    func showStatus(_ message: String) {
        status = message
        refreshHeader()
    }

    /// 草稿之后的定稿。手指已经按在候选栏上时先不换，免得点错。
    func settle(_ reply: Reply) {
        if header.touched {
            held = reply
            return
        }
        showReply(reply)
    }

    /// 手指离开候选栏，补上刚才没换的定稿。
    func showHeld() {
        if let held {
            showReply(held)
        }
    }

    func showReply(_ reply: Reply) {
        held = nil
        // 展开的候选铺满整个面板，草稿不上，等定稿一次换好。
        if reply.draft && overlayKind == KeyboardRootView.overlayExpanded {
            return
        }
        composing = reply.composing
        associating = reply.associating
        // 按样板显示成 ni'hao；已经选定的汉字后面不加撇号。
        preedit = reply.preedit.replacingOccurrences(of: " ", with: "'")
            .replacingOccurrences(of: "(?<=\\p{Han})'", with: "", options: .regularExpression)
        candidates = reply.all
        syllables = reply.syllables
        highlight = reply.highlight
        if !composing && overlayKind == KeyboardRootView.overlayExpanded {
            showMain()
            return
        }
        refreshHeader()
        refreshPages()
    }

    func showIdle() {
        held = nil
        composing = false
        associating = false
        preedit = ""
        candidates = []
        syllables = []
        highlight = 0
        if overlayKind == KeyboardRootView.overlayExpanded {
            showMain()
            return
        }
        refreshHeader()
        refreshPages()
    }

    private func refreshHeader() {
        if composing || associating {
            header.showCandidates(preedit, candidates, highlight: highlight)
        } else if !status.isEmpty {
            header.showStatus(status)
        } else if page == KeyboardRootView.pageNumbers {
            header.showNumberStrip()
        } else {
            header.showToolbar()
        }
    }

    private func refreshPages() {
        pages[page]?.update()
        overlay?.update()
    }

    // MARK: 气泡

    func show(_ key: KeyView, text: String) {
        let bounds = key.convert(key.bounds, to: self)
        let width: CGFloat = 44
        let height = keys.tall(50)
        let x = max(0, min(bounds.midX - width / 2, self.bounds.width - width))
        bubbleLabel.text = text
        bubbleLabel.frame = CGRect(x: x, y: max(0, bounds.minY - height + 4), width: width, height: height)
        bubbleLabel.layer.backgroundColor = Theme.key.resolvedColor(with: traitCollection).cgColor
        bubbleLabel.isHidden = false
    }

    func hide() {
        bubbleLabel.isHidden = true
    }
}
