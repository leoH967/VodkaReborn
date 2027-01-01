//! Cross-lane keyboard arbitration for mapped window actions.
//!
//! Host GameInput GetAsyncKeyState and window WM_KEYDOWN/UP are independent.
//! Never pass a press to the title and then run a late window callback for it.
//! A host-observed candidate temporarily waits for the message (bounded 36ms).
//! If the window refuses, the title gets the held key or a one-poll replay of
//! its already-observed short tap. Accepted presses never replay. Once dispatch
//! starts, wait for its real result instead of timing it out into a double action.
//! No callback is executed under the bridge lock. The caller seeds its first
//! host scan on focus regain with eligible=false and does not inject replays
//! while modal/capturing; it cancels bridge state on real focus loss. Window
//! eligibility includes queued WM message age <= WAIT_MS (tick-wrap-safe),
//! and never dispatches stale/ambiguous or remap-held presses.
use std::{collections::VecDeque,sync::Mutex};

pub const WAIT_MS:u64=36;
const MATCH_MS:u64=250;
const MAX:usize=4;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum Phase{Pending,Dispatching,Taken,Pass}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Ticket{vk:u8,id:u64}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Window{Dispatch(Ticket),Pass,Consume}
#[derive(Clone,Copy,Debug)]
struct Press{
    id:u64,phase:Phase,born:u64,
    host_seen:bool,host_down:bool,host_delivered:bool,settled_by_poll_owner:bool,scan:u32,
    window_seen:bool,window_down:bool,
}
impl Press{
    fn new(id:u64,born:u64,phase:Phase)->Self{
        Self{id,phase,born,host_seen:false,host_down:false,host_delivered:false,settled_by_poll_owner:false,scan:0,window_seen:false,window_down:false}
    }
    fn expire(&mut self,now:u64){
        if self.phase==Phase::Pending&&now.saturating_sub(self.born)>=WAIT_MS{self.phase=Phase::Pass}
    }
    fn done(&self,now:u64)->bool{
        if matches!(self.phase,Phase::Pending|Phase::Dispatching){return false}
        let old=now.saturating_sub(self.born)>=MATCH_MS;
        let host_done=if self.host_seen{!self.host_down&&(self.phase==Phase::Taken||self.host_delivered||self.settled_by_poll_owner)}else{old};
        let window_done=if self.window_seen{!self.window_down}else{old};
        host_done&&window_done
    }
}
#[derive(Default)]
struct Slot{
    presses:VecDeque<Press>,
    host:Option<u64>,
    window:Option<u64>,
    // Overflow passes new input rather than accidentally matching it to a
    // much older unresolved press. Reset only after both lanes released.
    overflow:bool,
    raw_down:bool,
    wm_down:bool,
    replay_was_down:bool,
}
impl Slot{
    fn find(&mut self,id:u64)->Option<&mut Press>{self.presses.iter_mut().find(|p|p.id==id)}
    fn expire(&mut self,now:u64){for p in &mut self.presses{p.expire(now)}}
    fn prune(&mut self,now:u64){
        self.presses.retain(|p|!p.done(now));
        if self.overflow&&!self.raw_down&&!self.wm_down&&self.presses.is_empty(){self.overflow=false}
    }
    fn fresh(&mut self,id:u64,now:u64,phase:Phase)->Option<u64>{
        if self.presses.len()>=MAX{self.overflow=true;return None}
        if self.overflow{return None}
        self.presses.push_back(Press::new(id,now,phase));
        Some(id)
    }
}
struct State{slots:[Slot;256],serial:u64}
impl State{
    fn next(&mut self)->u64{self.serial=self.serial.wrapping_add(1).max(1);self.serial}
}
pub struct Bridge(Mutex<State>);
pub struct Host{
    /// Whether each physically held key is delivered this poll.
    pub visible:[bool;256],
    /// One-poll replay for a previously host-observed, withheld, rejected tap.
    /// Caller must represent these as the original scan codes, not host actions.
    pub replay:Vec<(u8,u32)>,
}
impl Default for Bridge{
    fn default()->Self{Self(Mutex::new(State{slots:std::array::from_fn(|_|Slot::default()),serial:0}))}
}
impl Bridge{
    pub fn focus_lost(&self){
        let mut st=self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Never inject a delayed tap into a different focus or menu context.
        for slot in &mut st.slots{*slot=Slot::default()}
        st.next();
    }
    pub fn host(&self,focused:bool,held:&[(u8,u32)],watch:&[bool;256],eligible:&[bool;256],now:u64)->Host{
        let mut out=Host{visible:[false;256],replay:Vec::new()};
        if !focused{self.focus_lost();return out}
        let mut raw=[None;256];
        for &(vk,scan) in held{raw[usize::from(vk)]=Some(scan)}
        let mut st=self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (i,physical) in raw.into_iter().enumerate(){
            // Allocate a token only for a new watched physical press.
            let new_id=if physical.is_some()&&!st.slots[i].raw_down&&watch[i]{Some(st.next())}else{None};
            let slot=&mut st.slots[i];
            if !watch[i]&&slot.presses.is_empty()&&!slot.overflow&&!slot.wm_down{
                // Ordinary keys do not pay queue/expiry work on every game poll.
                slot.raw_down=physical.is_some();
                slot.host=None;
                slot.replay_was_down=false;
                out.visible[i]=physical.is_some();
                continue
            }
            slot.expire(now);
            slot.prune(now);
            // A replay is one poll long; insert a release poll before another
            // replay or a newly delayed pass of this same tracked VK.
            let replay_gap=std::mem::take(&mut slot.replay_was_down);
            if let Some(scan)=physical{
                if !slot.raw_down{
                    slot.raw_down=true;
                    // Match a message-first press that is still physically
                    // down in the window. A previously released window-only
                    // press can't own a new raw physical down.
                    let match_id=slot.presses.iter().find(|p|p.window_seen&&p.window_down&&!p.host_seen).map(|p|p.id);
                    slot.host=match_id.or_else(||new_id.and_then(|id|slot.fresh(id,now,if eligible[i]{Phase::Pending}else{Phase::Pass})));
                    if let Some(id)=slot.host{
                        if let Some(p)=slot.find(id){p.host_seen=true;p.host_down=true;p.scan=scan}
                    }
                }
                out.visible[i]=if let Some(id)=slot.host {
                    match slot.find(id){
                        Some(p) if p.phase==Phase::Pass&&!replay_gap&&!p.settled_by_poll_owner=>{p.host_delivered=true;true}
                        Some(_)=>false,
                        None=>true,
                    }
                } else {true};
            }else if slot.raw_down{
                slot.raw_down=false;
                if let Some(id)=slot.host.take(){if let Some(p)=slot.find(id){p.host_down=false}}
            }
            // A rejected key released during Pending/Dispatching would otherwise
            // disappear. Replay only when a newer held physical press of this
            // same VK cannot merge with it.
            if physical.is_none()&&!replay_gap{
                if let Some(p)=slot.presses.iter_mut().find(|p|p.host_seen&&!p.host_down&&!p.host_delivered&&!p.settled_by_poll_owner&&p.phase==Phase::Pass){
                    out.replay.push((i as u8,p.scan));p.host_delivered=true;slot.replay_was_down=true;
                }
            }
            slot.prune(now);
        }
        out
    }
    /// Classic preserves an explicit debug/window alias. If the independent
    /// poll-side action actually accepted this raw press, reject/replay on the
    /// window side must not put it back in the title.
    pub fn host_owned(&self,vk:u8){
        let mut st=self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let slot=&mut st.slots[usize::from(vk)];
        if let Some(id)=slot.host{if let Some(p)=slot.find(id){p.settled_by_poll_owner=true}}
    }
    pub fn window_down(&self,vk:u8,repeat:bool,eligible:bool,now:u64)->Window{
        let mut st=self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let id=st.next();
        let slot=&mut st.slots[usize::from(vk)];
        slot.expire(now);
        slot.prune(now);
        if slot.wm_down||repeat {
            if !slot.wm_down {
                // Initial repeat means the first down was outside this focus.
                slot.wm_down=true;
                slot.window=slot.fresh(id,now,Phase::Pass);
                if let Some(id)=slot.window{if let Some(p)=slot.find(id){p.window_seen=true;p.window_down=true}}
            }
            return match slot.window.and_then(|id|slot.find(id)).map(|p|p.phase){
                Some(Phase::Taken|Phase::Dispatching)=>Window::Consume,_=>Window::Pass,
            }
        }
        slot.wm_down=true;
        if slot.overflow{slot.window=None;return Window::Pass}
        // Match oldest host-observed press lacking its message, including an
        // already-released short physical tap that was withheld while pending.
        let match_id=slot.presses.iter().find(|p|p.host_seen&&!p.window_seen&&(p.host_down||now.saturating_sub(p.born)<=MATCH_MS)).map(|p|p.id);
        let eligible=eligible&&!(slot.raw_down&&slot.host.is_none());
        slot.window=match_id.or_else(||slot.fresh(id,now,if eligible{Phase::Dispatching}else{Phase::Pass}));
        let Some(id)=slot.window else{return Window::Pass};
        let Some(p)=slot.find(id) else{return Window::Pass};
        p.window_seen=true;p.window_down=true;
        if p.phase==Phase::Pending{p.phase=if eligible{Phase::Dispatching}else{Phase::Pass}}
        match p.phase{
            Phase::Dispatching=>Window::Dispatch(Ticket{vk,id}),
            Phase::Taken=>Window::Consume,
            _=>Window::Pass,
        }
    }
    pub fn finish(&self,ticket:Ticket,accepted:bool){
        let mut st=self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(p)=st.slots[usize::from(ticket.vk)].find(ticket.id){
            if p.phase==Phase::Dispatching{p.phase=if accepted{Phase::Taken}else{Phase::Pass}}
        }
    }
    pub fn window_up(&self,vk:u8,now:u64)->bool{
        let mut st=self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let slot=&mut st.slots[usize::from(vk)];
        slot.wm_down=false;
        let consume=if let Some(id)=slot.window.take(){
            if let Some(p)=slot.find(id){p.window_down=false;matches!(p.phase,Phase::Taken|Phase::Dispatching)}else{false}
        }else{false};
        slot.prune(now);consume
    }
    /// Query only a real accepted physical press, never a Pending key.
    pub fn taken(&self,vk:u8)->bool{
        let st=self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        st.slots[usize::from(vk)].presses.iter().any(|p|p.phase==Phase::Taken&&(p.host_down||p.window_down))
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    const K:u8=0x78;
    fn one(value:bool)->[bool;256]{let mut a=[false;256];a[K as usize]=value;a}
    fn read(b:&Bridge,down:bool,eligible:bool,t:u64)->Host{
        b.host(true,if down{&[(K,0x43)]}else{&[]},&one(true),&one(eligible),t)
    }
    fn dispatch(w:Window)->Ticket{match w{Window::Dispatch(t)=>t,_=>panic!("not dispatch {w:?}")}}
    #[test]fn host_first_then_accept_never_leaks(){
        let b=Bridge::default();assert!(!read(&b,true,true,0).visible[K as usize]);let t=dispatch(b.window_down(K,false,true,4));
        b.finish(t,true);assert!(b.taken(K));assert!(!read(&b,true,true,8).visible[K as usize]);
        assert_eq!(b.window_down(K,true,true,9),Window::Consume);assert!(b.window_up(K,10));
        assert!(read(&b,false,true,16).replay.is_empty());
    }
    #[test]fn host_first_rejection_while_held_passes_original_key(){
        let b=Bridge::default();assert!(!read(&b,true,true,0).visible[K as usize]);
        let t=dispatch(b.window_down(K,false,true,3));b.finish(t,false);assert!(!b.taken(K));
        assert!(read(&b,true,true,8).visible[K as usize]);assert!(!b.window_up(K,10));
        assert!(read(&b,false,true,11).replay.is_empty());
    }
    #[test]fn rejected_short_tap_replays_once_with_original_scan(){
        let b=Bridge::default();assert!(!read(&b,true,true,0).visible[K as usize]);
        assert!(read(&b,false,true,3).replay.is_empty());
        let t=dispatch(b.window_down(K,false,true,4));b.finish(t,false);assert!(!b.window_up(K,5));
        assert_eq!(read(&b,false,true,8).replay,[(K,0x43)]);assert!(read(&b,false,true,16).replay.is_empty());
    }
    #[test]fn accepted_short_tap_never_replays(){
        let b=Bridge::default();assert!(!read(&b,true,true,0).visible[K as usize]);
        assert!(read(&b,false,true,3).replay.is_empty());
        let t=dispatch(b.window_down(K,false,true,4));b.finish(t,true);assert!(b.window_up(K,5));
        assert!(read(&b,false,true,8).replay.is_empty());
    }
    #[test]fn timeout_passes_and_late_window_does_not_act(){
        let b=Bridge::default();assert!(!read(&b,true,true,0).visible[K as usize]);
        assert!(read(&b,true,true,36).visible[K as usize]);assert_eq!(b.window_down(K,false,true,40),Window::Pass);
        assert!(!b.window_up(K,41));assert!(read(&b,false,true,43).replay.is_empty());
    }
    #[test]fn timeout_short_tap_replays_once(){
        let b=Bridge::default();assert!(!read(&b,true,true,0).visible[K as usize]);
        assert!(read(&b,false,true,3).replay.is_empty());assert_eq!(read(&b,false,true,36).replay,[(K,0x43)]);
        assert_eq!(b.window_down(K,false,true,40),Window::Pass);
    }
    #[test]fn window_first_accept_suppresses_next_raw(){
        let b=Bridge::default();let t=dispatch(b.window_down(K,false,true,0));b.finish(t,true);
        assert!(!read(&b,true,true,2).visible[K as usize]);assert!(b.window_up(K,3));
        assert!(!read(&b,true,true,4).visible[K as usize]);assert!(read(&b,false,true,5).replay.is_empty());
    }
    #[test]fn unavailable_first_raw_is_passed_and_later_context_cannot_steal(){
        let b=Bridge::default();assert!(read(&b,true,false,0).visible[K as usize]);
        assert_eq!(b.window_down(K,false,true,1),Window::Pass);
        assert!(!b.window_up(K,2));assert!(read(&b,false,false,3).replay.is_empty());
    }
    #[test]fn dispatching_does_not_timeout_into_both_actions(){
        let b=Bridge::default();assert!(!read(&b,true,true,0).visible[K as usize]);
        let t=dispatch(b.window_down(K,false,true,1));assert!(!read(&b,true,true,100).visible[K as usize]);
        b.finish(t,true);assert!(!read(&b,true,true,101).visible[K as usize]);
    }
    #[test]fn old_ticket_cannot_claim_new_press_after_focus_loss(){
        let b=Bridge::default();let old=dispatch(b.window_down(K,false,true,0));b.focus_lost();
        let fresh=dispatch(b.window_down(K,false,true,10));b.finish(old,true);assert!(!b.taken(K));b.finish(fresh,false);
        assert!(read(&b,true,true,11).visible[K as usize]);
    }
    #[test]fn accepted_classic_poll_alias_prevents_replay_after_window_reject(){
        let b=Bridge::default();assert!(!read(&b,true,true,0).visible[K as usize]);
        b.host_owned(K);
        let t=dispatch(b.window_down(K,false,true,2));b.finish(t,false);assert!(!b.window_up(K,3));
        assert!(!read(&b,true,true,4).visible[K as usize]);
        assert!(read(&b,false,true,5).replay.is_empty());
    }
    #[test]fn focus_loss_discards_pending_replay_and_disabling_frees_later_press(){
        let b=Bridge::default();assert!(!read(&b,true,true,0).visible[K as usize]);assert!(read(&b,false,true,1).replay.is_empty());
        b.focus_lost();assert!(read(&b,false,false,100).replay.is_empty());
        let out=b.host(true,&[(K,0x43)],&one(false),&one(false),110);assert!(out.visible[K as usize]);
    }
}
