#include "candidate_window.h"

namespace {
constexpr wchar_t kClass[] = L"PinyinIMECandidate";
}

LRESULT CALLBACK CandidateWindow::proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    auto* self = (CandidateWindow*)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if (msg == WM_PAINT && self) {
        self->paint();
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

void CandidateWindow::paint() {
    PAINTSTRUCT ps;
    HDC hdc = BeginPaint(hwnd_, &ps);
    RECT rc;
    GetClientRect(hwnd_, &rc);
    FillRect(hdc, &rc, (HBRUSH)(COLOR_WINDOW + 1));
    SetBkMode(hdc, TRANSPARENT);
    std::wstring line = reply_.preedit + L"\n";
    for (size_t i = 0; i < reply_.candidates.size(); i++) {
        if ((int)i == reply_.highlight) line += L"[";
        line += std::to_wstring(i + 1) + L"." + reply_.candidates[i].text;
        if (reply_.candidates[i].source == "user") line += L"*";
        if ((int)i == reply_.highlight) line += L"]";
        line += L"  ";
    }
    DrawTextW(hdc, line.c_str(), (int)line.size(), &rc, DT_LEFT | DT_NOPREFIX);
    EndPaint(hwnd_, &ps);
}

void CandidateWindow::show(const EngineReply& reply, POINT anchor) {
    reply_ = reply;
    if (!reply.composing || reply.candidates.empty()) {
        hide();
        return;
    }
    if (!hwnd_) {
        WNDCLASSW wc{};
        wc.lpfnWndProc = proc;
        wc.hInstance = GetModuleHandleW(nullptr);
        wc.lpszClassName = kClass;
        wc.hCursor = LoadCursor(nullptr, IDC_ARROW);
        RegisterClassW(&wc);
        hwnd_ = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, kClass, L"",
                                WS_POPUP, 0, 0, 520, 56, nullptr, nullptr, wc.hInstance, nullptr);
        SetWindowLongPtrW(hwnd_, GWLP_USERDATA, (LONG_PTR)this);
    }
    SetWindowPos(hwnd_, HWND_TOPMOST, anchor.x, anchor.y + 20, 520, 56, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    InvalidateRect(hwnd_, nullptr, TRUE);
}

void CandidateWindow::hide() {
    if (hwnd_) ShowWindow(hwnd_, SW_HIDE);
}
