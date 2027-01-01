//! Private build-time Native runtime input review. Never a product/release pin.
//! Absent inputs emit an empty table. An independently reviewed manifest digest
//! is required; a receipt cannot approve itself or substitute a different route.
//! The normal hotkey_pin_build module remains separate and unchanged.
use serde::{Deserialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io::Read, path::{Path,PathBuf}, process::Command};

type Result<T> = std::result::Result<T,String>;
const ROOT: &str = match option_env!("REBORN_PRIVATE_STAGE_ROOT") { Some(v) => v, None => "" };
const REVIEW: &str = match option_env!("REBORN_PRIVATE_SUPERVISOR_ROOT") { Some(v) => v, None => "" };
const SIDE: &str = "reborn-hotkeys-native.ini";
const MAX_JSON: u64 = 16 * 1024 * 1024;
const MAX_SMALL: u64 = 1024 * 1024;
const MAX_RAW: u64 = 1024 * 1024 * 1024;
const ACTIONS: [&str;8] = ["panel_key","menu_key","fullscreen_key","frame_log_key",
    "cursor_capture_key","vehicle_auto_center_key","sensitivity_down_key","sensitivity_up_key"];
const DEFAULTS: [&str;8] = ["F9","F10","F11","F6","F8","F7","LBracket","RBracket"];
const CONSUMERS: [&str;9] = [
    "crates/enginehook-settings/src/hotkeys.rs",
    "crates/enginehook-settings/src/hotkeys/profile.rs",
    "crates/enginehook-settings/src/hotkeys/runtime.rs",
    "crates/enginehook-settings/src/hotkeys/runtime/window_race.rs",
    "crates/enginehook-settings/src/hub.rs",
    "crates/enginehook-hle/src/modules/lifecycle.rs",
    "crates/enginehook-hle/src/modules/gameinput.rs",
    "crates/enginehook-hle/src/modules/gameinput/host.rs",
    "apps/enginehook/src/run/mod.rs",
];

#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Artifact { path: PathBuf, sha256: String }
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Deserialize)]
#[serde(rename_all="kebab-case")]
enum Route { FgOff, FgOn }
impl Route {
    fn name(self)->&'static str { match self {Self::FgOff=>"fg-off",Self::FgOn=>"fg-on"} }
    fn wrapper(self)->&'static str {match self {Self::FgOff=>"Launch-Native-Menu.ps1",Self::FgOn=>"Launch-Native-Fg.ps1"}}
    fn guard(self)->&'static str {match self {Self::FgOff=>"Guard-Manual-Menu-Template.ps1",Self::FgOn=>"Guard-FSRFG-Graphics-Custody-Hotkeys-Manual-Template.ps1"}}
    fn run_guard(self)->&'static str {match self {Self::FgOff=>"Guard-PERSONAL-NATIVE-MENU.ps1",Self::FgOn=>"Guard-FSRFG-Review.ps1"}}
    fn run_folder(self)->&'static str {match self {Self::FgOff=>"runs",Self::FgOn=>"fg-runs"}}
    fn outcome(self)->&'static str {match self {Self::FgOff=>"LIVE-POLICY2-OWN-MENU-RECEIPT.json",Self::FgOn=>"LIVE-FSRFG-REVIEW-RECEIPT.json"}}
}
#[derive(Clone,Copy,PartialEq,Eq,PartialOrd,Ord,Debug,Deserialize)]
#[serde(rename_all="kebab-case")]
enum Action { Panel, SettingsMenu, FrameLog }
impl Action {
    fn index(self)->usize {match self{Self::Panel=>0,Self::SettingsMenu=>1,Self::FrameLog=>3}}
    fn rust(self)->&'static str {match self{Self::Panel=>"Panel",Self::SettingsMenu=>"SettingsMenu",Self::FrameLog=>"FrameLog"}}
}
const BASELINE_ACTIONS:[Action;3]=[Action::Panel,Action::SettingsMenu,Action::FrameLog];
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Deserialize)]
#[serde(rename_all="kebab-case")]
enum Mode { Default, Remapped, Disabled }
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Deserialize)]
#[serde(rename_all="kebab-case")]
enum Check { DefaultAction, RemappedAction, OldKeyTitlePassthrough,
    DisabledDefaultTitlePassthrough, DisabledRemapTitlePassthrough,
    HeldRepeatOnce, FocusRegainNoUnexpectedAction }

#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Manifest {
    schema_version:u32, purpose:String, launcher_source_commit:String,
    launcher_build_id:String, routes:Vec<Review>,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Review {
    route:Route, runtime:Artifact, runtime_bytes:u64, source_commit:String, source_tree:String,
    source_root:PathBuf, source_files:Vec<SourceFile>, compiler_receipt:Artifact, compiler_log:Artifact,
    wrapper:Artifact, guard:Artifact, editable_actions:Vec<Action>,
    runs:Vec<Run>, observer_receipt:Artifact,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct SourceFile { relative_path:String, sha256:String }
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Run {
    mode:Mode, run_id:String, guard_copy:Artifact, profile_copy:Artifact,
    actual_guard_outcome:Artifact, observations:Vec<Observation>,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Observation {
    action:Action, check:Check, key:String, actual_action_count:u32,
    actual_title_key_down:bool, actual_title_key_up:bool,
    actual_foreground:bool, actual_release_observed:bool,
    actual_hold_repeat:bool, actual_focus_cycle:bool,
    evidence:Artifact,
}
// Independent observer seal, cross-bound to each raw actual run/profile snapshot.
// The digest is independently supplied at build, not derived by the generator.
// Neither a synthetic test nor a mere declaration of source integration suffices.
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct ObserverReceipt {
    schema_version:u32, purpose:String, route:Route, source_commit:String,
    source_tree:String, runtime_sha256:String, wrapper_sha256:String, guard_sha256:String,
    actual_gameplay:bool, actual_input_observed:bool, isolated_profile:bool,
    no_crash_or_guard_stop:bool, source_and_compiler_independently_reviewed:bool,
    profile_copy_independently_reviewed:bool, actual_title_passthrough_independently_reviewed:bool,
    all_originals_restored:bool, run_ids:Vec<String>, outcome_sha256:Vec<String>,
    profile_snapshot_sha256:Vec<String>, observation_sha256:Vec<String>,
}
pub(crate) struct Generated {pub(crate) code:String,pub(crate) inputs:Vec<PathBuf>}
fn require(ok:bool,why:&str)->Result<()> { if ok {Ok(())}else{Err(why.into())} }
fn hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|x|x.is_ascii_hexdigit())}
fn commit(s:&str)->bool {hex(s,40)&&s==s.to_ascii_lowercase()}
fn eq_sha(a:&str,b:&str)->bool{hex(a,64)&&hex(b,64)&&a.eq_ignore_ascii_case(b)}
fn sha(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
fn review_identity(source:&str,id:&str)->bool{
    if !commit(source)||id.len()!=27||!id.is_ascii()||id.get(..12)!=source.get(..12)||
        id.as_bytes()[12]!=b'-'||!id.as_bytes()[13..].iter().all(u8::is_ascii_digit){return false}
    let p=|a:usize,b:usize|id[a..b].parse::<u32>().unwrap();
    let y=p(13,17);let m=p(17,19);let d=p(19,21);
    let max=match m{1|3|5|7|8|10|12=>31,4|6|9|11=>30,2 if y%4==0&&(y%100!=0||y%400==0)=>29,2=>28,_=>0};
    y>=1970&&d>=1&&d<=max&&p(21,23)<24&&p(23,25)<60&&p(25,27)<60
}
fn slash(p:&Path)->Result<String>{
    let s=p.to_str().ok_or("private path not UTF-8")?.replace('/',"\\");
    require(!s.contains(['\r','\n','\0'])&&!s.starts_with("\\\\")&&s.len()>3,
        "unexpected private path")?;
    require(s.as_bytes().get(1..3)==Some(b":\\")&&s.as_bytes()[0].is_ascii_alphabetic()&&
        s[3..].split('\\').all(|x|!x.is_empty()&&x!="."&&x!=".."&&!x.ends_with(['.',' '])&&!x.contains(':')),
        "non-canonical private path")?;
    Ok(s)
}
fn exact_path(p:&Path,wanted:&Path)->bool{
    slash(p).ok().zip(slash(wanted).ok()).is_some_and(|(a,b)|a.eq_ignore_ascii_case(&b))
}
fn in_root(p:&Path,root:&str)->bool{
    !root.is_empty() && slash(Path::new(root)).is_ok_and(|r| slash(p).is_ok_and(|s|s.to_ascii_lowercase().starts_with(&(r.to_ascii_lowercase()+"\\"))))
}
fn ordinary_path(p:&Path,is_dir:bool)->Result<fs::Metadata>{
    require(p.is_absolute()&&in_root(p,ROOT),"private proof input outside exact Windows stage")?;
    for a in p.ancestors(){
        let m=fs::symlink_metadata(a).map_err(|e|format!("private path {}: {e}",a.display()))?;
        require(!m.file_type().is_symlink(),"private proof symlink refused")?;
        #[cfg(windows)] {
            use std::os::windows::fs::MetadataExt;
            require(m.file_attributes()&0x400==0,"private proof reparse point refused")?;
        }
    }
    let m=fs::metadata(p).map_err(|e|e.to_string())?;
    require(if is_dir{m.is_dir()}else{m.is_file()},"private proof expected ordinary path type")?;
    Ok(m)
}
fn bytes(a:&Artifact,max:u64,inputs:&mut Vec<PathBuf>)->Result<Vec<u8>>{
    require(hex(&a.sha256,64),"invalid private artifact SHA256")?;
    let m=ordinary_path(&a.path,false)?;
    require(m.len()>0&&m.len()<=max,"private artifact size refused")?;
    let mut b=Vec::with_capacity(m.len() as usize);
    fs::File::open(&a.path).map_err(|e|e.to_string())?.take(max+1).read_to_end(&mut b).map_err(|e|e.to_string())?;
    require(b.len() as u64==m.len()&&eq_sha(&sha(&b),&a.sha256),"private artifact digest/size mismatch")?;
    inputs.push(a.path.clone());Ok(b)
}
fn artifact_size(a:&Artifact,max:u64,inputs:&mut Vec<PathBuf>)->Result<u64>{
    require(hex(&a.sha256,64),"invalid private artifact SHA256")?;
    let m=ordinary_path(&a.path,false)?;
    require(m.len()>0&&m.len()<=max,"private artifact size refused")?;
    let mut f=fs::File::open(&a.path).map_err(|e|e.to_string())?;let mut h=Sha256::new();
    let mut b=[0u8;65536];let mut total=0u64;
    loop{let n=f.read(&mut b).map_err(|e|e.to_string())?;if n==0{break}total+=n as u64;
        require(total<=m.len(),"private artifact length changed")?;h.update(&b[..n]);}
    require(total==m.len()&&eq_sha(&format!("{:x}",h.finalize()),&a.sha256),"private artifact digest mismatch")?;
    inputs.push(a.path.clone());Ok(total)
}
fn json<T:DeserializeOwned>(a:&Artifact,inputs:&mut Vec<PathBuf>)->Result<T>{
    serde_json::from_slice(&bytes(a,MAX_JSON,inputs)?).map_err(|e|format!("private receipt JSON: {e}"))
}
fn valid_relative(p:&str)->bool{
    !p.is_empty()&&!p.contains(['\\',':','\r','\n','\0'])&&
    p.split('/').all(|x|!x.is_empty()&&x!="."&&x!=".."&&!x.starts_with('-'))
}
fn git(root:&Path,args:&[&str])->Result<Vec<u8>>{
    let output=Command::new("git").arg("-C").arg(root).arg("--no-pager")
        .args(["-c","core.hooksPath=NUL","-c","core.fsmonitor=false"]).args(args)
        .env("GIT_OPTIONAL_LOCKS","0").env("GIT_TERMINAL_PROMPT","0")
        .output().map_err(|e|format!("private exact source Git: {e}"))?;
    require(output.status.success()&&output.stdout.len()<=8*1024*1024,"private exact source Git read refused")?;
    Ok(output.stdout)
}
fn source(r:&Review,inputs:&mut Vec<PathBuf>)->Result<()>{
    ordinary_path(&r.source_root,true)?;
    let tree=git(&r.source_root,&["rev-parse",&format!("{}^{{tree}}",r.source_commit)])?;
    require(std::str::from_utf8(&tree).is_ok_and(|s|s.trim()==r.source_tree),"source Git commit/tree mismatch")?;
    let mut paths=BTreeSet::new();
    require(r.source_files.len()>=CONSUMERS.len()&&r.source_files.len()<=24,"private reviewed consumer source list size")?;
    for file in &r.source_files{
        require(valid_relative(&file.relative_path)&&hex(&file.sha256,64)&&paths.insert(file.relative_path.as_str()),"invalid/duplicate consumer source path")?;
        let blob=git(&r.source_root,&["show",&format!("{}:{}",r.source_commit,file.relative_path)])?;
        require(!blob.is_empty()&&eq_sha(&sha(&blob),&file.sha256),"exact compiled consumer source differs")?;
        let t=std::str::from_utf8(&blob).map_err(|_|"consumer source non-UTF8")?;
        let expected:&[&str]=match file.relative_path.as_str(){
            "crates/enginehook-settings/src/hotkeys.rs"=>&["pub enum Action","SettingsMenu","FrameLog","pub fn load","pub fn render"],
            "crates/enginehook-settings/src/hotkeys/profile.rs"=>&["reborn-hotkeys-native.ini","Loaded::Valid","map.load"],
            "crates/enginehook-settings/src/hotkeys/runtime.rs"=>&["profile::read","PROFILE.store","pub fn action","pub fn mapped_keys","pub fn host"],
            "crates/enginehook-settings/src/hotkeys/runtime/window_race.rs"=>&["pub fn window_down","pub fn window_up","pub fn finish","pub fn host"],
            "crates/enginehook-settings/src/hub.rs"=>&["hotkeys::key(Action::Panel)","hotkeys::key(Action::SettingsMenu)","hotkeys::key(Action::FrameLog)","on_frame_log_key"],
            "crates/enginehook-hle/src/modules/lifecycle.rs"=>&["fn reborn_hotkey","keys::action","keys::down","keys::finish","keys::up","hub::key"],
            "crates/enginehook-hle/src/modules/gameinput.rs"=>&["mod host"],
            "crates/enginehook-hle/src/modules/gameinput/host.rs"=>&["hotkeys::runtime::host","self.keyboard.held","frame_log_live"],
            "apps/enginehook/src/run/mod.rs"=>&["hotkeys::runtime::prepare_from_settings_path"],
            _=>&[],
        };
        require(expected.iter().all(|s|t.contains(s)),"compiled source missing actual private input consumer")?;
    }
    require(CONSUMERS.iter().all(|p|paths.contains(p)),"required actual input consumer file missing")?;
    // Git objects are immutable by commit; changing the source root/reference
    // still reruns this private check when Cargo sees the repo metadata change.
    let git_dir=r.source_root.join(".git");
    let head=git_dir.join("HEAD");
    if git_dir.is_file(){inputs.push(git_dir);}else if head.is_file(){inputs.push(head);}
    Ok(())
}
fn raw_build(r:&Review,inputs:&mut Vec<PathBuf>)->Result<()>{
    use serde_json::Value;
    let b:Value=json(&r.compiler_receipt,inputs)?;
    let log=bytes(&r.compiler_log,64*1024*1024,inputs)?;
    let text=String::from_utf8_lossy(&log);
    require(b["sourceCommit"].as_str()==Some(r.source_commit.as_str())&&b["tree"].as_str()==Some(r.source_tree.as_str())&&
        b["exitCode"].as_u64()==Some(0),"actual raw compiler source/exit mismatch")?;
    let log_expected=b.get("stderrSHA").or_else(||b.get("stderrSha")).or_else(||b.get("stderrSha256")).and_then(Value::as_str);
    require(log_expected.is_some_and(|h|eq_sha(h,&r.compiler_log.sha256)),"raw compiler log digest missing/differs")?;
    require(!text.is_empty()&&(text.contains("--crate-name enginehook")||text.contains("--crate-name=enginehook"))&&
        text.contains("x86_64-pc-windows-msvc"),"raw final Native compiler invocation not observed")?;
    let art=match r.route{
        Route::FgOn=>{
            require(b["actualSuccess"].as_bool()==Some(true)&&b["productMarkerAbsent"].as_bool()==Some(true)&&
                b["noGame"].as_bool()==Some(true)&&b["noInstall"].as_bool()==Some(true)&&
                b["noProductPin"].as_bool()==Some(true)&&b["ownedRemaining"].as_u64()==Some(0)&&
                b["remainingRelevant"].as_u64()==Some(0)&&b["sourceVerifiedAfter"].as_bool()==Some(true)&&
                b["localSdkAndCargoInputsVerifiedAfter"].as_bool()==Some(true)&&
                b["features"].as_str()==Some("nvidia,native-sr-nr,native-fg316-distinct-sr,enginehook-d3d12/diagnostics"),
                "private FG actual compiler receipt refused")?;
            let cfg=b["actualCompilerCfgProof"].as_array().ok_or("actual compiler cfg missing")?;
            require(cfg.len()==3,"unexpected compiler cfg rows")?;
            let mut seen=BTreeSet::new();
            for row in cfg{
                let c=row["crate"].as_str().ok_or("missing compiler crate")?;
                require(["enginehook","enginehook_adapter","enginehook_d3d12"].contains(&c)&&seen.insert(c)&&
                    row["diagnostics"].as_bool()==Some(c=="enginehook_d3d12")&&row["nativeFg316"].as_bool()==Some(true)&&
                    row["nativeFg316DistinctSr"].as_bool()==Some(true)&&row["nativeSrNr"].as_bool()==Some(true)&&
                    row["nativeSlfg"].as_bool()==Some(false),"actual compiler feature closure differs")?;
            }
            &b["PE"]
        }
        Route::FgOff=>{
            require(b["sourceClean"].as_bool()==Some(true)&&b["sourcePreflight"].as_bool()==Some(true)&&
                b["jobActiveFinal"].as_u64()==Some(0)&&b["stopReason"].is_null()&&
                b["productPinEligible"].as_bool()==Some(false)&&b["nativeSlfgFeatureSelected"].as_bool()==Some(false)&&
                b["nrRuntimeDefaultOff"].as_bool()==Some(true)&&b["noRuntimeProviderLoad"].as_bool()==Some(true)&&
                b["originalArchiveVerifiedAfter"].as_bool()==Some(true)&&b["noGame"].as_bool()==Some(true)&&
                b["features"].as_str()==Some("nvidia,native-sr-nr")&&b["artifact"]["x64PE"].as_bool()==Some(true)&&
                b["artifact"]["productMarkerPresent"].as_bool()==Some(false),"private Off actual compiler receipt refused")?;
            &b["artifact"]
        }
    };
    require(art["sha256"].as_str().is_some_and(|x|eq_sha(x,&r.runtime.sha256))&&
        art["bytes"].as_u64()==Some(r.runtime_bytes),"raw compiler PE identity differs")?;
    if let Some(path)=art["path"].as_str() {
        // FG compiler output can have an independently preserved exact-copy path;
        // require actual original compiler bytes too, rather than trusting a copy label.
        let original=Artifact{path:PathBuf::from(path),sha256:r.runtime.sha256.clone()};
        require(artifact_size(&original,MAX_RAW,inputs)?==r.runtime_bytes,"actual compiler output missing/differs")?;
    }else{return Err("raw compiler output path absent".into())}
    Ok(())
}
fn canonical_key(k:&str)->bool{
    matches!(k,"off"|"Insert"|"Home"|"End"|"PageUp"|"PageDown"|"Pause"|"ScrollLock"|"PrintScreen"|"LBracket"|"RBracket")||
    k.strip_prefix('F').and_then(|n|n.parse::<u8>().ok()).is_some_and(|v|(1..=24).contains(&v)&&k==format!("F{v}"))
}
fn profile(b:&[u8])->Result<[String;8]>{
    let t=std::str::from_utf8(b).map_err(|_|"Native hotkey profile UTF8")?;
    let lines=t.lines().collect::<Vec<_>>();
    require(lines.len()==10&&lines[0]=="version=1"&&lines[1]=="renderer=native","expected complete canonical Native profile")?;
    let mut keys:[String;8]=std::array::from_fn(|_|String::new());let mut seen=BTreeSet::new();
    for (i,action) in ACTIONS.iter().enumerate(){
        let (id,k)=lines[2+i].split_once('=').ok_or("profile missing action separator")?;
        require(id==*action&&canonical_key(k)&&
            (k=="off"||seen.insert(k))&&!(i==1&&matches!(k,"Home"|"End"|"PageUp"|"PageDown")),"profile action/key/conflict invalid")?;
        keys[i]=k.into();
    }Ok(keys)
}
fn mode_map(mode:Mode,map:&[String;8],editable:&BTreeSet<Action>,remap:Option<&[String;8]>)->Result<()>{
    for (i,d) in DEFAULTS.iter().enumerate(){
        let editing=editable.iter().any(|a|a.index()==i);
        match (mode,editing){
            (Mode::Default,_)|(_,false)=>require(map[i]==*d,"baseline/untested action changed")?,
            (Mode::Remapped,true)=>require(map[i]!="off"&&map[i]!=*d&& !DEFAULTS.contains(&map[i].as_str()),"remap is disabled/original/reserved")?,
            (Mode::Disabled,true)=>require(map[i]=="off"&&remap.is_some(),"unmapped action not truly disabled")?,
        }
    }Ok(())
}
fn wanted(mode:Mode,editable:&BTreeSet<Action>)->BTreeSet<(Action,Check)>{
    let mut out=BTreeSet::new();
    let actions:Vec<Action>=if mode==Mode::Default{BASELINE_ACTIONS.to_vec()}else{editable.iter().copied().collect()};
    for action in actions{
        let checks:&[Check]=match mode{
            Mode::Default=>&[Check::DefaultAction],
            Mode::Remapped=>&[Check::RemappedAction,Check::OldKeyTitlePassthrough,Check::HeldRepeatOnce,Check::FocusRegainNoUnexpectedAction],
            Mode::Disabled=>&[Check::DisabledDefaultTitlePassthrough,Check::DisabledRemapTitlePassthrough],
        };
        for check in checks{out.insert((action,*check));}
    }out
}
fn observation(o:&Observation,base:&[String;8],remap:&[String;8])->Result<()>{
    let i=o.action.index();
    let (key,actions,title,hold,focus)=match o.check{
        Check::DefaultAction=>(&base[i],1,false,false,false),
        Check::RemappedAction=>(&remap[i],1,false,false,false),
        Check::OldKeyTitlePassthrough|Check::DisabledDefaultTitlePassthrough=>(&base[i],0,true,false,false),
        Check::DisabledRemapTitlePassthrough=>(&remap[i],0,true,false,false),
        Check::HeldRepeatOnce=>(&remap[i],1,false,true,false),
        Check::FocusRegainNoUnexpectedAction=>(&remap[i],0,false,true,true),
    };
    let title_consistent=if focus {o.actual_title_key_down==o.actual_title_key_up}else{o.actual_title_key_down==title&&o.actual_title_key_up==title};
    require(o.key==*key&&o.actual_action_count==actions&&title_consistent&&o.actual_foreground&&o.actual_release_observed&&
        o.actual_hold_repeat==hold&&o.actual_focus_cycle==focus,
        "actual remap/unmap action, key ownership or focus/held proof differs")
}
fn run_id(s:&str)->bool{
    // wrapper allocator run-YYYYMMDDHHMMSSmmm-eighthex (not a traversal).
    s.len()==30&&s.starts_with("run-")&&s.as_bytes()[4..21].iter().all(u8::is_ascii_digit)&&
        s.as_bytes()[21]==b'-'&&s.as_bytes()[22..].iter().all(u8::is_ascii_hexdigit)
}
fn raw_outcome(r:&Review,run:&Run,dir:&Path,profile_bytes:u64,inputs:&mut Vec<PathBuf>)->Result<()>{
    use serde_json::Value;let v:Value=json(&run.actual_guard_outcome,inputs)?;
    require(v["candidateSha256"].as_str().is_some_and(|h|eq_sha(h,&r.runtime.sha256))&&
        v["sourceCommit"].as_str()==Some(r.source_commit.as_str())&&v["sourceTree"].as_str()==Some(r.source_tree.as_str())&&
        v["ownedRemaining"].as_u64()==Some(0)&&v["exitCode"].as_u64()==Some(0)&&
        v["failure"].is_null()&&v["actualChildStarted"].as_bool()==Some(true)&&
        v["framesInPlay"].as_u64().is_some_and(|n|n>0),
        "actual guard run did not complete gameplay cleanly for this runtime")?;
    let required:&[&str]=match r.route{
        Route::FgOn=>&["restored","allRestoreVerified","actualMatchingTitleAndProxyExtent",
            "actualFirstPresent","actualUserPlayReview"],
        Route::FgOff=>&["originalImagesAndTempRestored","privateStageRestored","titleImmutableVerified",
            "largeStoresVerified","originalUserSaveSettingsVerified","menuPrivateFilesReverified","firstTitlePresent","manualUserPlay"],
    };
    require(required.iter().all(|x|v[*x].as_bool()==Some(true)),"actual guard restoration/title proof refused")?;
    if r.route==Route::FgOn{require(v["guardStopped"].as_bool()==Some(false),"FG actual guard stopped")?;}
    if let Some(id)=v["runId"].as_str(){require(id==run.run_id,"guard run ID differs")?;}
    // Actual fresh guarded sidecar copy evidence, not proof of runtime input by
    // itself. Retain a distinct immutable profile snapshot inside each run.
    let flags=["hotkeyProfileCopyRequested","hotkeyProfileCopyVerified","hotkeyProfileSourceUnchanged",
        "hotkeyProfileSingleLink","hotkeyProfileBeforeGameSpawn"];
    let data=dir.join("data");
    require(flags.iter().all(|x|v[*x].as_bool()==Some(true))&&
        v["hotkeyProfileSourceSha256"].as_str().is_some_and(|x|eq_sha(x,&run.profile_copy.sha256))&&
        v["hotkeyProfileCopySha256"].as_str().is_some_and(|x|eq_sha(x,&run.profile_copy.sha256))&&
        v["hotkeyRequestSHA"].as_str().is_some_and(|x|hex(x,64))&&
        v["hotkeyProfileBytes"].as_u64()==Some(profile_bytes)&&
        v["hotkeyProfileCopyPath"].as_str().is_some_and(|p|exact_path(Path::new(p),&data.join(SIDE)))&&
        v["hotkeyProfileArchivePath"].as_str().is_some_and(|p|exact_path(Path::new(p),&run.profile_copy.path))&&
        v["hotkeyProfileArchiveSha256"].as_str().is_some_and(|x|eq_sha(x,&run.profile_copy.sha256))&&
        v["privateData"].as_str().is_some_and(|p|exact_path(Path::new(p),&data)),
        "actual guard copied sidecar evidence/path differs")?;
    Ok(())
}
fn same_set(from:&[String],want:&BTreeSet<String>,digest:bool)->bool{
    let actual:BTreeSet<_>=from.iter().map(|s|if digest{s.to_ascii_lowercase()}else{s.clone()}).collect();
    actual.len()==from.len()&&&actual==want
}
fn route_review(r:&Review,inputs:&mut Vec<PathBuf>)->Result<()>{
    require(commit(&r.source_commit)&&commit(&r.source_tree)&&r.runtime_bytes>0&&
        r.runtime.path.file_name().and_then(|x|x.to_str())==Some("enginehook.exe"),"actual private Native runtime identity")?;
    require(exact_path(&r.wrapper.path,&Path::new(REVIEW).join(r.route.wrapper()))&&
        exact_path(&r.guard.path,&Path::new(REVIEW).join(r.route.guard())),"private route wrapper/guard path mismatch")?;
    artifact_size(&r.wrapper,MAX_SMALL,inputs)?;artifact_size(&r.guard,MAX_SMALL,inputs)?;
    require(artifact_size(&r.runtime,MAX_RAW,inputs)?==r.runtime_bytes,"actual Native runtime byte count differs")?;
    let editable:BTreeSet<_>=r.editable_actions.iter().copied().collect();
    require(!editable.is_empty()&&editable.len()==r.editable_actions.len()&&editable.len()<=3,"private editable subset invalid")?;
    source(r,inputs)?;raw_build(r,inputs)?;
    require(r.runs.len()==3,"three actual guarded Native profile runs required")?;
    let mut modes=BTreeSet::new();let mut ids=BTreeSet::new();let mut outcomes=BTreeSet::new();
    let mut copies=BTreeSet::new();let mut observation_shas=BTreeSet::new();
    let mut profile_maps=Vec::new();
    for run in &r.runs{
        require(run_id(&run.run_id)&&modes.insert(run.mode)&&ids.insert(run.run_id.clone()),"duplicate/invalid independent guard run")?;
        let dir=Path::new(REVIEW).join(r.route.run_folder()).join(&run.run_id);
        require(exact_path(&run.guard_copy.path,&dir.join(r.route.run_guard()))&&
            exact_path(&run.actual_guard_outcome.path,&dir.join(r.route.outcome()))&&
            exact_path(&run.profile_copy.path,&dir.join(SIDE)),"actual per-run profile/guard evidence path differs")?;
        require(eq_sha(&run.guard_copy.sha256,&r.guard.sha256),"actual run did not use approved guard")?;
        artifact_size(&run.guard_copy,MAX_SMALL,inputs)?;
        let copied=bytes(&run.profile_copy,64*1024,inputs)?;
        let p=profile(&copied)?;
        raw_outcome(r,run,&dir,copied.len() as u64,inputs)?;
        require(outcomes.insert(run.actual_guard_outcome.sha256.to_ascii_lowercase())&&
            copies.insert(run.profile_copy.sha256.to_ascii_lowercase()),"duplicate actual run/profile receipts")?;
        profile_maps.push((run.mode,p));
    }
    let get=|m|profile_maps.iter().find(|(v,_)|*v==m).map(|(_,p)|p).ok_or("missing exact mode");
    let base=get(Mode::Default)?;let remap=get(Mode::Remapped)?;let disabled=get(Mode::Disabled)?;
    mode_map(Mode::Default,base,&editable,None)?;mode_map(Mode::Remapped,remap,&editable,None)?;
    mode_map(Mode::Disabled,disabled,&editable,Some(remap))?;
    for run in &r.runs{
        let mut checks=BTreeSet::new();
        for o in &run.observations{
            require(checks.insert((o.action,o.check)),"duplicate actual action/input observation")?;
            observation(o,base,remap)?;
            // Raw observed video/log/screenshots are separately pinned. Never
            // accept a made-up status JSON in place of an independently observed run.
            let dir=Path::new(REVIEW).join(r.route.run_folder()).join(&run.run_id);
            require(slash(&dir).is_ok_and(|p|in_root(&o.evidence.path,&p))&&
                observation_shas.insert(o.evidence.sha256.to_ascii_lowercase()),"duplicate/out-of-run observation evidence")?;
            require(matches!(o.evidence.path.extension().and_then(|x|x.to_str()),
                Some("mp4"|"mkv"|"webm"|"log"|"etl"|"png"|"jpg")),"raw input observation evidence extension refused")?;
            artifact_size(&o.evidence,MAX_RAW,inputs)?;
        }
        require(checks==wanted(run.mode,&editable),"required per-action private live parity is incomplete")?;
    }
    let o:ObserverReceipt=json(&r.observer_receipt,inputs)?;
    require(o.schema_version==1&&o.purpose=="independently-observed-private-native-hotkey-parity"&&o.route==r.route&&
        o.source_commit==r.source_commit&&o.source_tree==r.source_tree&&eq_sha(&o.runtime_sha256,&r.runtime.sha256)&&
        eq_sha(&o.wrapper_sha256,&r.wrapper.sha256)&&eq_sha(&o.guard_sha256,&r.guard.sha256)&&o.actual_gameplay&&
        o.actual_input_observed&&o.isolated_profile&&o.no_crash_or_guard_stop&&o.source_and_compiler_independently_reviewed&&
        o.profile_copy_independently_reviewed&&o.actual_title_passthrough_independently_reviewed&&o.all_originals_restored&&
        same_set(&o.run_ids,&ids,false)&&same_set(&o.outcome_sha256,&outcomes,true)&&
        same_set(&o.profile_snapshot_sha256,&copies,true)&&same_set(&o.observation_sha256,&observation_shas,true),
        "independent exact original-restored actual input review missing")?;
    Ok(())
}
pub(crate) fn generate(private:bool,receipt:Option<&Path>,digest:Option<&str>,source:&str,build:&str)->Result<Generated>{
    let (path,digest)=match(receipt,digest){
        (None,None)=>return Ok(Generated{code:"&[]\n".into(),inputs:vec![]}),
        (Some(p),Some(h))=>(p,h),
        _=>return Err("both private hotkey review path and SHA256 required".into()),
    };
    require(private,"private hotkey reviews cannot be enabled on ordinary/product builds")?;
    require(slash(Path::new(ROOT)).is_ok() && slash(Path::new(REVIEW)).is_ok() && in_root(Path::new(REVIEW), ROOT),
        "exact private stage and supervisor roots required; supervisor must be inside stage")?;
    ordinary_path(Path::new(REVIEW), true)?;
    require(review_identity(source,build),"actual private launcher source/build identity required")?;
    let mut inputs=Vec::new();
    let m:Manifest=json(&Artifact{path:path.into(),sha256:digest.into()},&mut inputs)?;
    require(m.schema_version==1&&m.purpose=="private-native-hotkeys-only"&&m.launcher_source_commit==source&&
        m.launcher_build_id==build&&!m.routes.is_empty()&&m.routes.len()<=2,"private exact launcher review identity/schema mismatch")?;
    let mut routes=BTreeSet::new();let mut rows=String::from("&[\n");
    for r in &m.routes{
        require(routes.insert(r.route),"duplicate private route")?;
        route_review(r,&mut inputs)?;
        use std::fmt::Write as _;
        let a=r.editable_actions.iter().map(|v|format!("Action::{}",v.rust())).collect::<Vec<_>>().join(", ");
        let path=slash(&r.runtime.path)?;
        writeln!(rows,"    PrivateRuntimePin {{ route: {:?}, runtime_path: {:?}, sha256: {:?}, source_commit: {:?}, wrapper_sha256: {:?}, guard_sha256: {:?}, editable_actions: &[{}], review_sha256: {:?} }},",
            r.route.name(),path,r.runtime.sha256.to_ascii_lowercase(),r.source_commit,
            r.wrapper.sha256.to_ascii_lowercase(),r.guard.sha256.to_ascii_lowercase(),a,digest.to_ascii_lowercase()).unwrap();
    }
    rows.push_str("]\n");Ok(Generated{code:rows,inputs})
}
#[cfg(test)]
mod tests{
    use super::*;
    fn profile_text(keys:[&str;8])->Vec<u8>{
        let mut s="version=1\nrenderer=native\n".to_string();for(i,k)in keys.iter().enumerate(){s+=&format!("{}={k}\n",ACTIONS[i])}s.into_bytes()
    }
    #[test]fn default_and_product_are_fail_closed(){
        assert_eq!(generate(false,None,None,"dev","dev").unwrap().code,"&[]\n");
        assert_eq!(generate(true,None,None,"dev","dev").unwrap().code,"&[]\n");
        assert!(generate(true,None,Some("x"),"dev","dev").is_err());
        assert!(generate(false,Some(Path::new("fake")),Some("x"),"dev","dev").is_err());
    }
    #[test]fn exact_review_identity_real_calendar(){
        let c="0123456789abcdef0123456789abcdef01234567";
        assert!(review_identity(c,"0123456789ab-20261231164200"));
        assert!(!review_identity(c,"0123456789ab-20260230164200"));
        assert!(!review_identity(c,"0123456789ac-20261231164200"));
        assert!(!review_identity(c,"dev"));
    }
    #[test]fn exact_private_path_and_route_are_disjoint(){
        assert!(exact_path(Path::new(r"X:\IsolatedReview\Supervisor\Launch-Native-Fg.ps1"),Path::new(r"x:\isolatedreview\Supervisor\Launch-Native-Fg.ps1")));
        assert!(!in_root(Path::new(r"X:\IsolatedReview-evil\thing"),r"X:\IsolatedReview"));
        assert!(!in_root(Path::new(r"X:\IsolatedReview\..\thing"),r"X:\IsolatedReview"));
        assert!(!in_root(Path::new(r"X:\IsolatedReview\thing:stream"),r"X:\IsolatedReview"));
        assert_ne!(Route::FgOff.wrapper(),Route::FgOn.wrapper());
    }
    #[test]fn canonical_profiles_preserve_untested_actions(){
        let baseline=profile(&profile_text(DEFAULTS)).unwrap();
        let edit=BTreeSet::from([Action::Panel,Action::SettingsMenu,Action::FrameLog]);
        assert!(mode_map(Mode::Default,&baseline,&edit,None).is_ok());
        let mut r=DEFAULTS;r[0]="F1";r[1]="F2";r[3]="F3";
        let remap=profile(&profile_text(r)).unwrap();assert!(mode_map(Mode::Remapped,&remap,&edit,None).is_ok());
        let mut d=DEFAULTS;d[0]="off";d[1]="off";d[3]="off";
        let disabled=profile(&profile_text(d)).unwrap();assert!(mode_map(Mode::Disabled,&disabled,&edit,Some(&remap)).is_ok());
        d[2]="off";assert!(mode_map(Mode::Disabled,&profile(&profile_text(d)).unwrap(),&edit,Some(&remap)).is_err());
        r[1]="F1";assert!(profile(&profile_text(r)).is_err());
        r[1]="Home";assert!(profile(&profile_text(r)).is_err());
    }
    #[test]fn each_actual_action_needs_remap_old_and_disabled_passthrough_repeat_focus(){
        let all=BTreeSet::from(BASELINE_ACTIONS);let one=BTreeSet::from([Action::Panel]);
        assert_eq!(wanted(Mode::Default,&one).len(),3);
        assert_eq!(wanted(Mode::Remapped,&all).len(),12);assert_eq!(wanted(Mode::Disabled,&all).len(),6);
        assert_eq!(wanted(Mode::Remapped,&one).len(),4);
        assert!(!wanted(Mode::Remapped,&one).contains(&(Action::FrameLog,Check::RemappedAction)));
    }
    #[test]fn no_claim_from_absent_action_alone(){
        let a=profile(&profile_text(DEFAULTS)).unwrap();let mut b=DEFAULTS;b[0]="F1";
        let b=profile(&profile_text(b)).unwrap();
        let e=Artifact{path:"fictional.log".into(),sha256:"".into()};
        let mut o=Observation{action:Action::Panel,check:Check::OldKeyTitlePassthrough,key:"F9".into(),actual_action_count:0,
            actual_title_key_down:false,actual_title_key_up:false,actual_foreground:true,actual_release_observed:true,
            actual_hold_repeat:false,actual_focus_cycle:false,evidence:e};
        assert!(observation(&o,&a,&b).is_err());o.actual_title_key_down=true;o.actual_title_key_up=true;
        assert!(observation(&o,&a,&b).is_ok());o.actual_action_count=1;assert!(observation(&o,&a,&b).is_err());
    }
}
