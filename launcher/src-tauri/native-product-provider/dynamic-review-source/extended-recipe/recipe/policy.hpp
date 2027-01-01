#pragma once
#include <cmath>
#include <initializer_list>
#include <string_view>
namespace reborn {
inline constexpr unsigned render_w=1280, render_h=720, output_w=2560, output_h=1440;
inline constexpr unsigned api_version=0x01001001;
// Legacy constants above describe the original Performance synthetic probe only.
// Live contexts use a validated, immutable contract, never those constants.
enum class Mode { refused, performance, balanced, quality, ultra_quality, dlaa, quality_custom_77 };
constexpr bool extended_mode(Mode m) {
 return m==Mode::ultra_quality || m==Mode::dlaa || m==Mode::quality_custom_77;
}
// This identifies only the explicit private probe route. No mode is inferred
// merely from a 77%/100% setting, and custom Quality is never named SDK UQ.
constexpr Mode extended_probe_mode(std::wstring_view name) {
 if(name==L"ultra-quality") return Mode::ultra_quality;
 if(name==L"dlaa") return Mode::dlaa;
 if(name==L"quality-custom-77") return Mode::quality_custom_77;
 return Mode::refused;
}
struct Extent {
 unsigned w{}, h{};
 constexpr bool operator==(Extent other) const { return w==other.w && h==other.h; }
 constexpr bool operator!=(Extent other) const { return !(*this==other); }
};
struct Contract {
 Extent render{}, output{};
 Mode mode=Mode::refused;
};
constexpr bool menu_output(Extent out) {
 // Exact EngineHook InternalResolution and WideOutput choices. This permits
 // requesting a capability query, NOT assuming hardware/DLSS support.
 return out==Extent{1920,1080} || out==Extent{2560,1440} ||
        out==Extent{3840,2160} || out==Extent{5120,2880} ||
        out==Extent{2560,1080} || out==Extent{3440,1440} ||
        out==Extent{3840,1600} || out==Extent{3840,1080} ||
        out==Extent{5120,1440} || out==Extent{5120,2160};
}
constexpr float scale(Mode m) {
 // Exact host render-size convention (f32 multiply, truncation).
 // Only to identify the menu request, NOT to determine NGX support.
 switch(m) {
 case Mode::performance: return 0.5f;
 case Mode::balanced: return 1.0f/1.7f;
 case Mode::quality: return 1.0f/1.5f;
 case Mode::ultra_quality: case Mode::quality_custom_77: return 1.0f/1.3f;
 case Mode::dlaa: return 1.0f;
 default: return 0.0f;
 }
}
constexpr Extent menu_render(Extent o,Mode m) {
 if(!menu_output(o) || m==Mode::refused) return {};
 // Explicit extended mode is still required, and actual SDK bounds remain mandatory.
 // Output extent follows the requested menu resolution.

 const float s=scale(m);
 return {unsigned(float(o.w)*s),unsigned(float(o.h)*s)};
}
constexpr Contract requested(Extent r,Extent o,Mode extended=Mode::refused) {
 if(!menu_output(o) || !r.w || !r.h || r.w>4096 || r.w>o.w || r.h>o.h) return {};
 // The existing P/B/Q route is unchanged. Extended modes require an explicit
 // private startup/probe selection and exact *both* axes. An exact custom-77
 // tuple is ambiguous with UQ unless the explicit type selects one of them.
 // Choosing an extension never falls back to a legacy mode.
 if(extended!=Mode::refused) {
  if(!extended_mode(extended) ||
     r!=menu_render(o,extended)) return {};
  return {r,o,extended};
 }
 // The original FFX ABI has no quality enum. Match BOTH exact dimensions of
 // one known menu selection. Never choose a nearest ratio or another mode.
 Mode found=Mode::refused;
 for(auto m : {Mode::performance,Mode::balanced,Mode::quality}) {
  if(r==menu_render(o,m)) {
   if(found!=Mode::refused) return {}; // refuse ambiguity
   found=m;
  }
 }
 if(found==Mode::refused) return {};
 return {r,o,found};
}
struct OptimalSettings {
 Extent optimal{}, minimum{}, maximum{};
 bool have_reported_bounds=false;
};
constexpr bool in_range(unsigned v,unsigned lo,unsigned hi) {
 return lo!=0 && hi>=lo && v>=lo && v<=hi;
}
constexpr bool admitted(const Contract& c,const OptimalSettings& s) {
 if(c.mode==Mode::refused ||
    c.mode!=requested(c.render,c.output,extended_mode(c.mode)?c.mode:Mode::refused).mode ||
    !s.optimal.w || !s.optimal.h ||
    s.optimal.w>c.output.w || s.optimal.h>c.output.h) return false;
 // An actual DLAA query must report native-size optimum. A lower optimum
 // from a scaling mode is not evidence of genuine DLAA support.
 if(c.mode==Mode::dlaa && s.optimal!=c.output) return false;
 // No reported complete bounds = only exact official optimum is supported.
 if(!s.have_reported_bounds) return c.render==s.optimal;
 // Bounds must include SDK optimum and requested size on both axes.
 // The original menu ratio alone cannot authorize a resolution.
 return s.maximum.w<=16384 && s.maximum.h<=16384 &&
        in_range(s.optimal.w,s.minimum.w,s.maximum.w) &&
        in_range(s.optimal.h,s.minimum.h,s.maximum.h) &&
        in_range(c.render.w,s.minimum.w,s.maximum.w) &&
        in_range(c.render.h,s.minimum.h,s.maximum.h);
}
constexpr bool dispatch_matches(const Contract& c,Extent r,Extent o) {
 // FFX permits an omitted upscaleSize as (0,0), never a partial zero.
 return c.mode!=Mode::refused && r==c.render &&
        (o==Extent{} || o==c.output);
}
constexpr int phase_count(const Contract& c) {
 if(c.mode==Mode::refused || !c.render.w || !c.output.w) return 0;
 // FFX camera jitter helper convention: ceil(8*(display/render)^2).
 // Exact integer arithmetic and bounded to the validated mode's range.
 const auto n=8ull*c.output.w*c.output.w, d=1ull*c.render.w*c.render.w;
 const auto phases=(n+d-1)/d;
 return phases<=64 ? int(phases) : 0;
}
inline bool frame_values(float jx,float jy,float mx,float my,float exposure,float ms) {
 return std::isfinite(jx)&&std::isfinite(jy)&&std::abs(jx)<=0.5f&&std::abs(jy)<=0.5f&&
 std::isfinite(mx)&&std::isfinite(my)&&mx!=0.f&&my!=0.f&&
 std::isfinite(exposure)&&exposure>0.f&&std::isfinite(ms)&&ms>0.f;
}
constexpr float halton(unsigned index,unsigned base) {
 float sum=0, f=1; while(index) { f/=float(base); sum+=f*float(index%base); index/=base; } return sum;
}
}