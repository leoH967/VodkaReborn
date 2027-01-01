//! Browser accelerators are bypassed only on the focused main launcher
//! WebView during an explicit hotkey Record session. This is NOT a global
//! keyboard hook or runtime gameplay input handler. Never set Handled: the
//! original key event still belongs to the DOM capture/validation path.
use std::time::{Duration,Instant};
const RECORD_MAX:Duration=Duration::from_secs(25);

#[derive(Default)]
struct CaptureGate{generation:u64,active:Option<Lease>}
struct Lease{token:String,generation:u64,deadline:Instant,ready:bool}
impl CaptureGate{
    fn begin(&mut self,token:String,now:Instant)->u64{
        self.generation=self.generation.wrapping_add(1).max(1);
        let generation=self.generation;
        self.active=Some(Lease{token,generation,deadline:now+RECORD_MAX,ready:false});generation
    }
    fn ready(&mut self,generation:u64,now:Instant)->bool{
        let Some(lease)=self.active.as_mut().filter(|l|l.generation==generation&&now<l.deadline) else{return false};
        lease.ready=true;true
    }
    fn pending(&self,generation:u64,now:Instant)->bool{self.active.as_ref().is_some_and(|l|l.generation==generation&&now<l.deadline)}
    fn active(&self,generation:u64,now:Instant)->bool{
        self.active.as_ref().is_some_and(|l|l.generation==generation&&l.ready&&now<l.deadline)
    }
    fn end_token(&mut self,token:&str){if self.active.as_ref().is_some_and(|l|l.token==token){self.active=None}}
    fn end_generation(&mut self,generation:u64){if self.active.as_ref().is_some_and(|l|l.generation==generation){self.active=None}}
    fn end_all(&mut self){self.active=None}
}
fn valid_token(token:&str)->bool{token.len()==36&&token.bytes().enumerate().all(|(i,b)|if [8,13,18,23].contains(&i){b==b'-'}else{b.is_ascii_hexdigit()})}
fn function_key(vk:u32)->bool{(0x70..=0x87).contains(&vk)}

#[cfg(windows)]
mod win{
    use super::*;
    use std::{cell::RefCell,sync::{Mutex,mpsc}};
    use webview2_com::{AcceleratorKeyPressedEventHandler,Microsoft::Web::WebView2::Win32::{ICoreWebView2Controller,ICoreWebView2AcceleratorKeyPressedEventArgs2,COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP}};
    use windows_core::Interface;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    static GATE:Mutex<CaptureGate>=Mutex::new(CaptureGate{generation:0,active:None});
    fn gate()->std::sync::MutexGuard<'static,CaptureGate>{GATE.lock().unwrap_or_else(|e|{let mut gate=e.into_inner();gate.end_all();gate})}
    struct Registration{controller:ICoreWebView2Controller,registration:i64,token:String}
    // All COM access and add/remove happens in with_webview's UI apartment.
    // A stale callback after failed teardown is inert by generation identity.
    thread_local!{static REGISTRATION:RefCell<Option<Registration>>=const{RefCell::new(None)};}
    fn remove(token:Option<&str>)->Result<(),String>{
        REGISTRATION.with(|slot|{
            let mut slot=slot.borrow_mut();
            if slot.as_ref().is_some_and(|r|token.is_none_or(|t|t==r.token.as_str())){
                let r=slot.as_ref().expect("registration checked");
                unsafe{r.controller.remove_AcceleratorKeyPressed(r.registration)}.map_err(|e|e.to_string())?;
                *slot=None;
            }Ok(())
        })
    }
    fn unmodified()->bool{
        // Read modifier state only for this app-focused accelerator event.
        // No input monitoring, hooks, or OS-global shortcut registration.
        [0x10,0x11,0x12,0x5b,0x5c].into_iter().all(|key|unsafe{GetKeyState(key)}>=0)
    }
    fn register(controller:ICoreWebView2Controller,token:String,generation:u64)->Result<bool,String>{
        if !gate().pending(generation,Instant::now()){return Ok(false)}
        remove(None)?;
        let handler=AcceleratorKeyPressedEventHandler::create(Box::new(move|_,args|{
            if !gate().active(generation,Instant::now()){return Ok(())}
            let Some(args)=args else{return Ok(())};
            let mut kind=COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
            if unsafe{args.KeyEventKind(&mut kind)}.is_err()||kind!=COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN&&kind!=COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP{return Ok(())}
            let mut vk=0u32;
            if unsafe{args.VirtualKey(&mut vk)}.is_err()||!function_key(vk)||!unmodified(){return Ok(())}
            // This WebView2 API disables ONLY the browser feature accelerator
            // for this event and still delivers the real key to web content.
            // Downlevel browser without Args2 simply retains normal handling.
            if let Ok(args2)=args.cast::<ICoreWebView2AcceleratorKeyPressedEventArgs2>(){
                let _=unsafe{args2.SetIsBrowserAcceleratorKeyEnabled(false)};
            }Ok(())
        }));
        let mut registration=0i64;
        unsafe{controller.add_AcceleratorKeyPressed(&handler,&mut registration)}.map_err(|e|e.to_string())?;
        REGISTRATION.with(|slot|*slot.borrow_mut()=Some(Registration{controller,registration,token:token.clone()}));
        let ready=gate().ready(generation,Instant::now());
        if !ready{let _=remove(Some(&token));}
        Ok(ready)
    }
    pub(super) fn cancel_all(){gate().end_all()}
    pub(super) async fn set(window:tauri::WebviewWindow,token:String,active:bool)->Result<bool,String>{
        if !valid_token(&token)||window.label()!="main"{return Ok(false)}
        if !active{
            gate().end_token(&token);
            // Only remove the matching callback; an old queued cancel cannot
            // remove a newer Record session's registration.
            let _=window.with_webview(move |_|{let _=remove(Some(&token));});
            return Ok(false)
        }
        if !window.is_focused().unwrap_or(false){cancel_all();return Ok(false)}
        let generation=gate().begin(token.clone(),Instant::now());
        let (tx,rx)=mpsc::sync_channel(1);
        if let Err(error)=window.with_webview(move |view|{
            let result=register(view.controller(),token,generation);
            let _=tx.send(result);
        }){gate().end_generation(generation);return Err(error.to_string())}
        let received=tauri::async_runtime::spawn_blocking(move||rx.recv_timeout(Duration::from_secs(2))).await;
        match received{
            Ok(Ok(Ok(true)))=>Ok(true),
            Ok(Ok(Err(error)))=>{gate().end_generation(generation);Err(error)},
            _=>{gate().end_generation(generation);Ok(false)}
        }
    }
}
pub(crate) fn cancel_all(){#[cfg(windows)]win::cancel_all();}
pub(crate) async fn set(window:tauri::WebviewWindow,token:String,active:bool)->Result<bool,String>{
    #[cfg(windows)]{win::set(window,token,active).await}
    #[cfg(not(windows))]{let _=(window,token,active);Ok(false)}
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn record_gate_expires_and_rejects_stale_start(){let now=Instant::now();let mut g=CaptureGate::default();let a=g.begin("a".into(),now);assert!(g.pending(a,now));assert!(!g.active(a,now));assert!(g.ready(a,now));assert!(g.active(a,now));assert!(!g.active(a,now+RECORD_MAX));let b=g.begin("b".into(),now);assert!(!g.pending(a,now));assert!(!g.ready(a,now));assert!(g.ready(b,now));g.end_token("a");assert!(g.active(b,now));g.end_generation(a);assert!(g.active(b,now));g.end_all();assert!(!g.active(b,now));}
    #[test]fn only_unmodified_function_key_range_can_be_considered(){assert!(function_key(0x70));assert!(function_key(0x72));assert!(function_key(0x78));assert!(function_key(0x87));for vk in [0x1b,0x10,0x11,0x12,0x6f,0x88,0x41,0xff]{assert!(!function_key(vk));}assert!(valid_token("abcd1234-5678-4abc-abcd-0123456789ab"));assert!(!valid_token("not-a-session"));}
}
