// Exercise the bundled VISE implementation with isolated rows, no game or profile.
#include <vise/game_ui_runtime.hpp>
#include <cassert>
#include <cstdio>

int main(){
    auto rt=std::make_unique<vise::core::GameUiRuntime>();
    rt->settings_pages_ready=true;
    const auto& api=*vise::core::make_game_ui_api(*rt);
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
    puts("PASS: VISE initial, staged, committed and unchanged row visibility across two pages");
}
