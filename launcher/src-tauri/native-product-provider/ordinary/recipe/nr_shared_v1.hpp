// Private Reborn same-owner SR+NR ABI; x64, no SDK header dependencies.
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <cstdint>
#include <cstddef>
constexpr uint64_t REBORN_NR_BIND_V1=0x52424E5200000001ull;
constexpr uint64_t REBORN_NR_QUERY_V1=0x52424E5200000002ull;
constexpr uint32_t REBORN_NR_VERSION=1;
constexpr uint32_t REBORN_NR_OK=1, REBORN_NR_REFUSED=0, REBORN_NR_UNCERTAIN=2;
struct ID3D12Device;
struct ID3D12GraphicsCommandList;
struct ID3D12Resource;
struct NrHeader { uint64_t type; const void* pNext; };
struct RebornNrBindV1 {
    NrHeader header; uint32_t size,version;
    const wchar_t *model,*driver,*sr,*data; const char* project;
};
struct NrCreate {
    uint32_t size,version; ID3D12Device* device; ID3D12GraphicsCommandList* list;
    uint32_t width,height,preset,reserved;
};
struct NrEval {
    uint32_t size,version; ID3D12GraphicsCommandList* list;
    ID3D12Resource *shown,*given,*depth,*motion;
    uint32_t width,height,render_width,render_height;
    float mv_scale_x,mv_scale_y,intensity,local_tone,local_structure,skin_structure;
    uint32_t reset,inverted,style,auto_mask;
};
struct RebornNrV1 {
    uint32_t size,version;
    uint32_t (*create)(const NrCreate*,void**);
    uint32_t (*evaluate)(void*,const NrEval*);
    uint32_t (*release)(void*);
};
struct RebornNrQueryV1 { NrHeader header; uint32_t size,version; RebornNrV1* api; };
static_assert(sizeof(void*)==8);
static_assert(sizeof(RebornNrBindV1)==64 && offsetof(RebornNrBindV1,project)==56);
static_assert(sizeof(RebornNrQueryV1)==32 && offsetof(RebornNrQueryV1,api)==24);
static_assert(sizeof(RebornNrV1)==32 && sizeof(NrCreate)==40 && sizeof(NrEval)==104);
static_assert(offsetof(NrEval,shown)==16 && offsetof(NrEval,width)==48 &&
              offsetof(NrEval,mv_scale_x)==64 && offsetof(NrEval,reset)==88);
