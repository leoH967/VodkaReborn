//! Separate ordinary PRODUCT Native hotkey input review. Never accepts a
//! private guard, stock/Classic input suite, or test-only candidate plan as
//! approval. Reuses the unchanged exact marked Native compiler/stage checks.
use super::*;
use serde::Deserialize;
// Use the same actual single-VK parser/map as launcher IPC, not a second
// handwritten accepted-key table or a special F1/F3 proof-only UI domain.
#[allow(dead_code)]
#[path="../../../crates/larp-game/src/hotkeys.rs"]
mod key_model;

const PURPOSE:&str="product-native-hotkeys";
const ACTIONS:[&str;8]=["panel_key","menu_key","fullscreen_key","frame_log_key","cursor_capture_key","vehicle_auto_center_key","sensitivity_down_key","sensitivity_up_key"];
const DEFAULT:[&str;8]=["F9","F10","F11","F6","F8","F7","LBracket","RBracket"];
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct ProductManifest{
    schema_version:u32,purpose:String,launcher_source_commit:String,launcher_build_id:String,
    runtime:Runtime,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Closure{
    package_receipt:Artifact,provider_recipe:Artifact,provider_license:Artifact,
    provider_wrapper:Artifact,provider_effect:Artifact,provider_model:Artifact,
    menu_manifest:Artifact,menu_manifest_blake3:String,menu_asi:Artifact,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Input{
    schema_version:u32,purpose:String,source_commit:String,source_tree:String,build_id:String,
    native_profile:NativeProfile,runtime_sha256:String,closure:Closure,
    test_plan:Artifact,initial_copy_manifest:Artifact,isolated_data:PathBuf,review_root:PathBuf,
    actual_gameplay:bool,actual_input_observed:bool,actual_normal_product_play:bool,
    isolated_profile:bool,original_user_data_unchanged:bool,no_guard_or_crash:bool,
    runs:Vec<Run>,observer_receipt:Artifact,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct CandidateCopyReceipt{
    schema_version:u32,host_sha256:String,initial_copy_manifest_sha256:String,
    copied_existing_save:bool,source_preserved:bool,separate_writable_data:bool,no_hardlinks:bool,
}
#[derive(Clone,Copy,PartialEq,Eq,PartialOrd,Ord,Debug,Deserialize)]
#[serde(rename_all="lowercase")]
enum Mode{Baseline,Remapped,Disabled}
impl Mode{fn name(self)->&'static str{match self{Self::Baseline=>"baseline",Self::Remapped=>"remapped",Self::Disabled=>"disabled"}}}
#[derive(Clone,Copy,PartialEq,Eq,PartialOrd,Ord,Debug,Deserialize)]
#[serde(rename_all="kebab-case")]
enum Action{Panel,FrameLog,RetiredF10,OwnMenu}
impl Action{fn index(self)->Option<usize>{match self{Self::Panel=>Some(0),Self::FrameLog=>Some(3),Self::RetiredF10=>Some(1),Self::OwnMenu=>None}}}
#[derive(Clone,Copy,PartialEq,Eq,PartialOrd,Ord,Debug,Deserialize)]
#[serde(rename_all="kebab-case")]
enum Check{DefaultAction,RemappedAction,OldKeyTitlePassthrough,DisabledDefaultTitlePassthrough,
    DisabledRemapTitlePassthrough,HeldRepeatOnce,FocusRegainNoUnexpectedAction,
    RetiredDevF10TitlePassthrough,OwnMenuActivation}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Run{
    mode:Mode,run_id:String,profile_snapshot:Artifact,normal_play_log:Artifact,
    observed_exit_code:u32,owned_remaining:u32,actual_gameplay:bool,actual_normal_product_play:bool,
    actual_same_isolated_profile:bool,original_user_data_unchanged:bool,
    actual_product_provider_evaluated:bool,actual_own_menu_loaded:bool,
    observations:Vec<Observation>,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Observation{
    action:Action,check:Check,key:String,actual_action_count:u32,actual_title_key_down:bool,
    actual_title_key_up:bool,actual_foreground:bool,actual_release_observed:bool,
    actual_hold_repeat:bool,actual_focus_cycle:bool,evidence:Artifact,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Observer{
    schema_version:u32,purpose:String,source_commit:String,source_tree:String,build_id:String,runtime_sha256:String,
    test_plan_sha256:String,closure_sha256:Vec<String>,run_ids:Vec<String>,profile_sha256:Vec<String>,
    play_log_sha256:Vec<String>,observation_sha256:Vec<String>,
    actual_normal_product_play:bool,actual_gameplay_and_input_observed:bool,
    production_f10_passthrough_observed:bool,actual_own_menu_activation_observed:bool,
    exact_product_identity_reviewed:bool,original_user_data_unchanged:bool,no_guard_or_crash:bool,
}
fn eq(a:&str,b:&str)->bool{hash_text(a,64)&&hash_text(b,64)&&a.eq_ignore_ascii_case(b)}
fn named(a:&Artifact,name:&str)->Result<()>{
    require(a.path.file_name().and_then(|n|n.to_str())==Some(name),"exact product artifact name differs")
}
fn closure(c:&Closure,inputs:&mut Vec<PathBuf>)->Result<BTreeSet<String>>{
    named(&c.provider_wrapper,"reborn_native_dlss_sr_dx12.dll")?;
    named(&c.provider_effect,"amd_fidelityfx_upscaler_dx12.dll")?;
    named(&c.provider_model,"nvngx_dlss.dll")?;
    named(&c.menu_manifest,"reborn-native-menu.manifest")?;
    named(&c.menu_asi,"reborn-settings.asi")?;
    require(hash_text(&c.menu_manifest_blake3,64),"exact product menu manifest BLAKE3 missing")?;
    let mut out=BTreeSet::new();
    for a in [&c.package_receipt,&c.provider_recipe,&c.provider_license,&c.provider_wrapper,&c.provider_effect,&c.provider_model,&c.menu_manifest,&c.menu_asi]{
        evidence(a,inputs)?;
        require(out.insert(a.sha256.to_ascii_lowercase()),"duplicate product closure evidence")?;
    }
    // Runtime matching also independently verifies the active product
    // candidate's exact provider and sole menu inventory. A supplied BLAKE3
    // value is not a substitute for the actual menu file SHA.
    out.insert(c.menu_manifest_blake3.to_ascii_lowercase());
    Ok(out)
}
fn canonical_name(p:&Path)->Result<PathBuf>{
    require(p.is_absolute(),"product hotkey evidence path must be absolute")?;
    for a in p.ancestors(){
        let m=fs::symlink_metadata(a).map_err(|e|format!("product isolated evidence path {}: {e}",a.display()))?;
        require(!m.file_type().is_symlink(),"product isolated evidence link refused")?;
        #[cfg(windows)]{
            use std::os::windows::fs::MetadataExt;
            require(m.file_attributes()&0x400==0,"product isolated evidence reparse point refused")?;
        }
    }
    p.canonicalize().map_err(|e|e.to_string())
}
fn isolated_under(root:&Path,file:&Path)->Result<()>{
    let r=canonical_name(root)?;let f=canonical_name(file)?;
    require(f.starts_with(&r)&&f!=r,"product input evidence escaped unique review root")
}
fn profile_for(mode:Mode,b:&[u8])->Result<[String;8]>{
    let p=std::str::from_utf8(b).map_err(|_|"Native product profile UTF-8")?;
    let rows=p.lines().collect::<Vec<_>>();
    require(rows.len()==10&&rows[0]=="version=1"&&rows[1]=="renderer=native","expected complete Native product profile")?;
    let mut out:[String;8]=std::array::from_fn(|_|String::new());
    for(i,k)in ACTIONS.iter().enumerate(){
        let (name,val)=rows[2+i].split_once('=').ok_or("product profile row missing separator")?;
        require(name==*k,"product profile row identity differs")?;
        if mode==Mode::Remapped&&matches!(i,0|3){
            let canonical=key_model::Key::parse(val).ok().flatten().is_some_and(|key|key.name()==val);
            // Representative proof may use any real canonical single-VK key
            // not occupied by a default action. In particular both old F9
            // and F6 must be free, because the actual review proves each old
            // key's title passthrough; F10 remains reserved/retired.
            require(canonical&&!DEFAULT.contains(&val),"representative product remap must use a canonical free key")?;
        }else{
            let expected=if mode==Mode::Disabled&&matches!(i,0|3){"off"}else{DEFAULT[i]};
            require(val==expected,"product profile must change only Panel and FrameLog test assignments")?;
        }
        out[i]=val.into();
    }
    require(mode!=Mode::Remapped||out[0]!=out[3],"representative product remaps must use distinct keys")?;
    let mut map=key_model::Map::defaults(key_model::Renderer::Native);
    map.load(p).map_err(|e|format!("representative product profile does not pass actual runtime key model: {e:?}"))?;
    Ok(out)
}
fn wanted(mode:Mode)->BTreeSet<(Action,Check)>{
    let mut out=BTreeSet::new();
    match mode {
        Mode::Baseline=>{
            out.insert((Action::Panel,Check::DefaultAction));out.insert((Action::FrameLog,Check::DefaultAction));
            out.insert((Action::RetiredF10,Check::RetiredDevF10TitlePassthrough));
            out.insert((Action::OwnMenu,Check::OwnMenuActivation));
        }
        Mode::Remapped=>for a in [Action::Panel,Action::FrameLog]{
            for c in [Check::RemappedAction,Check::OldKeyTitlePassthrough,Check::HeldRepeatOnce,Check::FocusRegainNoUnexpectedAction]{out.insert((a,c));}
        },
        Mode::Disabled=>for a in [Action::Panel,Action::FrameLog]{
            for c in [Check::DisabledDefaultTitlePassthrough,Check::DisabledRemapTitlePassthrough]{out.insert((a,c));}
        },
    }
    out
}
fn observed(o:&Observation,base:&[String;8],remap:&[String;8])->Result<()>{
    let i=o.action.index();
    let default=i.map(|j|base[j].as_str()).unwrap_or("");
    let mapped=i.map(|j|remap[j].as_str()).unwrap_or("");
    let (key,count,title,hold,focus)=match (o.action,o.check){
        (Action::RetiredF10,Check::RetiredDevF10TitlePassthrough)=>("F10",0,true,false,false),
        (Action::OwnMenu,Check::OwnMenuActivation)=>("pause-settings",1,false,false,false),
        (Action::Panel|Action::FrameLog,Check::DefaultAction)=>(default,1,false,false,false),
        (Action::Panel|Action::FrameLog,Check::RemappedAction)=>(mapped,1,false,false,false),
        (Action::Panel|Action::FrameLog,Check::OldKeyTitlePassthrough|Check::DisabledDefaultTitlePassthrough)=>(default,0,true,false,false),
        (Action::Panel|Action::FrameLog,Check::DisabledRemapTitlePassthrough)=>(mapped,0,true,false,false),
        (Action::Panel|Action::FrameLog,Check::HeldRepeatOnce)=>(mapped,1,false,true,false),
        (Action::Panel|Action::FrameLog,Check::FocusRegainNoUnexpectedAction)=>(mapped,0,false,true,true),
        _=>return Err("incorrect product action/check pair".into()),
    };
    let title_ok=if focus{o.actual_title_key_down==o.actual_title_key_up}
        else{o.actual_title_key_down==title&&o.actual_title_key_up==title};
    require(o.key==key&&o.actual_action_count==count&&title_ok&&o.actual_foreground&&o.actual_release_observed&&
        o.actual_hold_repeat==hold&&o.actual_focus_cycle==focus,
        "product Native actual action, title down/up, held/focus or retired F10 evidence differs")
}
fn exact_set(rows:&[String],want:&BTreeSet<String>,hashes:bool)->bool{
    let set:BTreeSet<_>=rows.iter().map(|s|if hashes{s.to_ascii_lowercase()}else{s.clone()}).collect();
    rows.len()==set.len()&&&set==want
}
fn product_review(r:&Runtime,p:NativeProfile,size:u64,inputs:&mut Vec<PathBuf>)->Result<Input>{
    let q:Input=json(&r.input_receipt,inputs)?;
    require(q.schema_version==1&&q.purpose==PURPOSE&&q.source_commit==r.source_commit&&q.source_tree==r.source_tree&&
        q.build_id==r.build_id&&q.native_profile==p&&eq(&q.runtime_sha256,&r.executable.sha256)&&size>0&&
        q.actual_gameplay&&q.actual_input_observed&&q.actual_normal_product_play&&q.isolated_profile&&
        q.original_user_data_unchanged&&q.no_guard_or_crash&&q.runs.len()==3,
        "product normal title input identity or custody evidence absent")?;
    let closure=closure(&q.closure,inputs)?;
    let copy:CandidateCopyReceipt=json(&q.test_plan,inputs)?;
    evidence(&q.initial_copy_manifest,inputs)?;
    require(copy.schema_version==1&&eq(&copy.host_sha256,&q.runtime_sha256)&&
        eq(&copy.initial_copy_manifest_sha256,&q.initial_copy_manifest.sha256)&&copy.copied_existing_save&&
        copy.source_preserved&&copy.separate_writable_data&&copy.no_hardlinks,"exact product candidate initial data copy receipt missing")?;
    let data=canonical_name(&q.isolated_data)?;
    let parent=data.parent().ok_or("isolated product candidate parent missing")?;
    require(data.is_dir()&&data.file_name().and_then(|n|n.to_str())==Some("data")&&
        parent.file_name().and_then(|n|n.to_str()).is_some_and(|n|n.eq_ignore_ascii_case(&q.runtime_sha256[..16]))&&
        parent.parent().and_then(|p|p.file_name()).and_then(|n|n.to_str())==Some("candidate-review")&&
        canonical_name(&q.test_plan.path)?==parent.join("candidate-data-copy.json"),
        "isolated product data must be exact managed candidate-review copy")?;
    let review=canonical_name(&q.review_root)?;
    require(review.is_dir()&&!review.starts_with(&data)&&!data.starts_with(&review),
        "product raw review folder must be separate from live isolated data")?;
    let mut ids=BTreeSet::new();let mut modes=BTreeSet::new();let mut profiles=BTreeSet::new();
    let mut logs=BTreeSet::new();let mut raw=BTreeSet::new();let mut maps=Vec::new();
    for run in &q.runs{
        require(!run.run_id.is_empty()&&run.run_id.len()<=64&&run.run_id.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-')&&
            ids.insert(run.run_id.clone())&&modes.insert(run.mode)&&run.observed_exit_code==0&&run.owned_remaining==0&&
            run.actual_gameplay&&run.actual_normal_product_play&&run.actual_same_isolated_profile&&run.original_user_data_unchanged&&
            run.actual_product_provider_evaluated&&run.actual_own_menu_loaded,"product actual user Play case not clean")?;
        let dir=q.review_root.join(&run.run_id);
        for a in [&run.profile_snapshot,&run.normal_play_log]{isolated_under(&dir,&a.path)?;}
        let profile=bytes(&run.profile_snapshot,64*1024,inputs)?;
        maps.push((run.mode,profile_for(run.mode,&profile)?));
        require(profiles.insert(run.profile_snapshot.sha256.to_ascii_lowercase())&&
            logs.insert(run.normal_play_log.sha256.to_ascii_lowercase()),"duplicate product run/sidecar/log")?;
        let log=bytes(&run.normal_play_log,MAX_LOG,inputs)?;
        let log=std::str::from_utf8(&log).map_err(|_|"product normal title log UTF-8")?;
        require(log.contains("REBORN_PUBLIC_DLSS_SR actual-evaluate")&&log.contains("provider_id=0x5245424f524e5301")&&
            !log.contains("local-sr-provider-identity-changed")&&!log.contains("fg316-distinct-sr-identity"),
            "actual same normal product title provider identity/evaluation missing")?;
    }
    let read=|mode|maps.iter().find(|(m,_)|*m==mode).map(|(_,map)|map).ok_or("missing product input mode");
    let base=read(Mode::Baseline)?;let remap=read(Mode::Remapped)?;read(Mode::Disabled)?;
    for run in &q.runs{
        let mut checks=BTreeSet::new();let dir=q.review_root.join(&run.run_id);
        for o in &run.observations{
            require(checks.insert((o.action,o.check)),"duplicate product input observation")?;
            observed(o,base,remap)?;isolated_under(&dir,&o.evidence.path)?;
            require(raw.insert(o.evidence.sha256.to_ascii_lowercase())&&
                matches!(o.evidence.path.extension().and_then(|x|x.to_str()),Some("mp4"|"mkv"|"webm"|"log"|"etl"|"png"|"jpg")),
                "duplicate or unsupported actual product input observation artifact")?;
            evidence(&o.evidence,inputs)?;
        }
        require(checks==wanted(run.mode),"missing product Panel/FrameLog/F10/own menu live parity observations")?;
    }
    let o:Observer=json(&q.observer_receipt,inputs)?;
    require(o.schema_version==1&&o.purpose=="independently-observed-product-native-hotkey-parity"&&
        o.source_commit==q.source_commit&&o.source_tree==q.source_tree&&o.build_id==q.build_id&&eq(&o.runtime_sha256,&q.runtime_sha256)&&
        eq(&o.test_plan_sha256,&q.test_plan.sha256)&&exact_set(&o.closure_sha256,&closure,true)&&
        exact_set(&o.run_ids,&ids,false)&&exact_set(&o.profile_sha256,&profiles,true)&&exact_set(&o.play_log_sha256,&logs,true)&&
        exact_set(&o.observation_sha256,&raw,true)&&o.actual_normal_product_play&&o.actual_gameplay_and_input_observed&&
        o.production_f10_passthrough_observed&&o.actual_own_menu_activation_observed&&o.exact_product_identity_reviewed&&
        o.original_user_data_unchanged&&o.no_guard_or_crash,"independent product Native observed input/custody review missing")?;
    Ok(q)
}
pub(super) fn generate(normal_windows:bool,receipt:Option<&Path>,digest:Option<&str>,source:&str,build:&str)->Result<Generated>{
    let (path,digest)=match(receipt,digest){
        (None,None)=>return Ok(Generated{code:"&[]\n".into(),inputs:vec![]}),
        (Some(p),Some(h))=>(p,h),
        _=>return Err("both product Native hotkey review path and SHA256 required".into()),
    };
    require(normal_windows&&build_id(build,source),"product Native hotkey review requires ordinary exact Windows launcher, never private")?;
    let mut inputs=Vec::new();let m:ProductManifest=json(&Artifact{path:path.into(),sha256:digest.into()},&mut inputs)?;
    let r=&m.runtime;
    require(m.schema_version==1&&m.purpose==PURPOSE&&m.launcher_source_commit==source&&m.launcher_build_id==build&&
        r.renderer==Renderer::Native&&commit(&r.source_commit)&&commit(&r.source_tree)&&build_id(&r.build_id,&r.source_commit),
        "exact product Native marked review identity mismatch")?;
    let p=r.native_profile.ok_or("explicit product Native build profile missing")?;
    let size=runtime(&r.executable,Renderer::Native,Some(p),&r.build_id,&mut inputs)?;
    native_review(r,p,r.native_review.as_ref().ok_or("exact independent product marked build receipts required")?,size,&mut inputs)?;
    let stage:StageReceipt=json(&r.stage_receipt,&mut inputs)?;
    require(stage.schema_version==2&&stage.renderer==Renderer::Native&&stage.native_profile==Some(p)&&
        stage.source_commit==r.source_commit&&stage.source_tree==r.source_tree&&stage.build_id==r.build_id&&
        eq(&stage.runtime_sha256,&r.executable.sha256)&&stage.runtime_size==size&&stage.compiler_exit==0&&
        stage.actual_build&&stage.isolated_stage&&stage.source_tree_verified,"marked product Native stage receipt refused")?;
    let q=product_review(r,p,size,&mut inputs)?;
    let c=q.closure;
    let code=format!("&[ProductNativeHotkeyPin {{ runtime_sha256: {:?}, source_commit: {:?}, source_tree: {:?}, package_receipt_sha256: {:?}, provider_recipe_sha256: {:?}, provider_license_sha256: {:?}, provider_wrapper_sha256: {:?}, provider_effect_sha256: {:?}, provider_model_sha256: {:?}, menu_manifest_blake3: {:?}, menu_manifest_sha256: {:?}, menu_asi_sha256: {:?}, review_sha256: {:?} }}]\n",
        q.runtime_sha256,q.source_commit,q.source_tree,c.package_receipt.sha256,c.provider_recipe.sha256,c.provider_license.sha256,
        c.provider_wrapper.sha256,c.provider_effect.sha256,c.provider_model.sha256,c.menu_manifest_blake3,c.menu_manifest.sha256,c.menu_asi.sha256,digest);
    Ok(Generated{code,inputs})
}
#[cfg(test)]
mod tests{
    use super::*;
    fn text(v:[&str;8])->Vec<u8>{format!("version=1\nrenderer=native\n{}",ACTIONS.iter().zip(v).map(|(a,k)|format!("{a}={k}\n")).collect::<String>()).into_bytes()}
    #[test]fn exact_product_gate_default_empty_and_private_refused(){
        assert_eq!(generate(false,None,None,"dev","dev").unwrap().code,"&[]\n");
        assert!(generate(false,None,Some("not-digest"),"dev","dev").is_err());
        assert!(generate(false,Some(Path::new("no")),Some("bad"),"dev","dev").is_err());
    }
    #[test]fn exact_two_actions_f10_fixed_in_profile_but_retired_in_input(){
        let mut m=DEFAULT;m[0]="F1";m[3]="F3";
        let mut d=DEFAULT;d[0]="off";d[3]="off";
        assert!(profile_for(Mode::Baseline,&text(DEFAULT)).is_ok());
        assert!(profile_for(Mode::Remapped,&text(m)).is_ok());
        assert!(profile_for(Mode::Disabled,&text(d)).is_ok());
        let mut arbitrary=DEFAULT;arbitrary[0]="F12";arbitrary[3]="F24";
        let remap=profile_for(Mode::Remapped,&text(arbitrary)).unwrap();
        let base=profile_for(Mode::Baseline,&text(DEFAULT)).unwrap();
        assert_eq!(remap[0],"F12");assert_eq!(remap[3],"F24");
        // Actual observation must refer to the exact genuine sidecar value,
        // not the historical examples or merely another accepted key.
        let mut observation=Observation{action:Action::Panel,check:Check::RemappedAction,key:"F12".into(),actual_action_count:1,
            actual_title_key_down:false,actual_title_key_up:false,actual_foreground:true,actual_release_observed:true,
            actual_hold_repeat:false,actual_focus_cycle:false,evidence:Artifact{path:PathBuf::from("synthetic-test-only"),sha256:String::new()}};
        assert!(observed(&observation,&base,&remap).is_ok());
        observation.key="F1".into();assert!(observed(&observation,&base,&remap).is_err());
        observation.check=Check::OldKeyTitlePassthrough;observation.key="F9".into();observation.actual_action_count=0;
        observation.actual_title_key_down=true;observation.actual_title_key_up=true;
        assert!(observed(&observation,&base,&remap).is_ok());
        observation.key="F12".into();assert!(observed(&observation,&base,&remap).is_err());
        arbitrary[0]="Insert";arbitrary[3]="Pause";
        assert!(profile_for(Mode::Remapped,&text(arbitrary)).is_ok());
        for key in ["F9","F6","F10","F11","F7","F8","LBracket","RBracket","f1","F25","A","off","ins"]{
            let mut invalid=m;invalid[0]=key;assert!(profile_for(Mode::Remapped,&text(invalid)).is_err(),"{key} must be refused");
        }
        let mut duplicate=m;duplicate[0]="F3";assert!(profile_for(Mode::Remapped,&text(duplicate)).is_err());
        m[1]="F2";assert!(profile_for(Mode::Remapped,&text(m)).is_err());
        assert_eq!(wanted(Mode::Baseline).len(),4);assert_eq!(wanted(Mode::Remapped).len(),8);assert_eq!(wanted(Mode::Disabled).len(),4);
        assert!(wanted(Mode::Baseline).contains(&(Action::RetiredF10,Check::RetiredDevF10TitlePassthrough)));
        assert!(!wanted(Mode::Baseline).contains(&(Action::RetiredF10,Check::DefaultAction)));
    }
}
