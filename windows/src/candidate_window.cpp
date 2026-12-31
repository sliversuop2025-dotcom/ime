#include "candidate_window.h"

#include <algorithm>

namespace {
constexpr wchar_t kClass[] = L"PinyinIMECandidate";

// 以下尺寸按 96 DPI 写，使用时再缩放。
constexpr int kInset = 2;
constexpr int kPreeditHeight = 18;
constexpr int kRowHeight = 24;
constexpr int kRowGap = 2;
constexpr int kColumnWidth = 64;
constexpr int kColumns = 7;
constexpr int kTextOffset = 15;
constexpr int kTextTrailing = 7;
constexpr int kChevronWidth = 30;

// Segoe MDL2 Assets 图标字体里的向下、向上箭头。
constexpr wchar_t kChevronDown[] = L"\uE70D";
constexpr wchar_t kChevronUp[] = L"\uE70E";

struct Palette {
    COLORREF background;
    COLORREF text;
    COLORREF dim;
    COLORREF line;
};

bool dark_mode() {
    DWORD light = 1;
    DWORD size = sizeof(light);
    RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                 L"AppsUseLightTheme", RRF_RT_REG_DWORD, nullptr, &light, &size);
    return light == 0;
}

Palette palette() {
    if (dark_mode()) return {RGB(44, 44, 46), RGB(242, 242, 247), RGB(152, 152, 157), RGB(80, 80, 84)};
    return {RGB(250, 250, 250), RGB(28, 28, 30), RGB(110, 110, 115), RGB(214, 214, 218)};
}

HFONT make_font(int height, int weight, const wchar_t* face) {
    return CreateFontW(-height, 0, 0, 0, weight, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
                       CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH, face);
}

int text_width(HDC hdc, HFONT font, const std::wstring& text) {
    SelectObject(hdc, font);
    SIZE size{};
    GetTextExtentPoint32W(hdc, text.c_str(), (int)text.size(), &size);
    return size.cx;
}

void draw_text(HDC hdc, HFONT font, COLORREF color, const std::wstring& text, RECT rc, UINT align) {
    SelectObject(hdc, font);
    SetTextColor(hdc, color);
    DrawTextW(hdc, text.c_str(), (int)text.size(), &rc, align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
}

void fill(HDC hdc, const RECT& rc, COLORREF color) {
    HBRUSH brush = CreateSolidBrush(color);
    FillRect(hdc, &rc, brush);
    DeleteObject(brush);
}

void fill_round(HDC hdc, const RECT& rc, int diameter, COLORREF color) {
    HBRUSH brush = CreateSolidBrush(color);
    HGDIOBJ old_brush = SelectObject(hdc, brush);
    HGDIOBJ old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
    RoundRect(hdc, rc.left, rc.top, rc.right + 1, rc.bottom + 1, diameter, diameter);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    DeleteObject(brush);
}
}  // namespace

LRESULT CALLBACK CandidateWindow::proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    auto* self = (CandidateWindow*)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if (msg == WM_PAINT && self) {
        self->paint();
        return 0;
    }
    if (msg == WM_ERASEBKGND) return 1;
    return DefWindowProcW(hwnd, msg, wp, lp);
}

int CandidateWindow::scale(int value) const { return MulDiv(value, dpi_, 96); }

SIZE CandidateWindow::layout(HDC hdc) {
    cells_.clear();
    chevron_ = RECT{};
    divider_ = RECT{};
    scroller_ = RECT{};

    const int inset = scale(kInset);
    const int row_height = scale(kRowHeight);
    const int top = inset + scale(kPreeditHeight);
    const int offset = scale(kTextOffset);

    HFONT text_font = make_font(scale(16), FW_NORMAL, L"Microsoft YaHei UI");
    HFONT small_font = make_font(scale(12), FW_NORMAL, L"Microsoft YaHei UI");
    HGDIOBJ old_font = SelectObject(hdc, text_font);

    auto add_cell = [&](const Candidate& c, RECT frame, int row, int index) {
        const bool current = row == reply_.page;
        const int pill = offset + text_width(hdc, text_font, c.text) + scale(kTextTrailing);
        cells_.push_back({frame, (std::min)((int)(frame.right - frame.left), pill), c.text,
                          current ? index + 1 : 0, current && index == reply_.highlight, c.source == "user" || c.source == "habit"});
    };

    int width = 0;
    int bottom = 0;
    if (!reply_.expanded) {
        int x = inset;
        for (size_t i = 0; i < reply_.candidates.size(); i++) {
            const Candidate& c = reply_.candidates[i];
            const int w = offset + text_width(hdc, text_font, c.text) + scale(kTextTrailing);
            add_cell(c, RECT{x, top, x + w, top + row_height}, reply_.page, (int)i);
            x += w + scale(4);
        }
        if (reply_.pages > 1) {
            divider_ = RECT{x + scale(3), top + scale(5), x + scale(3) + 1, top + row_height - scale(5)};
            chevron_ = RECT{x + scale(6), top, x + scale(6) + scale(kChevronWidth), top + row_height};
            x = chevron_.right;
        }
        width = x + inset;
        bottom = top + row_height;
    } else {
        const int column_width = scale(kColumnWidth);
        int y = top;
        for (size_t r = 0; r < reply_.grid.size(); r++) {
            int column = 0;
            for (size_t i = 0; i < reply_.grid[r].size(); i++) {
                const Candidate& c = reply_.grid[r][i];
                const int left = inset + column * column_width;
                add_cell(c, RECT{left, y, left + c.span * column_width, y + row_height},
                         reply_.grid_first + (int)r, (int)i);
                column += c.span;
            }
            y += row_height + scale(kRowGap);
        }
        bottom = y - scale(kRowGap);
        width = inset + kColumns * column_width + scale(kChevronWidth) + inset;
        chevron_ = RECT{width - inset - scale(kChevronWidth), top, width - inset, top + row_height};

        const int shown = (int)reply_.grid.size();
        if (reply_.pages > shown) {
            const int track_top = top + row_height + scale(4);
            const int track = bottom - track_top;
            const int length = (std::max)(scale(16), MulDiv(track, shown, reply_.pages));
            const int y_pos = track_top + MulDiv(track - length, reply_.grid_first, reply_.pages - shown);
            const int left = (chevron_.left + chevron_.right) / 2 - scale(2);
            scroller_ = RECT{left, y_pos, left + scale(4), y_pos + length};
        }
    }

    width = (std::max)(width, text_width(hdc, small_font, reply_.preedit) + inset * 2 + scale(16));
    SelectObject(hdc, old_font);
    DeleteObject(text_font);
    DeleteObject(small_font);
    return SIZE{width, bottom + inset};
}

void CandidateWindow::paint() {
    PAINTSTRUCT ps;
    HDC screen = BeginPaint(hwnd_, &ps);
    RECT rc;
    GetClientRect(hwnd_, &rc);

    // 先画到内存里再整块贴上，避免按键时闪烁。
    HDC hdc = CreateCompatibleDC(screen);
    HBITMAP bitmap = CreateCompatibleBitmap(screen, rc.right, rc.bottom);
    HGDIOBJ old_bitmap = SelectObject(hdc, bitmap);

    const Palette colors = palette();
    const COLORREF accent = RGB(10, 108, 255);
    fill(hdc, rc, colors.background);
    SetBkMode(hdc, TRANSPARENT);

    HFONT text_font = make_font(scale(16), FW_NORMAL, L"Microsoft YaHei UI");
    HFONT small_font = make_font(scale(12), FW_NORMAL, L"Microsoft YaHei UI");
    HFONT number_font = make_font(scale(11), FW_NORMAL, L"Segoe UI");
    HFONT icon_font = make_font(scale(11), FW_NORMAL, L"Segoe MDL2 Assets");
    HGDIOBJ old_font = SelectObject(hdc, text_font);

    draw_text(hdc, small_font, colors.dim, reply_.preedit,
              RECT{scale(12), scale(kInset), rc.right - scale(8), scale(kInset + kPreeditHeight)}, DT_LEFT);

    for (const Cell& cell : cells_) {
        const RECT& f = cell.frame;
        if (cell.selected) {
            fill_round(hdc, RECT{f.left, f.top, f.left + cell.pill_width, f.bottom}, f.bottom - f.top, accent);
        }
        const COLORREF text_color = cell.selected ? RGB(255, 255, 255) : colors.text;
        const COLORREF dim_color = cell.selected ? RGB(225, 236, 255) : colors.dim;
        if (cell.number > 0) {
            draw_text(hdc, number_font, dim_color, std::to_wstring(cell.number),
                      RECT{f.left + scale(5), f.top + scale(1), f.left + scale(kTextOffset), f.bottom}, DT_LEFT);
        }
        draw_text(hdc, text_font, text_color, cell.text,
                  RECT{f.left + scale(kTextOffset), f.top, f.right, f.bottom}, DT_LEFT);
        if (cell.learned) {
            const int x = f.left + cell.pill_width - scale(5);
            fill_round(hdc, RECT{x, f.top + scale(5), x + scale(3), f.top + scale(8)}, scale(3), dim_color);
        }
    }

    if (divider_.right > divider_.left) fill(hdc, divider_, colors.line);
    if (scroller_.right > scroller_.left) fill_round(hdc, scroller_, scale(4), colors.line);
    if (chevron_.right > chevron_.left) {
        draw_text(hdc, icon_font, colors.dim, reply_.expanded ? kChevronUp : kChevronDown, chevron_, DT_CENTER);
    }

    BitBlt(screen, 0, 0, rc.right, rc.bottom, hdc, 0, 0, SRCCOPY);
    SelectObject(hdc, old_font);
    SelectObject(hdc, old_bitmap);
    DeleteObject(text_font);
    DeleteObject(small_font);
    DeleteObject(number_font);
    DeleteObject(icon_font);
    DeleteObject(bitmap);
    DeleteDC(hdc);
    EndPaint(hwnd_, &ps);
}

void CandidateWindow::show(const EngineReply& reply, POINT anchor) {
    reply_ = reply;
    if ((!reply.composing && !reply.associating) || reply.candidates.empty()) {
        hide();
        return;
    }
    if (!hwnd_) {
        WNDCLASSW wc{};
        wc.lpfnWndProc = proc;
        wc.hInstance = GetModuleHandleW(nullptr);
        wc.lpszClassName = kClass;
        wc.hCursor = LoadCursor(nullptr, IDC_ARROW);
        wc.style = CS_DROPSHADOW;
        RegisterClassW(&wc);
        hwnd_ = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, kClass, L"",
                                WS_POPUP, 0, 0, 1, 1, nullptr, nullptr, wc.hInstance, nullptr);
        SetWindowLongPtrW(hwnd_, GWLP_USERDATA, (LONG_PTR)this);
    }
    HDC hdc = GetDC(hwnd_);
    dpi_ = GetDeviceCaps(hdc, LOGPIXELSY);
    const SIZE size = layout(hdc);
    ReleaseDC(hwnd_, hdc);

    const int diameter = scale(reply_.expanded ? 28 : 24);
    SetWindowRgn(hwnd_, CreateRoundRectRgn(0, 0, size.cx + 1, size.cy + 1, diameter, diameter), FALSE);
    SetWindowPos(hwnd_, HWND_TOPMOST, anchor.x, anchor.y + 20, size.cx, size.cy, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    InvalidateRect(hwnd_, nullptr, FALSE);
}

void CandidateWindow::hide() {
    if (hwnd_) ShowWindow(hwnd_, SW_HIDE);
}
