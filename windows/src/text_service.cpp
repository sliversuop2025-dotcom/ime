#include "text_service.h"

#include <cstring>
#include <string>

extern LONG g_locks;

namespace {
// 单独按住 Shift 超过这个时间就不算切换。
constexpr ULONGLONG kShiftTapMs = 500;

bool shortcut_modifier_down() {
    return ((GetKeyState(VK_CONTROL) | GetKeyState(VK_MENU) | GetKeyState(VK_LWIN) | GetKeyState(VK_RWIN)) & 0x8000) != 0;
}

// 按当前键盘布局和 Shift 状态，这个键打出的可见 ASCII 字符；不是可见字符时返回 0。
char typed_char(WPARAM wParam) {
    BYTE state[256]{};
    WCHAR typed[4]{};
    const UINT scan = MapVirtualKeyW((UINT)wParam, MAPVK_VK_TO_VSC);
    if (GetKeyboardState(state) && ToUnicode((UINT)wParam, scan, state, typed, 4, 0) == 1 && typed[0] > 0x20 &&
        typed[0] < 0x7f) {
        return (char)typed[0];
    }
    return 0;
}

// 中文模式下引擎会换成中文标点的字符，和引擎里的对照表一致。
bool chinese_punct(char c) { return c && std::strchr(",.?!;:()\\<>\"'[]^_", c); }

bool keeps_ascii_after_digit(char c) { return c == '.' || c == ',' || c == ':'; }
}  // namespace

TextService::TextService() { InterlockedIncrement(&g_locks); }
TextService::~TextService() {
    if (context_) context_->Release();
    if (mgr_) mgr_->Release();
    InterlockedDecrement(&g_locks);
}

STDMETHODIMP TextService::QueryInterface(REFIID riid, void** ppv) {
    if (!ppv) return E_POINTER;
    if (riid == IID_IUnknown || riid == IID_ITfTextInputProcessor || riid == IID_ITfTextInputProcessorEx) {
        *ppv = static_cast<ITfTextInputProcessorEx*>(this);
    } else if (riid == IID_ITfKeyEventSink) {
        *ppv = static_cast<ITfKeyEventSink*>(this);
    } else if (riid == IID_ITfCompositionSink) {
        *ppv = static_cast<ITfCompositionSink*>(this);
    } else {
        *ppv = nullptr;
        return E_NOINTERFACE;
    }
    AddRef();
    return S_OK;
}

STDMETHODIMP_(ULONG) TextService::AddRef() { return InterlockedIncrement(&refs_); }
STDMETHODIMP_(ULONG) TextService::Release() {
    LONG n = InterlockedDecrement(&refs_);
    if (n == 0) delete this;
    return n;
}

STDMETHODIMP TextService::Activate(ITfThreadMgr* mgr, TfClientId id) {
    return ActivateEx(mgr, id, 0);
}

STDMETHODIMP TextService::ActivateEx(ITfThreadMgr* mgr, TfClientId id, DWORD) {
    mgr_ = mgr;
    mgr_->AddRef();
    client_id_ = id;
    ITfKeystrokeMgr* keys = nullptr;
    if (SUCCEEDED(mgr_->QueryInterface(IID_ITfKeystrokeMgr, (void**)&keys))) {
        keys->AdviseKeyEventSink(client_id_, this, TRUE);
        keys->Release();
    }
    pipe_.ensure();
    return S_OK;
}

STDMETHODIMP TextService::Deactivate() {
    window_.hide();
    if (mgr_) {
        ITfKeystrokeMgr* keys = nullptr;
        if (SUCCEEDED(mgr_->QueryInterface(IID_ITfKeystrokeMgr, (void**)&keys))) {
            keys->UnadviseKeyEventSink(client_id_);
            keys->Release();
        }
        mgr_->Release();
        mgr_ = nullptr;
    }
    return S_OK;
}

STDMETHODIMP TextService::OnSetFocus(BOOL foreground) {
    if (!foreground) dismiss_association();
    return S_OK;
}

// 联想期间只有空格、Esc 和有对应词的数字键归输入法。
bool TextService::keeps_association(WPARAM wParam) const {
    if (shortcut_modifier_down()) return false;
    if (wParam == VK_SPACE || wParam == VK_ESCAPE) return true;
    if (wParam < '0' || wParam > '9' || (GetKeyState(VK_SHIFT) & 0x8000)) return false;
    const size_t index = wParam == '0' ? 9 : static_cast<size_t>(wParam - '1');
    return index < association_count_;
}

void TextService::dismiss_association() {
    if (!associating_) return;
    associating_ = false;
    pipe_.reset();
    window_.hide();
}

bool TextService::wants_key(WPARAM wParam) const {
    // Ctrl、Alt、Win 组合是应用快捷键。
    if (shortcut_modifier_down()) return false;
    // 英文模式没在打字时只接字母。
    if (!chinese_ && !composing_ && !associating_) return wParam >= 'A' && wParam <= 'Z';
    if (wParam == VK_SHIFT || wParam == VK_BACK || wParam == VK_RETURN || wParam == VK_ESCAPE ||
        wParam == VK_SPACE || wParam == VK_LEFT || wParam == VK_RIGHT || wParam == VK_UP || wParam == VK_DOWN || wParam == VK_PRIOR ||
        wParam == VK_NEXT || wParam == VK_DELETE) {
        return true;
    }
    // 中文模式没在打拼音时，Shift 加字母是要打大写，交给应用。
    if (wParam >= 'A' && wParam <= 'Z') return !chinese_ || composing_ || !(GetKeyState(VK_SHIFT) & 0x8000);
    const char c = typed_char(wParam);
    if (!c) return false;
    // 打到一半时可见字符都接住，漏给应用会插在没上屏的内容中间。
    if (composing_) return true;
    if (c >= '0' && c <= '9') return true;
    return chinese_ && chinese_punct(c) && !(after_digit_ && keeps_ascii_after_digit(c));
}

STDMETHODIMP TextService::OnTestKeyDown(ITfContext*, WPARAM wParam, LPARAM lParam, BOOL* eaten) {
    *eaten = FALSE;
    if (wParam == VK_SHIFT) {
        // lParam 第 30 位表示按住时的自动重复，只在刚按下时计时。
        if (!(lParam & (1 << 30))) {
            shift_down_ = true;
            shift_alone_ = !shortcut_modifier_down();
            shift_time_ = GetTickCount64();
        }
        return S_OK;
    }
    if (shift_down_) shift_alone_ = false;
    const bool letter = wParam >= 'A' && wParam <= 'Z';
    // 退格、回车、方向键等收起联想后交给应用；接下来要打的字母由引擎自己收起。
    if (associating_ && !keeps_association(wParam) && !(letter && wants_key(wParam))) dismiss_association();
    const char c = letter ? 0 : typed_char(wParam);
    // 没在打字时的标点也要接住，换成中文标点。
    const bool punct = chinese_ && !composing_ && chinese_punct(c);
    if (letter || composing_ || associating_ || punct) {
        *eaten = wants_key(wParam) ? TRUE : FALSE;
    }
    if (!keeps_ascii_after_digit(c)) after_digit_ = !composing_ && c >= '0' && c <= '9';
    return S_OK;
}

STDMETHODIMP TextService::OnTestKeyUp(ITfContext* pic, WPARAM wParam, LPARAM, BOOL* eaten) {
    *eaten = FALSE;
    if (wParam == VK_SHIFT) {
        const bool tapped = shift_down_ && shift_alone_ && GetTickCount64() - shift_time_ < kShiftTapMs;
        shift_down_ = false;
        shift_alone_ = false;
        if (tapped) toggle_language(pic);
    }
    return S_OK;
}

void TextService::toggle_language(ITfContext* pic) {
    // 打到一半的拼音或单词原样上屏。
    if (composing_ && pic) {
        EngineReply reply = pipe_.key("auto:enter", L"");
        composing_ = reply.composing;
        associating_ = reply.associating;
        if (reply.handled) apply(pic, reply);
    }
    dismiss_association();
    window_.hide();
    chinese_ = !chinese_;
    pipe_.set_english(!chinese_);
}

std::string TextService::key_name(WPARAM wParam) const {
    switch (wParam) {
        case VK_BACK: return "backspace";
        case VK_RETURN: return "enter";
        case VK_ESCAPE: return "escape";
        case VK_SPACE: return "space";
        case VK_LEFT: return "left";
        case VK_RIGHT: return "right";
        case VK_UP: return "up";
        case VK_DOWN: return "down";
        case VK_PRIOR: return "pageup";
        case VK_NEXT: return "pagedown";
        case VK_DELETE: return "delete";
        default: break;
    }
    // 中文模式的字母按拼音传小写；打到一半按着 Shift 的是在打英文。
    if (chinese_ && wParam >= 'A' && wParam <= 'Z' && !(composing_ && (GetKeyState(VK_SHIFT) & 0x8000))) {
        return std::string(1, (char)(wParam - 'A' + 'a'));
    }
    // 其余按实际打出的字符传，保留大小写和 Shift 打出的符号。
    const char c = typed_char(wParam);
    return c ? std::string(1, c) : "";
}

STDMETHODIMP TextService::OnKeyDown(ITfContext* pic, WPARAM wParam, LPARAM, BOOL* eaten) {
    *eaten = FALSE;
    if (wParam == VK_SHIFT) return S_OK;
    if (!wants_key(wParam)) return S_OK;
    *eaten = on_key(pic, wParam) ? TRUE : FALSE;
    return S_OK;
}

STDMETHODIMP TextService::OnKeyUp(ITfContext*, WPARAM, LPARAM, BOOL* eaten) {
    *eaten = FALSE;
    return S_OK;
}

STDMETHODIMP TextService::OnPreservedKey(ITfContext*, REFGUID, BOOL* eaten) {
    *eaten = FALSE;
    return S_OK;
}

STDMETHODIMP TextService::OnCompositionTerminated(TfEditCookie, ITfComposition* composition) {
    // 提交文字时会用空指针调到这里，composition_ 也可能为空。
    if (composition_ && composition_ == composition) {
        composition_->Release();
        composition_ = nullptr;
    }
    pipe_.reset();
    window_.hide();
    composing_ = false;
    return S_OK;
}

void TextService::set_context(ITfContext* ctx) {
    if (context_) context_->Release();
    context_ = ctx;
    if (context_) context_->AddRef();
}

bool TextService::on_key(ITfContext* pic, WPARAM wParam) {
    std::string name = key_name(wParam);
    if (name.empty()) return false;
    // 密码框不读上文。普通编辑框取光标前的文字，这里用空串让引擎退回已上屏内容。
    EngineReply reply = pipe_.key(name, L"");
    associating_ = reply.associating;
    association_count_ = reply.candidates.size();
    if (!reply.handled) {
        if (!reply.composing && !reply.associating) window_.hide();
        return false;
    }
    composing_ = reply.composing;
    apply(pic, reply);
    return true;
}

std::wstring TextService::context_text(ITfContext*) { return L""; }

class EditSession : public ITfEditSession {
public:
    EditSession(TextService* svc, ITfContext* ctx, std::wstring commit, std::wstring preedit, bool composing)
        : svc_(svc), ctx_(ctx), commit_(std::move(commit)), preedit_(std::move(preedit)), composing_(composing) {
        svc_->AddRef();
        ctx_->AddRef();
    }
    ~EditSession() {
        svc_->Release();
        ctx_->Release();
    }
    STDMETHODIMP QueryInterface(REFIID riid, void** ppv) override {
        if (riid == IID_IUnknown || riid == IID_ITfEditSession) {
            *ppv = this;
            AddRef();
            return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }
    STDMETHODIMP_(ULONG) AddRef() override { return InterlockedIncrement(&refs_); }
    STDMETHODIMP_(ULONG) Release() override {
        LONG n = InterlockedDecrement(&refs_);
        if (n == 0) delete this;
        return n;
    }
    STDMETHODIMP DoEditSession(TfEditCookie cookie) override;

private:
    LONG refs_ = 1;
    TextService* svc_;
    ITfContext* ctx_;
    std::wstring commit_;
    std::wstring preedit_;
    bool composing_;
};

void TextService::apply(ITfContext* pic, const EngineReply& reply) {
    set_context(pic);
    auto* session = new EditSession(this, pic, reply.commit, reply.preedit, reply.composing);
    HRESULT hr = S_OK;
    pic->RequestEditSession(client_id_, session, TF_ES_SYNC | TF_ES_READWRITE, &hr);
    session->Release();
    POINT pt{80, 80};
    window_.show(reply, pt);
}

// 组合文本的写入放在编辑会话里，保证在 TSF 允许改文档的时候执行。
HRESULT EditSession::DoEditSession(TfEditCookie cookie) {
    if (!commit_.empty()) {
        ITfInsertAtSelection* insert = nullptr;
        if (SUCCEEDED(ctx_->QueryInterface(IID_ITfInsertAtSelection, (void**)&insert))) {
            ITfRange* range = nullptr;
            insert->InsertTextAtSelection(cookie, 0, commit_.c_str(), (LONG)commit_.size(), &range);
            if (range) range->Release();
            insert->Release();
        }
    }
    // 这里不能走 OnCompositionTerminated：它会让引擎放弃输入，刚出来的联想也跟着没了。
    if (!composing_) return S_OK;
    TF_SELECTION sel{};
    ULONG fetched = 0;
    if (FAILED(ctx_->GetSelection(cookie, TF_DEFAULT_SELECTION, 1, &sel, &fetched)) || !sel.range) return S_OK;
    sel.range->SetText(cookie, 0, preedit_.c_str(), (LONG)preedit_.size());
    sel.range->Release();
    return S_OK;
}
