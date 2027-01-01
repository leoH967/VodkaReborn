// Narrow local-Win32 compatibility helper. A verbatim path may be used for
// loader verification, but NGX expects the equivalent ordinary DOS path.
// Never change the mapped DLL, underlying file identity, or SDK capability.
#pragma once
#include <windows.h>
#include <filesystem>
#include <string>
#include <cwchar>
#include <iterator>
namespace reborn_path {
inline bool is_verbatim(const std::wstring& p) {
    return p.rfind(L"\\\\?\\",0)==0;
}
inline bool local_drive_path(const std::wstring& p) {
    return p.size()>=4 && p.size()<MAX_PATH &&
        ((p[0]>=L'A'&&p[0]<=L'Z')||(p[0]>=L'a'&&p[0]<=L'z')) &&
        p[1]==L':' && p[2]==L'\\';
}
inline bool ordinary_lexical(const std::wstring& p) {
    if(!local_drive_path(p))return false;
    for(size_t begin=3;begin<p.size();) {
        const auto end=p.find(L'\\',begin);
        const auto finish=end==std::wstring::npos?p.size():end;
        if(finish==begin)return false;
        const auto part=p.substr(begin,finish-begin);
        if(part==L"."||part==L".."||part.back()==L' '||part.back()==L'.')return false;
        for(const auto c:part) if(c<32||c==L'/'||c==L':'||c==L'?'||c==L'*'||c==L'"'||c==L'<'||c==L'>'||c==L'|')return false;
        if(finish==p.size())return true;
        begin=finish+1;
    }
    return false; // no trailing separator on named files/directories
}
inline bool ordinary_full_unchanged(const std::wstring& p) {
    if(!ordinary_lexical(p))return false;
    wchar_t full[MAX_PATH]{};
    const auto n=GetFullPathNameW(p.c_str(),static_cast<DWORD>(std::size(full)),full,nullptr);
    return n&&n<std::size(full)&&n==p.size()&&_wcsicmp(p.c_str(),full)==0;
}
inline bool no_reparse_components(const std::wstring& p) {
    if(!ordinary_full_unchanged(p))return false;
    // Every ordinary prefix resolves as a non-reparse directory, and the
    // final component is non-reparse. File types are separately checked.
    for(size_t pos=3;(pos=p.find(L'\\',pos))!=std::wstring::npos;++pos) {
        const auto attrs=GetFileAttributesW(p.substr(0,pos).c_str());
        if(attrs==INVALID_FILE_ATTRIBUTES||(attrs&FILE_ATTRIBUTE_REPARSE_POINT)||!(attrs&FILE_ATTRIBUTE_DIRECTORY))return false;
    }
    const auto attrs=GetFileAttributesW(p.c_str());
    return attrs!=INVALID_FILE_ATTRIBUTES&&!(attrs&FILE_ATTRIBUTE_REPARSE_POINT);
}
inline bool file_info(const std::filesystem::path& p,bool dir,BY_HANDLE_FILE_INFORMATION& result) {
    auto h=CreateFileW(p.c_str(),FILE_READ_ATTRIBUTES,FILE_SHARE_READ|FILE_SHARE_WRITE|FILE_SHARE_DELETE,
        nullptr,OPEN_EXISTING,FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_BACKUP_SEMANTICS,nullptr);
    if(h==INVALID_HANDLE_VALUE)return false;
    const bool ok=GetFileInformationByHandle(h,&result)&&!(result.dwFileAttributes&FILE_ATTRIBUTE_REPARSE_POINT)&&
        bool(result.dwFileAttributes&FILE_ATTRIBUTE_DIRECTORY)==dir;
    CloseHandle(h);return ok;
}
inline bool same_identity(const std::filesystem::path& mapped,const std::filesystem::path& ordinary,bool dir) {
    BY_HANDLE_FILE_INFORMATION a{},b{};
    return file_info(mapped,dir,a)&&file_info(ordinary,dir,b)&&
        a.dwVolumeSerialNumber==b.dwVolumeSerialNumber&&a.nFileIndexHigh==b.nFileIndexHigh&&a.nFileIndexLow==b.nFileIndexLow;
}
inline bool sdk_module_path(const std::filesystem::path& mapped,std::filesystem::path& sdk,
    bool& normalized) {
    normalized=false;sdk.clear();
    const auto raw=mapped.native();
    if(raw.empty())return false;
    if(!is_verbatim(raw)){sdk=mapped;return true;} // preexisting ordinary route unchanged
    auto ordinary=raw.substr(4);
    if(!ordinary_full_unchanged(ordinary))return false;
    const std::filesystem::path base(ordinary);
    const auto old_dir=mapped.parent_path(),new_dir=base.parent_path();
    if(old_dir.empty()||new_dir.empty())return false;
    const auto old_model=old_dir/L"nvngx_dlss.dll",new_model=new_dir/L"nvngx_dlss.dll";
    const auto old_data=old_dir/L"ngx-data",new_data=new_dir/L"ngx-data";
    if(!no_reparse_components(base.native())||!no_reparse_components(new_dir.native())||
       !no_reparse_components(new_model.native())||!no_reparse_components(new_data.native())||
       !same_identity(mapped,base,false)||!same_identity(old_dir,new_dir,true)||
       !same_identity(old_model,new_model,false)||!same_identity(old_data,new_data,true)) return false;
    sdk=base;normalized=true;return true;
}
}
