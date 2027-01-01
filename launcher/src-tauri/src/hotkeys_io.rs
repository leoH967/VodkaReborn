//! Revision-aware hotkey IPC. Reads never create profiles. Writes require a
//! tested, exact renderer executable pin and re-resolve the saved scope.
use anyhow::{Context,Result,ensure};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{fs,io::{Read,ErrorKind},path::{Path,PathBuf}};
#[allow(dead_code)]
#[path="../../../crates/larp-game/src/hotkeys.rs"]
mod model;
pub(crate) use model::{Action,Key,Map,Renderer};

const LIMIT:usize=64*1024;
#[derive(Clone,Debug)]
pub(crate) struct Target {
    sidecar:PathBuf,
    legacy:Map,
    known_game_keys:Option<Vec<Key>>,
    locked:Vec<Action>,
    /// INTERNAL exact verified executable identity; absent means legacy authority.
    proof_identity:Option<String>,
    private_scope:Option<&'static str>,
    product_scope:Option<&'static str>,
    classic_candidate_test:bool,
    private_unverified:Vec<Action>,
    #[cfg(all(windows,feature="native-menu-private-review"))]
    private_proof:Option<PrivateRuntimeProof>,
}
fn no_reparse(path:&Path)->Result<()>{
    match fs::symlink_metadata(path){
        Ok(m)=>{
            ensure!(!m.file_type().is_symlink(),"Hotkey profile link refused: {}",path.display());
            #[cfg(windows)]{
                use std::os::windows::fs::MetadataExt;
                ensure!(m.file_attributes()&0x400==0,"Hotkey reparse point refused: {}",path.display());
            }
            Ok(())
        }
        Err(e) if e.kind()==ErrorKind::NotFound=>Ok(()),
        Err(e)=>Err(e.into()),
    }
}
impl Target{
    /// The settings path is from the validated renderer configuration. Require
    /// its existing parent; a read cannot prepare Native or create a data dir.
    fn trusted(settings:PathBuf,legacy:Map,known_game_keys:Option<Vec<Key>>,locked:Vec<Action>,proof_identity:Option<String>)->Result<Self>{
        ensure!(settings.is_absolute(),"Absolute renderer settings path required");
        let (file,dir)=match legacy.renderer(){
            Renderer::Classic=>("settings.ini","7952987A"),
            Renderer::Native=>("enginehook-settings.ini","data"),
        };
        let parent=settings.parent().context("Missing renderer settings parent")?;
        ensure!(settings.file_name().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case(file))&&parent.file_name().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case(dir)),
            "Not the expected renderer settings profile");
        ensure!(parent.is_dir(),"Renderer settings directory is not ready");
        for p in parent.ancestors(){no_reparse(p)?;}
        no_reparse(&settings)?;
        let parent=parent.canonicalize()?;
        let sidecar=model::profile::sidecar_path(&parent.join(file),legacy.renderer());
        no_reparse(&sidecar)?;
        Ok(Self{sidecar,legacy,known_game_keys,locked,proof_identity,private_scope:None,product_scope:None,classic_candidate_test:false,private_unverified:vec![],
            #[cfg(all(windows,feature="native-menu-private-review"))] private_proof:None})
    }
    fn verified(&self)->bool{self.proof_identity.is_some()}
    fn owner_tested(&self)->bool{self.proof_identity.as_deref().is_some_and(|p|p.starts_with("owner-tested:"))}
}
// Empty until both renderer IPC and live input parity have been validated.
// No frontend flag, file marker or stock version number may bypass this.
#[derive(Clone,Copy)]
enum NativeProfile{Release,ReleaseLowmem}
impl NativeProfile{
    fn name(self)->&'static str{match self{Self::Release=>"release",Self::ReleaseLowmem=>"release-lowmem"}}
}
struct RuntimePin{renderer:Renderer,sha256:&'static str,source_commit:&'static str,native_profile:Option<NativeProfile>}
const APPROVED_HOTKEY_RUNTIMES:&[RuntimePin]=include!(concat!(env!("OUT_DIR"), "/approved_hotkey_runtimes.rs"));
fn verified_runtime(renderer:Renderer,exe:&Path)->Result<Option<String>>{
    if !APPROVED_HOTKEY_RUNTIMES.iter().any(|p|p.renderer==renderer){return Ok(None)}
    ensure!(exe.is_absolute(),"Runtime executable path must be absolute");
    for p in exe.ancestors(){no_reparse(p)?;}
    let m=match exe.metadata(){Ok(m)=>m,Err(e) if e.kind()==ErrorKind::NotFound=>return Ok(None),Err(e)=>return Err(e.into())};
    ensure!(m.is_file()&&m.len()<=1024*1024*1024,"Unexpected runtime executable");
    let mut h=Sha256::new();let mut f=fs::File::open(exe)?;
    let mut bytes=[0u8;64*1024];let mut seen=0u64;
    loop{let n=f.read(&mut bytes)?;if n==0{break}seen+=n as u64;ensure!(seen<=m.len(),"Runtime executable changed");h.update(&bytes[..n]);}
    ensure!(seen==m.len(),"Runtime executable changed");
    let sha=format!("{:x}",h.finalize());
    Ok(APPROVED_HOTKEY_RUNTIMES.iter().find(|p|p.renderer==renderer&&p.sha256.eq_ignore_ascii_case(&sha))
        .and_then(|p|match (p.renderer,p.native_profile){
            (Renderer::Classic,None)=>Some(format!("{}:{}",p.source_commit,sha)),
            (Renderer::Native,Some(profile))=>Some(format!("native:{}:{}:{}",profile.name(),p.source_commit,sha)),
            _=>None,
        }))
}
// Private experimental runtimes are deliberately NOT part of the ordinary
// release hotkey approval table. This separately generated table is empty
// unless exact private build + guard + real per-action input proof is sealed.
#[cfg(all(windows,feature="native-menu-private-review"))]
struct PrivateRuntimePin {
    route:&'static str, runtime_path:&'static str, sha256:&'static str,
    source_commit:&'static str, wrapper_sha256:&'static str, guard_sha256:&'static str,
    editable_actions:&'static [Action], review_sha256:&'static str,
}
#[cfg(all(windows,feature="native-menu-private-review"))]
const APPROVED_PRIVATE_HOTKEY_RUNTIMES:&[PrivateRuntimePin]=include!(concat!(env!("OUT_DIR"),"/approved_private_hotkey_runtimes.rs"));
#[cfg(all(windows,feature="native-menu-private-review"))]
#[derive(Clone,Debug)]
struct PrivateRuntimeProof {
    identity:String, route:&'static str, runtime_sha256:&'static str,
    wrapper_sha256:&'static str, guard_sha256:&'static str, review_sha256:&'static str,
    editable:Vec<Action>,
}
#[cfg(all(windows,feature="native-menu-private-review"))]
fn private_runtime_path_key(path:&Path)->Result<String>{
    ensure!(path.is_absolute(),"Private hotkey runtime must be absolute");
    for p in path.ancestors(){no_reparse(p)?;}
    let canon=path.canonicalize()?;let s=canon.to_string_lossy().replace('/',"\\");
    Ok(s.strip_prefix(r"\\?\").unwrap_or(&s).to_ascii_lowercase())
}
#[cfg(all(windows,feature="native-menu-private-review"))]
fn private_runtime_digest(exe:&Path)->Result<String>{
    let m=fs::metadata(exe)?;ensure!(m.is_file()&&m.len()<=1024*1024*1024,"Unexpected private runtime executable");
    let mut f=fs::File::open(exe)?;let mut h=Sha256::new();let mut buf=[0u8;64*1024];let mut seen=0u64;
    loop{let n=f.read(&mut buf)?;if n==0{break}seen+=n as u64;ensure!(seen<=m.len(),"Private runtime changed");h.update(&buf[..n]);}
    ensure!(seen==m.len(),"Private runtime changed");Ok(format!("{:x}",h.finalize()))
}
#[cfg(all(windows,feature="native-menu-private-review"))]
fn verified_private_runtime(scope:&crate::enginehook::PrivateHotkeyScope,exe:&Path)->Result<Option<PrivateRuntimeProof>>{
    if !APPROVED_PRIVATE_HOTKEY_RUNTIMES.iter().any(|p|p.route==scope.route){return Ok(None)}
    let actual_path=private_runtime_path_key(exe)?;let sha=private_runtime_digest(exe)?;
    for pin in APPROVED_PRIVATE_HOTKEY_RUNTIMES {
        if pin.route!=scope.route||!pin.sha256.eq_ignore_ascii_case(&sha)||
            !pin.wrapper_sha256.eq_ignore_ascii_case(scope.wrapper_sha)||!pin.guard_sha256.eq_ignore_ascii_case(scope.guard_sha){continue}
        if private_runtime_path_key(Path::new(pin.runtime_path))?!=actual_path{continue}
        let mut editable=vec![];
        for &a in pin.editable_actions{
            ensure!(a.supported(Renderer::Native)&&!editable.contains(&a),"Invalid private hotkey approved action scope");editable.push(a);
        }
        ensure!(!editable.is_empty(),"No actually verified private input actions");
        return Ok(Some(PrivateRuntimeProof{identity:format!("private-native:{}:{}:{}:{}:{}:{}",pin.route,pin.source_commit,sha,pin.wrapper_sha256,pin.guard_sha256,pin.review_sha256),
            route:pin.route,runtime_sha256:pin.sha256,wrapper_sha256:pin.wrapper_sha256,guard_sha256:pin.guard_sha256,review_sha256:pin.review_sha256,editable}));
    }
    Ok(None)
}
// Distinct managed PRODUCT Native scope from checked normal launcher route.
// The candidate-test path is explicitly opted in and uses a compiled,
// independently staged copied-data receipt. It is *not* input approval.
#[derive(Clone,Debug)]
pub(crate) struct ProductHotkeyScope{
    pub(crate) candidate_test:bool,
    pub(crate) candidate_test_plan_sha256:Option<String>,
    pub(crate) runtime_sha256:String,
    pub(crate) source_commit:String,
    pub(crate) source_tree:String,
    pub(crate) package_receipt_sha256:String,
    pub(crate) provider_recipe_sha256:String,
    pub(crate) provider_license_sha256:String,
    pub(crate) provider_wrapper_sha256:String,
    pub(crate) provider_effect_sha256:String,
    pub(crate) provider_model_sha256:String,
    pub(crate) menu_manifest_blake3:String,
    pub(crate) menu_manifest_sha256:String,
    pub(crate) menu_asi_sha256:String,
}
struct ProductNativeHotkeyPin{
    runtime_sha256:&'static str,source_commit:&'static str,source_tree:&'static str,
    package_receipt_sha256:&'static str,provider_recipe_sha256:&'static str,
    provider_license_sha256:&'static str,provider_wrapper_sha256:&'static str,
    provider_effect_sha256:&'static str,provider_model_sha256:&'static str,
    menu_manifest_blake3:&'static str,menu_manifest_sha256:&'static str,menu_asi_sha256:&'static str,
    review_sha256:&'static str,
}
const APPROVED_PRODUCT_NATIVE_HOTKEY_RUNTIMES:&[ProductNativeHotkeyPin]=include!(concat!(env!("OUT_DIR"),"/approved_product_native_hotkey_runtimes.rs"));
fn product_test_action(a:Action)->bool{matches!(a,Action::Panel|Action::FrameLog)}
fn hotkey_digest(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|b|b.is_ascii_hexdigit())}
fn product_runtime_sha(exe:&Path)->Result<String>{
    ensure!(exe.is_absolute(),"Product Native runtime executable must be absolute");
    for p in exe.ancestors(){no_reparse(p)?;}
    let m=exe.metadata()?;ensure!(m.is_file()&&m.len()>0&&m.len()<=1024*1024*1024,"Unexpected marked product Native runtime");
    let mut f=fs::File::open(exe)?;let mut h=Sha256::new();let mut buf=[0;64*1024];let mut seen=0u64;
    loop{let n=f.read(&mut buf)?;if n==0{break}seen+=n as u64;ensure!(seen<=m.len(),"Product Native runtime changed");h.update(&buf[..n]);}
    ensure!(seen==m.len(),"Product Native runtime changed");Ok(format!("{:x}",h.finalize()))
}
// Owner-tested packaging compatibility, distinct from independent input parity.
fn owner_classic_runtime(exe:&Path)->Result<Option<String>>{
    if !cfg!(windows)||cfg!(feature="native-menu-private-review"){return Ok(None)}
    let Some(pin)=option_env!("VODKA_OWNER_TESTED_CLASSIC_HOTKEY_SHA256") else{return Ok(None)};
    let build=env!("VODKA_BUILD_ID");let source=env!("VODKA_SOURCE_COMMIT");
    if !hotkey_digest(pin,64)||!hotkey_digest(source,40)||build.len()!=27||build.get(..12)!=source.get(..12)||!exe.is_file(){return Ok(None)}
    if !product_runtime_sha(exe)?.eq_ignore_ascii_case(pin)||crate::updater::installed_build_id(exe).as_deref()!=Some(build){return Ok(None)}
    Ok(Some(format!("owner-tested:classic:{}:{}",source,pin.to_ascii_lowercase())))
}
fn owner_native_matches(scope:&ProductHotkeyScope,host:Option<&str>,packages:Option<&str>)->bool{
    !scope.candidate_test&&host.is_some_and(|h|hotkey_digest(h,64)&&h.eq_ignore_ascii_case(&scope.runtime_sha256))&&
    packages.is_some_and(|p|p.split(',').all(|h|hotkey_digest(h,64))&&p.split(',').any(|h|h.eq_ignore_ascii_case(&scope.package_receipt_sha256)))
}
fn product_scope_fields(s:&ProductHotkeyScope)->[&str;10]{
    [&s.runtime_sha256,&s.package_receipt_sha256,&s.provider_recipe_sha256,&s.provider_license_sha256,
     &s.provider_wrapper_sha256,&s.provider_effect_sha256,&s.provider_model_sha256,
     &s.menu_manifest_blake3,&s.menu_manifest_sha256,&s.menu_asi_sha256]
}
fn product_pin_fields(p:&ProductNativeHotkeyPin)->[&str;10]{
    [p.runtime_sha256,p.package_receipt_sha256,p.provider_recipe_sha256,p.provider_license_sha256,
     p.provider_wrapper_sha256,p.provider_effect_sha256,p.provider_model_sha256,
     p.menu_manifest_blake3,p.menu_manifest_sha256,p.menu_asi_sha256]
}
fn product_proof(scope:&ProductHotkeyScope,exe:&Path)->Result<Option<String>>{
    let fields=product_scope_fields(scope);
    ensure!(fields.iter().all(|h|hotkey_digest(h,64))&&hotkey_digest(&scope.source_commit,40)&&hotkey_digest(&scope.source_tree,40),
        "Unrecognized exact marked product Native hotkey scope");
    let sha=product_runtime_sha(exe)?;
    ensure!(sha.eq_ignore_ascii_case(&scope.runtime_sha256),"Product Native hotkey executable changed");
    let scope_id=fields.iter().map(|v|v.to_ascii_lowercase()).collect::<Vec<_>>().join(":");
    if scope.candidate_test{
        // Only enginehook::product_hotkey_scope constructs this from the
        // actual compiled candidate table, managed provider/menu validation,
        // and exact independently copied test data receipt.
        let receipt=scope.candidate_test_plan_sha256.as_deref().context("Product candidate isolated hotkey copy not verified")?;
        ensure!(hotkey_digest(receipt,64),"Product candidate copy identity invalid");
        return Ok(Some(format!("product-native-candidate-test:{}:{}:{}:{}",scope.source_commit,scope.source_tree,scope_id,receipt)));
    }
    ensure!(scope.candidate_test_plan_sha256.is_none(),"Product test identity cannot authorize normal Play");
    let mut matches=APPROVED_PRODUCT_NATIVE_HOTKEY_RUNTIMES.iter()
        .filter(|p|p.source_commit==scope.source_commit&&p.source_tree==scope.source_tree&&
          product_pin_fields(p).iter().zip(fields).all(|(a,b)|a.eq_ignore_ascii_case(b))&&hotkey_digest(p.review_sha256,64));
    let Some(pin)=matches.next()else{
        if cfg!(windows)&&!cfg!(feature="native-menu-private-review")&&owner_native_matches(scope,
            option_env!("VODKA_OWNER_TESTED_NATIVE_HOTKEY_HOST_SHA256"),option_env!("VODKA_OWNER_TESTED_NATIVE_HOTKEY_PACKAGES_SHA256")){
            return Ok(Some(format!("owner-tested:product-native:{}:{}:{}",scope.source_commit,scope.source_tree,scope_id)))
        }
        return Ok(None)
    };
    ensure!(matches.next().is_none(),"Ambiguous independently reviewed product Native hotkey scope");
    Ok(Some(format!("product-native-reviewed:{}:{}:{}:{}",scope.source_commit,scope.source_tree,scope_id,pin.review_sha256)))
}
fn product_target(settings:PathBuf,legacy:Map,known:Option<Vec<Key>>,locked:Vec<Action>,exe:&Path,scope:ProductHotkeyScope)->Result<Target>{
    if scope.candidate_test{
        let data=settings.parent().context("Product test data path missing")?;
        let test=data.parent().context("Product test parent missing")?;
        ensure!(hotkey_digest(&scope.runtime_sha256,64)&&test.file_name().and_then(|v|v.to_str()).is_some_and(|s|s.eq_ignore_ascii_case(&scope.runtime_sha256[..16]))&&
          test.parent().and_then(|v|v.file_name()).and_then(|v|v.to_str())==Some("candidate-review"),
          "Product candidate hotkey writes require the independently staged candidate-review data copy");
    }
    let proof=product_proof(&scope,exe)?;
    let mut t=Target::trusted(settings,legacy,known,locked,proof)?;
    let owner=t.owner_tested();
    t.product_scope=Some(if scope.candidate_test{"candidate-test"}else if owner{"owner-tested"}else if t.verified(){"reviewed"}else{"unreviewed"});
    t.private_unverified=Action::ALL.into_iter().filter(|a|a.supported(Renderer::Native)&&
        (if owner{*a==Action::SettingsMenu}else{!t.verified()||!product_test_action(*a)})).collect();
    if t.verified(){ensure!(t.private_unverified.iter().all(|a|t.legacy.key(*a)==a.default_key(Renderer::Native)),
        "Untested product Native legacy action differs from exact reviewed default; profile remains read-only");}
    Ok(t)
}
/// Actual product plan must call under the existing normal owned Play
/// serialization and after re-verifying its checked scope. Never stage a
/// candidate sidecar at the user's real data path.
pub(crate) fn verify_product_hotkey_launch(scope:&ProductHotkeyScope,settings:&Path,exe:&Path,ini:Option<&str>,binding_data:&Path)->Result<()>{
    let t=product_target(settings.to_path_buf(),native_legacy(ini)?,known_native_game_keys(binding_data)?,vec![],exe,scope.clone())?;
    let bytes=raw(&t.sidecar)?;
    if t.verified(){
        let c=current(&t)?;
        ensure!(c.warning.is_none(),"Product Native hotkey profile was refused; refresh before Play");
        if scope.candidate_test{ensure!(c.profile_active&&bytes.is_some(),"Stage the exact baseline candidate hotkey profile in the copied data before testing");}
    }else if let Some(bytes)=bytes{
        // Never silently honor an unapproved changed profile on this exact
        // product route. Preserve the user's file and fail visibly.
        let mut map=t.legacy.clone();
        let text=std::str::from_utf8(&bytes).context("Unreviewed product hotkey profile is invalid")?;
        map.load(text).map_err(|e|anyhow::anyhow!("Unreviewed product hotkey profile refused: {e:?}"))?;
        ensure!(map==t.legacy,"The product Native hotkey profile is not independently approved for this exact runtime/provider/menu; preserve it and refresh");
    }
    Ok(())
}

fn raw(path:&Path)->Result<Option<Vec<u8>>>{
    no_reparse(path)?;
    let meta=match fs::symlink_metadata(path){
        Ok(m)=>m,Err(e) if e.kind()==ErrorKind::NotFound=>return Ok(None),Err(e)=>return Err(e.into()),
    };
    ensure!(meta.is_file()&&meta.len()<=LIMIT as u64,"Unexpected or oversized hotkey profile; left untouched");
    let mut bytes=Vec::with_capacity(meta.len() as usize);
    fs::File::open(path)?.take(LIMIT as u64+1).read_to_end(&mut bytes)?;
    ensure!(bytes.len()<=LIMIT,"Hotkey profile is too large; left untouched");
    Ok(Some(bytes))
}
fn hash_field(h:&mut Sha256,data:&[u8]){h.update((data.len() as u64).to_le_bytes());h.update(data)}
fn path_bytes(path:&Path)->Vec<u8>{
    #[cfg(windows)]{use std::os::windows::ffi::OsStrExt;path.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect()}
    #[cfg(unix)]{use std::os::unix::ffi::OsStrExt;path.as_os_str().as_bytes().to_vec()}
    #[cfg(not(any(windows,unix)))]{path.to_string_lossy().as_bytes().to_vec()}
}
fn revision(target:&Target,bytes:Option<&[u8]>)->String{
    let mut h=Sha256::new();
    hash_field(&mut h,b"reborn-hotkeys-revision-v1");
    hash_field(&mut h,&path_bytes(&target.sidecar));
    hash_field(&mut h,target.legacy.render().as_bytes());
    hash_field(&mut h,&[u8::from(bytes.is_some()),u8::from(target.verified())]);
    if let Some(identity)=&target.proof_identity{hash_field(&mut h,identity.as_bytes())}
    if let Some(bytes)=bytes{hash_field(&mut h,bytes)}
    hash_field(&mut h,&[u8::from(target.known_game_keys.is_some())]);
    if let Some(keys)=&target.known_game_keys{
        let mut keys:Vec<_>=keys.iter().map(|k|k.vk()).collect();
        keys.sort_unstable();keys.dedup();hash_field(&mut h,&keys)
    }
    let mut locked:Vec<_>=target.locked.iter().map(|a|*a as u8).collect();locked.sort_unstable();locked.dedup();
    hash_field(&mut h,&locked);
    if let Some(scope)=target.product_scope{hash_field(&mut h,b"managed-product-native");hash_field(&mut h,scope.as_bytes());}
    if target.product_scope==Some("candidate-test"){
        // Reject a stale UI revision from the historical two-key trial domain.
        // Runtime/copy custody and production proof identity are unchanged.
        hash_field(&mut h,b"product-candidate-generic-single-vk-v2");
    }
    if target.classic_candidate_test{hash_field(&mut h,b"classic-copied-candidate-test-only");}
    if target.private_scope.is_some()||target.product_scope.is_some(){
        if let Some(scope)=target.private_scope{hash_field(&mut h,scope.as_bytes());}
        let mut unverified:Vec<_>=target.private_unverified.iter().map(|a|*a as u8).collect();unverified.sort_unstable();unverified.dedup();
        hash_field(&mut h,&unverified);
    }
    format!("{:x}",h.finalize())
}
struct Current{map:Map,revision:String,warning:Option<String>,profile_active:bool}
fn current(target:&Target)->Result<Current>{
    let bytes=raw(&target.sidecar)?;
    // An unverified or downgraded runtime does not consume this sidecar.
    // Preserve its bytes/revision, but report only the actual legacy mapping.
    if !target.verified(){return Ok(Current{map:target.legacy.clone(),revision:revision(target,bytes.as_deref()),warning:bytes.is_some().then(||"Saved hotkey profile is inactive for the selected renderer executable".into()),profile_active:false})}
    let mut map=target.legacy.clone();
    let mut warning=bytes.as_deref().and_then(|b|match std::str::from_utf8(b){
        Ok(s) if !s.contains('\0')=>map.load(s).err().map(|e|format!("Hotkey profile refused: {e:?}; legacy remains active")),
        _=>Some("Hotkey profile refused: invalid UTF-8 or NUL; legacy remains active".into()),
    });
    if warning.is_none()&&target.locked.iter().any(|a|map.key(*a)!=target.legacy.key(*a)){
        map=target.legacy.clone();
        warning=Some("Hotkey profile differs from an effective launch override; legacy remains active".into());
    }
    if warning.is_none()&&target.private_unverified.iter().any(|a|map.key(*a)!=target.legacy.key(*a)){
        map=target.legacy.clone();
        warning=Some("Hotkey profile changes an action not independently tested on this runtime; legacy retained".into());
    }
    if warning.is_none()&&(target.product_scope==Some("candidate-test")||target.product_scope==Some("owner-tested"))&&
        Action::ALL.iter().filter(|a|a.supported(Renderer::Native)&&!target.private_unverified.contains(a))
            .any(|a|map.key(*a).is_some_and(|k|!target_choices(target,*a).contains(&k.name()))){
        map=target.legacy.clone();
        warning=Some("Product Native candidate profile assigns a reserved or unsupported hotkey; legacy retained".into());
    }
    // Map::load is transactional; never rewrite invalid content on a read.
    let profile_active=bytes.is_some()&&warning.is_none();
    Ok(Current{map,revision:revision(target,bytes.as_deref()),warning,profile_active})
}
fn not_true(v:&bool)->bool{!*v}
#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct Row{
    id:&'static str,
    configured_key:Option<String>,
    default_key:Option<String>,
    configured:bool,
    supported:bool,
    /// None: exact capability is a runtime check, not inferred in launcher.
    available:Option<bool>,
    locked:bool,
    #[serde(skip_serializing_if="not_true")]
    private_unverified:bool,
    conflicts:Vec<&'static str>,
    known_title_binding_overlap:Option<bool>,
    choices:Vec<String>,
    would_free:bool,
}
#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct Snapshot{
    renderer:&'static str,
    revision:String,
    rows:Vec<Row>,
    warning:Option<String>,
    writable:bool,
    runtime_verified:bool,
    applies_next_launch:bool,
    profile_active:bool,
    known_title_keys:Option<Vec<String>>,
    #[serde(skip_serializing_if="Option::is_none")] private_scope:Option<&'static str>,
    #[serde(skip_serializing_if="Option::is_none")] product_hotkey_scope:Option<&'static str>,
    #[serde(skip_serializing_if="not_true")] classic_hotkey_test_scope:bool,
    #[serde(skip_serializing_if="not_true")] owner_tested_compatibility:bool,
}
fn choices(a:Action)->Vec<String>{
    (0u8..=255).filter_map(Key::from_vk)
        .filter(|k|a!=Action::SettingsMenu||!k.menu_navigation()).map(Key::name).collect()
}
fn target_choices(target:&Target,a:Action)->Vec<String>{
    // The exact Native startup profile and window dispatch use the same
    // generic single-VK model as the launcher. F1/F3 were representative
    // trial assignments, not an input capability boundary. Keep F10 reserved
    // by the fixed hidden development menu mapping in product profiles; actual
    // duplicates/known game-binding overlaps remain independently checked.
    let mut keys=choices(a);
    if target.product_scope.is_some()&&(product_test_action(a)||target.owner_tested()){keys.retain(|k|k!="F10");}
    keys
}
pub(crate) fn load(target:&Target)->Result<Snapshot>{
    let c=current(target)?;
    Ok(snapshot(target,c))
}
fn snapshot(target:&Target,c:Current)->Snapshot{
    let conflicts=c.map.conflicts();
    let renderer=c.map.renderer();
    let rows=Action::ALL.into_iter().map(|a|{
        let key=c.map.key(a);
        let supported=a.supported(renderer);
        let overlaps=target.known_game_keys.as_ref().map(|all|key.is_some_and(|k|all.contains(&k)));
        Row{id:a.id(),configured_key:key.map(Key::name),default_key:a.default_key(renderer).map(Key::name),
            configured:key.is_some(),supported,available:(!supported).then_some(false),locked:target.locked.contains(&a)||target.private_unverified.contains(&a),private_unverified:target.private_unverified.contains(&a),
            conflicts:conflicts.iter().filter_map(|c|if c.first==a{Some(c.second.id())}else if c.second==a{Some(c.first.id())}else{None}).collect(),
            known_title_binding_overlap:overlaps,choices:if supported{target_choices(target,a)}else{Vec::new()},
            would_free:key.is_some_and(Key::free_function_set)}
    }).collect();
    Snapshot{renderer:renderer.name(),revision:c.revision,rows,warning:c.warning.clone(),
        writable:c.warning.is_none()&&target.verified(),runtime_verified:target.verified()&&!target.owner_tested()&&target.product_scope!=Some("candidate-test")&&!target.classic_candidate_test,
        applies_next_launch:true,profile_active:c.profile_active,
        known_title_keys:target.known_game_keys.as_ref().map(|keys|keys.iter().map(|k|k.name()).collect()),private_scope:target.private_scope,product_hotkey_scope:target.product_scope,classic_hotkey_test_scope:target.classic_candidate_test,owner_tested_compatibility:target.owner_tested()}
}
#[derive(Clone,Copy,Deserialize)]
#[serde(rename_all="lowercase")]
pub(crate) enum ChoiceRenderer{Classic,Native}
impl ChoiceRenderer{
    fn model(self)->Renderer{match self{Self::Classic=>Renderer::Classic,Self::Native=>Renderer::Native}}
}
pub(crate) fn unavailable(renderer:ChoiceRenderer,warning:String)->Snapshot{
    let legacy=Map::defaults(renderer.model());
    let target=Target{sidecar:PathBuf::new(),legacy:legacy.clone(),known_game_keys:None,locked:vec![],proof_identity:None,private_scope:None,product_scope:None,classic_candidate_test:false,private_unverified:vec![],
        #[cfg(all(windows,feature="native-menu-private-review"))] private_proof:None};
    snapshot(&target,Current{map:legacy,revision:String::new(),warning:Some(warning),profile_active:false})
}
fn classic_legacy(values:&crate::settings::Values)->Result<(Map,Vec<Action>)>{
    let v=|id:&str,default:&str|values.get(id).map_or_else(||default.to_owned(),Clone::clone);
    let mut p=v("panel_key","F9");let f=v("first_person_key","F7");
    let mut locked=Vec::new();
    if let Some(value)=std::env::var_os("LARP_PANEL_KEY"){
        locked.push(Action::Panel);
        // Refuse unclear overrides instead of guessing a different key.
        let value=value.into_string().map_err(|_|anyhow::anyhow!("Unrecognized LARP_PANEL_KEY launch override"))?;
        let def=crate::settings::SETTINGS.iter().find(|def|def.key=="panel_key").context("Panel setting unavailable")?;
        let index=def.choice_index(&value).context("Unrecognized LARP_PANEL_KEY launch override")?;
        p=def.choices[index].text.to_owned();
    }
    Ok((Map::migrate_legacy(Renderer::Classic,Some(&p),Some(&f),None).map_err(|e|anyhow::anyhow!("{e:?}"))?,locked))
}
fn native_legacy(ini:Option<&str>)->Result<Map>{
    let mut frame=None;
    if let Some(ini)=ini{
        for line in ini.lines(){
            let line=line.split('#').next().unwrap_or_default().trim();
            if let Some((name,value))=line.split_once('=')&&name.trim().eq_ignore_ascii_case("frame_log_key") {frame=Some(value.trim());}
        }
    }
    if let Some(value)=frame{
        ensure!(value=="off"||value.strip_prefix(['F','f']).and_then(|n|n.parse::<u8>().ok()).is_some_and(|n|[1,2,3,4,5,6,12].contains(&n)),
            "Unrecognized legacy Native frame_log_key; profile left untouched");
    }
    Map::migrate_legacy(Renderer::Native,None,None,frame).map_err(|e|anyhow::anyhow!("{e:?}"))
}
fn classic_parts(base:&Path,c:&crate::config::Config)->Result<(PathBuf,Map,Option<Vec<Key>>,Vec<Action>,PathBuf)>{
    let settings=crate::settings::path(&c.paths.data_dir);
    for p in settings.ancestors(){no_reparse(p)?;}
    let bytes=raw(&settings)?.unwrap_or_default();
    let values=crate::settings::parse(std::str::from_utf8(&bytes).context("Invalid Classic settings text")?);
    let (legacy,locked)=classic_legacy(&values)?;
    let bindings=crate::bindings::resolve_path(&c.paths.bindings,&c.paths.game_dir,&c.paths.data_dir,base);
    let known=known_classic_game_keys(&bindings).unwrap_or(None);
    Ok((settings,legacy,known,locked,c.paths.larp_exe.clone()))
}
fn classic_candidate_target(settings:PathBuf,legacy:Map,known:Option<Vec<Key>>,locked:Vec<Action>,identity:String)->Result<Target>{
    let mut target=Target::trusted(settings,legacy,known,locked,Some(identity))?;
    // Source-integrated single-VK actions may be exercised in this actual
    // disposable test. Runtime capability/conditional activation is still
    // checked in the real core; no production reviewed status is asserted.
    target.classic_candidate_test=true;
    Ok(target)
}
pub(crate) fn verify_classic_candidate_launch(base:&Path,c:&crate::config::Config)->Result<()>{
    let Some(identity)=crate::enginehook::classic_candidate_hotkey_identity(base,c)?else{return Ok(())};
    let (settings,legacy,known,locked,_)=classic_parts(base,c)?;
    let target=classic_candidate_target(settings,legacy,known,locked,identity)?;
    let current=current(&target)?;
    ensure!(current.warning.is_none(),"Classic candidate copied hotkey profile was refused; refresh before Play");
    Ok(())
}
pub(crate) fn resolve(base:&Path,renderer:ChoiceRenderer,native_options:Option<&crate::enginehook::Options>)->Result<Target>{
    let c=crate::config::Config::read_saved(base)?.context("Save launcher paths first")?;
    let (settings,legacy,known,locked,exe,private_scope)=match renderer{
        ChoiceRenderer::Classic=>{
            let (settings,legacy,known,locked,exe)=classic_parts(base,&c)?;
            if let Some(identity)=crate::enginehook::classic_candidate_hotkey_identity(base,&c)?{
                return classic_candidate_target(settings,legacy,known,locked,identity);
            }
            (settings,legacy,known,locked,exe,None)
        }
        ChoiceRenderer::Native=>{
            let o=native_options.context("Choose a Native workspace first")?;
            let (settings,exe,ini,binding_data,private_scope)=crate::enginehook::hotkey_target(base,&c,o)?;
            let legacy=native_legacy(ini.as_deref())?;
            let known=known_native_game_keys(&binding_data).unwrap_or(None);
            (settings,legacy,known,vec![],exe,private_scope)
        }
    };
    #[cfg(all(windows,feature="native-menu-private-review"))]
    if let Some(scope)=private_scope{
        let proof=verified_private_runtime(&scope,&exe)?;
        let proof_identity=proof.as_ref().map(|p|p.identity.clone());
        let mut t=Target::trusted(settings,legacy,known,locked,proof_identity)?;
        t.private_scope=Some(scope.route);
        t.private_unverified=Action::ALL.into_iter().filter(|a|a.supported(Renderer::Native)&&!proof.as_ref().is_some_and(|p|p.editable.contains(a))).collect();
        if proof.is_some(){ensure!(t.private_unverified.iter().all(|a|t.legacy.key(*a)==a.default_key(Renderer::Native)),
            "Untested Native legacy hotkey differs from independently verified default; private profile remains read-only");}
        t.private_proof=proof;
        return Ok(t)
    }
    // Normal managed PRODUCT candidate/test and reviewed subsets are distinct
    // from the ordinary full stock/Classic approval table. Never fall through
    // from a selected product scope to an unrelated ordinary pin.
    #[cfg(not(all(windows,feature="native-menu-private-review")))]
    if matches!(renderer,ChoiceRenderer::Native){
        let o=native_options.context("Choose a Native workspace first")?;
        if let Some(scope)=crate::enginehook::product_hotkey_scope(base,&c,o)?{
            return product_target(settings,legacy,known,locked,&exe,scope);
        }
    }
    let mut proof_identity=verified_runtime(renderer.model(),&exe)?;
    if proof_identity.is_none()&&matches!(renderer,ChoiceRenderer::Classic){proof_identity=owner_classic_runtime(&exe)?;}
    Target::trusted(settings,legacy,known,locked,proof_identity)
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub(crate) struct Edit{id:String,#[serde(deserialize_with="required_key")] key:Option<String>}
fn required_key<'de,D:serde::Deserializer<'de>>(d:D)->std::result::Result<Option<String>,D::Error>{Option::<String>::deserialize(d)}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",tag="operation",deny_unknown_fields)]
pub(crate) enum Change{
    Edit{edits:Vec<Edit>},
    FreeFunctionKeys,
    ResetDefaults,
}
fn transaction(target:&Target,current:&Map,change:Change,confirm_game_conflicts:bool)->Result<Map>{
    let mut next=current.clone();
    let all_edits=match change{
        Change::Edit{edits}=>{
            ensure!(edits.len()<=Action::ALL.len(),"Too many hotkey edits");
            edits.into_iter().map(|e|{
                let a=Action::from_id(&e.id).with_context(||format!("Unknown action {}",e.id))?;
                let key=e.key.as_deref().map(Key::parse).transpose().map_err(|e|anyhow::anyhow!("{e:?}"))?.flatten();
                Ok((a,key))
            }).collect::<Result<Vec<_>>>()?
        }
        Change::FreeFunctionKeys=>{
            next.free_function_keys();
            Action::ALL.into_iter().filter(|a|next.key(*a)!=current.key(*a)).map(|a|(a,next.key(a))).collect()
        }
        Change::ResetDefaults=>Action::ALL.into_iter().filter(|a|a.supported(current.renderer())).map(|a|(a,a.default_key(current.renderer()))).collect(),
    };
    for &(a,k) in &all_edits {
        ensure!(!target.locked.contains(&a)||k==current.key(a),"{} is fixed by a launch override",a.id());
        ensure!(!target.private_unverified.contains(&a)||k==current.key(a),"{} is not independently verified for this renderer scope",a.id());
        if target.product_scope.is_some()&&(product_test_action(a)||target.owner_tested())&&k!=current.key(a){
            ensure!(k.is_none()||k.is_some_and(|key|target_choices(target,a).contains(&key.name())),
                "Unsupported product Native hotkey choice for this scope");
        }
    }
    if all_edits.iter().any(|(a,k)| k.is_some()&&*k!=current.key(*a)) {
        ensure!(target.known_game_keys.is_some(),"Cannot check existing game key conflicts until the bindings can be read");
    }
    next=current.clone();
    next.update(&all_edits,target.known_game_keys.as_deref().unwrap_or_default(),confirm_game_conflicts)
        .map_err(|e|anyhow::anyhow!("{e:?}"))?;
    Ok(next)
}
/// Resolver MUST re-read saved profile, launch overrides, verified package and
/// known game bindings. Re-run before each atomic-persist retry, not just a
/// cached Target. Outer launcher settings_io writer lock serializes UI traffic.
pub(crate) fn save(
    expected_revision:&str,change:Change,confirm_game_conflicts:bool,
    mut resolve:impl FnMut()->Result<Target>,
)->Result<Snapshot>{
    let target=resolve()?;
    ensure!(target.verified(),"Hotkey controls require a verified renderer with complete integration");
    let before=current(&target)?;
    ensure!(before.warning.is_none(),"Invalid hotkey profile is preserved; repair requires explicit recovery");
    ensure!(before.revision==expected_revision,"Hotkey profile or binding scope changed; refresh and try again");
    let next=transaction(&target,&before.map,change,confirm_game_conflicts)?;
    if next==before.map{return load(&target)}
    let staged=crate::settings::stage_write(&target.sidecar,next.render().as_bytes())?;
    crate::settings::persist_staged(staged,&target.sidecar,||{
        let latest=resolve()?;
        ensure!(latest.sidecar==target.sidecar&&latest.verified(),"Renderer target changed; nothing written");
        let check=current(&latest)?;
        ensure!(check.warning.is_none()&&check.revision==expected_revision,"Hotkey profile or binding scope changed; nothing written");
        Ok(())
    })?;
    let latest=resolve()?;
    ensure!(latest.sidecar==target.sidecar&&latest.proof_identity==target.proof_identity,"Renderer switched after save; re-open the original profile");
    let verified=current(&latest)?;
    ensure!(verified.warning.is_none()&&verified.map==next,"Hotkey profile changed after the save; refresh");
    load(&latest)
}

#[cfg(all(windows,feature="native-menu-private-review"))]
#[derive(Clone,Debug,Deserialize,Serialize,PartialEq,Eq)]
#[serde(rename_all="lowercase")]
enum PrivateNoteMode {Approved,Probe}
#[cfg(all(windows,feature="native-menu-private-review"))]
#[derive(Clone,Debug,Deserialize,Serialize,PartialEq,Eq)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub(crate) struct PrivateHotkeyRequest {
    schema:u32, request_id:String, request_sha256:String, launcher_pid:u32, route:String,
    runtime_sha256:String, wrapper_sha256:String, guard_sha256:String, mode:PrivateNoteMode,
    review_sha256:Option<String>, probe_case:Option<String>, probe_plan_sha256:Option<String>,
    sidecar_sha256:String, sidecar_bytes:u64,
}
#[cfg(all(windows,feature="native-menu-private-review"))]
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct PrivateProbePlan {schema:u32,test_only:bool,profiles:Vec<PrivateProbeProfile>}
#[cfg(all(windows,feature="native-menu-private-review"))]
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct PrivateProbeProfile {
    route:String,runtime_path:PathBuf,runtime_sha256:String,wrapper_sha256:String,guard_sha256:String,cases:Vec<PrivateProbeCase>,
}
#[cfg(all(windows,feature="native-menu-private-review"))]
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct PrivateProbeCase {case:String,sidecar_sha256:String,sidecar_bytes:u64}
#[cfg(all(windows,feature="native-menu-private-review"))]
fn probe_hash(s:&str)->bool{s.len()==64&&s.bytes().all(|x|x.is_ascii_hexdigit())}
#[cfg(all(windows,feature="native-menu-private-review"))]
fn private_probe_note(base:&Path,o:&crate::enginehook::Options,id:&str,request_sha:&str,pid:u32,case:&str,plan_sha:&str)->Result<PrivateHotkeyRequest>{
    ensure!(probe_hash(plan_sha)&&matches!(case,"baseline"|"remapped"|"disabled"),"Unreviewed private hotkey probe case");
    let c=crate::config::Config::read_saved(base)?.context("Save launcher paths first")?;
    let (runtime,scope)=crate::enginehook::private_menu_review::hotkey_probe_target(base,&c,o)?;
    let probe_dir=crate::enginehook::private_menu_review::hotkey_probe_dir();
    let mut f=crate::enginehook::private_menu_review::hotkey_probe_file(&probe_dir.join("plan.json"))?;
    let mut plan_bytes=Vec::new();f.read_to_end(&mut plan_bytes)?;
    ensure!(plan_bytes.len()<=LIMIT&&format!("{:x}",Sha256::digest(&plan_bytes)).eq_ignore_ascii_case(plan_sha),"Private hotkey probe plan digest mismatch");
    let plan:PrivateProbePlan=serde_json::from_slice(&plan_bytes).context("Invalid reviewed private hotkey probe plan")?;
    ensure!(plan.schema==1&&plan.test_only&&!plan.profiles.is_empty()&&plan.profiles.len()<=2,"Private hotkey probe plan scope refused");
    let mut routes=std::collections::BTreeSet::new();
    for p in &plan.profiles{
        ensure!(matches!(p.route.as_str(),"fg-on"|"fg-off")&&routes.insert(p.route.as_str())&&probe_hash(&p.runtime_sha256)&&probe_hash(&p.wrapper_sha256)&&probe_hash(&p.guard_sha256),"Private hotkey probe route/pins refused");
        let mut cases=std::collections::BTreeSet::new();
        for c in &p.cases{ensure!(matches!(c.case.as_str(),"baseline"|"remapped"|"disabled")&&cases.insert(c.case.as_str())&&probe_hash(&c.sidecar_sha256)&&c.sidecar_bytes>0&&c.sidecar_bytes<=LIMIT as u64,"Private hotkey probe case refused");}
        ensure!(cases.len()==3,"All three immutable probe profiles are required");
    }
    let selected=plan.profiles.iter().find(|p|p.route==scope.route).context("Private hotkey probe route not reviewed")?;
    let runtime_sha=private_runtime_digest(&runtime)?;
    ensure!(private_runtime_path_key(&selected.runtime_path)?==private_runtime_path_key(&runtime)?&&selected.runtime_sha256.eq_ignore_ascii_case(&runtime_sha)&&selected.wrapper_sha256.eq_ignore_ascii_case(scope.wrapper_sha)&&selected.guard_sha256.eq_ignore_ascii_case(scope.guard_sha),"Exact private hotkey probe runtime/guard/wrapper changed");
    let selected_case=selected.cases.iter().find(|p|p.case==case).context("Private hotkey probe case missing")?;
    let folder=if scope.route=="fg-on"{"fg"}else{"off"};
    let path=probe_dir.join(folder).join(case).join("reborn-hotkeys-native.ini");
    let mut input=crate::enginehook::private_menu_review::hotkey_probe_file(&path)?;
    let mut bytes=Vec::new();input.read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64==selected_case.sidecar_bytes&&format!("{:x}",Sha256::digest(&bytes)).eq_ignore_ascii_case(&selected_case.sidecar_sha256),"Private hotkey probe bytes changed");
    let text=std::str::from_utf8(&bytes).context("Invalid probe profile text")?;
    let mut map=Map::defaults(Renderer::Native);map.load(text).map_err(|e|anyhow::anyhow!("Invalid exact probe profile: {e:?}"))?;
    if case=="baseline"{ensure!(map==Map::defaults(Renderer::Native),"Baseline probe is not the canonical Native defaults");}
    Ok(PrivateHotkeyRequest{schema:1,request_id:id.into(),request_sha256:request_sha.into(),launcher_pid:pid,route:scope.route.into(),
        runtime_sha256:runtime_sha,wrapper_sha256:scope.wrapper_sha.into(),guard_sha256:scope.guard_sha.into(),mode:PrivateNoteMode::Probe,
        review_sha256:None,probe_case:Some(case.into()),probe_plan_sha256:Some(plan_sha.into()),sidecar_sha256:selected_case.sidecar_sha256.clone(),sidecar_bytes:selected_case.sidecar_bytes})
}
#[cfg(all(windows,feature="native-menu-private-review"))]
pub(crate) fn private_play_note(base:&Path,o:&crate::enginehook::Options,id:&str,request_sha:&str,pid:u32)->Result<Option<PrivateHotkeyRequest>>{
    // Compile-gated isolated harness only. A normal launcher build ignores a
    // runtime case variable entirely. No probe grants a writable UI/approval.
    if let Some(plan_sha)=option_env!("REBORN_PRIVATE_HOTKEY_PROBE_PLAN_SHA256"){
        if let Some(case)=std::env::var_os("REBORN_PRIVATE_HOTKEY_PROBE_CASE"){
            let case=case.into_string().map_err(|_|anyhow::anyhow!("Invalid private hotkey probe case encoding"))?;
            return Ok(Some(private_probe_note(base,o,id,request_sha,pid,&case,plan_sha)?));
        }
    }
    // An unapproved route uses actual legacy defaults; do not inspect an
    // arbitrary private sidecar merely because it exists. Once this compiled
    // exact route is approved, a changed/missing target must fail visibly,
    // not silently launch with different input from the saved profile.
    let route=match o.private_fsr_fg{
        crate::enginehook::PrivateFsrFg::Off=>"fg-off",
        crate::enginehook::PrivateFsrFg::SdkDefaultDiagnostic2x=>"fg-on",
    };
    if !APPROVED_PRIVATE_HOTKEY_RUNTIMES.iter().any(|pin|pin.route==route){return Ok(None)}
    let target=resolve(base,ChoiceRenderer::Native,Some(o)).context("Approved private hotkey target is no longer valid; refresh hotkeys before Play")?;
    let proof=target.private_proof.as_ref().context("Approved private runtime hotkey identity changed; refresh before Play")?;
    ensure!(proof.route==route,"Approved private hotkey route changed");
    let before=current(&target)?;
    ensure!(before.warning.is_none(),"Saved private hotkey profile is invalid or changes an unverified action; refresh hotkeys before Play");
    if !before.profile_active{return Ok(None)}
    let bytes=raw(&target.sidecar)?.context("Private hotkey profile disappeared before Play")?;
    ensure!(revision(&target,Some(&bytes))==before.revision,"Private hotkey profile or binding scope changed before Play; refresh and retry");
    Ok(Some(PrivateHotkeyRequest{schema:1,request_id:id.into(),request_sha256:request_sha.into(),launcher_pid:pid,route:proof.route.into(),
        runtime_sha256:proof.runtime_sha256.into(),wrapper_sha256:proof.wrapper_sha256.into(),guard_sha256:proof.guard_sha256.into(),mode:PrivateNoteMode::Approved,
        review_sha256:Some(proof.review_sha256.into()),probe_case:None,probe_plan_sha256:None,sidecar_sha256:format!("{:x}",Sha256::digest(&bytes)),sidecar_bytes:bytes.len() as u64}))
}
// The ordinary Classic title-binding editor must consult the same sidecar.
// Legacy absence/refusal retains existing validation; no new writes here.
fn active_map(target:&Target)->Result<Option<Map>>{
    if !target.verified(){return Ok(None)}
    let now=current(target)?;
    Ok((now.profile_active&&now.warning.is_none()).then_some(now.map))
}
/// Bindings and legacy settings use the same saved-path/real-executable
/// authority as get_hotkeys and save_hotkeys. An existing sidecar alone is
/// insufficient. A mismatched active profile fails closed rather than guessing.
pub(crate) fn classic_active(base:&Path,data_dir:&Path)->Result<Option<Map>>{
    let settings=crate::settings::path(data_dir);
    let side=model::profile::sidecar_path(&settings,Renderer::Classic);
    no_reparse(&side)?;
    if !side.try_exists()?{return Ok(None)}
    for p in settings.ancestors(){no_reparse(p)?;}
    let parent=settings.parent().context("Missing Classic settings parent")?.canonicalize()?;
    let requested=model::profile::sidecar_path(&parent.join("settings.ini"),Renderer::Classic);
    let target=resolve(base,ChoiceRenderer::Classic,None)?;
    ensure!(target.sidecar==requested,"Save the selected Classic profile before editing its bindings or shortcuts");
    active_map(&target)
}
pub(crate) fn refuse_legacy_shortcut_edit(base:&Path,data_dir:&Path,changes:&crate::settings::Values)->Result<()>{
    if !changes.keys().any(|k|matches!(k.as_str(),"panel_key"|"first_person_key")){return Ok(())}
    let old=crate::settings::load(data_dir)?;
    if classic_active(base,data_dir)?.is_some(){
        for id in ["panel_key","first_person_key"]{
            if let Some(next)=changes.get(id){
                let before=old.get(id).map(String::as_str).unwrap_or(crate::settings::DEFAULT);
                ensure!(next.as_str()==before,"Change Reborn hotkeys in Settings > Controls > Hotkeys, not the legacy setting");
            }
        }
    }
    Ok(())
}
// Include only keys recognized by the shared hotkey policy. Hex virtual-key
// bindings and the launcher/game's canonical punctuation names are supported.
fn binding_key(value:&str)->Option<Key>{
    let value=value.trim();
    if let Some(s)=value.strip_prefix("0x").or_else(||value.strip_prefix("0X")){
        return u8::from_str_radix(s,16).ok().and_then(Key::from_vk)
    }
    Key::parse(value).ok().flatten()
}
pub(crate) fn known_classic_game_keys(path:&Path)->Result<Option<Vec<Key>>>{
    for p in path.ancestors(){no_reparse(p)?;}
    let Some(bindings)=crate::bindings::load(path)?.bindings else{return Ok(None)};
    let mut keys:Vec<_>=bindings.keys.values().flatten().filter_map(|s|binding_key(s)).collect();
    keys.sort_by_key(|k|k.vk());keys.dedup();Ok(Some(keys))
}
/// Read only a checked Native workspace's enginehook-keys.ini (actual title
/// bindings). An absent or invalid source is unknown, not "no conflicts".
/// Existing title parser remains authoritative; the scan is conservative
/// (all assignment rows, including unknown future rows, count as overlaps).
pub(crate) fn known_native_game_keys(data_dir:&Path)->Result<Option<Vec<Key>>>{
    let Some(bytes)=raw(&data_dir.join("enginehook-keys.ini"))? else{return Ok(None)};
    let Ok(text)=std::str::from_utf8(&bytes) else{return Ok(None)};
    if text.contains('\0'){return Ok(None)}
    let mut keys=Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines(){
        let line=line.split('#').next().unwrap_or_default().trim();
        if line.is_empty(){continue}
        let Some((name,value))=line.split_once('=') else{return Ok(None)};
        if name.trim().is_empty(){return Ok(None)}
        keys.extend(value.split(',').filter_map(binding_key));
    }
    keys.sort_by_key(|k|k.vk());keys.dedup();Ok(Some(keys))
}

#[cfg(test)]
mod tests{
    use super::*;
    fn scoped(dir:&Path,known:Option<Vec<Key>>,locked:Vec<Action>,ready:bool)->Result<Target>{
        let profile=dir.join("7952987A");fs::create_dir_all(&profile)?;
        Target::trusted(profile.join("settings.ini"),Map::defaults(Renderer::Classic),known,locked,ready.then(||"test-only-exact-runtime".into()))
    }
    #[test]fn read_has_no_side_effects_and_invalid_profile_is_refused(){
        let d=tempfile::tempdir().unwrap();let t=scoped(d.path(),Some(vec![]),vec![],true).unwrap();
        let s=load(&t).unwrap();assert!(s.warning.is_none()&&!t.sidecar.exists());
        fs::write(&t.sidecar,"broken").unwrap();let s=load(&t).unwrap();
        assert!(s.warning.is_some()&&!s.writable);assert_eq!(fs::read_to_string(t.sidecar).unwrap(),"broken");
    }
    #[test]fn revision_changes_on_external_edit_and_binding_scope(){
        let d=tempfile::tempdir().unwrap();let t=scoped(d.path(),Some(vec![]),vec![],true).unwrap();
        let a=load(&t).unwrap().revision;fs::write(&t.sidecar,t.legacy.render()).unwrap();
        let b=load(&t).unwrap().revision;assert_ne!(a,b);
        let t2=scoped(d.path(),Some(vec![Key::function(12).unwrap()]),vec![],true).unwrap();
        assert_ne!(b,load(&t2).unwrap().revision);
    }
    #[test]fn transactional_conflict_and_free_preset(){
        let d=tempfile::tempdir().unwrap();let t=scoped(d.path(),Some(vec![Key::function(12).unwrap()]),vec![],true).unwrap();
        let cur=t.legacy.clone();
        let e=||Change::Edit{edits:vec![Edit{id:"pt_toggle_key".into(),key:Some("F12".into())}]};
        assert!(transaction(&t,&cur,e(),false).is_err());
        let altered=transaction(&t,&cur,e(),true).unwrap();
        assert_eq!(altered.key(Action::PtToggle),Key::function(12));
        let free=transaction(&t,&altered,Change::FreeFunctionKeys,false).unwrap();
        assert!(free.key(Action::PtToggle).is_none()&&free.key(Action::Panel)==Key::function(9));
        assert!(!t.sidecar.exists());
    }
    #[test]fn private_unverified_action_cannot_be_unassigned_but_tested_action_can(){
        let d=tempfile::tempdir().unwrap();let data=d.path().join("data");fs::create_dir_all(&data).unwrap();
        let mut t=Target::trusted(data.join("enginehook-settings.ini"),Map::defaults(Renderer::Native),Some(vec![]),vec![],Some("synthetic-private-proof".into())).unwrap();
        t.private_scope=Some("fg-on");t.private_unverified=vec![Action::Fullscreen];
        let no=Change::Edit{edits:vec![Edit{id:"fullscreen_key".into(),key:None}]};
        assert!(transaction(&t,&t.legacy,no,false).is_err());
        let yes=Change::Edit{edits:vec![Edit{id:"panel_key".into(),key:None}]};
        assert_eq!(transaction(&t,&t.legacy,yes,false).unwrap().key(Action::Panel),None);
        let snapshot=load(&t).unwrap();let row=snapshot.rows.iter().find(|r|r.id=="fullscreen_key").unwrap();
        assert!(row.locked&&row.private_unverified);
    }
    #[test]fn product_candidate_is_writable_but_never_runtime_verified_and_offers_generic_test_keys(){
        let d=tempfile::tempdir().unwrap();let data=d.path().join("data");fs::create_dir_all(&data).unwrap();
        let mut t=Target::trusted(data.join("enginehook-settings.ini"),Map::defaults(Renderer::Native),Some(vec![]),vec![],Some("synthetic-cpu-fixture-only".into())).unwrap();
        t.product_scope=Some("candidate-test");
        t.private_unverified=Action::ALL.into_iter().filter(|a|a.supported(Renderer::Native)&&!product_test_action(*a)).collect();
        fs::write(&t.sidecar,t.legacy.render()).unwrap();
        let initial=load(&t).unwrap();
        assert!(initial.writable&&initial.profile_active&&!initial.runtime_verified);
        assert_eq!(initial.product_hotkey_scope,Some("candidate-test"));
        for action in [Action::Panel,Action::FrameLog]{
            let offered=&initial.rows.iter().find(|r|r.id==action.id()).unwrap().choices;
            let expected=choices(action).into_iter().filter(|k|k!="F10").collect::<Vec<_>>();
            assert_eq!(offered,&expected);
            for n in 1..=24{assert_eq!(offered.contains(&format!("F{n}")),n!=10);}
            assert!(offered.contains(&"Insert".into())&&!offered.contains(&"A".into()));
        }
        let pair=|panel:&str,frame:&str|Change::Edit{edits:vec![Edit{id:"panel_key".into(),key:Some(panel.into())},Edit{id:"frame_log_key".into(),key:Some(frame.into())}]};
        let remapped=transaction(&t,&t.legacy,pair("F1","F3"),false).unwrap();
        assert_eq!(remapped.key(Action::Panel),Key::function(1));assert_eq!(remapped.key(Action::FrameLog),Key::function(3));
        let generic=transaction(&t,&t.legacy,pair("F12","F24"),false).unwrap();
        assert_eq!(generic.key(Action::Panel),Key::function(12));assert_eq!(generic.key(Action::FrameLog),Key::function(24));
        let swap=transaction(&t,&t.legacy,pair("F6","F9"),false).unwrap();
        assert_eq!(swap.key(Action::Panel),Key::function(6));assert_eq!(swap.key(Action::FrameLog),Key::function(9));
        let edit=|key:&str|Change::Edit{edits:vec![Edit{id:"panel_key".into(),key:Some(key.into())}]};
        for key in ["F10","F11","F8","F7","A"]{assert!(transaction(&t,&t.legacy,edit(key),true).is_err(),"{key} must remain reserved/occupied/unsupported");}
        assert!(transaction(&t,&t.legacy,pair("F12","F12"),true).is_err());
        assert!(transaction(&t,&t.legacy,Change::Edit{edits:vec![Edit{id:"menu_key".into(),key:None}]},false).is_err());
        assert!(transaction(&t,&t.legacy,Change::FreeFunctionKeys,false).is_err());
        t.known_game_keys=Some(vec![Key::function(12).unwrap()]);
        assert!(transaction(&t,&t.legacy,edit("F12"),false).is_err());
        assert!(transaction(&t,&t.legacy,edit("F12"),true).is_ok());
        t.known_game_keys=None;
        assert!(transaction(&t,&t.legacy,edit("F12"),true).is_err());
        let off=transaction(&t,&remapped,Change::Edit{edits:vec![Edit{id:"panel_key".into(),key:None},Edit{id:"frame_log_key".into(),key:None}]},false).unwrap();
        assert_eq!(off.key(Action::Panel),None);assert_eq!(off.key(Action::FrameLog),None);
        fs::write(&t.sidecar,generic.render()).unwrap();let loaded=load(&t).unwrap();
        assert!(loaded.writable&&!loaded.runtime_verified&&loaded.profile_active);
        assert_eq!(loaded.rows.iter().find(|r|r.id=="panel_key").unwrap().configured_key.as_deref(),Some("F12"));
        let mut external=t.legacy.clone();external.update(&[(Action::SettingsMenu,None),(Action::Panel,Key::function(10))],&[],false).unwrap();
        fs::write(&t.sidecar,external.render()).unwrap();let refused=load(&t).unwrap();
        assert!(!refused.writable&&!refused.runtime_verified&&!refused.profile_active);
    }
    #[test]fn owner_compatibility_is_writable_without_claiming_independent_input_proof(){
        let d=tempfile::tempdir().unwrap();let mut classic=scoped(d.path(),Some(vec![]),vec![],true).unwrap();
        classic.proof_identity=Some("owner-tested:classic:fixture".into());
        let c=load(&classic).unwrap();assert!(c.writable&&c.owner_tested_compatibility&&!c.runtime_verified);
        let data=d.path().join("data");fs::create_dir_all(&data).unwrap();
        let mut t=Target::trusted(data.join("enginehook-settings.ini"),Map::defaults(Renderer::Native),Some(vec![]),vec![],Some("owner-tested:product-native:fixture".into())).unwrap();
        t.product_scope=Some("owner-tested");t.private_unverified=vec![Action::SettingsMenu];
        let c=load(&t).unwrap();assert!(c.writable&&c.owner_tested_compatibility&&!c.runtime_verified);
        let edit=|id:&str,key:Option<&str>|Change::Edit{edits:vec![Edit{id:id.into(),key:key.map(str::to_owned)}]};
        assert!(transaction(&t,&t.legacy,edit("fullscreen_key",Some("F12")),false).is_ok());
        assert!(transaction(&t,&t.legacy,edit("fullscreen_key",Some("F10")),true).is_err());
        assert!(transaction(&t,&t.legacy,edit("menu_key",None),false).is_err());
    }
    #[test]fn no_assignment_when_bindings_unknown_or_key_locked(){
        let d=tempfile::tempdir().unwrap();let t=scoped(d.path(),None,vec![Action::Panel],true).unwrap();
        let e=||Change::Edit{edits:vec![Edit{id:"pt_toggle_key".into(),key:Some("F12".into())}]};
        assert!(transaction(&t,&t.legacy,e(),true).is_err());
        let off=Change::Edit{edits:vec![Edit{id:"panel_key".into(),key:None}]};
        assert!(transaction(&t,&t.legacy,off,true).is_err());
    }
    #[test]fn existing_sidecar_downgrade_and_reselect_use_actual_authority(){
        let d=tempfile::tempdir().unwrap();
        let verified=scoped(d.path(),Some(vec![]),vec![],true).unwrap();
        let mut changed=verified.legacy.clone();
        changed.update(&[(Action::Panel,None),(Action::PtToggle,Key::function(12))],&[],false).unwrap();
        let raw=changed.render();fs::write(&verified.sidecar,&raw).unwrap();
        let initial=load(&verified).unwrap();
        assert!(initial.runtime_verified&&initial.profile_active&&initial.writable);
        assert_eq!(active_map(&verified).unwrap(),Some(changed.clone()));
        let mut downgraded=verified.clone();downgraded.proof_identity=None;
        let old=load(&downgraded).unwrap();
        assert!(!old.runtime_verified&&!old.profile_active&&!old.writable);
        assert_ne!(old.revision,initial.revision);
        assert!(old.warning.is_some()&&active_map(&downgraded).unwrap().is_none());
        assert_eq!(old.rows.iter().find(|r|r.id=="panel_key").unwrap().configured_key.as_deref(),Some("F9"));
        assert!(save(&old.revision,Change::FreeFunctionKeys,false,||Ok(downgraded.clone())).is_err());
        assert_eq!(fs::read_to_string(&verified.sidecar).unwrap(),raw);
        let resumed=load(&verified).unwrap();
        assert!(resumed.runtime_verified&&resumed.profile_active&&resumed.writable);
        assert_eq!(resumed.revision,initial.revision);
        assert_eq!(active_map(&verified).unwrap(),Some(changed));
    }
    #[test]fn classic_candidate_editor_is_test_only_and_generic_map(){
        let temp=tempfile::tempdir().unwrap();let data=temp.path().join("7952987A");fs::create_dir(&data).unwrap();
        let t=classic_candidate_target(data.join("settings.ini"),Map::defaults(Renderer::Classic),Some(vec![]),vec![],"synthetic-copy-only-no-real-pin".into()).unwrap();
        let current=current(&t).unwrap();let view=snapshot(&t,current);
        assert!(view.writable&&!view.runtime_verified&&view.classic_hotkey_test_scope);
        let offered=&view.rows.iter().find(|r|r.id=="panel_key").unwrap().choices;
        assert_eq!(offered,&choices(Action::Panel));
        for n in 1..=24{assert!(offered.contains(&format!("F{n}")));}
        let map=transaction(&t,&Map::defaults(Renderer::Classic),Change::Edit{edits:vec![Edit{id:"panel_key".into(),key:Some("F12".into())}]},false).unwrap();
        assert_eq!(map.key(Action::Panel),Key::function(12));
        assert_eq!(transaction(&t,&map,Change::Edit{edits:vec![Edit{id:"panel_key".into(),key:None}]},false).unwrap().key(Action::Panel),None);
    }
    #[test]fn verified_runtime_requires_valid_active_sidecar_not_just_proof(){
        let d=tempfile::tempdir().unwrap();let t=scoped(d.path(),Some(vec![]),vec![],true).unwrap();
        assert!(active_map(&t).unwrap().is_none());
        fs::write(&t.sidecar,"broken").unwrap();
        assert!(active_map(&t).unwrap().is_none());
        assert!(!load(&t).unwrap().profile_active);
        assert_eq!(fs::read_to_string(t.sidecar).unwrap(),"broken");
    }
    #[test]fn conditional_save_refuses_stale_revision_and_unverified_renderer(){
        let d=tempfile::tempdir().unwrap();let t=scoped(d.path(),Some(vec![]),vec![],false).unwrap();
        let r=load(&t).unwrap().revision;
        assert!(save(&r,Change::FreeFunctionKeys,false,||Ok(t.clone())).is_err());assert!(!t.sidecar.exists());
        let t=scoped(d.path(),Some(vec![]),vec![],true).unwrap();
        let r=load(&t).unwrap().revision;
        fs::write(&t.sidecar,t.legacy.render()).unwrap();
        assert!(save(&r,Change::FreeFunctionKeys,false,||Ok(t.clone())).is_err());
        assert_eq!(fs::read_to_string(&t.sidecar).unwrap(),t.legacy.render());
    }
}
