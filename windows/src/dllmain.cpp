#include "guids.h"
#include "text_service.h"

#include <msctf.h>
#include <windows.h>

HINSTANCE g_instance = nullptr;
LONG g_locks = 0;

BOOL APIENTRY DllMain(HINSTANCE instance, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_instance = instance;
        DisableThreadLibraryCalls(instance);
    }
    return TRUE;
}

class ClassFactory : public IClassFactory {
public:
    STDMETHODIMP QueryInterface(REFIID riid, void** ppv) override {
        if (riid == IID_IUnknown || riid == IID_IClassFactory) {
            *ppv = this;
            AddRef();
            return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }
    STDMETHODIMP_(ULONG) AddRef() override { return 2; }
    STDMETHODIMP_(ULONG) Release() override { return 1; }
    STDMETHODIMP CreateInstance(IUnknown* outer, REFIID riid, void** ppv) override {
        if (outer) return CLASS_E_NOAGGREGATION;
        auto* svc = new TextService();
        HRESULT hr = svc->QueryInterface(riid, ppv);
        svc->Release();
        return hr;
    }
    STDMETHODIMP LockServer(BOOL lock) override {
        if (lock) InterlockedIncrement(&g_locks);
        else InterlockedDecrement(&g_locks);
        return S_OK;
    }
};

static ClassFactory g_factory;

STDAPI DllGetClassObject(REFCLSID clsid, REFIID riid, void** ppv) {
    if (clsid != CLSID_PinyinIME) return CLASS_E_CLASSNOTAVAILABLE;
    return g_factory.QueryInterface(riid, ppv);
}

STDAPI DllCanUnloadNow() {
    return g_locks == 0 ? S_OK : S_FALSE;
}

static HRESULT register_profile(bool enable) {
    ITfInputProcessorProfiles* profiles = nullptr;
    HRESULT hr = CoCreateInstance(CLSID_TF_InputProcessorProfiles, nullptr, CLSCTX_INPROC_SERVER,
                                  IID_ITfInputProcessorProfiles, (void**)&profiles);
    if (FAILED(hr)) return hr;
    if (enable) {
        profiles->Register(CLSID_PinyinIME);
        wchar_t path[MAX_PATH];
        GetModuleFileNameW(g_instance, path, MAX_PATH);
        profiles->AddLanguageProfile(CLSID_PinyinIME, 0x0804, GUID_PinyinIMEProfile,
                                     L"小智", 2, path, (ULONG)wcslen(path), 0);
        profiles->EnableLanguageProfile(CLSID_PinyinIME, 0x0804, GUID_PinyinIMEProfile, TRUE);
    } else {
        profiles->Unregister(CLSID_PinyinIME);
    }
    profiles->Release();
    return S_OK;
}

static HRESULT register_server(bool enable) {
    wchar_t path[MAX_PATH];
    GetModuleFileNameW(g_instance, path, MAX_PATH);
    wchar_t clsid[64];
    StringFromGUID2(CLSID_PinyinIME, clsid, 64);
    wchar_t key[128];
    wsprintfW(key, L"CLSID\\%s", clsid);
    if (!enable) {
        RegDeleteTreeW(HKEY_CLASSES_ROOT, key);
        return S_OK;
    }
    HKEY hkey = nullptr;
    RegCreateKeyExW(HKEY_CLASSES_ROOT, key, 0, nullptr, 0, KEY_WRITE, nullptr, &hkey, nullptr);
    RegSetValueExW(hkey, nullptr, 0, REG_SZ, (BYTE*)L"小智", sizeof(L"小智"));
    RegCloseKey(hkey);
    wchar_t inproc[160];
    wsprintfW(inproc, L"%s\\InprocServer32", key);
    RegCreateKeyExW(HKEY_CLASSES_ROOT, inproc, 0, nullptr, 0, KEY_WRITE, nullptr, &hkey, nullptr);
    RegSetValueExW(hkey, nullptr, 0, REG_SZ, (BYTE*)path, (DWORD)((wcslen(path) + 1) * sizeof(wchar_t)));
    RegSetValueExW(hkey, L"ThreadingModel", 0, REG_SZ, (BYTE*)L"Apartment", sizeof(L"Apartment"));
    RegCloseKey(hkey);
    return S_OK;
}

STDAPI DllRegisterServer() {
    HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    HRESULT a = register_server(true);
    HRESULT b = register_profile(true);
    if (SUCCEEDED(hr)) CoUninitialize();
    return FAILED(a) ? a : b;
}

STDAPI DllUnregisterServer() {
    HRESULT hr = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    register_profile(false);
    register_server(false);
    if (SUCCEEDED(hr)) CoUninitialize();
    return S_OK;
}
