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

private:
    bool connect();
    bool start_server();
    std::string request(const std::string& json);
    void* pipe_ = nullptr;
};
