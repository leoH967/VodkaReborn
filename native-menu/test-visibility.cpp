// Exercise the bundled VISE implementation with isolated rows, no game or profile.
#include <vise/game_ui_runtime.hpp>
#include <array>
#include <cassert>
#include <cstddef>
#include <cstdio>

namespace {
static_assert(offsetof(vise_gameui_api_v1, sprite_budget) == 912);
static_assert(offsetof(vise_gameui_api_v1, settings_page_row_set_visible_when) == 920);
static_assert(offsetof(vise_gameui_api_v1, settings_choice_add) == 928);
static_assert(offsetof(vise_gameui_api_v1, settings_row_set) == 936);
static_assert(offsetof(vise_gameui_api_v1, settings_row_needs) == 944);
static_assert(offsetof(vise_gameui_api_v1, settings_page_row_set_hidden) == 952);
static_assert(offsetof(vise_gameui_api_v1, settings_page_refill_rows) == 960);
static_assert(sizeof(vise_gameui_api_v1) == 968);

struct LegacyGameUi {
    uint32_t size;
    std::array<std::byte, 916> prefix;
    decltype(vise_gameui_api_v1::settings_page_row_set_hidden) set_hidden;
    decltype(vise_gameui_api_v1::settings_page_refill_rows) refill;
};
static_assert(offsetof(LegacyGameUi, set_hidden) == 920);
static_assert(sizeof(LegacyGameUi) == vise::core::legacy_reborn_gameui_size);

void check_abi(const vise_gameui_api_v1& api)
{
    const uint32_t official_size = offsetof(vise_gameui_api_v1, settings_page_row_set_hidden);
    vise_gameui_api_v1 official{};
    assert(vise::core::copy_game_ui_api(api, &official, official_size, true));
    assert(official.size == official_size);
    assert(official.settings_page_row_set_visible_when == api.settings_page_row_set_visible_when);
    assert(official.settings_choice_add == api.settings_choice_add);
    assert(official.settings_row_set == api.settings_row_set);
    assert(official.settings_row_needs == api.settings_row_needs);
    assert(official.settings_page_row_set_hidden == nullptr);

    vise_gameui_api_v1 official_prefix{};
    const uint32_t legacy_size = sizeof(LegacyGameUi);
    assert(vise::core::copy_game_ui_api(api, &official_prefix, legacy_size));
    assert(official_prefix.size == legacy_size);
    assert(official_prefix.settings_page_row_set_visible_when == api.settings_page_row_set_visible_when);
    assert(official_prefix.settings_choice_add == api.settings_choice_add);
    assert(official_prefix.settings_row_set == nullptr);

    LegacyGameUi legacy{};
    assert(vise::core::copy_game_ui_api(api, &legacy, legacy_size, true));
    assert(legacy.size == legacy_size);
    assert(legacy.set_hidden == api.settings_page_row_set_hidden);
    assert(legacy.refill == api.settings_page_refill_rows);
}

void check_tabs(const vise_gameui_api_v1& api)
{
    uint32_t page_id = 0;
    assert(api.settings_page_create(api.ctx, "Fixture", &page_id) == VISE_OK);
    uint32_t tab_id = 0;
    for (unsigned i = 0; i < 16; ++i) {
        assert(api.settings_page_tab_add(api.ctx, page_id, "Tab", &tab_id) == VISE_OK);
        assert(tab_id != 0);
    }
    assert(api.settings_page_tab_add(api.ctx, page_id, "Tab", &tab_id) == VISE_ERR_OUT_OF_MEMORY);
    assert(tab_id == 0);
    assert(api.settings_page_destroy(api.ctx, page_id) == VISE_OK);
}
}

int main(){
    auto rt=std::make_unique<vise::core::GameUiRuntime>();
    rt->settings_pages_ready=true;
    const auto& api=*vise::core::make_game_ui_api(*rt);
    check_abi(api);
    check_tabs(api);
    auto& rows=rt->settings_page_rows;
    for(unsigned i=0;i<6;++i){
        rows[i].active=true;
        rows[i].id=100+i;
        rows[i].page_id=i<5 ? 1 : 2;
    }
    auto stage=[&](bool adaptive){
        // Toggle, fixed resolution, min/max/target, unrelated page.
        for(unsigned i=0;i<5;++i){
            const bool hidden=i==1 ? adaptive : (i>=2 && !adaptive);
            assert(api.settings_page_row_set_hidden(api.ctx,100+i,hidden)==VISE_OK);
        }
    };
    auto check=[&](bool adaptive){
        assert(!rows[0].hidden && rows[1].hidden==adaptive);
        for(unsigned i=2;i<5;++i) assert(rows[i].hidden!=adaptive);
        assert(!rows[5].hidden);
    };
    stage(false);
    check(false);
    assert(rt->settings_page_refill_id==0);
    rt->settings_page_active_id=1;
    for(bool on : {true,false,true,false}){
        stage(on);
        check(!on);
        assert(api.settings_page_refill_rows(api.ctx,2)==VISE_OK);
        check(!on);
        assert(rt->settings_page_refill_id==0);
        assert(api.settings_page_refill_rows(api.ctx,1)==VISE_OK);
        check(on);
        assert(rt->settings_page_refill_id==1);
        rt->settings_page_refill_id=0; // Simulate the next UI tick.
        stage(on);
        assert(api.settings_page_refill_rows(api.ctx,1)==VISE_OK);
        assert(rt->settings_page_refill_id==0);
    }
    puts("PASS: VISE current and legacy ABI, 16-tab registration, and batched visibility across two pages");
}
