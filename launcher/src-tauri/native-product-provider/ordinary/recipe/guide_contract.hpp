#pragma once
#include <cstdint>
// Individual failure bits preserve the original strict contract; this is
// diagnostic only. No descriptor is altered and no unsupported guide proceeds.
namespace reborn {
enum GuideReject : uint32_t {
    missing=1u<<0, declared_type=1u<<1, wrong_owner=1u<<2,
    native_shape=1u<<3, declared_shape=1u<<4, native_format=1u<<5,
    format_mapping=1u<<6, output_uav=1u<<7, input_deny_srv=1u<<8,
    state_mismatch=1u<<9
};
struct GuideChecks {
    bool present=true, type=true, owned=true, native_shape_ok=true, declared_shape_ok=true;
    bool native_format_ok=true, format_mapping_ok=true, output_uav_ok=true, input_srv_ok=true, state_ok=true;
};
constexpr uint32_t guide_rejection(const GuideChecks& g) {
    if (!g.present) return missing;
    if (!g.type) return declared_type;
    if (!g.owned) return wrong_owner;
    return (!g.native_shape_ok?native_shape:0u) |
        (!g.declared_shape_ok?declared_shape:0u) |
        (!g.native_format_ok?native_format:0u) |
        (!g.format_mapping_ok?format_mapping:0u) |
        (!g.output_uav_ok?output_uav:0u) |
        (!g.input_srv_ok?input_deny_srv:0u) |
        (!g.state_ok?state_mismatch:0u);
}
}
