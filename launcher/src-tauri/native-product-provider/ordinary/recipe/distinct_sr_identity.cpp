// Vodka Reborn, GPL-3.0-or-later. Build ONLY alongside the reviewed
// Reborn-authored SR provider sources in reborn_native_dlss_sr_dx12.dll.
// This marker identifies our private loader ABI, not GPU or vendor identity,
// entitlement, SDK signature, or a successful upscaling evaluation.
#include <cstdint>
extern "C" __declspec(dllexport) std::uint32_t rebornOwnedSrAbiVersion() noexcept {
    return 1u;
}
