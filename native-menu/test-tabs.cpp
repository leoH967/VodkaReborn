// Standalone menu registration test. Does not load the game or VISE.
#include "reborn.cpp"
#include <cassert>

namespace {
std::vector<std::string> titles;
std::vector<unsigned> counts;
unsigned next_id;

void group_rows(const char* category, const char* group, unsigned n) {
    for(unsigned i=0; i<n; ++i){
        const unsigned index=static_cast<unsigned>(rows.size());
        assert(add(index,category,group,"Setting","Help",VISE_SETTINGS_ROW_BOOL,
                   index%2,nullptr,0));
        assert(rows.at(index).id==index+1 && rows.at(index).value==int(index%2));
    }
}
}

int main(){
    ui.settings_page_tab_add=[](void*,unsigned,const char* name,unsigned* id){
        titles.emplace_back(name);
        counts.push_back(0);
        assert(titles.size()<=16);
        *id=static_cast<unsigned>(titles.size());
        return VISE_OK;
    };
    ui.settings_page_section_add=[](void*,unsigned parent,const char*,unsigned* id){
        assert(parent==titles.size());
        *id=parent;
        return VISE_OK;
    };
    ui.settings_page_row_add=[](void*,unsigned parent,const vise_gameui_settings_row_desc_v1*,unsigned* id){
        assert(parent==titles.size());
        assert(++counts.back()<=30);
        *id=++next_id;
        return VISE_OK;
    };
    for(int pass=0; pass<2; ++pass){
        // Use full sections even when some options would normally be hidden.
        group_rows("Graphics","Image quality",26);
        group_rows("Graphics","Path tracing",pass ? 3 : 1);
        assert(titles.back()=="Experimental");
        group_rows("Graphics","Experimental",10);
        group_rows("Display","Screen",20);
        group_rows("Controls","Mouse",17);
        group_rows("Key bindings","On foot",23);
        group_rows("Key bindings","Aircraft",22);
        group_rows("Controller","Driving",22);
        group_rows("Controller","Flying",25);
        group_rows("DualSense","Controller",30);
        group_rows("Advanced","Rendering",6);
        group_rows("Advanced","Shadows and ray tracing",15);
        group_rows("Advanced","Lighting and fog",9);
        group_rows("Advanced","Water and reflections",11);
        group_rows("Advanced","Textures and distance",23);
        group_rows("Advanced","World, vehicles and people",23);
        assert(titles.front()=="Graphics" && titles.back()=="World");
        assert((counts==std::vector<unsigned>{26,pass ? 13u : 11u,20,17,23,22,22,25,30,21,20,23,23}));
        assert(rows.size()==next_id);
        destroy();
        titles.clear();
        counts.clear();
        next_id=0;
    }
    group_rows("Advanced","Future section",61);
    assert((counts==std::vector<unsigned>{30,30,1}));
    assert(titles.back()=="Advanced 3");
    puts("PASS: native tab bounds, section placement, row identity and reopening");
}
