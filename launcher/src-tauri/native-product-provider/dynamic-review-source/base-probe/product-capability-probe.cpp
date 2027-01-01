// Product capability-only probe: no title, frame, queue, scene evaluation or FG.
// The launcher must independently verify the exact local bridge, signed effect and signed model before invocation.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_6.h>
#include <wrl/client.h>
#include <ffx_api.h>
#include <ffx_api_types.h>
#include <dx12/ffx_api_dx12.h>
#include <ffx_upscale.h>
#include <cstdio>
#include <cstdint>
#include <cwchar>
#include <iterator>
#include <string>
#include <filesystem>
#include "policy.hpp"
using Microsoft::WRL::ComPtr;
namespace {
constexpr wchar_t own[]=L"reborn_native_dlss_sr_dx12.dll";
constexpr wchar_t effect[]=L"amd_fidelityfx_upscaler_dx12.dll";
constexpr wchar_t model[]=L"nvngx_dlss.dll";
[[noreturn]] void refuse(const char* why,unsigned code=0) {
    std::fprintf(stderr,"CAPABILITY-PROBE refused %s code=0x%08x\n",why,code);std::fflush(stderr);
    ExitProcess(2);
}
struct Lock {
    HANDLE h=INVALID_HANDLE_VALUE; BY_HANDLE_FILE_INFORMATION i{};
    explicit Lock(const std::wstring& path) {
        h=CreateFileW(path.c_str(),GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,FILE_FLAG_OPEN_REPARSE_POINT,nullptr);
        if(h==INVALID_HANDLE_VALUE||!GetFileInformationByHandle(h,&i) ||
            i.dwFileAttributes&(FILE_ATTRIBUTE_REPARSE_POINT|FILE_ATTRIBUTE_DIRECTORY))refuse("file-lock",GetLastError());
    }
    ~Lock(){if(h!=INVALID_HANDLE_VALUE)CloseHandle(h);}
    Lock(const Lock&)=delete;Lock& operator=(const Lock&)=delete;
};
bool same(const Lock& a,const Lock& b) {
    return a.i.dwVolumeSerialNumber==b.i.dwVolumeSerialNumber && a.i.nFileIndexHigh==b.i.nFileIndexHigh && a.i.nFileIndexLow==b.i.nFileIndexLow;
}
std::wstring module_path(HMODULE m) {
    wchar_t p[32768]{};auto n=GetModuleFileNameW(m,p,static_cast<DWORD>(std::size(p)));
    if(!n||n==std::size(p))refuse("module-path",GetLastError());
    return std::wstring(p,n);
}
bool verbatim(const std::wstring& p){return p.rfind(L"\\\\?\\",0)==0;}
template<typename Fn> Fn symbol(HMODULE m,const char* n) {
    auto p=GetProcAddress(m,n);HMODULE actual{};
    if(!p||!GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS|GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        reinterpret_cast<LPCWSTR>(p),&actual)||m!=actual)refuse("export-owner",GetLastError());
    return reinterpret_cast<Fn>(p);
}
void hr(HRESULT r,const char* why){if(FAILED(r))refuse(why,static_cast<unsigned>(r));}
void budget(IDXGIAdapter1* adapter,const char* phase) {
    ComPtr<IDXGIAdapter3> a;hr(adapter->QueryInterface(IID_PPV_ARGS(&a)),"adapter3");
    DXGI_QUERY_VIDEO_MEMORY_INFO m{};hr(a->QueryVideoMemoryInfo(0,DXGI_MEMORY_SEGMENT_GROUP_LOCAL,&m),"video-budget");
    std::fprintf(stderr,"CAPABILITY-PROBE %s video_usage=%llu budget=%llu\n",phase,
        static_cast<unsigned long long>(m.CurrentUsage),static_cast<unsigned long long>(m.Budget));std::fflush(stderr);
    if(!m.Budget||m.CurrentUsage>m.Budget)refuse("video-budget");
}
}
int wmain(int argc,wchar_t** argv) try {
    if((argc!=4 && argc!=6)||std::wcscmp(argv[1],L"--native-product-capability")!=0)return 64;
    // Legacy invocation is 1440p; explicit typed output dimensions are required
    // for new resolutions. This creates a real context, not title/FG proof.
    const bool v=true;
    reborn::Extent output{2560,1440};
    if(argc==6){
        if(std::wcscmp(argv[4],L"1920")==0 && std::wcscmp(argv[5],L"1080")==0)output={1920,1080};
        else if(std::wcscmp(argv[4],L"2560")==0 && std::wcscmp(argv[5],L"1440")==0)output={2560,1440};
        else if(std::wcscmp(argv[4],L"3840")==0 && std::wcscmp(argv[5],L"2160")==0)output={3840,2160};
        else return 64;
    }
    auto mode=reborn::Mode::refused;
    if(std::wcscmp(argv[2],L"performance")==0)mode=reborn::Mode::performance;
    else if(std::wcscmp(argv[2],L"balanced")==0)mode=reborn::Mode::balanced;
    else if(std::wcscmp(argv[2],L"quality")==0)mode=reborn::Mode::quality;
    else return 64;
    const auto render=reborn::menu_render(output,mode);
    if(reborn::requested(render,output).mode!=mode)return 64;
    const UINT rw=render.w,rh=render.h;
    std::wstring stage=argv[3];if(stage.size()<4||stage[1]!=L':'||stage[2]!=L'\\'||verbatim(stage))return 64;
    if(GetModuleHandleW(own)||GetModuleHandleW(effect)||GetModuleHandleW(model)||GetModuleHandleW(L"amd_fidelityfx_loader_dx12.dll")||
        std::filesystem::exists(std::filesystem::path(module_path(GetModuleHandleW(nullptr))).parent_path()/model))
        refuse("unexpected-existing-provider");
    auto ordinary=stage+L"\\"+own,extended=std::wstring(L"\\\\?\\")+ordinary;
    auto effect_path=stage+L"\\"+effect, effect_extended=std::wstring(L"\\\\?\\")+effect_path;
    auto model_path=stage+L"\\"+model;
    Lock o(ordinary),e(extended),a(effect_path),b(effect_extended),s(model_path);
    if(!same(o,e)||!same(a,b))refuse("alias-not-same-file");
    // Both arms map the exact same AMD effect by verbatim path, as current
    // Native does. Only the OWN bridge's input path is changed.
    HMODULE em=LoadLibraryExW(effect_extended.c_str(),nullptr,LOAD_LIBRARY_SEARCH_SYSTEM32);
    if(!em)refuse("signed-effect-map",GetLastError());
    Lock emfile(module_path(em));if(!same(a,emfile))refuse("effect-owner");
    const auto& input=v?extended:ordinary;
    HMODULE m=LoadLibraryExW(input.c_str(),nullptr,LOAD_LIBRARY_SEARCH_SYSTEM32);
    if(!m)refuse("own-map",GetLastError());
    const auto reported=module_path(m);Lock observed(reported);
    if(!same(o,observed)||verbatim(reported)!=v)refuse("own-file-identity-or-path");
    using Marker=std::uint32_t(*)();
    if(symbol<Marker>(m,"rebornOwnedSrAbiVersion")()!=1u)refuse("own-marker");
    auto create=symbol<PfnFfxCreateContext>(m,"ffxCreateContext");
    auto destroy=symbol<PfnFfxDestroyContext>(m,"ffxDestroyContext");
    auto query=symbol<PfnFfxQuery>(m,"ffxQuery");
    if(GetModuleHandleW(model))refuse("model-loaded-before-SDK");
    ComPtr<IDXGIFactory1> factory;hr(CreateDXGIFactory1(IID_PPV_ARGS(&factory)),"factory");
    ComPtr<IDXGIAdapter1> gpu;DXGI_ADAPTER_DESC1 chosen{};
    for(UINT i=0;;++i){
        ComPtr<IDXGIAdapter1> a;auto r=factory->EnumAdapters1(i,&a);
        if(r==DXGI_ERROR_NOT_FOUND)break;hr(r,"enumerate");
        DXGI_ADAPTER_DESC1 d{};hr(a->GetDesc1(&d),"adapter-desc");
        if(d.VendorId==0x10de&&!(d.Flags&DXGI_ADAPTER_FLAG_SOFTWARE)){
            if(gpu)refuse("ambiguous-NVIDIA-adapter");gpu=a;chosen=d;
        }
    }
    if(!gpu)refuse("real-NVIDIA-adapter-not-found");
    std::fprintf(stderr,"CAPABILITY-PROBE input=%s reported_verbatim=%u wrapper_volume=%08lx wrapper_index=%08lx%08lx effect_volume=%08lx effect_index=%08lx%08lx model_volume=%08lx model_index=%08lx%08lx adapter=%04x:%04x luid=%08lx%08lx\n",
        v?"verbatim":"ordinary",unsigned(verbatim(reported)),o.i.dwVolumeSerialNumber,o.i.nFileIndexHigh,o.i.nFileIndexLow,
        a.i.dwVolumeSerialNumber,a.i.nFileIndexHigh,a.i.nFileIndexLow,s.i.dwVolumeSerialNumber,s.i.nFileIndexHigh,s.i.nFileIndexLow,
        chosen.VendorId,chosen.DeviceId,static_cast<unsigned long>(chosen.AdapterLuid.HighPart),chosen.AdapterLuid.LowPart);std::fflush(stderr);
    budget(gpu.Get(),"before-device");
    ComPtr<ID3D12Device> dev;hr(D3D12CreateDevice(gpu.Get(),D3D_FEATURE_LEVEL_12_0,IID_PPV_ARGS(&dev)),"real-device");
    if(dev->GetNodeCount()!=1)refuse("multi-node-device");
    const auto dl=dev->GetAdapterLuid();if(dl.HighPart!=chosen.AdapterLuid.HighPart||dl.LowPart!=chosen.AdapterLuid.LowPart)refuse("device-adapter-mismatch");
    ffxCreateContextDescUpscaleVersion version{};version.header.type=FFX_API_CREATE_CONTEXT_DESC_TYPE_UPSCALE_VERSION;version.version=reborn::api_version;
    ffxCreateBackendDX12Desc backend{};backend.header.type=FFX_API_CREATE_CONTEXT_DESC_TYPE_BACKEND_DX12;backend.header.pNext=&version.header;backend.device=dev.Get();
    ffxCreateContextDescUpscale desc{};desc.header.type=FFX_API_CREATE_CONTEXT_DESC_TYPE_UPSCALE;desc.header.pNext=&backend.header;
    desc.flags=FFX_UPSCALE_ENABLE_HIGH_DYNAMIC_RANGE|FFX_UPSCALE_ENABLE_DEPTH_INVERTED|FFX_UPSCALE_ENABLE_AUTO_EXPOSURE;
    static_assert((FFX_UPSCALE_ENABLE_HIGH_DYNAMIC_RANGE|FFX_UPSCALE_ENABLE_DEPTH_INVERTED|FFX_UPSCALE_ENABLE_AUTO_EXPOSURE)==0x29);
    desc.maxRenderSize={rw,rh};desc.maxUpscaleSize={output.w,output.h};
    ffxContext ctx=nullptr;const auto rc=create(&ctx,&desc.header,nullptr);
    std::fprintf(stderr,"CAPABILITY-PROBE result=%u context_present=%u flags=0x%x render=%ux%u output=%ux%u no_dispatch=1\n",
        unsigned(rc),unsigned(ctx!=nullptr),desc.flags,unsigned(rw),unsigned(rh),output.w,output.h);std::fflush(stderr);
    if(rc==FFX_API_RETURN_OK && ctx) {
        ffxQueryGetProviderVersion ver{};ver.header.type=FFX_API_QUERY_DESC_TYPE_GET_PROVIDER_VERSION;
        if(query(&ctx,&ver.header)!=FFX_API_RETURN_OK||ver.versionId!=0x5245424F524E5301ull)refuse("exact-provider-query");
        if(auto mm=GetModuleHandleW(model)){Lock lm(module_path(mm));if(!same(s,lm))refuse("SR-model-file-identity");}
        const auto dr=destroy(&ctx,nullptr);
        std::fprintf(stderr,"CAPABILITY-PROBE admitted provider_id=0x5245424f524e5301 destroy=%u handle_cleared=%u no_evaluation=1\n",unsigned(dr),unsigned(ctx==nullptr));std::fflush(stderr);
        if(dr!=FFX_API_RETURN_OK||ctx)refuse("context-retire",dr);
    }else if(rc==FFX_API_RETURN_NO_PROVIDER && !ctx) {
        std::fprintf(stderr,"CAPABILITY-PROBE honest-no-provider no_evaluation=1\n");std::fflush(stderr);
    }else refuse("other-capability-result",rc);
    budget(gpu.Get(),"after-capability");return 0;
}catch(...){refuse("exception");}