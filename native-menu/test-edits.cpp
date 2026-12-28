// Simulate the VISE settings API without loading the title or a user profile.
#include "reborn.cpp"
#include <cassert>

namespace {
bool visible, dirty;
int displayed, saved, writes;
unsigned next_page;

void tick_menu(){
    assert(IsThreadpoolTimerSet(poll_timer));
    poll_menu(nullptr,nullptr,poll_timer);
}
}

int main(){
    ui.settings_page_create=[](void*,const char*,unsigned* id){
        *id=++next_page;
        return VISE_OK;
    };
    ui.settings_page_destroy=[](void*,unsigned){
        dirty=false;
        return VISE_OK;
    };
    ui.settings_page_tab_add=[](void*,unsigned,const char*,unsigned* id){*id=2;return VISE_OK;};
    ui.settings_page_section_add=[](void*,unsigned,const char*,unsigned* id){*id=3;return VISE_OK;};
    ui.settings_page_row_add=[](void*,unsigned,const vise_gameui_settings_row_desc_v1* row,unsigned* id){
        displayed=row->int_value;
        *id=4;
        return VISE_OK;
    };
    ui.settings_page_open=[](void*,unsigned){visible=true;return VISE_OK;};
    ui.settings_page_is_open=[](void*,unsigned,int* out){*out=visible;return VISE_OK;};
    ui.settings_page_row_poll=[](void*,unsigned id,int* value,float*,int* changed){
        assert(id==4);
        *value=displayed;
        *changed=dirty;
        dirty=false;
        return VISE_OK;
    };
    build=[](Add fn){
        const char* choices[]={"Performance","Balanced","Quality","Ultra Quality"};
        return fn(0,"Graphics","Image quality","Upscaling mode","",3,saved,choices,4);
    };
    edit=[](unsigned i,int value){assert(i==0); saved=value; ++writes; return 1;};
    // Drive ticks synchronously so this checks the timer state without sleep races.
    poll_timer=CreateThreadpoolTimer([](PTP_CALLBACK_INSTANCE,void*,PTP_TIMER){},nullptr,nullptr);
    assert(poll_timer);
    select_menu(nullptr,entry);
    displayed=2;
    dirty=true;
    tick_menu();
    assert(saved==2);
    // During a renderer reset, VISE's last screen update can be over 250 ms old.
    visible=false;
    tick_menu();
    tick_menu();
    visible=true;
    displayed=3;
    dirty=true;
    tick_menu();
    assert(saved==3);
    visible=false;
    tick_menu();
    select_menu(nullptr,entry);
    assert(displayed==3 && writes==2);
    // Back and reopen before another worker tick.
    displayed=1;
    dirty=true;
    select_menu(nullptr,entry);
    assert(displayed==1 && writes==3);
    // A backing-value change and its notification may land on different ticks.
    displayed=2;
    tick_menu();
    dirty=true;
    tick_menu();
    assert(saved==2 && writes==4);
    displayed=0;
    visible=false;
    dirty=true;
    tick_menu();
    assert(saved==0 && writes==5);
    SetThreadpoolTimer(poll_timer,nullptr,0,0);
    WaitForThreadpoolTimerCallbacks(poll_timer,TRUE);
    CloseThreadpoolTimer(poll_timer);
    destroy();
    puts("PASS: edits survive a stale screen timestamp, Back and immediate reopen");
}
