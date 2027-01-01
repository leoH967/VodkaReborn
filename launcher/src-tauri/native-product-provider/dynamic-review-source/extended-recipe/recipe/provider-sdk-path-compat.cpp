// External SR provider with opt-in private same-owner NR ABI. No compiled binary or SDK is included.
// EngineHook external provider owns title queue retirement before destroy.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <d3d12.h>
#include <wrl/client.h>
#include <ffx_api.h>
#include <ffx_api_types.h>
#include <dx12/ffx_api_dx12.h>
#include <ffx_upscale.h>
#include <nvsdk_ngx.h>
#include <nvsdk_ngx_params.h>
#include <nvsdk_ngx_helpers.h>
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <exception>
#include <iterator>
#include <mutex>
#include <new>
#include <unordered_set>
#include <cstring>
#include <utility>
#include <string_view>
#include "nr_shared_v1.hpp"
#include "policy.hpp"
#include "guide_contract.hpp"
#include "depth_contract.hpp"
#include "sdk_path_compat.hpp"

using Microsoft::WRL::ComPtr;
namespace {
constexpr char project[] = "ce4663d1-62c6-46c3-b34b-d0b37e466317";
constexpr auto ok = FFX_API_RETURN_OK;
constexpr auto invalid = FFX_API_RETURN_ERROR_PARAMETER;
constexpr auto unsupported = FFX_API_RETURN_ERROR_UNKNOWN_DESCTYPE;
constexpr auto absent = FFX_API_RETURN_NO_PROVIDER;
constexpr auto runtime = FFX_API_RETURN_ERROR_RUNTIME_ERROR;
constexpr unsigned accepted_flags = FFX_UPSCALE_ENABLE_HIGH_DYNAMIC_RANGE |
    FFX_UPSCALE_ENABLE_DISPLAY_RESOLUTION_MOTION_VECTORS |
    FFX_UPSCALE_ENABLE_MOTION_VECTORS_JITTER_CANCELLATION |
    FFX_UPSCALE_ENABLE_DEPTH_INVERTED | FFX_UPSCALE_ENABLE_AUTO_EXPOSURE |
    FFX_UPSCALE_ENABLE_DEBUG_CHECKING;
static_assert(sizeof(ffxDispatchDescUpscale) == 0x1B0);
static_assert(sizeof(FfxApiResource) == 0x30);
static_assert(sizeof(ffxCreateContextDescUpscale) == 0x30);
static_assert(FFX_API_CREATE_CONTEXT_DESC_TYPE_BACKEND_DX12 == 2);
// Named SDK enums are mandatory, never numeric coercion/fallback. Header
// support is not actual driver/model admission: query and evaluate must pass.
static_assert(NVSDK_NGX_PerfQuality_Value_UltraQuality == 4);
static_assert(NVSDK_NGX_PerfQuality_Value_DLAA == 5);

struct Context {
    unsigned flags;
    const reborn::Contract contract;
    const NVSDK_NGX_PerfQuality_Value quality;
    bool failed{};
    NVSDK_NGX_Handle* feature{};
    NVSDK_NGX_Parameter* params{};
    bool evaluated{};
    bool guides_reported{};
};
struct NrFeature { NVSDK_NGX_Handle* handle{}; NVSDK_NGX_Parameter* params{}; uint32_t width{},height{}; bool quarantined{}; };
struct Owner {
    std::mutex lock;
    ComPtr<ID3D12Device> device;
    NVSDK_NGX_Parameter* caps{};
    std::unordered_set<Context*> contexts;
    std::filesystem::path directory;
    std::wstring feature_dir, data_dir;
    const wchar_t* search_path{};
    NVSDK_NGX_FeatureCommonInfo info{};
    bool initialized{}, admitted{}, poisoned{}, admission_blocked{};
    // Explicitly bound NR owner is retained across SR preflight/mode changes.
    bool nr_bound{},nr_disabled{},nr_cap_checked{},nr_available{};
    std::filesystem::path nr_model,nr_driver,nr_sr,nr_data;
    std::unordered_set<NrFeature*> nr_features;
};
// Avoid implicit SDK calls/destruction during loader lock/process teardown.
Owner& owner() { static Owner* o = new Owner; return *o; }

void evidence(const char* step, unsigned code) {
    char message[256]{};
    std::snprintf(message, sizeof(message), "REBORN_PUBLIC_DLSS_SR %s code=0x%08x\n", step, code);
    OutputDebugStringA(message);
    // Deliberately no writes to title or SDK paths by this adapter.
    std::fputs(message, stderr); std::fflush(stderr);
}
bool real(NVSDK_NGX_Result r, const char* action) {
    evidence(action, static_cast<unsigned>(r));
    return r == NVSDK_NGX_Result_Success;
}
ffxReturnCode_t poison(Owner& o, const char* reason) {
    o.poisoned = true; evidence(reason, runtime); return runtime;
}
std::filesystem::path module_path(HMODULE module) {
    if (!module) return {};
    wchar_t path[32768]{};
    const auto n = GetModuleFileNameW(module, path, static_cast<DWORD>(std::size(path)));
    if (!n || n == std::size(path)) return {};
    return std::filesystem::path(path);
}
bool stage_paths(Owner& o) {
    HMODULE self{};
    if (!GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                           GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                           reinterpret_cast<LPCWSTR>(&ffxCreateContext), &self)) return false;
    const auto mapped=module_path(self);
    std::filesystem::path sdk_module;bool normalized=false;
    if(!reborn_path::sdk_module_path(mapped,sdk_module,normalized)) {
        evidence("SR-SDK-local-path-identity-refused",absent);return false;
    }
    o.directory = sdk_module.parent_path();
    if(normalized) {
        std::fputs("REBORN_PUBLIC_DLSS_SR sdk-path-normalized mapped_verbatim=1 sdk_verbatim=0 verified_file_ids=4\n",stderr);
        std::fflush(stderr);
    }
    if (o.directory.empty()) return false;
    const auto model = o.directory / L"nvngx_dlss.dll";
    const auto data = o.directory / L"ngx-data";
    std::error_code ec;
    if (!std::filesystem::is_regular_file(model, ec) || ec ||
        !std::filesystem::is_directory(data, ec) || ec) return false;
    const auto app_model = module_path(GetModuleHandleW(nullptr)).parent_path() / L"nvngx_dlss.dll";
    if (std::filesystem::exists(app_model, ec) && !std::filesystem::equivalent(model, app_model, ec)) return false;
    if (ec) return false;
    o.feature_dir = o.directory.wstring();
    o.data_dir = data.wstring();
    o.search_path = o.feature_dir.c_str();
    o.info.PathListInfo = {&o.search_path, 1};
    const bool verbatim = o.feature_dir.rfind(L"\\\\?\\",0)==0;
    const bool data_verbatim = o.data_dir.rfind(L"\\\\?\\",0)==0;
    std::fprintf(stderr,"REBORN_PUBLIC_DLSS_SR sdk-path-form feature_verbatim=%u data_verbatim=%u model_file_verified=1 data_directory_verified=1\n",
        unsigned(verbatim),unsigned(data_verbatim));
    std::fflush(stderr);
    return true;
}
// The selected binary must actually be our isolated stage model. Provenance and
// SHA/signature verification are additionally required by the external runner.
bool selected_model(const Owner& o, bool required) {
    auto module = GetModuleHandleW(L"nvngx_dlss.dll");
    if (!module) return !required;
    auto path = module_path(module);
    std::error_code ec;
    const bool same = !path.empty() && _wcsicmp(path.c_str(), (o.directory / L"nvngx_dlss.dll").c_str()) == 0 &&
        std::filesystem::equivalent(path, o.directory / L"nvngx_dlss.dll", ec) && !ec;
    if (!same) evidence("unexpected-SR-module", runtime);
    return same;
}
bool owns(const Owner& o, ID3D12DeviceChild* child) {
    ComPtr<ID3D12Device> actual;
    return child && SUCCEEDED(child->GetDevice(IID_PPV_ARGS(&actual))) &&
        actual.Get() == o.device.Get();
}
bool nr_selected(const wchar_t*,const std::filesystem::path&,bool);
bool ensure_owner(Owner& o, ID3D12Device* device) {
    if (!device || o.poisoned) return false;
    if (o.initialized) return o.admitted && o.device.Get() == device;
    if (device->GetNodeCount() != 1 || !stage_paths(o) || !selected_model(o, false)) return false;
    if(o.nr_bound && !nr_selected(L"_nvngx.dll",o.nr_driver,false)) o.nr_disabled=true;
    o.device = device;
    if (!real(NVSDK_NGX_D3D12_Init_with_ProjectID(project, NVSDK_NGX_ENGINE_TYPE_CUSTOM,
          "Reborn Native SR 1", o.data_dir.c_str(), device, &o.info, NVSDK_NGX_Version_API),
          "init-project")) { o.poisoned = true; return false; }
    o.initialized = true;
    if(o.nr_bound && !nr_selected(L"_nvngx.dll",o.nr_driver,true)) o.nr_disabled=true;
    if (!real(NVSDK_NGX_D3D12_GetCapabilityParameters(&o.caps), "capability-map") || !o.caps) {
        o.poisoned = true; return false;
    }
    int available = 0, needs_driver = -1, init_result = 0;
    const bool reads_ok =
        real(o.caps->Get(NVSDK_NGX_Parameter_SuperSampling_Available, &available), "SR-available-read") &&
        real(o.caps->Get(NVSDK_NGX_Parameter_SuperSampling_NeedsUpdatedDriver, &needs_driver), "SR-driver-read") &&
        real(o.caps->Get(NVSDK_NGX_Parameter_SuperSampling_FeatureInitResult, &init_result), "SR-init-read");
    std::fprintf(stderr,"REBORN_PUBLIC_DLSS_SR capability-values reads_ok=%u available=%d needs_driver=%d init_result=0x%08x expected_success=0x%08x\n",
        unsigned(reads_ok),available,needs_driver,unsigned(init_result),unsigned(NVSDK_NGX_Result_Success));
    std::fflush(stderr);
    if (!reads_ok || available != 1 || needs_driver != 0 || init_result != NVSDK_NGX_Result_Success) {
        evidence("SR-capability-refused", absent); o.poisoned = true; return false;
    }
    if (!selected_model(o,false)) { o.poisoned=true; return false; }
    o.admitted = true;
    evidence("SR-capability-admitted-evaluation-pending", 1);
    return true;
}
// Explicit private probe-only route. Absent env retains exact old P/B/Q
// behavior. Unrecognized/empty/oversized values fail closed. This is not an
// entitlement or approval pin; only an independently authenticated private
// launcher/guard/probe may ever set it. No arbitrary live scale or NR pairing.
bool extended_startup_probe(reborn::Mode& selected) {
    struct Selection { reborn::Mode mode; bool valid; };
    // One process-start selection, latched on the first actual provider
    // context request; environment mutation later cannot switch a live mode.
    static const Selection startup=[] {
        wchar_t value[32]{};
        SetLastError(ERROR_SUCCESS);
        const DWORD n=GetEnvironmentVariableW(L"REBORN_NATIVE_SR_EXTENDED_PROBE",
            value,static_cast<DWORD>(std::size(value)));
        if(n==0) return Selection{reborn::Mode::refused,GetLastError()==ERROR_ENVVAR_NOT_FOUND};
        if(n>=std::size(value)) return Selection{reborn::Mode::refused,false};
        const auto mode=reborn::extended_probe_mode(std::wstring_view(value,n));
        return Selection{mode,reborn::extended_mode(mode)};
    }();
    selected=startup.mode;
    return startup.valid;
}
// SDK quality enum comes from the exact menu request, never from approximate
// render size or the support range of a different mode.
const char* mode_name(reborn::Mode m) {
    switch(m) {
        case reborn::Mode::performance: return "Performance";
        case reborn::Mode::balanced: return "Balanced";
        case reborn::Mode::quality: return "Quality";
        case reborn::Mode::ultra_quality: return "UltraQuality";
        case reborn::Mode::dlaa: return "DLAA";
        case reborn::Mode::quality_custom_77: return "QualityCustom77";
        default: return "Unsupported";
    }
}
NVSDK_NGX_PerfQuality_Value quality_for(reborn::Mode m) {
    // Call only after requested() admitted exact legacy or explicit probe mode.
    switch(m) {
        case reborn::Mode::performance: return NVSDK_NGX_PerfQuality_Value_MaxPerf;
        case reborn::Mode::balanced: return NVSDK_NGX_PerfQuality_Value_Balanced;
        case reborn::Mode::quality: return NVSDK_NGX_PerfQuality_Value_MaxQuality;
        case reborn::Mode::ultra_quality: return NVSDK_NGX_PerfQuality_Value_UltraQuality;
        case reborn::Mode::dlaa: return NVSDK_NGX_PerfQuality_Value_DLAA;
        // Explicitly different user/probe choice. This can only be advertised
        // as DLSS Quality at custom 77%, never as genuine UltraQuality.
        case reborn::Mode::quality_custom_77: return NVSDK_NGX_PerfQuality_Value_MaxQuality;
        default: std::terminate(); // impossible for a validated contract; no fallback
    }
}
bool check_settings(Owner& o,const reborn::Contract& c,NVSDK_NGX_PerfQuality_Value quality) {
    if(o.admission_blocked || !selected_model(o,false)) return false;
    // GetCapabilityParameters allocates a new independent SDK map. Avoid
    // accidentally reusing the optimum/bounds left by the last mode.
    NVSDK_NGX_Parameter* fresh{};
    const auto got=NVSDK_NGX_D3D12_GetCapabilityParameters(&fresh);
    if (!real(got,"mode-capability-map") || !fresh) {
        if(fresh) o.admission_blocked=true; // ambiguous output; do not guess ownership
        return false;
    }
    if(fresh==o.caps || std::any_of(o.contexts.begin(),o.contexts.end(),
            [fresh](const Context* old){return old->params==fresh;}) ||
       std::any_of(o.nr_features.begin(),o.nr_features.end(),[fresh](const NrFeature* f){return f->params==fresh;})) {
        o.admission_blocked=true; evidence("mode-capability-map-aliased",runtime); return false;
    }
    reborn::OptimalSettings settings{};
    auto& opt=settings.optimal; auto& hi=settings.maximum; auto& lo=settings.minimum;
    float sharpness{};
    const bool queried=real(NGX_DLSS_GET_OPTIMAL_SETTINGS(fresh,c.output.w,c.output.h,
        quality,&opt.w,&opt.h,&hi.w,&hi.h,&lo.w,&lo.h,&sharpness),"SR-mode-optimal-settings");
    // The official helper defaults missing bounds to optimum and does not
    // propagate individual Get errors. Require explicit reads of both
    // optimum axes; range is authoritative only when all four reads succeed.
    auto read=[fresh](const char* key,unsigned& v) {
        v=0;
        return fresh->Get(key,&v)==NVSDK_NGX_Result_Success && v!=0;
    };
    reborn::Extent exact{}, min{}, max{};
    const bool exact_ok=queried && read(NVSDK_NGX_Parameter_OutWidth,exact.w) &&
        read(NVSDK_NGX_Parameter_OutHeight,exact.h) && exact==opt;
    const bool have_range=exact_ok &&
        read(NVSDK_NGX_Parameter_DLSS_Get_Dynamic_Min_Render_Width,min.w) &&
        read(NVSDK_NGX_Parameter_DLSS_Get_Dynamic_Min_Render_Height,min.h) &&
        read(NVSDK_NGX_Parameter_DLSS_Get_Dynamic_Max_Render_Width,max.w) &&
        read(NVSDK_NGX_Parameter_DLSS_Get_Dynamic_Max_Render_Height,max.h);
    const bool range_consistent=!have_range || (min==lo && max==hi);
    settings.have_reported_bounds=have_range;
    settings.minimum=min; settings.maximum=max;
    const bool support=exact_ok && range_consistent && reborn::admitted(c,settings)
        && selected_model(o,false);
    std::fprintf(stderr,"REBORN_PUBLIC_DLSS_SR mode-settings mode=%s enum=%u render=%ux%u output=%ux%u "
        "optimal=%ux%u min=%ux%u max=%ux%u bounds_verified=%u admitted=%u\n",
        mode_name(c.mode),unsigned(quality),c.render.w,c.render.h,c.output.w,c.output.h,
        opt.w,opt.h,lo.w,lo.h,hi.w,hi.h,unsigned(have_range),unsigned(support));
    std::fflush(stderr);
    if(!real(NVSDK_NGX_D3D12_DestroyParameters(fresh),"destroy-mode-capability-map")) {
        // This fresh query never recorded GPU work or touched an old feature.
        // Refuse further new admission attempts; an existing context can still
        // dispatch and retire under its own proven lifetime.
        o.admission_blocked=true; return false;
    }
    return support;
}
Context* context(Owner& o, ffxContext* value) {
    if (!value || !*value) return nullptr;
    auto* c = static_cast<Context*>(*value);
    return o.contexts.count(c) ? c : nullptr;
}
enum class Guide { color, depth, motion, exposure, output };
bool format_ok(DXGI_FORMAT f, Guide g) {
    switch(g) {
        case Guide::color: case Guide::output:
            return f == DXGI_FORMAT_R16G16B16A16_FLOAT || f == DXGI_FORMAT_R11G11B10_FLOAT;
        case Guide::depth: case Guide::exposure:
            return f == DXGI_FORMAT_R32_FLOAT || f == DXGI_FORMAT_R16_FLOAT;
        case Guide::motion:
            return f == DXGI_FORMAT_R16G16_FLOAT || f == DXGI_FORMAT_R32G32_FLOAT;
    }
    return false;
}
const char* guide_name(Guide g) {
    switch(g) {
        case Guide::color: return "color";
        case Guide::depth: return "depth";
        case Guide::motion: return "motion";
        case Guide::exposure: return "exposure";
        case Guide::output: return "output";
    }
    return "unknown";
}
ID3D12Resource* guide(Owner& o, const FfxApiResource& input, Guide g, unsigned w, unsigned h, bool first) {
    reborn::GuideChecks checks{};
    checks.present = input.resource != nullptr;
    checks.type = input.description.type == FFX_API_RESOURCE_TYPE_TEXTURE2D;
    auto* resource = checks.present && checks.type ? static_cast<ID3D12Resource*>(input.resource) : nullptr;
    checks.owned = resource && owns(o, resource);
    D3D12_RESOURCE_DESC native{};
    uint32_t mapped = 0;
    if (checks.owned) {
        native = resource->GetDesc();
        mapped = ffxApiGetSurfaceFormatDX12(native.Format);
        checks.native_shape_ok = native.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D &&
            native.Width == w && native.Height == h && native.DepthOrArraySize == 1 &&
            native.MipLevels == 1 && native.SampleDesc.Count == 1;
        checks.declared_shape_ok = input.description.width == w && input.description.height == h &&
            input.description.depth == 1 &&
            (input.description.mipCount == 1 || input.description.mipCount == 0);
        const bool direct_depth = reborn::direct_d32s8_depth(g == Guide::depth,native,input);
        checks.native_format_ok = format_ok(native.Format, g) || direct_depth;
        if (direct_depth && first) evidence("direct-D32S8-guide-evaluation-pending",1);
        checks.format_mapping_ok = input.description.format == mapped;
        if (g == Guide::output) {
            checks.output_uav_ok = (native.Flags & D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS) != 0;
            checks.state_ok = input.state == FFX_API_RESOURCE_STATE_UNORDERED_ACCESS;
        } else {
            checks.input_srv_ok = (native.Flags & D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE) == 0;
            checks.state_ok = input.state == FFX_API_RESOURCE_STATE_COMPUTE_READ ||
                input.state == FFX_API_RESOURCE_STATE_PIXEL_COMPUTE_READ ||
                input.state == FFX_API_RESOURCE_STATE_GENERIC_READ;
        }
    }
    const auto mask = reborn::guide_rejection(checks);
    if (first || mask) {
        // All fields are metadata already supplied to/queried by the validator.
        // No pointer, path, resource content, ownership override or mutation.
        std::fprintf(stderr,
            "REBORN_PUBLIC_DLSS_SR guide-meta name=%s present=%u owned=%u expected=%ux%u "
            "ffx_type=%u ffx_format=%u ffx_extent=%ux%ux%u ffx_mips=%u ffx_state=0x%x ffx_flags=0x%x ffx_usage=0x%x "
            "native_valid=%u native_dimension=%u native_format=%u native_extent=%llux%ux%u native_mips=%u native_samples=%u native_quality=%u native_flags=0x%x mapped_ffx=%u reject_mask=0x%08x\n",
            guide_name(g), unsigned(checks.present), unsigned(checks.owned), w, h,
            unsigned(input.description.type), unsigned(input.description.format),
            unsigned(input.description.width), unsigned(input.description.height), unsigned(input.description.depth),
            unsigned(input.description.mipCount), unsigned(input.state), unsigned(input.description.flags), unsigned(input.description.usage),
            unsigned(checks.owned), unsigned(native.Dimension), unsigned(native.Format),
            static_cast<unsigned long long>(native.Width), unsigned(native.Height), unsigned(native.DepthOrArraySize),
            unsigned(native.MipLevels), unsigned(native.SampleDesc.Count), unsigned(native.SampleDesc.Quality),
            unsigned(native.Flags), unsigned(mapped), unsigned(mask));
        std::fflush(stderr);
    }
    return mask ? nullptr : resource;
}

// Same-owner alternate feature 18: actual Legends NGX parameter vocabulary
// (EngineHook-Legends 778b5e400960f01acfe11670b281908a44bac925,
// crates/enginehook-d3d12/src/upscale/dlss/nr.rs, GPL-3.0-or-later).
// Host owns immutable signed-file pins, actual queue retirement, and state barriers.
// No additional Init, no entitlement override, no model distribution.
// Rust's canonical pin may use the Win32 verbatim spelling while
// GetModuleFileNameW returns a normal DOS/UNC path. Canonicalize both, normalize
// only the two known equivalent namespace spellings, then require identical
// resolved names AND real filesystem object equivalence (hard-link aliases
// with different canonical names are still refused).
std::wstring nr_canonical_spelling(const std::filesystem::path& p) {
    auto name=p.native();
    constexpr wchar_t unc_prefix[]=L"\\\\?\\UNC\\";
    constexpr wchar_t dos_prefix[]=L"\\\\?\\";
    if(name.size()>=8 && _wcsnicmp(name.c_str(),unc_prefix,8)==0)
        return L"\\\\"+name.substr(8);
    if(name.size()>=7 && _wcsnicmp(name.c_str(),dos_prefix,4)==0 &&
       ((name[4]>=L'A' && name[4]<=L'Z') || (name[4]>=L'a' && name[4]<=L'z')) &&
       name[5]==L':' && name[6]==L'\\')
        return name.substr(4);
    return name;
}
bool exact_path(const std::filesystem::path& a,const std::filesystem::path& b) {
    if(a.empty() || b.empty() || !a.is_absolute() || !b.is_absolute()) return false;
    std::error_code ec;
    const auto ca=std::filesystem::canonical(a,ec);
    if(ec || ca.empty()) return false;
    const auto cb=std::filesystem::canonical(b,ec);
    if(ec || cb.empty()) return false;
    const auto na=nr_canonical_spelling(ca), nb=nr_canonical_spelling(cb);
    return !na.empty() && !nb.empty() && _wcsicmp(na.c_str(),nb.c_str())==0 &&
        std::filesystem::equivalent(a,b,ec) && !ec;
}
bool nr_selected(const wchar_t* name,const std::filesystem::path& path,bool required) {
    const auto mod=GetModuleHandleW(name);
    return mod ? exact_path(module_path(mod),path) : !required;
}
bool nr_ambiguity(const std::filesystem::path& expected,const std::filesystem::path& other) {
    std::error_code ec;
    bool exists=std::filesystem::exists(other,ec);
    return !ec && (!exists || exact_path(expected,other));
}
bool nr_bound_paths(const Owner& o,bool loaded_nr,bool loaded_driver) {
    return o.nr_bound && exact_path(o.nr_sr,o.directory/L"nvngx_dlss.dll") &&
        exact_path(o.nr_model,o.directory/L"nvngx_dlssnr.dll") &&
        exact_path(o.nr_data,o.directory/L"ngx-data") &&
        nr_selected(L"nvngx_dlss.dll",o.nr_sr,false) &&
        nr_selected(L"nvngx_dlssnr.dll",o.nr_model,loaded_nr) &&
        nr_selected(L"_nvngx.dll",o.nr_driver,loaded_driver);
}
bool nr_bind(Owner& o,const RebornNrBindV1& q) {
    if(q.size!=sizeof(q) || q.version!=REBORN_NR_VERSION || o.initialized ||
       o.nr_bound || !o.contexts.empty() || !q.project || strcmp(q.project,project)!=0 ||
       !q.model || !q.driver || !q.sr || !q.data) return false;
    Owner stage; // isolated discovery: invalid bind cannot modify real SR state
    if(!stage_paths(stage)) return false;
    std::filesystem::path model(q.model), driver(q.driver), sr(q.sr), data(q.data);
    if (!model.is_absolute() || !driver.is_absolute() || !sr.is_absolute() || !data.is_absolute() ||
        !exact_path(model,stage.directory/L"nvngx_dlssnr.dll") ||
        !exact_path(sr,stage.directory/L"nvngx_dlss.dll") ||
        !exact_path(data,stage.directory/L"ngx-data") ||
        _wcsicmp(driver.filename().c_str(),L"_nvngx.dll")!=0) return false;
    std::error_code ec;
    if (!std::filesystem::is_regular_file(driver,ec) || ec ||
        !std::filesystem::is_regular_file(model,ec) || ec ||
        !std::filesystem::is_directory(data,ec) || ec) return false;
    const auto app=module_path(GetModuleHandleW(nullptr)).parent_path();
    const auto cwd=std::filesystem::current_path(ec);
    if (ec || app.empty() || !nr_ambiguity(model,app/L"nvngx_dlssnr.dll") ||
        !nr_ambiguity(model,cwd/L"nvngx_dlssnr.dll") ||
        !nr_ambiguity(sr,app/L"nvngx_dlss.dll") ||
        !nr_ambiguity(sr,cwd/L"nvngx_dlss.dll") ||
        !nr_ambiguity(driver,app/L"_nvngx.dll") ||
        !nr_ambiguity(driver,cwd/L"_nvngx.dll") ||
        !nr_ambiguity(driver,stage.directory/L"_nvngx.dll") ||
        !nr_selected(L"nvngx_dlssnr.dll",model,false) ||
        !nr_selected(L"nvngx_dlss.dll",sr,false) ||
        !nr_selected(L"_nvngx.dll",driver,false)) return false;
    o.nr_model=std::move(model); o.nr_driver=std::move(driver); o.nr_sr=std::move(sr); o.nr_data=std::move(data);
    o.nr_bound=true;
    evidence("NR-bound-existing-owner-awaiting-real-SR",1);
    return true;
}
bool nr_context_admitted(Owner& o) {
    return o.admitted && !o.poisoned && !o.nr_disabled &&
        nr_bound_paths(o,false,true) && selected_model(o,true) &&
        std::any_of(o.contexts.begin(),o.contexts.end(),[](const Context* c){
            return c->evaluated && !c->failed && c->feature;
        });
}
bool nr_available(Owner& o) {
    if(!nr_context_admitted(o)) return false;
    if(o.nr_cap_checked) return o.nr_available;
    o.nr_cap_checked=true;
    NVSDK_NGX_Parameter* caps{};
    const auto queried=NVSDK_NGX_D3D12_GetCapabilityParameters(&caps);
    if(!real(queried,"NR-capability-map") || !caps) return false;
    if(caps==o.caps || std::any_of(o.contexts.begin(),o.contexts.end(),
         [caps](const Context* c){return c->params==caps;}) ||
       std::any_of(o.nr_features.begin(),o.nr_features.end(),[caps](const NrFeature* f){return f->params==caps;})) { o.nr_disabled=true; return false; }
    int available=0,needs=-1,init=0;
    bool supported=real(caps->Get("DLSSNR.Available",&available),"NR-available") &&
        real(caps->Get("DLSSNR.NeedsUpdatedDriver",&needs),"NR-driver") &&
        real(caps->Get("DLSSNR.FeatureInitResult",&init),"NR-init") &&
        available==1 && needs==0 && init==NVSDK_NGX_Result_Success;
    if(!real(NVSDK_NGX_D3D12_DestroyParameters(caps),"NR-destroy-capability")) {
        o.nr_disabled=true; return false;
    }
    return o.nr_available=supported && nr_bound_paths(o,false,true);
}
bool nr_list(Owner& o,ID3D12GraphicsCommandList* list) {
    return owns(o,list) && list->GetType()==D3D12_COMMAND_LIST_TYPE_DIRECT;
}
bool nr_resource(Owner& o,ID3D12Resource* r,uint32_t w,uint32_t h,DXGI_FORMAT f,bool write) {
    if(!owns(o,r)) return false;
    const auto d=r->GetDesc();
    return d.Dimension==D3D12_RESOURCE_DIMENSION_TEXTURE2D && d.Width==w && d.Height==h &&
       d.DepthOrArraySize==1 && d.MipLevels==1 && d.SampleDesc.Count==1 && d.Format==f &&
       !(d.Flags & D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE) &&
       (!write || (d.Flags&D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS));
}
uint32_t nr_create(const NrCreate* q,void** out) try {
    if(!q || !out || *out || q->size!=sizeof(*q) || q->version!=1 || q->reserved ||
       !q->width || !q->height || q->preset>3 || q->width>16384 || q->height>16384)
        return REBORN_NR_REFUSED;
    auto& o=owner(); std::lock_guard hold(o.lock);
    if(!nr_available(o) || q->device!=o.device.Get() || !nr_list(o,q->list)) return REBORN_NR_REFUSED;
    auto* f=new(std::nothrow) NrFeature{};
    if(!f) return REBORN_NR_REFUSED;
    // Register before SDK recording, so every uncertain pointer remains owned.
    try { o.nr_features.insert(f); } catch(...) { delete f; return REBORN_NR_REFUSED; }
    f->width=q->width; f->height=q->height;
    const auto allocated=NVSDK_NGX_D3D12_AllocateParameters(&f->params);
    if(!real(allocated,"NR-allocate") || !f->params) {
        if(f->params) { f->quarantined=true; o.nr_disabled=true; *out=f; return REBORN_NR_UNCERTAIN; }
        o.nr_features.erase(f); delete f; return REBORN_NR_REFUSED;
    }
    if(f->params==o.caps || std::any_of(o.contexts.begin(),o.contexts.end(),
          [f](const Context* c){return c->params==f->params;}) ||
       std::any_of(o.nr_features.begin(),o.nr_features.end(),
          [f](const NrFeature* other){return other!=f && other->params==f->params;})) {
        f->quarantined=true; o.nr_disabled=true; *out=f; return REBORN_NR_UNCERTAIN;
    }
    auto* map=f->params;
    map->Set("CreationNodeMask",1u); map->Set("VisibilityNodeMask",1u);
    for(const char* key:{"Width","OutWidth","DLSSNR.Width","DLSSNR.InputWidth","DLSSNR.OutputWidth","DLSSNR.Output.Width"}) map->Set(key,q->width);
    for(const char* key:{"Height","OutHeight","DLSSNR.Height","DLSSNR.InputHeight","DLSSNR.OutputHeight","DLSSNR.Output.Height"}) map->Set(key,q->height);
    map->Set("DLSSNR.Upscaling",0u); map->Set("DLSSNR.Hint.Render.Preset",q->preset);
    map->Set("DLSSNR.Scale",1.f); map->Set("DLSSNR.ScalingRatio",1.f);
    *out=f; // from here failure could record work; only quarantine until process exit.
    if(!real(NVSDK_NGX_D3D12_CreateFeature(q->list,static_cast<NVSDK_NGX_Feature>(18),map,&f->handle),"NR-create") ||
        !f->handle || !nr_bound_paths(o,true,true)) {
        f->quarantined=true; o.nr_disabled=true; return REBORN_NR_UNCERTAIN;
    }
    return REBORN_NR_OK;
} catch(...) { auto& o=owner(); std::lock_guard hold(o.lock); o.nr_disabled=true; return REBORN_NR_UNCERTAIN; }
void nr_tex(NVSDK_NGX_Parameter* p,const char* name,ID3D12Resource* r,uint32_t w,uint32_t h) {
    char key[128]{};
    std::snprintf(key,sizeof(key),"DLSSNR.%s",name); p->Set(key,r);
    for(const auto& x: {std::pair<const char*,uint32_t>{"SubrectBaseX",0u},{"SubrectBaseY",0u},
                        {"SubrectWidth",w},{"SubrectHeight",h}}) {
        std::snprintf(key,sizeof(key),"DLSSNR.%s%s",name,x.first); p->Set(key,x.second);
    }
}
bool nr_bounded(float v) { return std::isfinite(v) && v>=0.f && v<=1.f; }
uint32_t nr_evaluate(void* value,const NrEval* q) try {
    if(!q || q->size!=sizeof(*q) || q->version!=1 || q->reset>1 || q->inverted>1 ||
       q->auto_mask>1 || q->style>3 || !q->render_width || !q->render_height ||
       !(q->mv_scale_x>0.f) || !(q->mv_scale_y>0.f) ||
       !std::isfinite(q->mv_scale_x) || !std::isfinite(q->mv_scale_y) ||
       !nr_bounded(q->intensity) || !nr_bounded(q->local_tone) ||
       !nr_bounded(q->local_structure) || !(q->skin_structure==-1.f || nr_bounded(q->skin_structure)))
        return REBORN_NR_REFUSED;
    auto& o=owner(); std::lock_guard hold(o.lock);
    auto* f=static_cast<NrFeature*>(value);
    if(!f || !o.nr_features.count(f) || f->quarantined || !f->handle ||
       !nr_available(o) || !nr_bound_paths(o,true,true) || !nr_list(o,q->list) ||
       f->width!=q->width || f->height!=q->height ||
       !nr_resource(o,q->shown,q->width,q->height,DXGI_FORMAT_R8G8B8A8_UNORM,false) ||
       !nr_resource(o,q->given,q->width,q->height,DXGI_FORMAT_R8G8B8A8_UNORM,true) ||
       !nr_resource(o,q->depth,q->render_width,q->render_height,DXGI_FORMAT_R32_FLOAT,false) ||
       !nr_resource(o,q->motion,q->render_width,q->render_height,DXGI_FORMAT_R16G16_FLOAT,false) ||
       q->shown==q->given || q->shown==q->depth || q->shown==q->motion ||
       q->given==q->depth || q->given==q->motion || q->depth==q->motion)
        return REBORN_NR_REFUSED;
    auto* p=f->params;
    nr_tex(p,"Backbuffer",q->shown,q->width,q->height); nr_tex(p,"Color",q->shown,q->width,q->height);
    nr_tex(p,"Output",q->given,q->width,q->height); nr_tex(p,"Depth",q->depth,q->render_width,q->render_height);
    nr_tex(p,"MVec",q->motion,q->render_width,q->render_height);
    p->Set("DLSSNR.MVecScaleX",q->mv_scale_x); p->Set("DLSSNR.MVecScaleY",q->mv_scale_y);
    p->Set("DLSSNR.ScalingRatio",float(q->width)/float(q->render_width));
    p->Set("DLSSNR.Intensity",q->intensity); p->Set("DLSSNR.LocalToneStrength",q->local_tone);
    p->Set("DLSSNR.LocalStructureStrength",q->local_structure); p->Set("DLSSNR.SkinStructureStrength",q->skin_structure);
    p->Set("DLSSNR.Enabled",1u); p->Set("DLSSNR.Reset",q->reset);
    p->Set("DLSSNR.DepthInverted",q->inverted); p->Set("DLSSNR.Style",q->style);
    p->Set("DLSSNR.UseAutoMask",q->auto_mask); p->Set("DLSSNR.UICorrection",0u);
    if(!real(NVSDK_NGX_D3D12_EvaluateFeature(q->list,f->handle,p,nullptr),"NR-eval") ||
        !nr_bound_paths(o,true,true)) {
        f->quarantined=true; o.nr_disabled=true; return REBORN_NR_UNCERTAIN;
    }
    return REBORN_NR_OK;
} catch(...) { auto& o=owner(); std::lock_guard hold(o.lock); o.nr_disabled=true; return REBORN_NR_UNCERTAIN; }
uint32_t nr_release(void* value) try {
    auto& o=owner(); std::lock_guard hold(o.lock);
    auto* f=static_cast<NrFeature*>(value);
    // Host must prove all lists retired; provider cannot infer a GPU fence.
    if(!f || !o.nr_features.count(f) || f->quarantined || o.poisoned || o.nr_disabled) return REBORN_NR_REFUSED;
    if(f->handle && !real(NVSDK_NGX_D3D12_ReleaseFeature(f->handle),"NR-release")) {
        f->quarantined=true; o.nr_disabled=true; return REBORN_NR_UNCERTAIN;
    }
    f->handle=nullptr;
    if(f->params && !real(NVSDK_NGX_D3D12_DestroyParameters(f->params),"NR-destroy-map")) {
        f->quarantined=true; o.nr_disabled=true; return REBORN_NR_UNCERTAIN;
    }
    o.nr_features.erase(f); delete f;
    return REBORN_NR_OK;
} catch(...) { auto& o=owner(); std::lock_guard hold(o.lock); o.nr_disabled=true; return REBORN_NR_UNCERTAIN; }

bool shutdown(Owner& o) {
    if(o.nr_bound) return true; // never tear down this same owner under bound NR
    if (o.caps && !real(NVSDK_NGX_D3D12_DestroyParameters(o.caps), "destroy-capability-map")) return false;
    o.caps = nullptr;
    if (!real(NVSDK_NGX_D3D12_Shutdown1(o.device.Get()), "shutdown-owner")) return false;
    o.device.Reset(); o.initialized = false; o.admitted = false;
    return true;
}
}

extern "C" ffxReturnCode_t ffxCreateContext(ffxContext* value, ffxCreateContextDescHeader* desc,
                                             const ffxAllocationCallbacks* cb) try {
    if (!value || *value || !desc || cb || desc->type != FFX_API_CREATE_CONTEXT_DESC_TYPE_UPSCALE) return invalid;
    auto& d = *reinterpret_cast<ffxCreateContextDescUpscale*>(desc);
    reborn::Mode extended{};
    if(!extended_startup_probe(extended)) {
        evidence("SR-extended-startup-probe-selection-refused",unsupported); return unsupported;
    }
    const auto contract=reborn::requested({d.maxRenderSize.width,d.maxRenderSize.height},
        {d.maxUpscaleSize.width,d.maxUpscaleSize.height},extended);
    if(contract.mode==reborn::Mode::refused || !reborn::phase_count(contract)) {
        evidence("SR-menu-dimensions-unsupported",unsupported); return unsupported;
    }
    if ((d.flags & ~accepted_flags) || !(d.flags & FFX_UPSCALE_ENABLE_HIGH_DYNAMIC_RANGE) ||
        (d.flags & FFX_UPSCALE_ENABLE_DEBUG_CHECKING) || d.fpMessage) return unsupported;
    auto* b = d.header.pNext;
    if (!b || b->type != FFX_API_CREATE_CONTEXT_DESC_TYPE_BACKEND_DX12) return unsupported;
    auto& backend = *reinterpret_cast<ffxCreateBackendDX12Desc*>(b);
    auto* v = b->pNext;
    if (!v || v->type != FFX_API_CREATE_CONTEXT_DESC_TYPE_UPSCALE_VERSION || v->pNext ||
        reinterpret_cast<ffxCreateContextDescUpscaleVersion*>(v)->version != reborn::api_version)
        return unsupported;
    auto& o = owner(); std::lock_guard hold(o.lock);
    if(reborn::extended_mode(contract.mode) && (o.nr_bound || !o.nr_features.empty())) {
        evidence("SR-extended-probe-NR-conflict",unsupported); return unsupported;
    }
    if (!ensure_owner(o, backend.device) || o.admission_blocked) return absent;
    const auto quality=quality_for(contract.mode);
    // This is the host's preflight path too. On a normal refusal, publish
    // no handle, never poison or replace the already-running context.
    if(!check_settings(o,contract,quality)) {
        evidence("SR-mode-settings-refused",absent);
        if(o.contexts.empty() && !o.admission_blocked && !shutdown(o))
            return poison(o,"shutdown-after-refused-settings");
        return absent;
    }
    auto* c = new(std::nothrow) Context{d.flags,contract,quality};
    if(!c) {
        if(o.contexts.empty() && !shutdown(o)) return poison(o,"shutdown-after-context-memory");
        return FFX_API_RETURN_ERROR_MEMORY;
    }
    try { o.contexts.insert(c); } catch (...) {
        delete c;
        if(o.contexts.empty() && !shutdown(o)) return poison(o,"shutdown-after-context-insert");
        return FFX_API_RETURN_ERROR_MEMORY;
    }
    *value = c;
    // Capability/settings admitted, not yet an actual GPU feature or output.
    evidence("mode-context-admitted-evaluation-pending",1);
    return ok;
} catch (...) { return FFX_API_RETURN_ERROR_MEMORY; }

extern "C" ffxReturnCode_t ffxDispatch(ffxContext* value, const ffxDispatchDescHeader* desc) try {
    if (!desc || desc->pNext || desc->type != FFX_API_DISPATCH_DESC_TYPE_UPSCALE) return unsupported;
    auto& o = owner(); std::lock_guard hold(o.lock);
    auto* c = context(o,value);
    if (!c || !o.admitted || o.poisoned || c->failed) return runtime;
    const auto rw=c->contract.render.w, rh=c->contract.render.h;
    const auto ow=c->contract.output.w, oh=c->contract.output.h;
    auto& d = *reinterpret_cast<const ffxDispatchDescUpscale*>(desc);
    auto* list = static_cast<ID3D12GraphicsCommandList*>(d.commandList);
    if (!owns(o,list) || list->GetType() != D3D12_COMMAND_LIST_TYPE_DIRECT ||
        !reborn::dispatch_matches(c->contract,{d.renderSize.width,d.renderSize.height},
            {d.upscaleSize.width,d.upscaleSize.height}) ||
        d.flags || d.enableSharpening || d.reactive.resource || d.transparencyAndComposition.resource ||
        !reborn::frame_values(d.jitterOffset.x,d.jitterOffset.y,d.motionVectorScale.x,d.motionVectorScale.y,
                              d.preExposure,d.frameTimeDelta)) {
        c->failed=true; evidence("frame-contract-refused",runtime); return runtime;
    }
    const bool full_mv = c->flags & FFX_UPSCALE_ENABLE_DISPLAY_RESOLUTION_MOTION_VECTORS;
    const bool first = !c->guides_reported;
    auto* color = guide(o,d.color,Guide::color,rw,rh,first);
    auto* depth = guide(o,d.depth,Guide::depth,rw,rh,first);
    auto* motion = guide(o,d.motionVectors,Guide::motion,full_mv?ow:rw,full_mv?oh:rh,first);
    auto* out = guide(o,d.output,Guide::output,ow,oh,first);
    auto* exposure = d.exposure.resource ? guide(o,d.exposure,Guide::exposure,1,1,first) : nullptr;
    c->guides_reported = true;
    if (first || !color || !depth || !motion || !out || (d.exposure.resource && !exposure)) {
        std::fprintf(stderr,
            "REBORN_PUBLIC_DLSS_SR guide-group flags=0x%x auto_exposure=%u full_mv=%u exposure_present=%u exposure_valid=%u color_valid=%u depth_valid=%u motion_valid=%u output_valid=%u output_alias=%u\n",
            c->flags, unsigned(bool(c->flags & FFX_UPSCALE_ENABLE_AUTO_EXPOSURE)), unsigned(full_mv),
            unsigned(d.exposure.resource != nullptr), unsigned(exposure != nullptr),
            unsigned(color != nullptr), unsigned(depth != nullptr), unsigned(motion != nullptr), unsigned(out != nullptr),
            unsigned(out && (color == out || depth == out || motion == out || exposure == out)));
        std::fflush(stderr);
    }
    if (!color || !depth || !motion || !out || (d.exposure.resource && !exposure) ||
        (!exposure && !(c->flags & FFX_UPSCALE_ENABLE_AUTO_EXPOSURE)) ||
        (exposure && (c->flags & FFX_UPSCALE_ENABLE_AUTO_EXPOSURE)) ||
        color == out || depth == out || motion == out || exposure == out) {
        c->failed=true; evidence("typed-guides-refused",runtime); return runtime;
    }
    if (!c->feature) {
        if (!real(NVSDK_NGX_D3D12_AllocateParameters(&c->params),"allocate-feature-map") || !c->params) {
            // No NGX recording occurred; a clean null allocation refusal is
            // local to this context. Ambiguous map ownership stays terminal.
            if(c->params) return poison(o,"allocate-map-ownership-uncertain");
            c->failed=true; evidence("allocate-refused",runtime); return runtime;
        }
        if(c->params==o.caps ||
            std::any_of(o.contexts.begin(),o.contexts.end(),[c](const Context* other){return other!=c && other->params==c->params;}) ||
            std::any_of(o.nr_features.begin(),o.nr_features.end(),[c](const NrFeature* f){return f->params==c->params;}))
            return poison(o,"allocate-feature-map-aliased");
        NVSDK_NGX_DLSS_Create_Params params{};
        params.Feature.InWidth=rw; params.Feature.InHeight=rh;
        params.Feature.InTargetWidth=ow; params.Feature.InTargetHeight=oh;
        params.Feature.InPerfQualityValue=c->quality;
        params.InFeatureCreateFlags = NVSDK_NGX_DLSS_Feature_Flags_IsHDR;
        if (!full_mv) params.InFeatureCreateFlags |= NVSDK_NGX_DLSS_Feature_Flags_MVLowRes;
        if (c->flags & FFX_UPSCALE_ENABLE_MOTION_VECTORS_JITTER_CANCELLATION)
            params.InFeatureCreateFlags |= NVSDK_NGX_DLSS_Feature_Flags_MVJittered;
        if (c->flags & FFX_UPSCALE_ENABLE_DEPTH_INVERTED)
            params.InFeatureCreateFlags |= NVSDK_NGX_DLSS_Feature_Flags_DepthInverted;
        if (c->flags & FFX_UPSCALE_ENABLE_AUTO_EXPOSURE)
            params.InFeatureCreateFlags |= NVSDK_NGX_DLSS_Feature_Flags_AutoExposure;
        if (!real(NGX_D3D12_CREATE_DLSS_EXT(list,1,1,&c->feature,c->params,&params),"create-SR") ||
            !c->feature || !selected_model(o,true)) return poison(o,"create-refused");
    }
    if (!selected_model(o,true)) return poison(o,"model-changed");
    NVSDK_NGX_D3D12_DLSS_Eval_Params eval{};
    eval.Feature.pInColor=color; eval.Feature.pInOutput=out;
    eval.pInDepth=depth; eval.pInMotionVectors=motion; eval.pInExposureTexture=exposure;
    eval.InJitterOffsetX=d.jitterOffset.x; eval.InJitterOffsetY=d.jitterOffset.y;
    eval.InMVScaleX=d.motionVectorScale.x; eval.InMVScaleY=d.motionVectorScale.y;
    eval.InRenderSubrectDimensions={rw,rh};
    eval.InReset=d.reset || !c->evaluated; eval.InPreExposure=d.preExposure; eval.InExposureScale=1.f;
    eval.InFrameTimeDeltaInMsec=d.frameTimeDelta;
    const auto result = NGX_D3D12_EVALUATE_DLSS_EXT(list,c->feature,c->params,&eval);
    if (result != NVSDK_NGX_Result_Success) {
        evidence("evaluate-SR-result",static_cast<unsigned>(result)); return poison(o,"evaluate-refused");
    }
    if (!c->evaluated) {
        evidence("first-real-SR-evaluate-success",1);
        std::fprintf(stderr,"REBORN_PUBLIC_DLSS_SR actual-evaluate mode=%s enum=%u render=%ux%u output=%ux%u\n",
            mode_name(c->contract.mode),unsigned(c->quality),rw,rh,ow,oh);
        std::fflush(stderr);
    }
    c->evaluated=true;
    return ok;
} catch (...) { return runtime; }

extern "C" ffxReturnCode_t ffxDestroyContext(ffxContext* value, const ffxAllocationCallbacks* cb) try {
    if (cb) return invalid;
    auto& o=owner(); std::lock_guard hold(o.lock); auto* c=context(o,value);
    if (!c) return invalid;
    // Caller EngineHook already fenced its actual queue and proved no open
    // command list still refers to this context. Never release on uncertainty.
    if (o.poisoned) return runtime;
    if (c->feature && !real(NVSDK_NGX_D3D12_ReleaseFeature(c->feature),"release-feature"))
        return poison(o,"release-refused");
    c->feature=nullptr;
    if (c->params && !real(NVSDK_NGX_D3D12_DestroyParameters(c->params),"destroy-feature-map"))
        return poison(o,"destroy-map-refused");
    c->params=nullptr;
    o.contexts.erase(c); delete c; *value=nullptr;
    // If the independent admission-map release was uncertain, don't
    // shut down the SDK out from under it. Running contexts were unaffected.
    // Require process restart before another mode can be admitted.
    if (o.contexts.empty() && !o.admission_blocked && !shutdown(o)) return poison(o,"shutdown-refused");
    return ok;
} catch (...) { return runtime; }

extern "C" ffxReturnCode_t ffxQuery(ffxContext* value, ffxQueryDescHeader* desc) try {
    if (!desc || desc->pNext) return invalid;
    auto& o=owner(); std::lock_guard hold(o.lock);
    auto* c=context(o,value);
    if (o.poisoned) return runtime;
    // Private ABI only on this exact reviewed provider, selected by host hash.
    if(desc->type==REBORN_NR_BIND_V1) {
        if(value && *value) return invalid;
        const auto& q=*reinterpret_cast<const RebornNrBindV1*>(desc);
        return nr_bind(o,q) ? ok : absent;
    }
    if(desc->type==REBORN_NR_QUERY_V1) {
        auto& q=*reinterpret_cast<RebornNrQueryV1*>(desc);
        if(q.size!=sizeof(q) || q.version!=1 || !q.api) return invalid;
        if(q.api->size!=sizeof(RebornNrV1) || q.api->version!=1) return invalid;
        *q.api={sizeof(RebornNrV1),1,nullptr,nullptr,nullptr};
        if(!c || c->failed || !c->evaluated || !nr_available(o)) return absent;
        *q.api={sizeof(RebornNrV1),1,nr_create,nr_evaluate,nr_release};
        return ok;
    }
    switch(desc->type) {
        case FFX_API_QUERY_DESC_TYPE_GET_PROVIDER_VERSION: {
            if (!c || !o.admitted || c->failed) return absent;
            auto& q=*reinterpret_cast<ffxQueryGetProviderVersion*>(desc);
            q.versionId=0x5245424F524E5301ull; // private adapter, deliberately not FSR 4 ID
            q.versionName=c->evaluated ? "Reborn public DLSS SR (real evaluate)" :
                "Reborn public DLSS SR (capability admitted; evaluate pending)";
            return ok;
        }
        case FFX_API_QUERY_DESC_TYPE_UPSCALE_GETJITTERPHASECOUNT: {
            auto& q=*reinterpret_cast<ffxQueryDescUpscaleGetJitterPhaseCount*>(desc);
            if (!c || c->failed || !q.pOutPhaseCount ||
                q.renderWidth!=c->contract.render.w || q.displayWidth!=c->contract.output.w) return invalid;
            *q.pOutPhaseCount=reborn::phase_count(c->contract); return ok;
        }
        case FFX_API_QUERY_DESC_TYPE_UPSCALE_GETJITTEROFFSET: {
            auto& q=*reinterpret_cast<ffxQueryDescUpscaleGetJitterOffset*>(desc);
            if (!c || c->failed || !q.pOutX || !q.pOutY || q.index<0 ||
                q.phaseCount!=reborn::phase_count(c->contract)) return invalid;
            const auto i=unsigned(q.index%q.phaseCount)+1;
            *q.pOutX=reborn::halton(i,2)-0.5f; *q.pOutY=reborn::halton(i,3)-0.5f;
            return ok;
        }
        case FFX_API_QUERY_DESC_TYPE_UPSCALE_GPU_MEMORY_USAGE: {
            auto& q=*reinterpret_cast<ffxQueryDescUpscaleGetGPUMemoryUsage*>(desc);
            if (!q.gpuMemoryUsageUpscaler) return invalid;
            // EngineHook's documented external-provider answer: zero = not told.
            // Actual measured process/DXGI budget is required in benchmark.
            *q.gpuMemoryUsageUpscaler={0,0};
            return ok;
        }
        default: return unsupported;
    }
} catch (...) { return runtime; }

extern "C" ffxReturnCode_t ffxConfigure(ffxContext*, const ffxConfigureDescHeader*) {
    return unsupported;
}
