#include "text_service.h"

#include <string>

extern LONG g_locks;

namespace {
// 单独按住 Shift 超过这个时间就不算切换。
constexpr ULONGLONG kShiftTapMs = 500;

bool shortcut_modifier_down() {
    return ((GetKeyState(VK_CONTROL) | GetKeyState(VK_MENU) | GetKeyState(VK_LWIN) | GetKeyState(VK_RWIN)) & 0x8000) != 0;
}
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

STDMETHODIMP TextService::OnSetFocus(BOOL) { return S_OK; }

bool TextService::wants_key(WPARAM wParam) const {
    // Ctrl、Alt、Win 组合是应用快捷键。
    if (!chinese_ || shortcut_modifier_down()) return false;
    if (wParam == VK_SHIFT || wParam == VK_BACK || wParam == VK_RETURN || wParam == VK_ESCAPE ||
        wParam == VK_SPACE || wParam == VK_LEFT || wParam == VK_RIGHT || wParam == VK_UP || wParam == VK_DOWN || wParam == VK_PRIOR ||
        wParam == VK_NEXT || wParam == VK_DELETE) {
        return true;
    }
    // 没在打拼音时，Shift 加字母是要打大写，交给应用。
    if (wParam >= 'A' && wParam <= 'Z') return composing_ || !(GetKeyState(VK_SHIFT) & 0x8000);
    if (wParam >= '0' && wParam <= '9') return true;
    if (wParam == VK_OEM_1 || wParam == VK_OEM_COMMA || wParam == VK_OEM_PERIOD || wParam == VK_OEM_2 ||
        wParam == VK_OEM_7 || wParam == VK_OEM_4 || wParam == VK_OEM_6) {
        return true;
    }
    return false;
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
    if ((wParam >= 'A' && wParam <= 'Z') || composing_) {
        *eaten = wants_key(wParam) ? TRUE : FALSE;
    }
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
    // 打到一半的拼音原样上屏，当英文用。
    if (composing_ && pic) {
        EngineReply reply = pipe_.key("enter", L"");
        composing_ = reply.composing;
        if (reply.handled) apply(pic, reply);
    }
    window_.hide();
    chinese_ = !chinese_;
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
    if (wParam >= 'A' && wParam <= 'Z') return std::string(1, (char)(wParam - 'A' + 'a'));
    if (wParam >= '0' && wParam <= '9') return std::string(1, (char)wParam);
    if (wParam == VK_OEM_COMMA) return ",";
    if (wParam == VK_OEM_PERIOD) return ".";
    if (wParam == VK_OEM_2) return "/";
    if (wParam == VK_OEM_1) return ";";
    if (wParam == VK_OEM_7) return "'";
    return "";
}

STDMETHODIMP TextService::OnKeyDown(ITfContext* pic, WPARAM wParam, LPARAM, BOOL* eaten) {
    *eaten = FALSE;
    if (!chinese_ || wParam == VK_SHIFT) return S_OK;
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
    if (!reply.handled) return false;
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
    if (!composing_) {
        svc_->OnCompositionTerminated(cookie, nullptr);
        return S_OK;
    }
    TF_SELECTION sel{};
    ULONG fetched = 0;
    if (FAILED(ctx_->GetSelection(cookie, TF_DEFAULT_SELECTION, 1, &sel, &fetched)) || !sel.range) return S_OK;
    sel.range->SetText(cookie, 0, preedit_.c_str(), (LONG)preedit_.size());
    sel.range->Release();
    return S_OK;
}
