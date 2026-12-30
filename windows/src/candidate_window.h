#pragma once
#include "pipe_client.h"
#include <windows.h>

class CandidateWindow {
public:
    void show(const EngineReply& reply, POINT anchor);
    void hide();

private:
    static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp);
    void paint();
    HWND hwnd_ = nullptr;
    EngineReply reply_;
};
