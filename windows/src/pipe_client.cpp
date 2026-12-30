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

EngineReply parse_reply(const std::string& json) {
    EngineReply reply;
    reply.handled = json_bool(json, "handled");
    reply.composing = json_bool(json, "composing");
    reply.commit = utf8_to_wide(json_string(json, "commit"));
    reply.preedit = utf8_to_wide(json_string(json, "preedit"));
    reply.page = json_int(json, "page");
    reply.pages = json_int(json, "pages");
    reply.highlight = json_int(json, "highlight");
    auto pos = json.find("\"candidates\":[");
    if (pos == std::string::npos) return reply;
    pos += 14;
    while (pos < json.size() && json[pos] != ']') {
        auto t = json.find("\"text\":\"", pos);
        if (t == std::string::npos || t > json.find(']', pos)) break;
        t += 8;
        std::string text;
        while (t < json.size() && json[t] != '"') {
            if (json[t] == '\\' && t + 1 < json.size()) {
                text.push_back(json[t + 1]);
                t += 2;
            } else {
                text.push_back(json[t++]);
            }
        }
        Candidate c;
        c.text = utf8_to_wide(text);
        auto s = json.find("\"source\":\"", t);
        if (s != std::string::npos) {
            s += 10;
            while (s < json.size() && json[s] != '"') c.source.push_back(json[s++]);
        }
        reply.candidates.push_back(std::move(c));
        pos = t + 1;
    }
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
    std::string json = "{\"op\":\"key\",\"key\":\"" + json_escape(key) + "\",\"context\":\"" +
                       json_escape(wide_to_utf8(context)) + "\"}";
    return parse_reply(request(json));
}

EngineReply PipeClient::rerank() {
    return parse_reply(request("{\"op\":\"rerank\"}"));
}

EngineReply PipeClient::reset() {
    return parse_reply(request("{\"op\":\"reset\"}"));
}

void PipeClient::clear_history() {
    request("{\"op\":\"clear\"}");
}
