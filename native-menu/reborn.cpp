#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <vise/game_ui.hpp>
#include <string>
#include <string_view>
#include <vector>
#include <mutex>
#include <cstdio>
#include <cmath>
#pragma comment(lib,"user32.lib")

namespace {
vise_gameui_api_v1 ui{};
using Add = int (*)(unsigned,const char*,const char*,const char*,const char*,unsigned,int,const char* const*,unsigned);
int (*build)(Add);
int (*edit)(unsigned,int);
unsigned (*stamp)();
int (*row_hidden)(unsigned);
unsigned last_stamp;
unsigned page, tab, section;
std::string last_tab, last_group;
unsigned tab_rows, tab_part;
struct Row { unsigned id; int value; std::string label; std::string tab_name; bool action; };
std::vector<std::pair<unsigned,std::string>> tabs;
std::vector<Row> rows;
std::mutex page_mutex;
PTP_TIMER poll_timer{};
uint64_t exit_prompt{};
BOOL CALLBACK close_game(HWND,LPARAM);
vise_handle_t exit_entry{};
bool exit_registered;
vise_handle_t entry{}, tick{};
bool registered;
bool was_open;
const vise_host_api_v1* host_api;

void failed(const char* operation,int code,const char* label=""){
    char msg[512]{};
    sprintf_s(msg,"Reborn pause menu: %s failed (%d) %s",operation,code,label);
    host_api->log(host_api->ctx,VISE_LOG_ERROR,{msg,strlen(msg)});
}

// All row kinds draw from the same fixed widget pool. The title breaks
// inside its allocator before the row factory can report failure. Keep
// related sections together, with a hard ceiling for future catalog changes.
constexpr unsigned max_tab_rows = 30;
const char* native_tab(const char* category, std::string_view group) {
    const std::string_view name(category);
    if(name=="Advanced"){
        if(group=="Lighting and fog" || group=="Water and reflections") return "Lighting & water";
        if(group=="Textures and distance") return "Textures";
        if(group=="World, vehicles and people") return "World";
    }
    if(name=="Graphics" && (group=="Experimental" || group=="Path tracing")) return "Experimental";
    if(name=="Key bindings" && (group=="Aircraft" || group=="Phone and menus" ||
       group=="Minigames" || group=="Defaults")) return "More keys";
    if(name=="Controller" && (group=="Flying" || group=="Boats and swimming" ||
       group=="Phone and menus" || group=="DualSense Edge" || group=="Defaults"))
        return "More buttons";
    return category;
}

int add(unsigned index,const char* category,const char* group,const char* label,
        const char* help,unsigned kind,int value,const char* const* options,unsigned count) {
    if(index!=rows.size()) return 0;
    const char* tab_name=native_tab(category,group);
    if(last_tab!=tab_name || tab_rows>=max_tab_rows){
        tab_part=last_tab==tab_name ? tab_part+1 : 1;
        std::string title(tab_name);
        if(tab_part>1) title+=" "+std::to_string(tab_part);
        if(auto status=ui.settings_page_tab_add(ui.ctx,page,title.c_str(),&tab); status!=VISE_OK){
            failed("add tab",status,title.c_str());
            return 0;
        }
        last_tab=tab_name;
        tabs.push_back({tab,tab_name});
        tab_rows=0;
        section=0;
    }
    if(!section || last_group!=group){
        if(auto status=ui.settings_page_section_add(ui.ctx,tab,group,&section); status!=VISE_OK){
            failed("add section",status,group);
            return 0;
        }
        last_group=group;
    }
    vise_gameui_settings_row_desc_v1 desc{};
    desc.size=sizeof(desc);
    desc.label=label;
    desc.help=help;
    desc.kind=kind;
    desc.int_value=desc.int_default=value;
    desc.int_step=1;
    desc.int_min=0;
    desc.int_max=count ? static_cast<int>(count-1) : 1;
    if(kind==VISE_SETTINGS_ROW_LIST){
        desc.options=options;
        desc.option_count=count;
    }
    unsigned id=0;
    if(auto status=ui.settings_page_row_add(ui.ctx,section,&desc,&id); status!=VISE_OK){
        failed("add row",status,label);
        return 0;
    }
    rows.push_back({id,value,label,tab_name,kind==VISE_SETTINGS_ROW_ACTION});
    ++tab_rows;
    return 1;
}

void destroy(){
    if(page) ui.settings_page_destroy(ui.ctx,page);
    was_open=false;
    page=tab=section=0;
    tab_rows=tab_part=0;
    rows.clear();
    tabs.clear();
    last_tab.clear();
    last_group.clear();
}

// Rust publishes the index -> setting table only when build(add) returns.
// Apply the entire visibility pass before opening or requesting a UI refresh.
bool refresh_rows(bool initial=false){
    const unsigned now=stamp();
    if(!initial && now==last_stamp) return true;
    for(unsigned i=0;i<rows.size();++i){
        const auto status=ui.settings_page_row_set_hidden(ui.ctx,rows[i].id,row_hidden(i));
        if(status!=VISE_OK){
            failed("set visibility",status,rows[i].label.c_str());
            return false;
        }
    }
    if(!initial){
        if(auto status=ui.settings_page_refill_rows(ui.ctx,page); status!=VISE_OK){
            failed("refresh rows",status);
            return false;
        }
    }
    last_stamp=now;
    return true;
}

bool open_page(){
    auto status=ui.settings_page_create(ui.ctx,"Vodka Reborn",&page);
    if(status!=VISE_OK){
        failed("create page",status);
        return false;
    }
    if(!build(add)){
        failed("build settings",0);
        destroy();
        return false;
    }
    if(!refresh_rows(true)){
        destroy();
        return false;
    }
    if((status=ui.settings_page_open(ui.ctx,page))!=VISE_OK){
        failed("open page",status);
        destroy();
        return false;
    }
    was_open=true;
    return true;
}

// Called under page_mutex. Keep the original row indices until the last
// input has been committed, even when Back beats the next timer tick.
void drain_edits(){
    for(unsigned i=0;i<rows.size();++i){
        auto& row=rows[i];
        int value=0,changed=0;
        float unused=0;
        if(ui.settings_page_row_poll(ui.ctx,row.id,&value,&unused,&changed)!=VISE_OK) continue;
        // Some native controls write the backing value before notifying VISE.
        // Compare with the last accepted value so a late notification is harmless.
        if(value==row.value || (row.action && !changed)) continue;
        const int result=edit(i,value);
        if(result>0 || row.action) row.value=value;
        else {
            failed("apply setting",result,row.label.c_str());
            ui.settings_page_row_set_int(ui.ctx,row.id,row.value);
        }
    }
}

// Script ticks stop while Pause is open. VISE stores the page values under
// its own mutex, so read them here without calling into the game's UI thread.
void CALLBACK poll_menu(PTP_CALLBACK_INSTANCE,void*,PTP_TIMER timer){
    std::unique_lock lock(page_mutex,std::try_to_lock);
    if(!lock)return;
    if(exit_prompt){
        int answer=0;
        auto status=ui.page_poll(ui.ctx,exit_prompt,&answer);
        if(status==VISE_OK && !answer)return;
        SetThreadpoolTimer(timer,nullptr,0,0);
        ui.page_close(ui.ctx,exit_prompt);
        exit_prompt=0;
        if(status==VISE_OK && answer==1 && EnumWindows(close_game,0))
            failed("find game window",ERROR_NOT_FOUND);
        return;
    }
    if(!page)return;
    int open=0;
    if(ui.settings_page_is_open(ui.ctx,page,&open)!=VISE_OK)return;
    // is_open is a rendering heartbeat, not a page destruction event.
    // A DLSS reset can stall it for seconds. Flush on the falling edge and
    // keep checking for a resumed screen without scanning idle rows.
    if(open || was_open){
        drain_edits();
        refresh_rows();
    }
    was_open=open!=0;
}

int VISE_CALL select_menu(void*,vise_handle_t){
    // Preserve the original Accept event while VISE routes it to Settings.
    std::lock_guard lock(page_mutex);
    if(exit_prompt)return 1;
    if(page) drain_edits();
    destroy();
    if(open_page()){
        // Include the first drain even if Back arrives before the first frame.
        FILETIME now{};
        SetThreadpoolTimer(poll_timer,&now,50,0);
    }
    return 1;
}

BOOL CALLBACK close_game(HWND window,LPARAM){
    DWORD pid=0;
    GetWindowThreadProcessId(window,&pid);
    wchar_t name[64]{};
    if(pid!=GetCurrentProcessId() || !IsWindowVisible(window) || !GetClassNameW(window,name,64))
        return TRUE;
    // The title normally owns the window. The renderer can also host its own.
    if(wcscmp(name,L"sgaWindowClass")!=0 && wcscmp(name,L"larp")!=0)
        return TRUE;
    if(!PostMessageW(window,WM_CLOSE,0,0)) failed("close window",GetLastError());
    return FALSE;
}

int VISE_CALL select_exit(void*,vise_handle_t){
    std::lock_guard lock(page_mutex);
    if(exit_prompt)return 1;
    if(page) drain_edits();
    const char* buttons[]={"Exit game","Cancel"};
    auto status=ui.page_show(ui.ctx,"Exit game",
        "Are you sure you want to exit the game? Unsaved progress will be lost.",
        buttons,2,0,1,&exit_prompt);
    if(status!=VISE_OK){
        failed("show exit confirmation",status);
        exit_prompt=0;
    } else {
        FILETIME now{};
        SetThreadpoolTimer(poll_timer,&now,50,0);
    }
    return 1;
}

// Keep the VI outline legible at pause-row size, with the same two
// foreground colours as the stock monochrome icons.
void upload_emblem(const char* name, uint8_t ink){
    constexpr int side=64;
    uint8_t pixels[side*side*4]{};
    for(int y=0;y<side;++y){
        for(int x=0;x<side;++x){
            const float dx=std::abs(x-21.5f);
            const float outer=21.f-(y-10)*0.45f;
            const float inner=outer-14.f;
            const bool v=y>=10 && y<=54 && dx<=outer && dx>=inner &&
                (y<14 || dx>=outer-4.f || dx<=inner+4.f);
            const bool bar=x>=46 && x<=59 && y>=10 && y<=54 &&
                (x<50 || x>55 || y<14 || y>50);
            auto* pixel=pixels+4*(y*side+x);
            pixel[0]=pixel[1]=pixel[2]=ink;
            pixel[3]=(v || bar)?255:0;
        }
    }
    uint64_t key=0;
    auto status=ui.picture_rgba(ui.ctx,name,side,side,pixels,sizeof(pixels),&key);
    if(status!=VISE_OK)failed("upload menu icon",status,name);
}

void VISE_CALL update(void*,double){
    vise_pause_entry_desc_v1 d{};
    d.size=sizeof(d);
    d.flags=VISE_PAUSE_ENTRY_FLAG_TOP_LEVEL;
    d.icon_kind=VISE_PAUSE_ICON_STOCK;
    if(!registered){
        d.label={"Vodka Reborn",12};
        d.icon_index=7; // Bundled VISE menu emblem.
        d.on_select=select_menu;
        if(host_api->register_pause_entry(host_api->ctx,&d,&entry)!=VISE_OK)return;
        registered=true;
        if(ui.picture_rgba){
            upload_emblem("reborn_vi",255);
            upload_emblem("reborn_vi_focus",20);
        }
    }
    if(!exit_registered){
        d.label={"Exit game",9};
        d.icon_index=6;
        d.on_select=select_exit;
        exit_registered=host_api->register_pause_entry(host_api->ctx,&d,&exit_entry)==VISE_OK;
    }
}
}

VISE_PLUGIN_ENTRY(const vise_host_api_v1* host,vise_plugin_info_v1* info){
    if(!host || !info || host->size < offsetof(vise_host_api_v1, unregister_pause_entry)+sizeof(void*))return VISE_ERR_ABI_MISMATCH;
    auto core=GetModuleHandleW(L"vise_core.dll");
    auto exe=GetModuleHandleW(nullptr);
    auto get=reinterpret_cast<int(VISE_CALL*)(void*,uint32_t)>(GetProcAddress(core,"vise_core_get_gameui_api"));
    build=reinterpret_cast<decltype(build)>(GetProcAddress(exe,"reborn_pause_build"));
    edit=reinterpret_cast<decltype(edit)>(GetProcAddress(exe,"reborn_pause_edit"));
    stamp=reinterpret_cast<decltype(stamp)>(GetProcAddress(exe,"reborn_pause_stamp"));
    row_hidden=reinterpret_cast<decltype(row_hidden)>(GetProcAddress(exe,"reborn_pause_row_hidden"));
    if(!build || !edit || !stamp || !row_hidden || !get || !get(&ui,sizeof(ui)) ||
       ui.size<offsetof(vise_gameui_api_v1,settings_page_refill_rows)+sizeof(void*) ||
       !ui.page_show || !ui.page_close || !ui.page_poll ||
       !ui.settings_page_create || !ui.settings_page_open || !ui.settings_page_row_poll ||
       !ui.settings_page_is_open || !ui.settings_page_row_set_int ||
       !ui.settings_page_row_set_hidden || !ui.settings_page_refill_rows) return VISE_ERR_NOT_SUPPORTED;
    *info={sizeof(*info),VISE_ABI_MAJOR,VISE_ABI_MINOR,{"Reborn Settings",15},{"0.1",3},{"Vodka Reborn",12}};
    host_api=host;
    poll_timer=CreateThreadpoolTimer(poll_menu,nullptr,nullptr);
    if(!poll_timer)return VISE_ERR_OUT_OF_MEMORY;
    auto result=host->register_tick(host->ctx,update,nullptr,&tick);
    if(result!=VISE_OK) CloseThreadpoolTimer(poll_timer);
    return result;
}

VISE_PLUGIN_SHUTDOWN(const vise_host_api_v1* host){
    host->unregister_tick(host->ctx,tick);
    if(exit_registered)host->unregister_pause_entry(host->ctx,exit_entry);
    if(registered)host->unregister_pause_entry(host->ctx,entry);
    SetThreadpoolTimer(poll_timer,nullptr,0,0);
    WaitForThreadpoolTimerCallbacks(poll_timer,TRUE);
    CloseThreadpoolTimer(poll_timer);
    if(exit_prompt)ui.page_close(ui.ctx,exit_prompt);
    destroy();
}
