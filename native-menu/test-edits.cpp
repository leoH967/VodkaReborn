// Simulate the VISE settings API without loading the title or a user profile.
#include "reborn.cpp"
#include <cassert>

namespace {
bool visible, dirty;
int displayed, saved, writes;
unsigned next_page;
bool published, adaptive;
unsigned refills;
std::vector<int> hidden;

void check_visibility(){
    // A regular row and the toggle always show. The fixed resolution and
    // the three adaptive controls are mutually exclusive.
    assert((hidden==std::vector<int>{0,0,adaptive,!adaptive,!adaptive,!adaptive}));
}

void tick_menu(){
    assert(IsThreadpoolTimerSet(poll_timer));
    poll_menu(nullptr,nullptr,poll_timer);
}
}

int main(){
    stamp=[](){return 1u;};
    row_hidden=[](unsigned){return 0;};
    ui.settings_page_row_set_hidden=[](void*,unsigned,int){return VISE_OK;};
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
    destroy();
    build=[](Add fn){
        published=false;
        hidden.clear();
        const char* labels[]={"Colour filter","Adaptive Neural Rendering",
            "Neural Rendering resolution","Minimum NR resolution","Maximum NR resolution","NR target FPS"};
        for(unsigned i=0;i<6;++i)
            if(!fn(i,"Graphics","Experimental",labels[i],"",0,i==1 && adaptive,nullptr,0))return 0;
        published=true; // Rust publishes ROWS only after the last add callback.
        return 1;
    };
    ui.settings_page_row_add=[](void*,unsigned,const vise_gameui_settings_row_desc_v1*,unsigned* id){
        *id=100+static_cast<unsigned>(hidden.size());
        hidden.push_back(-1);
        return VISE_OK;
    };
    stamp=[](){return adaptive ? 22u : 11u;};
    row_hidden=[](unsigned i){return int(!published || (i==2 ? adaptive : i>=3 && !adaptive));};
    ui.settings_page_row_set_hidden=[](void*,unsigned id,int hide){
        hidden.at(id-100)=hide;
        return VISE_OK;
    };
    ui.settings_page_open=[](void*,unsigned){
        check_visibility();
        visible=true;
        displayed=adaptive;
        return VISE_OK;
    };
    ui.settings_page_refill_rows=[](void*,unsigned id){
        assert(id==page);
        check_visibility();
        ++refills;
        return VISE_OK;
    };
    ui.settings_page_row_poll=[](void*,unsigned id,int* value,float*,int* changed){
        *value=id==101 ? displayed : 0;
        *changed=0;
        return VISE_OK;
    };
    edit=[](unsigned i,int value){assert(i==1); adaptive=value!=0; return 1;};
    select_menu(nullptr,entry);
    const unsigned initial_page=page;
    for(unsigned n=1;n<=5;++n){
        displayed=!adaptive;
        tick_menu();
        tick_menu();
        assert(adaptive==bool(n%2) && refills==n && page==initial_page);
    }
    select_menu(nullptr,entry);
    assert(page!=initial_page && adaptive && refills==5);
    SetThreadpoolTimer(poll_timer,nullptr,0,0);
    WaitForThreadpoolTimerCallbacks(poll_timer,TRUE);
    CloseThreadpoolTimer(poll_timer);
    destroy();
    puts("PASS: edits, first-open visibility, repeated adaptive toggles and reopening");
}
