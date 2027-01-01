#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <cstdio>
#include <cwchar>
#include <filesystem>
#include <string>
#include "sdk_path_compat.hpp"
using namespace reborn_path;
static bool absent_vendors() {
    return !GetModuleHandleW(L"nvngx_dlss.dll")&&!GetModuleHandleW(L"_nvngx.dll")&&
        !GetModuleHandleW(L"amd_fidelityfx_upscaler_dx12.dll")&&!GetModuleHandleW(L"amd_fidelityfx_loader_dx12.dll");
}
int wmain(int argc,wchar_t** argv) {
    if(argc!=3||!absent_vendors())return 10;
    const std::wstring ordinary=argv[1],missing=argv[2],prefix=L"\\\\?\\";
    const std::wstring extended=prefix+ordinary;
    std::filesystem::path result;bool changed=true;
    if(!sdk_module_path(ordinary,result,changed)||changed||result.native()!=ordinary)return 11;
    if(!sdk_module_path(extended,result,changed)||!changed||result.native()!=ordinary||!same_identity(extended,result,false))return 12;
    if(sdk_module_path(prefix+missing,result,changed)||changed||!result.empty())return 13;
    if(sdk_module_path(L"\\\\?\\UNC\\server\\share\\x.dll",result,changed)||sdk_module_path(L"\\\\?\\GLOBALROOT\\Device\\x.dll",result,changed))return 14;
    if(ordinary_lexical(L"D:\\example\\..\\x.dll")||ordinary_lexical(L"D:\\example\\x.dll.")||
        ordinary_lexical(L"D:\\example\\x.dll ")||ordinary_lexical(L"D:\\example\\\\x.dll")||
        ordinary_lexical(L"D:\\example/x.dll")||ordinary_lexical(L"D:\\example\\x.dll:stream")||
        ordinary_lexical(L"D:\\"+std::wstring(MAX_PATH,L'x'))||ordinary_lexical(L"D:relative\\x.dll"))return 15;
    if(same_identity(ordinary,missing,false))return 16;
    const auto dir=std::filesystem::path(ordinary).parent_path();
    if(same_identity(dir,dir,false)||!same_identity(dir,dir,true))return 17;
    if(sdk_module_path(prefix+ordinary+L".",result,changed)||changed)return 18;
    HMODULE m=LoadLibraryExW(extended.c_str(),nullptr,LOAD_LIBRARY_SEARCH_SYSTEM32);
    if(!m||!absent_vendors())return 19;
    auto f=GetProcAddress(m,"ffxCreateContext");HMODULE owner{};
    if(!f||!GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS|GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        reinterpret_cast<LPCWSTR>(f),&owner)||owner!=m)return 20;
    wchar_t reported[32768]{};auto n=GetModuleFileNameW(owner,reported,static_cast<DWORD>(std::size(reported)));
    if(!n||n==std::size(reported)||!is_verbatim(reported)||!sdk_module_path(reported,result,changed)||
        !changed||result.native()!=ordinary||!absent_vendors())return 21;
    using Marker=unsigned(*)();auto marker=reinterpret_cast<Marker>(GetProcAddress(m,"rebornOwnedSrAbiVersion"));
    if(!marker||marker()!=1u)return 22;
    std::puts("SDK-PATH-COMPAT-FIXTURE actual_mapped_verbatim=1 normalized_ordinary=1 exact_module_parent_model_data_identity=1 ordinary_unchanged=1 missing_stage_refused=1 invalid_lexical_refused=1 wrong_identity_refused=1 vendor_modules_absent=1 marker=1");
    return 0;
}