#include "pipe_client.h"

#include <windows.h>

#include <string>

namespace {

std::wstring utf8_to_wide(const std::string& s) {
    if (s.empty()) return L"";
    int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0);
    std::wstring out(n, 0);
    MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), out.data(), n);
    return out;
}

std::string wide_to_utf8(const std::wstring& s) {
    if (s.empty()) return "";
    int n = WideCharToMultiByte(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0, nullptr, nullptr);
    std::string out(n, 0);
    WideCharToMultiByte(CP_UTF8, 0, s.data(), (int)s.size(), out.data(), n, nullptr, nullptr);
    return out;
}

std::string json_escape(const std::string& s) {
    std::string out;
    for (unsigned char c : s) {
        if (c == '"' || c == '\\') {
            out.push_back('\\');
            out.push_back((char)c);
        } else if (c < 0x20) {
            continue;
        } else {
            out.push_back((char)c);
        }
    }
    return out;
}

// 只解析引擎返回的固定字段，不引入额外 JSON 库。
std::string json_string(const std::string& json, const std::string& key) {
    std::string pat = "\"" + key + "\":";
    auto pos = json.find(pat);
    if (pos == std::string::npos) return "";
    pos += pat.size();
    while (pos < json.size() && json[pos] == ' ') pos++;
    if (pos >= json.size() || json[pos] == 'n') return "";
    if (json[pos] != '"') return "";
    pos++;
    std::string out;
    while (pos < json.size() && json[pos] != '"') {
        if (json[pos] == '\\' && pos + 1 < json.size()) {
            out.push_back(json[pos + 1]);
            pos += 2;
        } else {
            out.push_back(json[pos++]);
        }
    }
    return out;
}

int json_int(const std::string& json, const std::string& key) {
    std::string pat = "\"" + key + "\":";
    auto pos = json.find(pat);
    if (pos == std::string::npos) return 0;
    return atoi(json.c_str() + pos + pat.size());
}

bool json_bool(const std::string& json, const std::string& key) {
    std::string pat = "\"" + key + "\":";
    auto pos = json.find(pat);
    if (pos == std::string::npos) return false;
    pos += pat.size();
    while (pos < json.size() && json[pos] == ' ') pos++;
    return json.compare(pos, 4, "true") == 0;
}

// pos 指向开头引号，返回后指向结尾引号之后。
std::string read_string(const std::string& json, size_t& pos) {
    std::string out;
    pos++;
    while (pos < json.size() && json[pos] != '"') {
        if (json[pos] == '\\' && pos + 1 < json.size()) pos++;
        out.push_back(json[pos++]);
    }
    pos++;
    return out;
}

// 读 "key": 后面的候选数组。嵌套的内层数组各算一行，不嵌套时全部放在一行。
std::vector<std::vector<Candidate>> parse_rows(const std::string& json, const std::string& key) {
    std::vector<std::vector<Candidate>> rows;
    const std::string pat = "\"" + key + "\":[";
    size_t pos = json.find(pat);
    if (pos == std::string::npos) return rows;
    pos += pat.size();
    int depth = 1;
    while (pos < json.size() && depth > 0) {
        if (json[pos] == '[') {
            depth++;
            rows.emplace_back();
            pos++;
        } else if (json[pos] == ']') {
            depth--;
            pos++;
        } else if (json[pos] == '{') {
            Candidate c;
            pos++;
            while (pos < json.size() && json[pos] != '}') {
                if (json[pos] != '"') {
                    pos++;
                    continue;
                }
                const std::string name = read_string(json, pos);
                pos++;  // 冒号
                if (pos < json.size() && json[pos] == '"') {
                    const std::string value = read_string(json, pos);
                    if (name == "text") c.text = utf8_to_wide(value);
                    if (name == "source") c.source = value;
                } else if (name == "span") {
                    c.span = atoi(json.c_str() + pos);
                }
            }
            pos++;
            if (rows.empty()) rows.emplace_back();
            rows.back().push_back(std::move(c));
        } else {
            pos++;
        }
    }
    return rows;
}

EngineReply parse_reply(const std::string& json) {
    EngineReply reply;
    reply.handled = json_bool(json, "handled");
    reply.composing = json_bool(json, "composing");
    reply.associating = json_bool(json, "associating");
    reply.commit = utf8_to_wide(json_string(json, "commit"));
    reply.preedit = utf8_to_wide(json_string(json, "preedit"));
    reply.page = json_int(json, "page");
    reply.pages = json_int(json, "pages");
    reply.highlight = json_int(json, "highlight");
    reply.expanded = json_bool(json, "expanded");
    reply.grid = parse_rows(json, "grid");
    reply.grid_first = json_int(json, "grid_first");
    auto current = parse_rows(json, "candidates");
    if (!current.empty()) reply.candidates = std::move(current.front());
    return reply;
}

std::wstring module_dir() {
    wchar_t path[MAX_PATH];
    HMODULE self = nullptr;
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                       (LPCWSTR)&module_dir, &self);
    GetModuleFileNameW(self, path, MAX_PATH);
    std::wstring dir(path);
    auto slash = dir.find_last_of(L"\\/");
    if (slash != std::wstring::npos) dir.resize(slash);
    return dir;
}

}  // namespace

bool PipeClient::connect() {
    HANDLE h = CreateFileW(L"\\\\.\\pipe\\pinyin-ime", GENERIC_READ | GENERIC_WRITE, 0, nullptr, OPEN_EXISTING, 0, nullptr);
    if (h == INVALID_HANDLE_VALUE) return false;
    pipe_ = h;
    return true;
}

bool PipeClient::start_server() {
    std::wstring exe = module_dir() + L"\\pime-server.exe";
    std::wstring model = module_dir() + L"\\models";
    SetEnvironmentVariableW(L"PIME_MODEL", model.c_str());
    STARTUPINFOW si{};
    si.cb = sizeof(si);
    PROCESS_INFORMATION pi{};
    std::wstring cmd = L"\"" + exe + L"\"";
    if (!CreateProcessW(exe.c_str(), cmd.data(), nullptr, nullptr, FALSE, CREATE_NO_WINDOW, nullptr,
                        module_dir().c_str(), &si, &pi)) {
        return false;
    }
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    return true;
}

bool PipeClient::ensure() {
    if (pipe_) return true;
    if (connect()) return true;
    if (!start_server()) return false;
    for (int i = 0; i < 40; i++) {
        Sleep(100);
        if (connect()) return true;
    }
    return false;
}

std::string PipeClient::request(const std::string& json) {
    if (!ensure()) return "";
    HANDLE h = (HANDLE)pipe_;
    std::string line = json + "\n";
    DWORD written = 0;
    if (!WriteFile(h, line.data(), (DWORD)line.size(), &written, nullptr)) {
        CloseHandle(h);
        pipe_ = nullptr;
        return "";
    }
    std::string out;
    char buf[512];
    while (true) {
        DWORD got = 0;
        if (!ReadFile(h, buf, sizeof(buf), &got, nullptr) || got == 0) break;
        out.append(buf, got);
        if (out.find('\n') != std::string::npos) break;
    }
    return out;
}

EngineReply PipeClient::key(const std::string& key, const std::wstring& context) {
    // DLL 加载在应用进程里，进程号用来让引擎发现切换了应用。
    std::string json = "{\"op\":\"key\",\"app\":" + std::to_string(GetCurrentProcessId()) + ",\"key\":\"" +
                       json_escape(key) + "\",\"context\":\"" + json_escape(wide_to_utf8(context)) +
                       "\",\"english\":" + (english_ ? "true" : "false") + "}";
    return parse_reply(request(json));
}

EngineReply PipeClient::reset() {
    return parse_reply(request("{\"op\":\"reset\"}"));
}

void PipeClient::clear_history() {
    request("{\"op\":\"clear\"}");
}
