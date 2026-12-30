#pragma once
#include <string>
#include <vector>

struct Candidate {
    std::wstring text;
    std::string source;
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
};

class PipeClient {
public:
    bool ensure();
    EngineReply key(const std::string& key, const std::wstring& context);
    EngineReply rerank();
    EngineReply reset();
    void clear_history();

private:
    bool connect();
    bool start_server();
    std::string request(const std::string& json);
    void* pipe_ = nullptr;
};
