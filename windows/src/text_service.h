#pragma once
#include "candidate_window.h"
#include "pipe_client.h"

#include <msctf.h>
#include <windows.h>

class TextService : public ITfTextInputProcessorEx,
                    public ITfKeyEventSink,
                    public ITfCompositionSink {
public:
    TextService();
    ~TextService();

    STDMETHODIMP QueryInterface(REFIID riid, void** ppv) override;
    STDMETHODIMP_(ULONG) AddRef() override;
    STDMETHODIMP_(ULONG) Release() override;

    STDMETHODIMP Activate(ITfThreadMgr* mgr, TfClientId id) override;
    STDMETHODIMP ActivateEx(ITfThreadMgr* mgr, TfClientId id, DWORD flags) override;
    STDMETHODIMP Deactivate() override;

    STDMETHODIMP OnSetFocus(BOOL foreground) override;
    STDMETHODIMP OnTestKeyDown(ITfContext* pic, WPARAM wParam, LPARAM lParam, BOOL* eaten) override;
    STDMETHODIMP OnTestKeyUp(ITfContext* pic, WPARAM wParam, LPARAM lParam, BOOL* eaten) override;
    STDMETHODIMP OnKeyDown(ITfContext* pic, WPARAM wParam, LPARAM lParam, BOOL* eaten) override;
    STDMETHODIMP OnKeyUp(ITfContext* pic, WPARAM wParam, LPARAM lParam, BOOL* eaten) override;
    STDMETHODIMP OnPreservedKey(ITfContext* pic, REFGUID guid, BOOL* eaten) override;

    STDMETHODIMP OnCompositionTerminated(TfEditCookie cookie, ITfComposition* composition) override;

    ITfContext* context() const { return context_; }
    void set_context(ITfContext* ctx);

private:
    bool chinese_ = true;
    bool composing_ = false;
    bool associating_ = false;
    // 当前联想行里有几个词，决定哪些数字键归输入法。
    size_t association_count_ = 0;
    // 刚打的是不是数字，"3.14" 里的点不换成句号。
    bool after_digit_ = false;
    bool shift_down_ = false;
    bool shift_alone_ = false;
    ULONGLONG shift_time_ = 0;
    LONG refs_ = 1;
    ITfThreadMgr* mgr_ = nullptr;
    TfClientId client_id_ = TF_CLIENTID_NULL;
    ITfContext* context_ = nullptr;
    ITfComposition* composition_ = nullptr;
    PipeClient pipe_;
    CandidateWindow window_;
    DWORD key_sink_cookie_ = TF_INVALID_COOKIE;

    bool wants_key(WPARAM wParam) const;
    bool keeps_association(WPARAM wParam) const;
    void dismiss_association();
    void toggle_language(ITfContext* pic);
    bool on_key(ITfContext* pic, WPARAM wParam);
    std::string key_name(WPARAM wParam) const;
    std::wstring context_text(ITfContext* pic);
    void apply(ITfContext* pic, const EngineReply& reply);
    void update_composition(ITfContext* pic, const std::wstring& preedit);
    void commit_text(ITfContext* pic, const std::wstring& text);
    void end_composition(ITfContext* pic);
};
