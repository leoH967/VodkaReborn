//! Build-time only validation of an independently reviewed runtime input receipt.
//! Unset inputs generate an empty table. Never read this manifest at runtime.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io::Read, path::{Path, PathBuf}};

const MAX_RECEIPT: u64 = 256 * 1024;
const MAX_RUNTIME: u64 = 1024 * 1024 * 1024;
const MAX_LOG: u64 = 64 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;

#[path = "product_hotkey_pin_build.rs"]
mod product_hotkey_pin_build;
/// Independent modern managed Product Native subset. Never alters the stock
/// or Classic full-input approval path below.
pub(crate) fn generate_product_native(normal_windows:bool,receipt:Option<&Path>,digest:Option<&str>,source:&str,build:&str)->Result<Generated>{
    product_hotkey_pin_build::generate(normal_windows,receipt,digest,source,build)
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
enum Renderer { Classic, Native }
impl Renderer {
    fn rust(self) -> &'static str { match self { Self::Classic => "Classic", Self::Native => "Native" } }
    fn marker(self, profile: Option<NativeProfile>) -> Result<&'static [u8]> {
        match (self,profile) {
            (Self::Classic,None)=>Ok(b"VODKA-BUILD-ID:"),
            (Self::Native,Some(p))=>Ok(p.marker()),
            _=>Err("explicit Native release profile required only for Native runtime".into()),
        }
    }
    fn required(self) -> &'static [&'static str] {
        match self {
            Self::Classic => &["default_bindings","free_function_keys","disabled_title_passthrough","remapped_action","held_repeat_focus","menu_controller_os_keys","known_mod_passthrough","classic_retired_f10","classic_pt_or_advisor_unavailable_passthrough"],
            Self::Native => &["default_bindings","free_function_keys","disabled_title_passthrough","remapped_action","held_repeat_focus","menu_controller_os_keys","known_mod_passthrough","native_f9_f10_frame_log","native_fullscreen_capture"],
        }
    }
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum NativeProfile { Release, ReleaseLowmem }
impl NativeProfile {
    fn marker(self)->&'static [u8] {match self{
        Self::Release=>b"REBORN-NATIVE-BUILD-ID:",
        Self::ReleaseLowmem=>b"REBORN-NATIVE-LOWMEM-BUILD-ID:",
    }}
    fn other(self)->Self {match self{Self::Release=>Self::ReleaseLowmem,Self::ReleaseLowmem=>Self::Release}}
    fn rust(self)->&'static str{match self{Self::Release=>"Release",Self::ReleaseLowmem=>"ReleaseLowmem"}}
    fn lowmem(self)->bool{self==Self::ReleaseLowmem}
    fn args(self)->Vec<&'static str>{
        let mut a=vec!["build"];
        match self{Self::Release=>a.push("--release"),Self::ReleaseLowmem=>a.extend(["--profile","release-lowmem"])}
        a.extend(["--offline","--locked","--target","x86_64-pc-windows-msvc","-p","enginehook","--bin","enginehook","--features","nvidia","-j","1","-vv"]);
        a
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Artifact { path: PathBuf, sha256: String }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest { schema_version: u32, launcher_source_commit: String, classic_build_id: String, runtimes: Vec<Runtime> }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Runtime {
    renderer: Renderer, source_commit: String, source_tree: String, build_id: String,
    executable: Artifact, stage_receipt: Artifact, input_receipt: Artifact,
    native_profile: Option<NativeProfile>, native_review: Option<NativeReview>,
}
/// Native uses separately sealed raw review artifacts. A stage/input claim
/// alone or an executable with a marker does not establish compiler provenance.
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct NativeReview {
    build_receipt:Artifact, invocation_receipt:Artifact, source_receipt:Artifact,
    source_manifest:Artifact, offline_input_receipt:Artifact, compiler_log:Artifact, marker_test_receipt:Artifact,
}
// These raw producer receipts contain additional audit fields. Deserialize the
// required identity/profile/evidence fields explicitly, not arbitrary booleans.
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct NativeArtifact {path:PathBuf,sha256:String,bytes:u64}
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct NativeFlags {
    opt3:bool,no_incremental:bool,line_tables:bool,profile_name:bool,no_special_options:bool,
    target:bool,cpu_v3:bool,nvidia:bool,marker:bool,
    thin_lto:Option<bool>,sixteen_cgu:Option<bool>,fat_lto:Option<bool>,one_cgu:Option<bool>,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct NativeBuildReceipt {
    candidate_commit:String,candidate_tree:String,exit_code:u32,stop_reason:Option<String>,
    final_app_compiler_count:u32, profile_name:NativeProfile,actual_compiler_flags:NativeFlags,
    normal_release_succeeded:bool,lowmem_release_succeeded:bool,
    expected_marker:String,marker_count:u32,exact_marker_count:u32,normal_marker_count:Option<u32>,
    artifact:NativeArtifact,invocation_sha:String,stderr_sha:String,marker_test_receipt_sha256:String,
    actual_executable_built:bool,source_and_offline_inputs_reverified:bool,
    game_tested:bool,title_cache_borrowed:bool,runtime_pin_set:bool,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct NativeInvocationReceipt {
    commit:String,tree:String,profile:NativeProfile,args:Vec<String>,expected_marker:String,
    marker_enabled:bool,normal_release:bool,lowmem_release:bool,offline:bool,normal_nvidia:bool,
    exact_rust_flags:String,encoded_rust_flags_present:bool,input_receipt_sha256:String,
    marker_test_receipt_sha256:String,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct NativeSourceReceipt {
    commit:String,tree:String,clean:bool,source_files:usize,overlay_files_verified:usize,manifest_sha256:String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeSourceFile {path:String,size:u64,sha256:String}
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct NativeMarkerTests {source:String,compile_exit:u32,test_exit:u32,tests:Vec<String>,no_game:bool}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StageReceipt {
    schema_version: u32, renderer: Renderer, source_commit: String, source_tree: String, build_id: String,
    runtime_sha256: String, runtime_size: u64, compiler_exit: u32,
    actual_build: bool, isolated_stage: bool, source_tree_verified: bool,
    native_profile: Option<NativeProfile>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InputReceipt {
    schema_version: u32, renderer: Renderer, source_commit: String, source_tree: String, build_id: String,
    runtime_sha256: String, actual_gameplay: bool, actual_input_observed: bool, isolated_profile: bool,
    no_guard_or_crash: bool, passed_checks: Vec<String>, evidence: Vec<Artifact>,
    native_profile: Option<NativeProfile>,
}
#[derive(Debug)]
struct Pin { renderer: Renderer, sha256: String, source_commit: String, native_profile:Option<NativeProfile> }
pub(crate) struct Generated { pub(crate) code: String, pub(crate) inputs: Vec<PathBuf> }

fn hash_text(s: &str, n: usize) -> bool { s.len() == n && s.bytes().all(|c| c.is_ascii_hexdigit()) }
fn commit(s: &str) -> bool { hash_text(s, 40) && s == s.to_ascii_lowercase() }
fn build_id(id: &str, source: &str) -> bool {
    commit(source) && id.len() == 27 && id.is_ascii() &&
        id.get(..12) == source.get(..12) && id.as_bytes()[12] == b'-' && id.as_bytes()[13..].iter().all(u8::is_ascii_digit)
}
fn require(condition: bool, why: &str) -> Result<()> {
    if condition { Ok(()) } else { Err(why.to_owned()) }
}
fn ordinary(path: &Path, max: u64) -> Result<fs::Metadata> {
    require(path.is_absolute(), "pin input path must be absolute")?;
    for ancestor in path.ancestors() {
        let m = fs::symlink_metadata(ancestor).map_err(|e| format!("pin input metadata {}: {e}", ancestor.display()))?;
        require(!m.file_type().is_symlink(), "pin input symlink refused")?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            require(m.file_attributes() & 0x400 == 0, "pin input reparse point refused")?;
        }
    }
    let m = fs::metadata(path).map_err(|e| format!("pin input {}: {e}", path.display()))?;
    require(m.is_file() && m.len() > 0 && m.len() <= max, "pin input is missing, empty, or oversized")?;
    Ok(m)
}
fn bytes(artifact: &Artifact, max: u64, inputs: &mut Vec<PathBuf>) -> Result<Vec<u8>> {
    require(hash_text(&artifact.sha256,64), "invalid input SHA256")?;
    let m = ordinary(&artifact.path, max)?;
    let mut content = Vec::with_capacity(m.len() as usize);
    fs::File::open(&artifact.path).map_err(|e| e.to_string())?.take(max+1).read_to_end(&mut content).map_err(|e| e.to_string())?;
    require(content.len() as u64 == m.len(), "pin input size changed")?;
    require(format!("{:x}", Sha256::digest(&content)).eq_ignore_ascii_case(&artifact.sha256), "pin input SHA256 mismatch")?;
    inputs.push(artifact.path.clone());
    Ok(content)
}
fn json<T: serde::de::DeserializeOwned>(artifact: &Artifact, inputs: &mut Vec<PathBuf>) -> Result<T> {
    serde_json::from_slice(&bytes(artifact, MAX_RECEIPT, inputs)?).map_err(|e| format!("invalid pin receipt: {e}"))
}
fn evidence(artifact: &Artifact, inputs: &mut Vec<PathBuf>) -> Result<()> {
    require(hash_text(&artifact.sha256,64), "invalid evidence SHA256")?;
    let m = ordinary(&artifact.path, MAX_LOG)?;
    let mut f = fs::File::open(&artifact.path).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 64 * 1024];
    let mut hash = Sha256::new();
    let mut total = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 { break }
        total += n as u64;
        require(total <= m.len(), "evidence size changed")?;
        hash.update(&buf[..n]);
    }
    require(total == m.len() && format!("{:x}",hash.finalize()).eq_ignore_ascii_case(&artifact.sha256), "input evidence hash mismatch")?;
    inputs.push(artifact.path.clone());
    Ok(())
}
/// Check the real Native marker timestamp (Classic legacy ID semantics remain untouched).
fn valid_native_utc(id:&str)->bool{
    let Some(s)=id.get(13..) else{return false};
    if s.len()!=14||!s.bytes().all(|b|b.is_ascii_digit()){return false}
    let p=|a:usize,b:usize|s[a..b].parse::<u32>().unwrap();
    let y=p(0,4);let m=p(4,6);let d=p(6,8);
    let max=match m{1|3|5|7|8|10|12=>31,4|6|9|11=>30,2 if y%4==0&&(y%100!=0||y%400==0)=>29,2=>28,_=>return false};
    y>=1970&&d>=1&&d<=max&&p(8,10)<24&&p(10,12)<60&&p(12,14)<60
}
fn marker_at<'a>(bytes:&'a [u8],at:usize,prefix:&[u8])->Option<&'a str>{
    if bytes.get(at..at+prefix.len())?!=prefix{return None}
    let end=at+prefix.len()+27;
    if *bytes.get(end)?!=b';'{return None}
    let id=std::str::from_utf8(bytes.get(at+prefix.len()..end)?).ok()?;
    (id.is_ascii()&&id.len()==27&&id.as_bytes()[12]==b'-'&&id.as_bytes()[..12].iter().all(u8::is_ascii_hexdigit)
        &&id.as_bytes()[13..].iter().all(u8::is_ascii_digit)).then_some(id)
}
fn scan_markers(bytes:&[u8],positions:usize,prefix:&[u8],other:Option<&[u8]>,
    ids:&mut BTreeSet<String>,occurrences:&mut u64,opposite:&mut u64){
    for at in 0..positions{
        if let Some(id)=marker_at(bytes,at,prefix){ids.insert(id.into());*occurrences+=1;}
        if let Some(p)=other{if marker_at(bytes,at,p).is_some(){*opposite+=1;}}
    }
}
fn runtime(artifact: &Artifact, renderer: Renderer, profile:Option<NativeProfile>, expected_id: &str, inputs: &mut Vec<PathBuf>) -> Result<u64> {
    require(hash_text(&artifact.sha256,64), "invalid executable SHA256")?;
    let m = ordinary(&artifact.path, MAX_RUNTIME)?;
    let mut f = fs::File::open(&artifact.path).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 64 * 1024];
    let mut carry = Vec::new();
    let mut hash = Sha256::new();
    let mut total = 0u64;
    let prefix = renderer.marker(profile)?;
    let other = profile.map(|p|p.other().marker());
    let marker_len = prefix.len().max(other.map_or(0,|p|p.len()))+28;
    let mut ids = BTreeSet::new();
    let (mut occurrences,mut opposite)=(0u64,0u64);
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 { break }
        total += n as u64;
        require(total <= m.len(), "executable size changed")?;
        hash.update(&buf[..n]);
        carry.extend_from_slice(&buf[..n]);
        // Defer the last max-prefix window so the two unequal prefixes
        // cannot miss or count a boundary-spanning marker twice.
        let positions=carry.len().saturating_sub(marker_len-1);
        scan_markers(&carry,positions,prefix,other,&mut ids,&mut occurrences,&mut opposite);
        carry.drain(..positions);
    }
    scan_markers(&carry,carry.len(),prefix,other,&mut ids,&mut occurrences,&mut opposite);
    require(total == m.len() && format!("{:x}",hash.finalize()).eq_ignore_ascii_case(&artifact.sha256), "executable SHA256 mismatch")?;
    require(ids.len() == 1 && ids.contains(expected_id), "executable build marker missing or conflicting")?;
    if renderer==Renderer::Native{
        require(occurrences==1&&opposite==0&&valid_native_utc(expected_id),"Native executable has duplicate, cross-profile or invalid review marker")?;
    }
    inputs.push(artifact.path.clone());
    Ok(total)
}
fn native_review(r:&Runtime,profile:NativeProfile,review:&NativeReview,size:u64,inputs:&mut Vec<PathBuf>)->Result<()>{
    const MAX_SOURCE_MANIFEST:u64=8*1024*1024;
    let marker=format!("{}{};",std::str::from_utf8(profile.marker()).unwrap(),r.build_id);
    let b:NativeBuildReceipt=json(&review.build_receipt,inputs)?;
    let f=&b.actual_compiler_flags;
    let flags=f.opt3&&f.no_incremental&&f.line_tables&&f.profile_name&&f.no_special_options&&f.target&&f.cpu_v3&&f.nvidia&&f.marker
        &&if profile.lowmem(){f.thin_lto==Some(true)&&f.sixteen_cgu==Some(true)&&f.fat_lto!=Some(true)&&f.one_cgu!=Some(true)}
        else{f.fat_lto==Some(true)&&f.one_cgu==Some(true)&&f.thin_lto!=Some(true)&&f.sixteen_cgu!=Some(true)};
    require(b.candidate_commit==r.source_commit&&b.candidate_tree==r.source_tree&&b.exit_code==0&&b.stop_reason.is_none()
        &&b.final_app_compiler_count==1&&b.profile_name==profile&&flags
        &&b.normal_release_succeeded==!profile.lowmem()&&b.lowmem_release_succeeded==profile.lowmem()
        &&b.expected_marker==marker&&b.marker_count==1&&b.exact_marker_count==1
        &&(!profile.lowmem()||b.normal_marker_count==Some(0))
        &&b.artifact.bytes==size&&b.artifact.sha256.eq_ignore_ascii_case(&r.executable.sha256)
        &&b.actual_executable_built&&b.source_and_offline_inputs_reverified&&!b.game_tested&&!b.title_cache_borrowed&&!b.runtime_pin_set,
        "Native raw build receipt does not prove the exact explicit NVIDIA release profile")?;
    if b.artifact.path!=r.executable.path{
        let original=Artifact{path:b.artifact.path,sha256:b.artifact.sha256};
        require(runtime(&original,Renderer::Native,Some(profile),&r.build_id,inputs)?==size,"original compiled Native executable changed")?;
    }
    require(b.invocation_sha.eq_ignore_ascii_case(&review.invocation_receipt.sha256)
        &&b.stderr_sha.eq_ignore_ascii_case(&review.compiler_log.sha256)
        &&b.marker_test_receipt_sha256.eq_ignore_ascii_case(&review.marker_test_receipt.sha256),
        "Native raw receipt does not bind compiler invocation/log and marker tests")?;
    let inv:NativeInvocationReceipt=json(&review.invocation_receipt,inputs)?;
    let expected_args=profile.args();
    require(inv.commit==r.source_commit&&inv.tree==r.source_tree&&inv.profile==profile
        &&inv.args.iter().map(String::as_str).eq(expected_args.into_iter())
        &&inv.expected_marker==marker&&inv.marker_enabled&&inv.normal_release==!profile.lowmem()
        &&inv.lowmem_release==profile.lowmem()&&inv.offline&&inv.normal_nvidia
        &&inv.exact_rust_flags=="-C target-cpu=x86-64-v3"&&!inv.encoded_rust_flags_present
        &&inv.input_receipt_sha256.eq_ignore_ascii_case(&review.offline_input_receipt.sha256)
        &&inv.marker_test_receipt_sha256.eq_ignore_ascii_case(&review.marker_test_receipt.sha256),
        "Native compiler invocation/feature/profile is not the exact reviewed release build")?;
    evidence(&review.compiler_log,inputs)?;
    evidence(&review.offline_input_receipt,inputs)?;
    let src:NativeSourceReceipt=json(&review.source_receipt,inputs)?;
    require(src.commit==r.source_commit&&src.tree==r.source_tree&&src.clean&&src.source_files>0&&src.overlay_files_verified>0
        &&src.manifest_sha256.eq_ignore_ascii_case(&review.source_manifest.sha256),
        "Native independent source checkpoint or manifest identity mismatch")?;
    let files:Vec<NativeSourceFile>=serde_json::from_slice(&bytes(&review.source_manifest,MAX_SOURCE_MANIFEST,inputs)?)
        .map_err(|e|format!("Native source manifest: {e}"))?;
    require(files.len()==src.source_files,"Native source manifest file count mismatch")?;
    let mut paths=BTreeSet::new();let mut marker_module=None;
    for file in files{
        let key=file.path.replace('\\',"/").to_ascii_lowercase();
        require(!key.is_empty()&&!key.starts_with('/')&&!key.contains(':')&&key.split('/').all(|p|!p.is_empty()&&p!="."&&p!="..")
            &&paths.insert(key.clone())&&hash_text(&file.sha256,64),"invalid or duplicate Native source manifest path/digest")?;
        if key=="apps/enginehook/build_review_identity.rs"{require(file.size>0,"Native marker module is empty")?;marker_module=Some(file.sha256);}
    }
    let tests:NativeMarkerTests=json(&review.marker_test_receipt,inputs)?;
    require(marker_module.as_deref().is_some_and(|h|h.eq_ignore_ascii_case(&tests.source))
        &&tests.compile_exit==0&&tests.test_exit==0&&tests.no_game
        &&["exact_marker_only","exact_release_profiles_only","lowmem_identity_never_passes_for_normal_release","timestamp_is_ascii_calendar_value"]
            .iter().all(|name|tests.tests.iter().any(|line|line.contains(name)&&line.contains(" ... ok")))
        &&tests.tests.iter().any(|line|line.contains("test result: ok. 4 passed; 0 failed")),
        "Native source marker tests missing, failed or not from reviewed source")?;
    Ok(())
}
fn render(pins: &[Pin]) -> String {
    if pins.is_empty() { return "&[]\n".into() }
    let mut out = String::from("&[\n");
    for p in pins {
        use std::fmt::Write as _;
        let native=p.native_profile.map_or("None".to_owned(),|v|format!("Some(NativeProfile::{})",v.rust()));
        writeln!(out, "    RuntimePin {{ renderer: Renderer::{}, sha256: {:?}, source_commit: {:?}, native_profile: {} }},",p.renderer.rust(),p.sha256,p.source_commit,native).unwrap();
    }
    out.push_str("]\n");
    out
}
pub(crate) fn generate(receipt: Option<&Path>, expected_digest: Option<&str>, launcher_source: &str, launcher_build: &str) -> Result<Generated> {
    let (path,digest) = match (receipt,expected_digest) {
        (None,None) => return Ok(Generated{code:render(&[]),inputs:vec![]}),
        (Some(p),Some(h)) => (p,h),
        _ => return Err("both hotkey build receipt path and SHA256 are required".into()),
    };
    require(build_id(launcher_build,launcher_source), "hotkey pins require an actual launcher source/build identity")?;
    let mut inputs = Vec::new();
    let m: Manifest = json(&Artifact{path:path.into(),sha256:digest.into()},&mut inputs)?;
    require(matches!(m.schema_version,1|2) && m.launcher_source_commit == launcher_source && m.classic_build_id == launcher_build && !m.runtimes.is_empty() && m.runtimes.len() <= 2, "pin manifest identity/schema mismatch")?;
    let mut seen = BTreeSet::new();
    let mut pins = Vec::new();
    for r in &m.runtimes {
        require(seen.insert(r.renderer) && commit(&r.source_commit) && commit(&r.source_tree) && build_id(&r.build_id,&r.source_commit), "invalid or duplicate runtime identity")?;
        let (profile,review,schema)=match r.renderer{
            Renderer::Classic=>{
                require(r.source_commit == launcher_source && r.build_id == launcher_build, "Classic core must match launcher source/build identity")?;
                require(r.native_profile.is_none()&&r.native_review.is_none(),"Classic runtime must not claim a Native profile/review")?;
                (None,None,1)
            }
            Renderer::Native=>{
                require(m.schema_version==2,"Native runtime requires schema 2 explicit profile and raw review receipts")?;
                (Some(r.native_profile.ok_or("explicit Native release profile required")?),
                 Some(r.native_review.as_ref().ok_or("independent Native source/build review receipts required")?),2)
            }
        };
        let size = runtime(&r.executable,r.renderer,profile,&r.build_id,&mut inputs)?;
        if let (Some(p),Some(review))=(profile,review){native_review(r,p,review,size,&mut inputs)?;}
        let stage: StageReceipt = json(&r.stage_receipt,&mut inputs)?;
        require(stage.schema_version == schema && stage.native_profile==profile && stage.renderer == r.renderer && stage.source_commit == r.source_commit && stage.source_tree == r.source_tree && stage.build_id == r.build_id && stage.runtime_sha256.eq_ignore_ascii_case(&r.executable.sha256) && stage.runtime_size == size && stage.compiler_exit == 0 && stage.actual_build && stage.isolated_stage && stage.source_tree_verified, "stage receipt does not prove this exact built runtime/profile")?;
        let play: InputReceipt = json(&r.input_receipt,&mut inputs)?;
        require(play.schema_version == schema && play.native_profile==profile && play.renderer == r.renderer && play.source_commit == r.source_commit && play.source_tree == r.source_tree && play.build_id == r.build_id && play.runtime_sha256.eq_ignore_ascii_case(&r.executable.sha256) && play.actual_gameplay && play.actual_input_observed && play.isolated_profile && play.no_guard_or_crash, "runtime receipt does not prove actual isolated title input for this profile")?;
        let checks: BTreeSet<_> = play.passed_checks.iter().map(String::as_str).collect();
        require(checks.len() == play.passed_checks.len() && r.renderer.required().iter().all(|c| checks.contains(c)), "required actual input checks are missing")?;
        require(!play.evidence.is_empty() && play.evidence.len() <= 8, "independent runtime input evidence required")?;
        for item in &play.evidence { evidence(item,&mut inputs)?; }
        pins.push(Pin{renderer:r.renderer,sha256:r.executable.sha256.to_ascii_lowercase(),source_commit:r.source_commit.clone(),native_profile:profile});
    }
    pins.sort_by_key(|p| p.renderer);
    Ok(Generated{code:render(&pins),inputs})
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json,Value};
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
    const TREE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const ID: &str = "0123456789ab-20261230102500";
    fn write(path:&Path, data:&[u8]) -> Value {
        fs::write(path,data).unwrap();
        json!({"path":path,"sha256":format!("{:x}",Sha256::digest(data))})
    }
    struct Fixture { dir: tempfile::TempDir, manifest: PathBuf, value: Value }
    impl Fixture {
        fn new()->Self {
            let dir=tempfile::tempdir().unwrap();
            let exe=dir.path().join("candidate.exe");
            let exe_bytes=format!("synthetic test only VODKA-BUILD-ID:{ID}; tail");
            let runtime=write(&exe,exe_bytes.as_bytes());
            let sha=runtime["sha256"].clone();
            let stage=write(&dir.path().join("stage.json"),&serde_json::to_vec(&json!({
                "schemaVersion":1,"renderer":"classic","sourceCommit":COMMIT,"sourceTree":TREE,"buildId":ID,
                "runtimeSha256":sha,"runtimeSize":exe_bytes.len(),"compilerExit":0,"actualBuild":true,"isolatedStage":true,"sourceTreeVerified":true
            })).unwrap());
            let log=write(&dir.path().join("input.log"),b"synthetic input fixture - NEVER a production receipt");
            let input=write(&dir.path().join("input.json"),&serde_json::to_vec(&json!({
                "schemaVersion":1,"renderer":"classic","sourceCommit":COMMIT,"sourceTree":TREE,"buildId":ID,
                "runtimeSha256":sha,"actualGameplay":true,"actualInputObserved":true,"isolatedProfile":true,"noGuardOrCrash":true,
                "passedChecks":Renderer::Classic.required(),"evidence":[log]
            })).unwrap());
            let value=json!({"schemaVersion":1,"launcherSourceCommit":COMMIT,"classicBuildId":ID,"runtimes":[{
                "renderer":"classic","sourceCommit":COMMIT,"sourceTree":TREE,"buildId":ID,"executable":runtime,"stageReceipt":stage,"inputReceipt":input}]});
            let manifest=dir.path().join("manifest.json");Self{dir,manifest,value}
        }
        fn seal(&self)->String { write(&self.manifest,&serde_json::to_vec(&self.value).unwrap())["sha256"].as_str().unwrap().into() }
    }
    #[test] fn hotkey_pin_default_empty_and_half_config_refused() {
        let p=generate(None,None,"dev","dev").unwrap();assert_eq!(p.code,"&[]\n");assert!(p.inputs.is_empty());
        assert!(generate(None,Some("bad"),COMMIT,ID).is_err());
    }
    #[test] fn hotkey_pin_sealed_synthetic_fixture_checks_all_identity_fields() {
        let f=Fixture::new();let digest=f.seal();
        let p=generate(Some(&f.manifest),Some(&digest),COMMIT,ID).unwrap();
        assert!(p.code.contains("Renderer::Classic")&&p.code.contains(COMMIT));assert_eq!(p.inputs.len(),5);
        assert!(generate(Some(&f.manifest),Some(&digest),COMMIT,"0123456789ab-20261230102501").is_err());
    }
    #[test] fn hotkey_pin_rejects_receipt_executable_and_log_tamper() {
        let f=Fixture::new();let digest=f.seal();
        fs::write(f.dir.path().join("input.log"),b"tampered evidence").unwrap();
        assert!(generate(Some(&f.manifest),Some(&digest),COMMIT,ID).is_err());
        let f=Fixture::new();let digest=f.seal();
        fs::write(f.dir.path().join("candidate.exe"),b"tampered executable").unwrap();
        assert!(generate(Some(&f.manifest),Some(&digest),COMMIT,ID).is_err());
        let f=Fixture::new();let digest=f.seal();
        fs::write(&f.manifest,b"{}").unwrap();
        assert!(generate(Some(&f.manifest),Some(&digest),COMMIT,ID).is_err());
    }
    #[test] fn hotkey_pin_rejects_marker_mismatch_even_if_executable_digest_updated() {
        let mut f=Fixture::new();
        let exe=f.dir.path().join("candidate.exe");
        f.value["runtimes"][0]["executable"]=write(&exe,b"wrong build marker VODKA-BUILD-ID:0123456789ab-20261230102501;");
        let digest=f.seal();
        assert!(generate(Some(&f.manifest),Some(&digest),COMMIT,ID).is_err());
    }
    #[test] fn hotkey_pin_rejects_synthetic_claim_without_complete_input_checks() {
        let mut f=Fixture::new();
        let p=f.dir.path().join("input.json");
        let mut input:Value=serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        input["passedChecks"]=json!(["default_bindings"]);
        f.value["runtimes"][0]["inputReceipt"]=write(&p,&serde_json::to_vec(&input).unwrap());
        let digest=f.seal();assert!(generate(Some(&f.manifest),Some(&digest),COMMIT,ID).is_err());
    }

    fn native_fixture(profile:NativeProfile)->Fixture{
        let mut f=Fixture::new();
        let name=if profile.lowmem(){"release-lowmem"}else{"release"};
        let prefix=std::str::from_utf8(profile.marker()).unwrap();
        let marker=format!("{prefix}{ID};");
        let exe=f.dir.path().join("native-candidate.exe");
        // All fixtures are synthetic bytes. Never use these as runtime receipts.
        let exe_bytes=format!("synthetic test only {marker} tail");
        let executable=write(&exe,exe_bytes.as_bytes());
        let sha=executable["sha256"].clone();
        let source_module="b".repeat(64);
        let source_manifest=write(&f.dir.path().join("native-source-manifest.json"),&serde_json::to_vec(&json!([
            {"path":"Cargo.toml","size":10,"sha256":"c".repeat(64)},
            {"path":"apps/enginehook/build_review_identity.rs","size":100,"sha256":source_module}
        ])).unwrap());
        let source_receipt=write(&f.dir.path().join("native-source-receipt.json"),&serde_json::to_vec(&json!({
            "commit":COMMIT,"tree":TREE,"clean":true,"sourceFiles":2,"overlayFilesVerified":1,
            "manifestSha256":source_manifest["sha256"]
        })).unwrap());
        let marker_tests=write(&f.dir.path().join("native-marker-tests.json"),&serde_json::to_vec(&json!({
            "source":source_module,"compileExit":0,"testExit":0,"noGame":true,"tests":[
                "test tests::exact_marker_only ... ok",
                "test tests::exact_release_profiles_only ... ok",
                "test tests::lowmem_identity_never_passes_for_normal_release ... ok",
                "test tests::timestamp_is_ascii_calendar_value ... ok",
                "test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"
            ]
        })).unwrap());
        let offline=write(&f.dir.path().join("native-offline-input.json"),b"synthetic offline evidence");
        let compiler_log=write(&f.dir.path().join("native-compiler.log"),b"synthetic compiler evidence");
        let invocation=write(&f.dir.path().join("native-invocation.json"),&serde_json::to_vec(&json!({
            "commit":COMMIT,"tree":TREE,"profile":name,"args":profile.args(),"expectedMarker":marker,
            "markerEnabled":true,"normalRelease":!profile.lowmem(),"lowmemRelease":profile.lowmem(),
            "offline":true,"normalNvidia":true,"exactRustFlags":"-C target-cpu=x86-64-v3",
            "encodedRustFlagsPresent":false,"inputReceiptSha256":offline["sha256"],
            "markerTestReceiptSha256":marker_tests["sha256"]
        })).unwrap());
        let build=write(&f.dir.path().join("native-build.json"),&serde_json::to_vec(&json!({
            "candidateCommit":COMMIT,"candidateTree":TREE,"exitCode":0,"stopReason":null,
            "finalAppCompilerCount":1,"profileName":name,"actualCompilerFlags":{
                "opt3":true,"noIncremental":true,"lineTables":true,"profileName":true,
                "noSpecialOptions":true,"target":true,"cpuV3":true,"nvidia":true,"marker":true,
                "thinLto":profile.lowmem(),"sixteenCgu":profile.lowmem(),"fatLto":!profile.lowmem(),"oneCgu":!profile.lowmem()
            },
            "normalReleaseSucceeded":!profile.lowmem(),"lowmemReleaseSucceeded":profile.lowmem(),
            "expectedMarker":marker,"markerCount":1,"exactMarkerCount":1,"normalMarkerCount":if profile.lowmem(){0}else{1},
            "artifact":{"path":exe,"sha256":sha,"bytes":exe_bytes.len()},
            "invocationSha":invocation["sha256"],"stderrSha":compiler_log["sha256"],
            "markerTestReceiptSha256":marker_tests["sha256"],"actualExecutableBuilt":true,
            "sourceAndOfflineInputsReverified":true,"gameTested":false,"titleCacheBorrowed":false,"runtimePinSet":false
        })).unwrap());
        let staged=write(&f.dir.path().join("native-stage.json"),&serde_json::to_vec(&json!({
            "schemaVersion":2,"renderer":"native","nativeProfile":name,"sourceCommit":COMMIT,"sourceTree":TREE,
            "buildId":ID,"runtimeSha256":sha,"runtimeSize":exe_bytes.len(),"compilerExit":0,
            "actualBuild":true,"isolatedStage":true,"sourceTreeVerified":true
        })).unwrap());
        let log=write(&f.dir.path().join("native-input.log"),b"synthetic input tests - never actual gameplay");
        let input=write(&f.dir.path().join("native-input.json"),&serde_json::to_vec(&json!({
            "schemaVersion":2,"renderer":"native","nativeProfile":name,"sourceCommit":COMMIT,"sourceTree":TREE,
            "buildId":ID,"runtimeSha256":sha,"actualGameplay":true,"actualInputObserved":true,
            "isolatedProfile":true,"noGuardOrCrash":true,"passedChecks":Renderer::Native.required(),"evidence":[log]
        })).unwrap());
        f.value=json!({"schemaVersion":2,"launcherSourceCommit":COMMIT,"classicBuildId":ID,"runtimes":[{
            "renderer":"native","nativeProfile":name,"sourceCommit":COMMIT,"sourceTree":TREE,"buildId":ID,
            "executable":executable,"stageReceipt":staged,"inputReceipt":input,"nativeReview":{
                "buildReceipt":build,"invocationReceipt":invocation,"sourceReceipt":source_receipt,
                "sourceManifest":source_manifest,"offlineInputReceipt":offline,"compilerLog":compiler_log,
                "markerTestReceipt":marker_tests
            }
        }]});
        f
    }
    #[test] fn explicit_native_profiles_generate_distinct_synthetic_pins(){
        for profile in [NativeProfile::Release,NativeProfile::ReleaseLowmem]{
            let f=native_fixture(profile);let d=f.seal();
            let p=generate(Some(&f.manifest),Some(&d),COMMIT,ID).unwrap();
            assert!(p.code.contains(&format!("NativeProfile::{}",profile.rust()))&&p.code.contains("Renderer::Native"));
            assert!(p.inputs.len()>=12);
        }
    }
    #[test] fn native_build_receipt_and_live_input_remain_mandatory(){
        let mut f=native_fixture(NativeProfile::ReleaseLowmem);
        let p=f.dir.path().join("native-build.json");let mut b:Value=serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        b["actualCompilerFlags"]["sixteenCgu"]=json!(false);
        f.value["runtimes"][0]["nativeReview"]["buildReceipt"]=write(&p,&serde_json::to_vec(&b).unwrap());
        let d=f.seal();assert!(generate(Some(&f.manifest),Some(&d),COMMIT,ID).is_err());
        let mut f=native_fixture(NativeProfile::ReleaseLowmem);
        let p=f.dir.path().join("native-input.json");let mut play:Value=serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        play["actualInputObserved"]=json!(false);
        f.value["runtimes"][0]["inputReceipt"]=write(&p,&serde_json::to_vec(&play).unwrap());
        let d=f.seal();assert!(generate(Some(&f.manifest),Some(&d),COMMIT,ID).is_err());
        let mut f=native_fixture(NativeProfile::ReleaseLowmem);
        let p=f.dir.path().join("native-stage.json");let mut stage:Value=serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        stage["nativeProfile"]=json!("release");
        f.value["runtimes"][0]["stageReceipt"]=write(&p,&serde_json::to_vec(&stage).unwrap());
        let d=f.seal();assert!(generate(Some(&f.manifest),Some(&d),COMMIT,ID).is_err());
    }
    #[test] fn legacy_native_and_classic_profile_spoof_refused(){
        let mut f=native_fixture(NativeProfile::ReleaseLowmem);f.value["schemaVersion"]=json!(1);
        let d=f.seal();assert!(generate(Some(&f.manifest),Some(&d),COMMIT,ID).is_err());
        let mut f=native_fixture(NativeProfile::ReleaseLowmem);
        f.value["runtimes"][0].as_object_mut().unwrap().remove("nativeProfile");
        let d=f.seal();assert!(generate(Some(&f.manifest),Some(&d),COMMIT,ID).is_err());
        let mut f=Fixture::new();f.value["runtimes"][0]["nativeProfile"]=json!("release-lowmem");
        let d=f.seal();assert!(generate(Some(&f.manifest),Some(&d),COMMIT,ID).is_err());
    }
    #[test] fn native_stream_boundary_markers_unmarked_and_cross_profile(){
        let f=Fixture::new();let exe=f.dir.path().join("native-markers.exe");
        let low=format!("REBORN-NATIVE-LOWMEM-BUILD-ID:{ID};");
        let normal=format!("REBORN-NATIVE-BUILD-ID:{ID};");
        let mut boundary=vec![b'x';64*1024-7];boundary.extend(low.as_bytes());
        let digest=write(&exe,&boundary);let a=Artifact{path:exe.clone(),sha256:digest["sha256"].as_str().unwrap().into()};
        assert!(runtime(&a,Renderer::Native,Some(NativeProfile::ReleaseLowmem),ID,&mut vec![]).is_ok());
        assert!(runtime(&a,Renderer::Native,Some(NativeProfile::Release),ID,&mut vec![]).is_err());
        for data in [format!("{low}{normal}"),format!("{low}{low}"),"unmarked developer fixture".into(),"diagnostics fixture".into()] {
            let d=write(&exe,data.as_bytes());let a=Artifact{path:exe.clone(),sha256:d["sha256"].as_str().unwrap().into()};
            assert!(runtime(&a,Renderer::Native,Some(NativeProfile::ReleaseLowmem),ID,&mut vec![]).is_err());
        }
    }
    #[test] fn native_independent_source_and_compiler_log_tamper_refused(){
        let f=native_fixture(NativeProfile::ReleaseLowmem);let d=f.seal();
        fs::write(f.dir.path().join("native-source-manifest.json"),b"[]").unwrap();
        assert!(generate(Some(&f.manifest),Some(&d),COMMIT,ID).is_err());
        let f=native_fixture(NativeProfile::ReleaseLowmem);let d=f.seal();
        fs::write(f.dir.path().join("native-compiler.log"),b"tampered").unwrap();
        assert!(generate(Some(&f.manifest),Some(&d),COMMIT,ID).is_err());
    }
}
