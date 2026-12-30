cmake_minimum_required(VERSION 3.20)
project(pinyin_ime_tsf LANGUAGES CXX)

# 在 Windows 上编译。这台 Mac 不能生成或验证这个 DLL。
# 需要先在 core/ 里 cargo build --release，得到 pime-server.exe。
# 32 位和 64 位应用都要能加载输入法，所以两种架构各编一份 DLL。

add_library(PinyinIME SHARED
    src/dllmain.cpp
    src/text_service.cpp
    src/pipe_client.cpp
    src/candidate_window.cpp
    PinyinIME.def
)
target_compile_features(PinyinIME PRIVATE cxx_std_17)
if(MSVC)
    target_compile_options(PinyinIME PRIVATE /utf-8)
endif()
target_compile_definitions(PinyinIME PRIVATE UNICODE _UNICODE WIN32_LEAN_AND_MEAN)
target_include_directories(PinyinIME PRIVATE src)
target_link_libraries(PinyinIME PRIVATE ole32 oleaut32 uuid user32 gdi32 advapi32)
set_target_properties(PinyinIME PROPERTIES OUTPUT_NAME "PinyinIME")
