#pragma once
#include <d3d12.h>
#include <ffx_api_types.h>
#include <dx12/ffx_api_dx12.h>
namespace reborn {
// Exact observed title guide AND separately tested native resource. The real
// resource is passed to NGX unchanged; AMD's format declaration is not a cast.
// This only extends format admission; existing ownership/shape/state checks
// and group/alias gates still run, and actual NGX evaluation remains mandatory.
inline bool direct_d32s8_depth(bool depth_role, const D3D12_RESOURCE_DESC& native,
                              const FfxApiResource& input) {
    return depth_role && native.Format == DXGI_FORMAT_R32G8X24_TYPELESS &&
        native.Flags == D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL &&
        native.SampleDesc.Quality == 0 &&
        input.state == FFX_API_RESOURCE_STATE_PIXEL_COMPUTE_READ &&
        input.description.flags == FFX_API_RESOURCE_FLAGS_NONE &&
        input.description.usage == FFX_API_RESOURCE_USAGE_READ_ONLY &&
        input.description.format == FFX_API_SURFACE_FORMAT_R32_FLOAT &&
        ffxApiGetSurfaceFormatDX12(native.Format) == input.description.format;
}
}
