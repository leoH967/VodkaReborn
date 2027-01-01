//! Shared Classic startup map, actual poll actions, and the two-lane bridge
//! for actions that must happen on the title window thread.
use std::sync::{LazyLock,RwLock};
use std::time::Instant;
use larp_game::hotkeys::{Action,Context,Key,Map,Renderer,Route,profile,window_race::{self,Bridge,Window}};
use super::{KeyState,mnk};
static SIDE: RwLock<Option<Map>>=RwLock::new(None);
static BRIDGE:LazyLock<Bridge>=LazyLock::new(Bridge::default);
static STARTED:LazyLock<Instant>=LazyLock::new(Instant::now);
fn now()->u64{STARTED.elapsed().as_millis().min(u64::MAX as u128) as u64}
const WINDOW_ACTIONS:[Action;5]=[Action::ForceOnFoot,Action::CursorCapture,Action::VehicleAutoCenter,Action::SensitivityDown,Action::SensitivityUp];

pub(crate) fn begin_load(){*SIDE.write().unwrap_or_else(std::sync::PoisonError::into_inner)=None;BRIDGE.focus_lost()}
pub(super) fn explicit_profile()->bool{SIDE.read().unwrap_or_else(std::sync::PoisonError::into_inner).is_some()}
fn legacy()->Map{Map::classic_legacy_vks(super::PERF_KEY.load(std::sync::atomic::Ordering::Relaxed),super::FIRST_PERSON_KEY.load(std::sync::atomic::Ordering::Relaxed))}
fn snapshot()->Map{SIDE.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone().unwrap_or_else(legacy)}
pub(crate) fn install(settings_path:&std::path::Path){
    let old=legacy();
    let explicit=match profile::read(settings_path,&old){
        profile::Loaded::Absent=>None,
        profile::Loaded::Refused(reason)=>{tracing::warn!(%reason,"Reborn: Classic hotkey profile refused; legacy retained");None}
        profile::Loaded::Valid(map)=>{
            // The existing overlay environment pin is authoritative this run.
            if std::env::var_os("LARP_PANEL_KEY").is_some()&&map.key(Action::Panel)!=old.key(Action::Panel){
                tracing::warn!("Reborn: hotkeys differ from effective LARP_PANEL_KEY; profile refused, legacy retained");None
            }else{Some(map)}
        }
    };
    *SIDE.write().unwrap_or_else(std::sync::PoisonError::into_inner)=explicit;
    let map=snapshot();
    // Existing display and legacy accessors get the effective values too; the
    // profile remains authoritative and legacy setters cannot replace it live.
    let get=|a|map.key(a).map_or(0,Key::vk);
    super::PERF_KEY.store(get(Action::Panel),std::sync::atomic::Ordering::Relaxed);
    super::FIRST_PERSON_KEY.store(get(Action::FirstPerson),std::sync::atomic::Ordering::Relaxed);
    larp_gpu::overlay::advisor::set_panel_key(get(Action::Panel));
    larp_gpu::overlay::advisor::set_dismiss_key(get(Action::AdvisorDismiss));
    larp_gpu::overlay::advisor::set_dismiss_overridden(get(Action::Panel)!=0&&get(Action::Panel)==get(Action::AdvisorDismiss));
    mnk::refresh_flight_keys();
}
pub(super) fn reserved(vk:u8)->bool{
    if vk==0{return false}
    let map=snapshot();
    Action::ALL.into_iter().any(|a|map.key(a).is_some_and(|k|k.vk()==vk)&&match a{
        Action::PtToggle|Action::PtSplit=>larp_gpu::path_tracing::there(),
        Action::DiagnosticCapture=>cfg!(feature="diagnostics"),
        Action::DiagnosticPassRecorder=>{
            #[cfg(feature="diagnostics")]{larp_gpu::passrec::on()}
            #[cfg(not(feature="diagnostics"))]{false}
        }
        _=>true,
    })
}
pub(super) fn pt_reserved(vk:u8)->bool{
    let map=snapshot();
    vk!=0&&larp_gpu::path_tracing::there()&&[Action::PtToggle,Action::PtSplit].into_iter().any(|a|map.key(a).is_some_and(|k|k.vk()==vk))
}
fn context(focused:bool,alt:bool,gameplay:bool)->Context{
    Context{focused,alt,gameplay,menu_open:mnk::menu_open(),capturing:mnk::capturing_rebind(),
        mnk_enabled:mnk::enabled(),mouse_captured:crate::mouselook::captured(),vehicle_hook:crate::vehicle::auto_center_hook_active(),
        pt_available:larp_gpu::path_tracing::hotkeys_ready(),advisor_available:true,
        diagnostic_capture:{
            #[cfg(feature="diagnostics")]{larp_gpu::capture::hotkey_available()}
            #[cfg(not(feature="diagnostics"))]{false}
        },diagnostic_passrec:{
            #[cfg(feature="diagnostics")]{larp_gpu::passrec::on()}
            #[cfg(not(feature="diagnostics"))]{false}
        },..Default::default()}
}
struct PollState{down:[bool;256],taken:[bool;256],focused:bool}
impl Default for PollState{fn default()->Self{Self{down:[false;256],taken:[false;256],focused:false}}}
impl PollState{
    fn sample(&mut self,held:&[bool;256],focused:bool,mut fire:impl FnMut(u8)->bool){
        if !focused{self.focused=false;return}
        for (i,&down) in held.iter().enumerate(){
            if !down{self.taken[i]=false}
            else if self.focused&&!self.down[i]&&!self.taken[i]&&fire(i as u8){self.taken[i]=true}
        }
        self.down=*held;self.focused=true;
    }
}
fn poll_action(a:Action)->bool{
    match a {
        Action::Panel=>{crate::settings::cycle_overlay();true}
        Action::FirstPerson=>crate::settings::hotkey_first_person(),
        Action::PtToggle=>larp_gpu::path_tracing::hotkey(false),
        Action::PtSplit=>larp_gpu::path_tracing::hotkey(true),
        Action::AdvisorDismiss=>larp_gpu::overlay::advisor::hotkey(),
        Action::DiagnosticCapture=>{
            #[cfg(feature="diagnostics")]{larp_gpu::capture::key()}
            #[cfg(not(feature="diagnostics"))]{false}
        }
        Action::DiagnosticPassRecorder=>{
            #[cfg(feature="diagnostics")]{larp_gpu::passrec::key()}
            #[cfg(not(feature="diagnostics"))]{false}
        }
        _=>false,
    }
}
pub(super) fn poll(mut keys:Vec<KeyState>,focused:bool,gameplay:impl Fn()->bool)->Vec<KeyState>{
    thread_local!{static POLL:std::cell::RefCell<PollState>=std::cell::RefCell::new(PollState::default());}
    let map=snapshot();
    let mut held=[false;256];
    for k in &keys{held[usize::from(k.virtual_key)]=true;}
    let alt=keys.iter().any(|k|super::is_alt(k.virtual_key));
    let wants_gameplay=Action::ALL.into_iter().any(|a|a!=Action::Panel&&a!=Action::AdvisorDismiss&&map.key(a).is_some_and(|v|held[usize::from(v.vk())]));
    let ctx=context(focused,alt,wants_gameplay&&gameplay());
    let mut watch=[false;256];let mut eligible=[false;256];
    for a in WINDOW_ACTIONS{
        if let Some(key)=map.key(a){let i=usize::from(key.vk());watch[i]=true;eligible[i]=map.active_first_on_route(key.vk(),&ctx,Route::Window).is_some();}
    }
    // Only physical samples go into the bridge. If the window rejects a
    // short sampled tap the original scan is replayed to the title, not to the
    // hotkey owner; drop replay across modal/capture/foreground changes.
    let mut samples=[(0u8,0u32);256];let n=keys.len().min(samples.len());
    for (slot,key) in samples.iter_mut().zip(&keys){*slot=(key.virtual_key,key.scan_code);}
    POLL.with_borrow_mut(|state|{
        let first=!state.focused;
        if first{eligible.fill(false)}
        let bridge=BRIDGE.host(focused,&samples[..n],&watch,&eligible,now());
        state.sample(&held,focused,|vk|{
            // Preserve existing explicit F6/F8 debug aliases: an accepted
            // debug poll action does not suppress the window callback itself.
            let mut taken=false;
            for route in [Route::Poll,Route::Render]{
                if let Some(a)=map.active_first_on_route(vk,&ctx,route){taken|=poll_action(a);}
            }
            taken
        });
        for k in &keys{if state.taken[usize::from(k.virtual_key)]&&watch[usize::from(k.virtual_key)]{BRIDGE.host_owned(k.virtual_key);}}
        keys.retain(|k|bridge.visible[usize::from(k.virtual_key)]&&!state.taken[usize::from(k.virtual_key)]);
        if focused&&!first&&!mnk::menu_open()&&!mnk::capturing_rebind()&&!larp_gpu::pipeline::holding_input(){
            for (vk,scan_code) in bridge.replay { if !state.taken[usize::from(vk)] {keys.push(KeyState{virtual_key:vk,scan_code,..Default::default()});} }
        }
    });
    keys
}
#[cfg(windows)]
pub(super) fn window_event(hwnd:windows_sys::Win32::Foundation::HWND,message:u32,wparam:usize,lparam:isize,
    mut invoke:impl FnMut(Action)->bool)->bool{
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    let _=hwnd;
    if message==wm::WM_ACTIVATEAPP&&wparam==0{BRIDGE.focus_lost();return false}
    let Ok(vk)=u8::try_from(wparam) else{return false};
    if Key::from_vk(vk).is_none(){return false}
    if matches!(message,wm::WM_KEYUP|wm::WM_SYSKEYUP){return BRIDGE.window_up(vk,now())}
    if !matches!(message,wm::WM_KEYDOWN|wm::WM_SYSKEYDOWN){return false}
    let alt=lparam&(1<<29)!=0||unsafe{GetKeyState(0x12)}<0;
    let map=snapshot();
    let age=unsafe{GetTickCount()}.wrapping_sub(unsafe{wm::GetMessageTime()} as u32);
    let ctx=context(super::host::focused(),alt,crate::mouselook::pad_gameplay());
    let action=if u64::from(age)<=window_race::WAIT_MS{map.active_first_on_route(vk,&ctx,Route::Window)}else{None};
    match BRIDGE.window_down(vk,lparam&(1<<30)!=0,action.is_some(),now()){
        Window::Consume=>true,Window::Pass=>false,Window::Dispatch(ticket)=>{
            let accepted=action.is_some_and(&mut invoke);
            BRIDGE.finish(ticket,accepted);accepted
        }
    }
}
