#pragma once
#include "pipe_client.h"
#include <windows.h>

#include <string>
#include <vector>

class CandidateWindow {
public:
    void show(const EngineReply& reply, POINT anchor);
    void hide();

private:
    struct Cell {
        RECT frame;
        int pill_width;
        std::wstring text;
        int number;  // 0 表示不标数字（不是当前行）。
        bool selected;
        bool learned;
    };

    static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp);
    void paint();
    SIZE layout(HDC hdc);
    int scale(int value) const;
    HWND hwnd_ = nullptr;
    EngineReply reply_;
    std::vector<Cell> cells_;
    RECT chevron_{};
    RECT divider_{};
    RECT scroller_{};
    int dpi_ = 96;
};
