#pragma once
#include <string>
#include <vector>

struct Candidate {
    std::wstring text;
    std::string source;
    int span = 1;
};

struct EngineReply {
    bool handled = false;
    bool composing = false;
    // 没有预编辑文字，candidates 是上屏后联想的词。
    bool associating = false;
    std::wstring commit;
    std::wstring preedit;
    std::vector<Candidate> candidates;
    int page = 0;
    int pages = 1;
    int highlight = 0;
    bool expanded = false;
    std::vector<std::vector<Candidate>> grid;
    int grid_first = 0;
};

class PipeClient {
public:
    bool ensure();
    EngineReply key(const std::string& key, const std::wstring& context);
    EngineReply reset();
    void clear_history();
    // 引擎进程由多个应用共用，中英状态随每次按键带过去。
    void set_english(bool on) { english_ = on; }

private:
    bool connect();
    bool start_server();
    std::string request(const std::string& json);
    void* pipe_ = nullptr;
    bool english_ = false;
};
