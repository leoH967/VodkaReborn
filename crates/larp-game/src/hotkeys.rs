//! Isolated, dependency-free Reborn hotkey configuration and routing policy.
//! No Win32 hook, global hotkey registration, file writes, or gameplay dependency.
//! Copy/wire into both renderers only after reviewing their actual call sites.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renderer { Classic, Native }
impl Renderer {
    pub const fn name(self) -> &'static str { match self { Self::Classic=>"classic", Self::Native=>"native" } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key(u8);
impl Key {
    pub const fn vk(self)->u8 { self.0 }
    pub const fn from_vk(vk:u8)->Option<Self> {
        if matches!(vk,0x70..=0x87|0x2d|0x24|0x23|0x21|0x22|0x13|0x91|0x2c|0xdb|0xdd) { Some(Self(vk)) } else { None }
    }
    pub const fn function(number:u8)->Option<Self>{if number>=1&&number<=24 {Some(Self(0x6f+number))}else{None}}
    pub fn parse(value:&str)->Result<Option<Self>,Error>{
        let v=value.trim().to_ascii_lowercase();
        if matches!(v.as_str(),"off"|"none"|"disabled"){return Ok(None)}
        let vk=match v.as_str(){
            "insert"|"ins"=>0x2d,"home"=>0x24,"end"=>0x23,"pageup"|"pgup"|"page up"=>0x21,
            "pagedown"|"pgdn"|"page down"=>0x22,"pause"=>0x13,"scrolllock"|"scrlk"|"scroll lock"=>0x91,
            "printscreen"|"prtsc"|"print screen"=>0x2c,"lbracket"|"["=>0xdb,"rbracket"|"]"=>0xdd,
            _=>{
                let n=v.strip_prefix('f').and_then(|x|x.parse::<u8>().ok()).filter(|n|(1..=24).contains(n));
                return n.and_then(Self::function).map(Some).ok_or_else(||Error::UnknownKey(value.to_owned()))
            }
        };
        Ok(Some(Self(vk)))
    }
    pub fn name(self)->String{
        match self.0 {
            0x70..=0x87=>format!("F{}",self.0-0x6f),0x2d=>"Insert".into(),0x24=>"Home".into(),0x23=>"End".into(),
            0x21=>"PageUp".into(),0x22=>"PageDown".into(),0x13=>"Pause".into(),0x91=>"ScrollLock".into(),
            0x2c=>"PrintScreen".into(),0xdb=>"LBracket".into(),0xdd=>"RBracket".into(),
            _=>unreachable!("Key is constructed only through validated values"),
        }
    }
    pub const fn free_function_set(self)->bool { matches!(self.0,0x70..=0x77|0x7a|0x7b) }
    pub const fn menu_navigation(self)->bool { matches!(self.0,0x21..=0x24) }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Panel, SettingsMenu, Fullscreen, FrameLog, FirstPerson, PtToggle, PtSplit, ForceOnFoot,
    CursorCapture, VehicleAutoCenter, SensitivityDown, SensitivityUp, AdvisorDismiss,
    DiagnosticCapture, DiagnosticPassRecorder,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Route { Poll, Window, Render }
impl Action {
    // Deliberate priority for migrated duplicates: existing overlay wins,
    // then menu/fullscreen, then ordinary host actions. New duplicates rejected.
    pub const ALL:[Self;15]=[
        Self::Panel,Self::SettingsMenu,Self::Fullscreen,Self::FrameLog,Self::FirstPerson,Self::PtToggle,
        Self::PtSplit,Self::ForceOnFoot,Self::CursorCapture,Self::VehicleAutoCenter,Self::SensitivityDown,
        Self::SensitivityUp,Self::AdvisorDismiss,Self::DiagnosticCapture,Self::DiagnosticPassRecorder
    ];
    pub const fn id(self)->&'static str{
        match self{
            Self::Panel=>"panel_key",Self::SettingsMenu=>"menu_key",Self::Fullscreen=>"fullscreen_key",
            Self::FrameLog=>"frame_log_key",Self::FirstPerson=>"first_person_key",Self::PtToggle=>"pt_toggle_key",
            Self::PtSplit=>"pt_split_key",Self::ForceOnFoot=>"force_on_foot_key",Self::CursorCapture=>"cursor_capture_key",
            Self::VehicleAutoCenter=>"vehicle_auto_center_key",Self::SensitivityDown=>"sensitivity_down_key",
            Self::SensitivityUp=>"sensitivity_up_key",Self::AdvisorDismiss=>"advisor_dismiss_key",
            Self::DiagnosticCapture=>"diagnostic_capture_key",Self::DiagnosticPassRecorder=>"diagnostic_pass_recorder_key",
        }
    }
    pub fn from_id(id:&str)->Option<Self>{Self::ALL.into_iter().find(|a|a.id()==id)}
    pub const fn supported(self,r:Renderer)->bool{
        match self{
            Self::SettingsMenu|Self::Fullscreen|Self::FrameLog=>matches!(r,Renderer::Native),
            Self::FirstPerson|Self::PtToggle|Self::PtSplit|Self::ForceOnFoot|Self::AdvisorDismiss
                |Self::DiagnosticCapture|Self::DiagnosticPassRecorder=>matches!(r,Renderer::Classic),
            _=>true,
        }
    }
    pub const fn default_key(self,r:Renderer)->Option<Key>{
        if !self.supported(r){return None}
        let vk=match (self,r){
            (Self::Panel,_)=>0x78,(Self::SettingsMenu,_)=>0x79,(Self::Fullscreen,_)=>0x7a,
            (Self::FrameLog,_)=>0x75,(Self::FirstPerson,_)=>0x76,(Self::PtToggle,_)=>0x72,(Self::PtSplit,_)=>0x71,
            (Self::ForceOnFoot,_)=>0x74,(Self::CursorCapture,Renderer::Classic)=>0x75,
            (Self::CursorCapture,Renderer::Native)=>0x77,(Self::VehicleAutoCenter,Renderer::Classic)=>0x77,
            (Self::VehicleAutoCenter,Renderer::Native)=>0x76,(Self::SensitivityDown,_)=>0xdb,(Self::SensitivityUp,_)=>0xdd,
            (Self::AdvisorDismiss,_)=>0x7a,(Self::DiagnosticCapture,_)=>0x75,(Self::DiagnosticPassRecorder,_)=>0x77,
        };
        Some(Key(vk))
    }
    pub const fn route(self,r:Renderer)->Route{
        if matches!(r,Renderer::Native){return Route::Window}
        match self{
            Self::PtToggle|Self::PtSplit=>Route::Render,
            Self::ForceOnFoot|Self::CursorCapture|Self::VehicleAutoCenter|Self::SensitivityDown|Self::SensitivityUp=>Route::Window,
            _=>Route::Poll
        }
    }
    // A menu opener may not replace the menu's Home/End/Page Up/Page Down navigation.
    fn allowed(self,key:Key)->bool{ self!=Self::SettingsMenu || !key.menu_navigation() }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error{
    UnknownKey(String),UnknownAction(String),Unsupported(Action),DuplicateEdit(Action),
    Conflict{key:Key,first:Action,second:Action},GameplayConflict{key:Key,action:Action},
    InvalidMenuNavigation(Key),MissingVersion,WrongRenderer,MissingAction(Action),MalformedLine,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Conflict{pub key:Key,pub first:Action,pub second:Action}

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Map{
    renderer:Renderer,
    keys:[Option<Key>;Action::ALL.len()],
}
impl Map{
    pub fn defaults(renderer:Renderer)->Self{
        Self{renderer,keys:Action::ALL.map(|a|a.default_key(renderer))}
    }
    pub const fn renderer(&self)->Renderer{self.renderer}
    pub const fn key(&self,action:Action)->Option<Key>{self.keys[action as usize]}
    // Classic F10 is retired, not a supported action. Native's existing frame_log_key
    // textual F-number is imported to an actual virtual key, never interpreted as VK=6.
    pub fn migrate_legacy(renderer:Renderer,panel:Option<&str>,first_person:Option<&str>,frame_log:Option<&str>)->Result<Self,Error>{
        let mut map=Self::defaults(renderer);
        let set=|map:&mut Self,a:Action,v:Option<&str>|->Result<(),Error>{
            if !a.supported(renderer){return Ok(())}
            if let Some(v)=v{
                if !v.trim().eq_ignore_ascii_case("default"){
                    map.keys[a as usize]=Key::parse(v)?;
                }
            }
            Ok(())
        };
        // Old Native did not have mutable panel/first-person shortcut settings.
        if renderer==Renderer::Classic{
            set(&mut map,Action::Panel,panel)?;
            set(&mut map,Action::FirstPerson,first_person)?;
        }else{
            set(&mut map,Action::FrameLog,frame_log)?;
        }
        // Return legacy duplicates intact; runtime uses explicit precedence, UI shows conflict.
        Ok(map)
    }
    pub fn conflicts(&self)->Vec<Conflict>{
        let mut out=Vec::new();
        for(i,a)in Action::ALL.iter().copied().enumerate(){
            let Some(key)=self.key(a)else{continue};
            for b in Action::ALL.iter().copied().skip(i+1){
                if self.key(b)==Some(key)&&!legacy_diagnostics_pair(self.renderer,key,a,b){
                    out.push(Conflict{key,first:a,second:b});
                }
            }
        }
        out
    }
    /// All requested changes validate as one transaction. Previously migrated
    /// shadowing may remain until explicitly fixed; no new duplicate is accepted.
    /// Game bindings may be separately confirmed; built-in hotkey conflicts may not.
    pub fn update(&mut self,edits:&[(Action,Option<Key>)],known_game_keys:&[Key],accept_game_overlap:bool)->Result<(),Error>{
        let mut next=self.clone();
        let mut seen=[false;Action::ALL.len()];
        for &(action,key) in edits{
            if !action.supported(self.renderer){return Err(Error::Unsupported(action))}
            if std::mem::replace(&mut seen[action as usize],true){return Err(Error::DuplicateEdit(action))}
            if let Some(key)=key{
                if !action.allowed(key){return Err(Error::InvalidMenuNavigation(key))}
                if !accept_game_overlap && self.key(action)!=Some(key) && known_game_keys.contains(&key){
                    return Err(Error::GameplayConflict{key,action})
                }
            }
            next.keys[action as usize]=key;
        }
        let before=self.conflicts();
        if let Some(c)=next.conflicts().into_iter().find(|x|!before.contains(x)){
            return Err(Error::Conflict{key:c.key,first:c.first,second:c.second})
        }
        *self=next;
        Ok(())
    }
    /// Leaves F9/F10 (and unrelated chosen keys) unchanged. Every action mapped
    /// to F1–F8/F11/F12 is disabled, including diagnostics, so the preset
    /// genuinely frees those keys. Caller previews affected rows before saving.
    pub fn free_function_keys(&mut self)->Vec<Action>{
        let mut disabled=Vec::new();
        for a in Action::ALL{
            if self.key(a).is_some_and(Key::free_function_set){
                self.keys[a as usize]=None;disabled.push(a)
            }
        }
        disabled
    }
    /// Standalone complete per-renderer profile format. Existing graphics or
    /// keyboard binding INI files must not be rewritten by this parser.
    pub fn render(&self)->String{
        let mut out=format!("version=1\nrenderer={}\n",self.renderer.name());
        for action in Action::ALL{
            if action.supported(self.renderer){
                let value=self.key(action).map(Key::name).unwrap_or_else(||"off".into());
                out+=&format!("{}={}\n",action.id(),value);
            }
        }
        out
    }
    /// Strict loading into current/legacy known-good map; never partial apply.
    pub fn load(&mut self,text:&str)->Result<(),Error>{
        let mut version=None;let mut renderer=None;let mut edits=Vec::new();
        for raw in text.lines(){
            let line=raw.trim();if line.is_empty()||line.starts_with('#'){continue}
            let (name,value)=line.split_once('=').ok_or(Error::MalformedLine)?;
            let name=name.trim();let value=value.trim();
            match name{
                "version"=>{if version.replace(value).is_some(){return Err(Error::MalformedLine)}},
                "renderer"=>{if renderer.replace(value).is_some(){return Err(Error::MalformedLine)}},
                _=>{
                    let action=Action::from_id(name).ok_or_else(||Error::UnknownAction(name.into()))?;
                    edits.push((action,Key::parse(value)?));
                }
            }
        }
        if version!=Some("1"){return Err(Error::MissingVersion)}
        if renderer!=Some(self.renderer.name()){return Err(Error::WrongRenderer)}
        for a in Action::ALL.into_iter().filter(|a|a.supported(self.renderer)){
            if !edits.iter().any(|(x,_)|*x==a){return Err(Error::MissingAction(a))}
        }
        self.update(&edits,&[],true)
    }
    /// Actual selected runtime actions on this key, not every configured
    /// preference. Never calls disabled or unavailable features. Migrated
    /// aliases use priority and are not silently rewritten to disk.
    pub fn active_actions(&self,vk:u8,ctx:&Context)->Vec<Action>{
        let Some(key)=Key::from_vk(vk)else{return Vec::new()};
        if !ctx.focused||ctx.capturing||(ctx.alt&&vk==0x73){return Vec::new()}
        let mut actions=Vec::with_capacity(2);
        for a in Action::ALL{
            if self.key(a)!=Some(key)||!ctx.available(a,self.renderer,key){continue}
            if actions.is_empty()||actions.iter().all(|b|legacy_diagnostics_pair(self.renderer,key,a,*b)){
                actions.push(a)
            }
        }
        actions
    }
    pub fn active_on_route(&self,vk:u8,ctx:&Context,route:Route)->Vec<Action>{
        self.active_actions(vk,ctx).into_iter().filter(|a|a.route(self.renderer)==route).collect()
    }
}
fn legacy_diagnostics_pair(r:Renderer,key:Key,a:Action,b:Action)->bool{
    r==Renderer::Classic &&
       ((key.0==0x75 && ((a==Action::CursorCapture&&b==Action::DiagnosticCapture)||(b==Action::CursorCapture&&a==Action::DiagnosticCapture)))
       ||(key.0==0x77 && ((a==Action::VehicleAutoCenter&&b==Action::DiagnosticPassRecorder)||(b==Action::VehicleAutoCenter&&a==Action::DiagnosticPassRecorder))))
}

#[derive(Clone,Copy,Debug,Default)]
pub struct Context{
    pub focused:bool,pub menu_open:bool,pub capturing:bool,pub alt:bool,
    pub gameplay:bool,pub mnk_enabled:bool,pub mouse_captured:bool,pub vehicle_hook:bool,
    pub pt_available:bool,pub advisor_available:bool,pub frame_log_registered:bool,
    pub top_level_window:bool,pub diagnostic_capture:bool,pub diagnostic_passrec:bool,
}
impl Context{
    fn available(&self,a:Action,r:Renderer,key:Key)->bool{
        if !a.supported(r){return false}
        if self.menu_open{
            // Existing PageUp/PageDown/Home/End navigation wins in an open menu.
            if key.menu_navigation(){return false}
            if !matches!(a,Action::Panel|Action::SettingsMenu|Action::Fullscreen|Action::FrameLog){return false}
        }
        match a{
            Action::Panel|Action::SettingsMenu=>true,
            Action::Fullscreen=>self.top_level_window,
            Action::FrameLog=>self.frame_log_registered,
            Action::FirstPerson=>self.gameplay,
            Action::PtToggle|Action::PtSplit=>self.pt_available&&self.gameplay,
            Action::ForceOnFoot=>self.mnk_enabled&&self.gameplay,
            Action::CursorCapture=>if r==Renderer::Classic{self.mnk_enabled&&self.gameplay}else{true},
            Action::VehicleAutoCenter=>self.mnk_enabled&&(r==Renderer::Native||(self.vehicle_hook&&self.gameplay)),
            Action::SensitivityDown|Action::SensitivityUp=>self.mnk_enabled&&(r==Renderer::Native||(self.gameplay&&self.mouse_captured)),
            Action::AdvisorDismiss=>self.advisor_available,
            Action::DiagnosticCapture=>self.diagnostic_capture,
            Action::DiagnosticPassRecorder=>self.diagnostic_passrec,
        }
    }
}

/// One owner per actual input path. Poll physical state continuously even if
/// remapping/capturing/unfocused: a held key cannot trigger a new mapping.
/// Callbacks return true only if the action really took the press. A taken
/// press stays muted through its release, even if mapping changes; the next
/// press is free. Modal menu input/capture has its own existing mute path.
pub struct PressRouter{
    down:[bool;256],
    taken:[bool;256],
    focused:bool,
}
impl Default for PressRouter{
    fn default()->Self{Self{down:[false;256],taken:[false;256],focused:false}}
}
#[derive(Clone,Debug,Default,PartialEq,Eq)]
pub struct PollResult{pub fired:Vec<Action>,pub blocked:Vec<u8>}
impl PressRouter{
    pub fn sample(&mut self,keys:&[u8],map:&Map,ctx:&Context,route:Route,mut invoke:impl FnMut(Action)->bool)->PollResult{
        let mut now=[false;256];let mut out=PollResult::default();
        for &vk in keys{now[vk as usize]=true}
        for(i,&pressed)in now.iter().enumerate(){
            let vk=i as u8;
            if !pressed{self.taken[i]=false;continue}
            // On focus regain, everything already held is seeded, never dispatched.
            if !self.down[i]&&self.focused&&ctx.focused{
                for a in map.active_on_route(vk,ctx,route){
                    if invoke(a){self.taken[i]=true;out.fired.push(a)}
                }
            }
            if self.taken[i]{out.blocked.push(vk)}
        }
        self.down=now;self.focused=ctx.focused;
        out
    }
    pub fn was_taken(&self,vk:u8)->bool{self.taken[vk as usize]}
}

/// Event-driven window adapter: a first down may act; repeats and release
/// have exactly the same ownership as that press. The title's polled-key
/// filter reads was_taken (publish via existing synchronization in runtime).
pub struct WindowPressRouter{
    down:[bool;256],
    taken:[bool;256],
}
impl Default for WindowPressRouter{
    fn default()->Self{Self{down:[false;256],taken:[false;256]}}
}
#[derive(Clone,Debug,Default,PartialEq,Eq)]
pub struct WindowResult{pub fired:Vec<Action>,pub consume:bool}
impl WindowPressRouter{
    // On focus regain/after capture, seed physical held keys without acting.
    // Keys released while inactive must not stay muted permanently.
    pub fn seed(&mut self,keys:&[u8]){
        let mut now=[false;256];
        for &vk in keys{now[vk as usize]=true}
        for (i,&pressed) in now.iter().enumerate(){if !pressed{self.taken[i]=false}}
        self.down=now
    }
    pub fn event(&mut self,vk:u8,down:bool,repeat:bool,map:&Map,ctx:&Context,mut invoke:impl FnMut(Action)->bool)->WindowResult{
        let i=vk as usize;
        if !down{
            self.down[i]=false;
            return WindowResult{fired:Vec::new(),consume:std::mem::replace(&mut self.taken[i],false)}
        }
        let earlier=std::mem::replace(&mut self.down[i],true);
        let mut fired=Vec::new();
        if !earlier&&!repeat{
            for a in map.active_on_route(vk,ctx,Route::Window){
                if invoke(a){self.taken[i]=true;fired.push(a)}
            }
        }
        WindowResult{fired,consume:self.taken[i]}
    }
    pub fn was_taken(&self,vk:u8)->bool{self.taken[vk as usize]}
}

#[cfg(test)]
#[path="hotkey_tests.rs"]
mod tests;


impl Map {
    /// Effective legacy VK values from the actual title settings (including
    /// launch overrides) without allocation or re-parsing on a hot input poll.
    pub fn classic_legacy_vks(panel:u8,first_person:u8)->Self{
        let mut map=Self::defaults(Renderer::Classic);
        map.keys[Action::Panel as usize]=Key::from_vk(panel);
        map.keys[Action::FirstPerson as usize]=Key::from_vk(first_person);
        map
    }
    /// Same priority and explicit diagnostic aliases as active_actions,
    /// returning one owner on the requested route without allocating a Vec.
    pub fn active_first_on_route(&self,vk:u8,ctx:&Context,route:Route)->Option<Action>{
        let key=Key::from_vk(vk)?;
        if !ctx.focused||ctx.capturing||(ctx.alt&&vk==0x73){return None}
        let mut first=None;
        for a in Action::ALL{
            if self.key(a)!=Some(key)||!ctx.available(a,self.renderer,key){continue}
            let accepted=match first {
                None=>{first=Some(a);true},
                Some(b)=>legacy_diagnostics_pair(self.renderer,key,a,b),
            };
            if accepted&&a.route(self.renderer)==route{return Some(a)}
        }
        None
    }
}
#[path="hotkeys/window_race.rs"]
pub mod window_race;
#[path="hotkeys/profile.rs"]
pub mod profile;
