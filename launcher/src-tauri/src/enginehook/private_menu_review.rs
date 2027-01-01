//! Privately compiled, exact local V5 menu supervisor review (no product pin).
//! The ordinary launcher never enables this module. The supervisor owns the
//! exact V5/VISE stage, copied saves/settings, cache protection and recovery.
use super::*;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::windows::{ffi::OsStrExt, fs::{MetadataExt, OpenOptionsExt}, process::CommandExt};
use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const LAUNCHER_ROOT: &str = env!("REBORN_PRIVATE_LAUNCHER_ROOT");
const STAGE_ROOT: &str = env!("REBORN_PRIVATE_STAGE_ROOT");
const LAUNCHER_EXE: &str = "vodka-reborn-launcher.exe";
const SUPERVISOR_ROOT: &str = env!("REBORN_PRIVATE_SUPERVISOR_ROOT");
const TITLE_DIR: &str = env!("REBORN_PRIVATE_TITLE_DIR");
const PWSH: &str = env!("REBORN_PRIVATE_PWSH");
const PWSH_SHA: &str = env!("REBORN_PRIVATE_PWSH_SHA256");
// The final tested supervisor hash is supplied only at the private developer
// build. Missing build input is a compile failure, not a permissive fallback.
const WRAPPER_SHA: &str = env!("REBORN_PRIVATE_MENU_WRAPPER_SHA256");
// Optional, independently measured exact companion supervisor. Absent pin or
// changed bytes => no available FG option. This is never a normal product pin.
const FG_WRAPPER_SHA: Option<&str> = option_env!("REBORN_PRIVATE_FG_WRAPPER_SHA256");
const FG_GRAPHICS_WRAPPER_SHA: Option<&str> = option_env!("REBORN_PRIVATE_FG_GRAPHICS_WRAPPER_SHA256");
const FG_GRAPHICS_PROFILES: Option<&str> = option_env!("REBORN_PRIVATE_FG_GRAPHICS_PROFILES");
// These independent build inputs are deliberately absent until the exact
// private guard sidecar copy and live renderer input have actually passed.
// The generated approved-hotkey-runtime table in hotkeys_io is still required;
// these are additional scope/copy pins, not an alternate runtime allowlist.
const PRIVATE_MENU_HOTKEY_WRAPPER_SHA: Option<&str> = option_env!("REBORN_PRIVATE_MENU_HOTKEY_WRAPPER_SHA256");
const PRIVATE_FG_HOTKEY_WRAPPER_SHA: Option<&str> = option_env!("REBORN_PRIVATE_FG_HOTKEY_WRAPPER_SHA256");
const PRIVATE_MENU_HOTKEY_RUNTIME: Option<&str> = option_env!("REBORN_PRIVATE_MENU_HOTKEY_RUNTIME_EXE");
const PRIVATE_MENU_HOTKEY_RUNTIME_SHA: Option<&str> = option_env!("REBORN_PRIVATE_MENU_HOTKEY_RUNTIME_SHA256");
const PRIVATE_FG_HOTKEY_RUNTIME: Option<&str> = option_env!("REBORN_PRIVATE_FG_HOTKEY_RUNTIME_EXE");
const PRIVATE_FG_HOTKEY_RUNTIME_SHA: Option<&str> = option_env!("REBORN_PRIVATE_FG_HOTKEY_RUNTIME_SHA256");
const PRIVATE_MENU_HOTKEY_GUARD: Option<&str> = option_env!("REBORN_PRIVATE_MENU_HOTKEY_GUARD");
const PRIVATE_MENU_HOTKEY_GUARD_SHA: Option<&str> = option_env!("REBORN_PRIVATE_MENU_HOTKEY_GUARD_SHA256");
const PRIVATE_FG_HOTKEY_GUARD: Option<&str> = option_env!("REBORN_PRIVATE_FG_HOTKEY_GUARD");
const PRIVATE_FG_HOTKEY_GUARD_SHA: Option<&str> = option_env!("REBORN_PRIVATE_FG_HOTKEY_GUARD_SHA256");
// Both exact current private guards copy these same saved profile settings
// and title bindings into their fresh run; read those inputs only, not originals.
const PRIVATE_HOTKEY_BINDINGS: &str = env!("REBORN_PRIVATE_HOTKEY_BINDINGS");

const FG_WRAPPER: &str = "Launch-Native-Fg.ps1";
const FG_LIVE_RECEIPT: &str = "LIVE-FSRFG-REVIEW-RECEIPT.json";
const LIVE_RECEIPT: &str = "LIVE-POLICY2-OWN-MENU-RECEIPT.json";
const RECOVERY_RECEIPT: &str = "SELF-LAUNCH-RECOVERY.json";
const MAX_NOTE: u64 = 65536;
const FILE_SHARE_READ: u32 = 1;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x00200000;
static SERIAL: AtomicU64 = AtomicU64::new(0);

fn ordinary_dir(p: &Path) -> Result<()> {
    ensure!(p.is_absolute(), "Private review needs an absolute local directory");
    for dir in p.ancestors() {
        no_reparse(dir)?;
        ensure!(fs::symlink_metadata(dir)?.is_dir(), "Private review directory missing");
    }
    ensure!(key(&p.canonicalize()?) == key(p), "Private review directory identity changed");
    Ok(())
}
fn exact_file(p: &Path, limit: u64) -> Result<File> {
    ordinary_dir(p.parent().context("Private review file parent missing")?)?;
    no_reparse(p)?;
    let f = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(p)?;
    let m = f.metadata()?;
    ensure!(m.is_file() && m.file_attributes() & 0x400 == 0 && m.len() <= limit,
        "Private review file nonordinary or oversized");
    Ok(f)
}
fn hash_handle(f: &mut File) -> Result<String> {
    use std::io::{Seek, SeekFrom};
    f.seek(SeekFrom::Start(0))?;
    let mut hash = Sha256::new();
    let mut bytes = [0u8; 65536];
    loop {
        let n = f.read(&mut bytes)?;
        if n == 0 { break; }
        hash.update(&bytes[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
fn pinned_file(p: &Path, digest: &str, max: u64) -> Result<File> {
    ensure!(valid_review_sha(digest), "Missing exact private review artifact hash");
    let mut f = exact_file(p, max)?;
    ensure!(hash_handle(&mut f)?.eq_ignore_ascii_case(digest), "Private review artifact hash mismatch: {}", p.display());
    Ok(f)
}
fn verify_scope(base: &Path, config: &Config) -> Result<()> {
    let root = Path::new(LAUNCHER_ROOT);
    let stage = Path::new(STAGE_ROOT);
    ordinary_dir(stage)?;
    ensure!(contains(stage, root) && contains(stage, Path::new(SUPERVISOR_ROOT)) &&
        contains(stage, Path::new(PRIVATE_HOTKEY_BINDINGS)), "Private review paths must remain within the exact isolated stage");
    ordinary_dir(root)?;
    ordinary_dir(base)?;
    ensure!(key(base) == key(root), "Private review must use its separately owned portable launcher profile");
    let actual = std::env::current_exe()?;
    ensure!(key(&actual) == key(&root.join(LAUNCHER_EXE)), "Private review launcher executable is not the isolated copy");
    no_reparse(&actual)?;
    ordinary_dir(Path::new(SUPERVISOR_ROOT))?;
    ordinary_dir(Path::new(TITLE_DIR))?;
    let title = config.paths.game_dir.canonicalize().context("Select the verified local game folder")?;
    ensure!(key(&title) == key(Path::new(TITLE_DIR)), "Private review uses the exact verified local game folder");
    ordinary_dir(&Path::new(SUPERVISOR_ROOT).join("requests"))?;
    Ok(())
}
fn wrapper_name(fg: bool) -> &'static str {
    if fg { FG_WRAPPER } else { "Launch-Native-Menu.ps1" }
}
fn fg_pin() -> Result<File> {
    let h=FG_WRAPPER_SHA.context("Experimental FSR FG companion has no independently approved build pin")?;
    ordinary_dir(&Path::new(SUPERVISOR_ROOT).join("fg-runs"))?;
    pinned_file(&Path::new(SUPERVISOR_ROOT).join(FG_WRAPPER), h, 1024 * 1024)
}
fn supervisor_pins(fg: bool) -> Result<(File, File)> {
    let wrapper=if fg { fg_pin()? } else { pinned_file(&Path::new(SUPERVISOR_ROOT).join(wrapper_name(false)), WRAPPER_SHA, 1024 * 1024)? };
    Ok((pinned_file(Path::new(PWSH), PWSH_SHA, 64 * 1024 * 1024)?, wrapper))
}
fn reviewed_graphics_profiles() -> Vec<PrivateFgGraphics> {
    let (Some(wrapper),Some(graphics))=(FG_WRAPPER_SHA,FG_GRAPHICS_WRAPPER_SHA) else{return Vec::new()};
    if !valid_review_sha(wrapper) || !valid_review_sha(graphics) || !wrapper.eq_ignore_ascii_case(graphics){return Vec::new()}
    // Compile-time exact list is emitted only after independent real profile
    // evaluation and is tied to the exact new schema4 supervisor bytes.
    // Do not infer availability from any runtime environment or GPU name.
    use PrivateFgQuality::*;
    let modes:&[PrivateFgQuality]=match FG_GRAPHICS_PROFILES {
        Some("performance")=>&[Performance],
        Some("performance,balanced")=>&[Performance,Balanced],
        Some("performance,quality")=>&[Performance,Quality],
        Some("performance,balanced,quality")=>&[Performance,Balanced,Quality],
        _=>&[],
    };
    modes.iter().copied().map(PrivateFgGraphics::for_quality).collect()
}
fn reviewed_graphics(options:&Options)->Result<PrivateFgGraphics>{
    let selected=PrivateFgGraphics::for_quality(options.private_fg_quality.context("Select an experimental DLSS SR startup profile")?);
    ensure!(reviewed_graphics_profiles().contains(&selected),"Selected DLSS SR startup profile has not been independently verified for this private renderer");
    Ok(selected)
}
fn review_selection(options: &Options) -> Result<bool> {
    ensure!(options.product_graphics.is_none() && !options.candidate_test && options.local_native_candidate_archive.is_none() && options.native_provider_transition.is_none(),
        "Normal product graphics profiles are not private review requests");
    ensure!(options.expected_settings_revision.is_none(),
        "Ordinary Native settings revisions are not private review requests");
    ensure!(!options.inspect_product_provider,
        "Ordinary local product provider inspection is not a private review request");
    match options.private_fsr_fg {
        PrivateFsrFg::Off => {
            ensure!(options.private_fg_display == PrivateFgDisplay::Preserve && options.private_fg_quality.is_none(),
                "Frame generation Off uses your existing local profile display and graphics mode");
            Ok(false)
        }
        PrivateFsrFg::SdkDefaultDiagnostic2x => {
            ensure!(options.private_fg_display == PrivateFgDisplay::Borderless,
                "Experimental FSR FG needs explicitly selected Borderless startup with a matching extent; choose Off for windowed");
            ensure!(options.private_fg_quality.is_some(),"Select an experimental DLSS SR startup profile");
            Ok(true)
        }
    }
}
pub(super) fn status(base: &Path, config: &Config, options: &Options, mut s: Status) -> Status {
    s.private_menu_review = true;
    s.root = PathBuf::from(SUPERVISOR_ROOT);
    s.package_version = Some("Private Native menu review".into());
    s.required_conversion_bytes = 0;
    // Do not represent a stock/managed preparation receipt here. Play's
    // independently pinned supervisor verifies the actual private stage.
    s.prepared = false;
    s.package_verified = false;
    s.can_prepare = false;
    s.warnings = vec!["Private local menu test. Play verifies the isolated copied save, settings, cache and exact V5/VISE stage; the normal installation is not changed.".into()];
    s.capabilities.clear();
    if options.apply_settings {
        s.warnings.push("Private menu review does not apply pending graphics choices; the fixed isolated test settings are retained.".into());
    }
    // Only the exact separate companion pin can offer FG. Existing policy2
    // menu route stays selected and available when FG is Off.
    let scope=verify_scope(base, config);
    let profiles=reviewed_graphics_profiles();
    s.private_fsr_fg_review_available=scope.is_ok() && fg_pin().is_ok() && !profiles.is_empty();
    if s.private_fsr_fg_review_available{s.private_fsr_fg_quality_profiles=profiles;}
    if options.private_fsr_fg == PrivateFsrFg::SdkDefaultDiagnostic2x {
        s.package_version=Some("Private Native experimental FSR FG review".into());
        s.warnings=vec!["Experimental FSR 3.1.6 2x uses SDK default camera scale (title value 0), not validated metric scale. Actual generated callbacks were intermittent; no stable 2x or physical display proof. F10 only. The exact companion supervisor verifies the host and providers at Play.".into()];
    }
    let readiness=scope.and_then(|()|review_selection(options))
        .and_then(|fg|{if fg{reviewed_graphics(options)?;}supervisor_pins(fg).map(|_|())});
    if let Err(e) = readiness { s.blockers.push(format!("{e:#}")); }
    s.can_play = s.blockers.is_empty();
    s
}
fn hotkey_copy_pin_matches(current:Option<&str>,approved:Option<&str>)->bool{
    matches!((current,approved),(Some(a),Some(b)) if valid_review_sha(a)&&valid_review_sha(b)&&a.eq_ignore_ascii_case(b))
}
fn single_link(f:&File)->Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{Foundation::HANDLE,Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION,GetFileInformationByHandle}};
    let mut info=BY_HANDLE_FILE_INFORMATION::default();
    unsafe{GetFileInformationByHandle(HANDLE(f.as_raw_handle()),&mut info)?;}
    ensure!(info.nNumberOfLinks==1,"Private hotkey file must not be a hard link");
    Ok(())
}
fn private_hotkey_runtime_scope(base:&Path,c:&Config,o:&Options,probe:bool)->Result<(PathBuf,PrivateHotkeyScope,&'static str)>{
    verify_scope(base,c)?;
    let fg=review_selection(o)?;
    if fg{reviewed_graphics(o)?;}
    let (_pwsh,_wrapper)=supervisor_pins(fg)?;
    let (current,approved,path,digest,guard_path,guard_digest,route,profile_dir)=if fg{
        (FG_WRAPPER_SHA,PRIVATE_FG_HOTKEY_WRAPPER_SHA,PRIVATE_FG_HOTKEY_RUNTIME,PRIVATE_FG_HOTKEY_RUNTIME_SHA,
            PRIVATE_FG_HOTKEY_GUARD,PRIVATE_FG_HOTKEY_GUARD_SHA,"fg-on","fg")
    }else{
        (Some(WRAPPER_SHA),PRIVATE_MENU_HOTKEY_WRAPPER_SHA,PRIVATE_MENU_HOTKEY_RUNTIME,PRIVATE_MENU_HOTKEY_RUNTIME_SHA,
            PRIVATE_MENU_HOTKEY_GUARD,PRIVATE_MENU_HOTKEY_GUARD_SHA,"fg-off","off")
    };
    if probe{
        ensure!(option_env!("REBORN_PRIVATE_HOTKEY_PROBE_PLAN_SHA256").is_some_and(valid_review_sha),"Private hotkey probe gate is not present");
    }else{
        ensure!(hotkey_copy_pin_matches(current,approved),"Private hotkey startup copy has not been independently verified for this exact supervisor");
    }
    let runtime=PathBuf::from(path.context("No independently verified private hotkey runtime path")?);
    let runtime_sha=digest.context("No independently verified private hotkey runtime digest")?;
    ensure!(runtime.is_absolute()&&contains(Path::new(STAGE_ROOT),&runtime)&&
        runtime.file_name().and_then(|v|v.to_str())==Some("enginehook.exe"),"Private hotkey runtime path refused");
    let _runtime=pinned_file(&runtime,runtime_sha,64*1024*1024)?;
    let guard=PathBuf::from(guard_path.context("No independently verified private hotkey guard")?);
    let guard_sha=guard_digest.context("No independently verified private hotkey guard digest")?;
    ensure!(contains(Path::new(SUPERVISOR_ROOT),&guard)&&guard.extension().and_then(|x|x.to_str())==Some("ps1"),"Private hotkey guard path refused");
    let _guard=pinned_file(&guard,guard_sha,1024*1024)?;
    Ok((runtime,PrivateHotkeyScope{route,wrapper_sha:current.context("Missing exact private wrapper pin")?,guard_sha},profile_dir))
}
// Test-only route: same genuine launcher/wrapper/runtime authentication, but
// never grants a writable user profile or an approval-table entry. The caller
// must additionally verify the exact compiled probe-plan hash and case bytes.
pub(crate) fn hotkey_probe_target(base:&Path,c:&Config,o:&Options)->Result<(PathBuf,PrivateHotkeyScope)>{
    let (runtime,scope,_)=private_hotkey_runtime_scope(base,c,o,true)?;Ok((runtime,scope))
}
pub(crate) fn hotkey_probe_file(path:&Path)->Result<File>{
    ensure!(option_env!("REBORN_PRIVATE_HOTKEY_PROBE_PLAN_SHA256").is_some_and(valid_review_sha),"Private hotkey probe gate is not present");
    ensure!(contains(&Path::new(SUPERVISOR_ROOT).join("hotkeys").join("probe"),path),"Private hotkey probe path refused");
    let f=exact_file(path,64*1024)?;single_link(&f)?;Ok(f)
}
pub(crate) fn hotkey_target(base:&Path,c:&Config,o:&Options)->Result<(PathBuf,PathBuf,Option<String>,PathBuf,Option<PrivateHotkeyScope>)>{
    let (runtime,scope,profile_dir)=private_hotkey_runtime_scope(base,c,o,false)?;
    // Keep different experimental runtime profiles separate until both exact
    // consumers and their supported input actions have been independently tested.
    let private_data=Path::new(SUPERVISOR_ROOT).join("hotkeys").join(profile_dir).join("data");ordinary_dir(&private_data)?;
    let settings=private_data.join("enginehook-settings.ini");
    no_reparse(&settings)?;
    ensure!(!settings.try_exists()?,"Unexpected settings file in the private hotkey-only directory");
    let sidecar=private_data.join("reborn-hotkeys-native.ini");no_reparse(&sidecar)?;
    if sidecar.try_exists()?{let f=exact_file(&sidecar,64*1024)?;single_link(&f)?;}
    let binding_data=PathBuf::from(PRIVATE_HOTKEY_BINDINGS);ordinary_dir(&binding_data)?;
    let mut baseline=exact_file(&binding_data.join("enginehook-settings.ini"),1024*1024)?;
    let mut ini=String::new();baseline.read_to_string(&mut ini)?;
    ensure!(!ini.contains('\0'),"Invalid private legacy Native settings");
    // The actual title-binding parser below must read the real saved input,
    // never invent an empty conflict list in the private hotkey-only directory.
    no_reparse(&binding_data.join("enginehook-keys.ini"))?;
    Ok((settings,runtime,Some(ini),binding_data,Some(scope)))
}
/// Hold the same existing exclusive file lock as both authenticated private
/// supervisors across the entire revision-aware save. Never create/truncate
/// it or allow an external/manual private Play to race a hotkey transaction.
pub(crate) fn hotkey_edit_lock()->Result<File>{
    let dir=Path::new(SUPERVISOR_ROOT);ordinary_dir(dir)?;
    let path=dir.join("launcher.lock");no_reparse(&path)?;
    let f=OpenOptions::new().read(true).write(true).share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(&path)
        .context("Stop the private Native game before editing hotkeys")?;
    let m=f.metadata()?;
    ensure!(m.is_file()&&m.file_attributes()&0x400==0,"Private launcher lock is not ordinary");single_link(&f)?;
    Ok(f)
}
pub(crate) fn hotkey_probe_dir() -> PathBuf { Path::new(SUPERVISOR_ROOT).join("hotkeys").join("probe") }

pub(crate) fn lock_root() -> &'static Path { Path::new(LAUNCHER_ROOT) }
pub(crate) fn logs_root() -> Result<PathBuf> {
    ordinary_dir(Path::new(LAUNCHER_ROOT))?;
    let dir = Path::new(LAUNCHER_ROOT).join("private-review-logs");
    no_reparse(&dir)?;
    if dir.try_exists()? { ordinary_dir(&dir)?; }
    for name in ["launcher.log", "launcher.log.1"] {
        no_reparse(&dir.join(name))?;
    }
    Ok(dir)
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RequestNote { schema: u32, request_id: String, launcher_pid: u32 }
// An explicit authenticated user Play request, distinct from the older
// supervised schema2 diagnostics. Not a user-controlled arbitrary string.
#[derive(Serialize, Deserialize, PartialEq, Eq)]
enum FgExecutionPolicy {
    #[serde(rename = "manual-user")]
    ManualUser,
}
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FgRequestNote {
    schema: u32,
    request_id: String,
    launcher_pid: u32,
    fsr_fg: PrivateFsrFg,
    display_mode: PrivateFgDisplay,
    execution_policy: FgExecutionPolicy,
    graphics: PrivateFgGraphics,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RunNote { schema: u32, request_id: String, run_id: String, run_dir: PathBuf }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FinishedNote {
    schema: u32,
    request_id: String,
    run_id: Option<String>,
    status: String,
    restored: bool,
    receipt_path: Option<PathBuf>,
    #[serde(rename = "receiptSHA")]
    receipt_sha: Option<String>,
}
fn valid_request_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn valid_run_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 30 && b.starts_with(b"run-") && b[4..21].iter().all(u8::is_ascii_digit)
        && b[21] == b'-' && b[22..].iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
}
fn read_note<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let file = exact_file(path, MAX_NOTE)?;
    Ok(serde_json::from_reader(file).context("Invalid private review request/receipt")?)
}
fn immutable_write(dir: &Path, stem: &str, data: &[u8]) -> Result<()> {
    ordinary_dir(dir)?;
    let target = dir.join(stem);
    let staged = dir.join(format!("{stem}.tmp"));
    ensure!(!target.try_exists()?, "Private request file already exists");
    // Retry an interrupted rename only if the exact previously staged bytes
    // match. Never replace another process's existing request or stop file.
    if staged.try_exists()? {
        let mut file=exact_file(&staged, MAX_NOTE)?;
        let mut prior=Vec::new(); file.read_to_end(&mut prior)?;
        ensure!(prior==data, "Existing staged private request differs");
    } else {
        let mut file = OpenOptions::new().create_new(true).write(true).open(&staged)?;
        file.write_all(data)?;
        file.sync_all()?;
    }
    ordinary_dir(dir)?;
    no_reparse(&staged)?;
    let from:Vec<u16>=staged.as_os_str().encode_wide().chain([0]).collect();
    let to:Vec<u16>=target.as_os_str().encode_wide().chain([0]).collect();
    // MoveFileW has no replace flag; fails atomically if target exists.
    unsafe { windows::Win32::Storage::FileSystem::MoveFileW(windows::core::PCWSTR(from.as_ptr()),windows::core::PCWSTR(to.as_ptr()))?; }
    Ok(())
}

// Explain only what this exact, already authenticated FG restoration receipt
// establishes. `guard-stopped` is an intentionally broad wrapper status: it
// also covers native/guard process failure and missing own-menu admission.
// Never display arbitrary receipt strings or infer a memory problem from it.
const FG_STOP_UNKNOWN: &str = "stopped before verified successful completion (cause not established)";
fn fg_stop_detail(v: &serde_json::Value, request: &str, run: &str) -> &'static str {
    let flag = |name: &str| v.get(name).and_then(|x| x.as_bool());
    let number = |name: &str| v.get(name).and_then(|x| x.as_i64());
    let text = |name: &str| v.get(name).and_then(|x| x.as_str());
    if number("schemaVersion") != Some(1) || text("requestId") != Some(request) ||
        text("runId") != Some(run) || flag("restored") != Some(true) ||
        flag("allRestoreVerified") != Some(true) || number("ownedRemaining") != Some(0) ||
        flag("actualChildStarted") != Some(true) || flag("cancelled") != Some(false) {
        return FG_STOP_UNKNOWN;
    }
    // A genuine resource throw recorded in both fields of the guard's
    // receipt is stronger evidence than a generic stopped status or low
    // transient sample. Unknown and mismatched reasons remain unclassified.
    if flag("guardStopped") == Some(true) {
        if let Some(reason) = text("reason").filter(|r| text("failure") == Some(*r)) {
            match reason {
                "Actual launch resource guard" => return "stopped by the verified launch resource guard",
                "Live emergency resource or competing process guard" => return "stopped by the live resource or competing-process safety guard",
                "Three samples physical memory below512MiB" => return "stopped by the physical-memory safety guard (three samples below 512 MiB)",
                "Sustained rapid commit decline predicts below1GiB within5s" => return "stopped by the commit-headroom safety guard (rapid decline)",
                "Manual rollback space protection refused" if text("executionPolicy") == Some("manual-user") =>
                    return "stopped to protect required rollback disk space (not a RAM or commit cutoff)",
                "Manual live ownership conflict" if text("executionPolicy") == Some("manual-user") =>
                    return "stopped by the live process-ownership integrity guard",
                _ => (),
            }
        }
    }
    if flag("menuRefusalLog") == Some(true) || flag("menuRowRefusalLog") == Some(true) {
        return "stopped after Native menu admission was refused, not a proven resource failure";
    }
    match flag("guardStopped") {
        Some(true) => return "stopped by its supervisory guard (specific cause not established)",
        Some(false) => (),
        None => return FG_STOP_UNKNOWN,
    }
    match number("exitCode") {
        Some(code) if code != 0 => return "stopped after the Native runtime returned a nonzero exit code",
        Some(0) => (),
        _ => return FG_STOP_UNKNOWN,
    }
    if flag("ownViseMenuRequested") == Some(true) {
        let admitted = ["actualMenuBootstrap", "actualMenuChainAttested", "actualOwnAsiLoadedLog"].map(flag);
        if admitted.iter().all(Option::is_some) && admitted.contains(&Some(false)) {
            return "stopped without verified Native menu admission (this alone does not establish FG failure)";
        }
    }
    FG_STOP_UNKNOWN
}

pub(crate) struct Session {
    id: String,
    dir: PathBuf,
    launcher_pid: u32,
    fg: bool,
    graphics: Option<PrivateFgGraphics>,
    hotkey_note:Option<crate::hotkeys_io::PrivateHotkeyRequest>,
    hotkey_note_sha:Option<String>,
    // Keep exact executable/wrapper bytes held across spawn and execution.
    _pwsh: File,
    _wrapper: File,
}
impl Session {
    pub(crate) fn create(base: &Path, c: &Config, o: &Options, action: Action) -> Result<Self> {
        ensure!(action == Action::Play, "Private menu review supports Play Native only");
        ensure!(!o.apply_settings, "Private menu review uses the supervisor's fixed test settings");
        ensure!(key(&o.root) == key(Path::new(SUPERVISOR_ROOT)), "Private review scope changed; refresh Native status");
        verify_scope(base, c)?;
        let b = platform_blockers(&crate::hardware::detect());
        ensure!(b.is_empty(), "{}", b.join(" "));
        let fg=review_selection(o)?;
        let graphics=if fg{Some(reviewed_graphics(o)?)}else{None};
        let (_pwsh, _wrapper) = supervisor_pins(fg)?;
        let launcher_pid = std::process::id();
        let mut hash = Sha256::new();
        hash.update(launcher_pid.to_le_bytes());
        hash.update(SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos().to_le_bytes());
        hash.update(SERIAL.fetch_add(1, Ordering::Relaxed).to_le_bytes());
        let id = format!("{:x}", hash.finalize())[..32].to_owned();
        ensure!(valid_request_id(&id), "Invalid private request identity");
        let dir = Path::new(SUPERVISOR_ROOT).join("requests").join(&id);
        fs::create_dir(&dir).context("Creating new private supervisor request")?;
        let note=if fg {
            serde_json::to_vec(&FgRequestNote {schema:4,request_id:id.clone(),launcher_pid,
                fsr_fg:PrivateFsrFg::SdkDefaultDiagnostic2x,display_mode:PrivateFgDisplay::Borderless,
                execution_policy:FgExecutionPolicy::ManualUser,graphics:graphics.context("Missing verified DLSS SR startup profile")?})?
        } else { serde_json::to_vec(&RequestNote{schema:1,request_id:id.clone(),launcher_pid})? };
        immutable_write(&dir, "request.json", &note)?;
        let request_sha=format!("{:x}",Sha256::digest(&note));
        let hotkey_note=crate::hotkeys_io::private_play_note(base,o,&id,&request_sha,launcher_pid)?;
        let hotkey_note_sha=if let Some(profile)=&hotkey_note{
            let bytes=serde_json::to_vec(profile)?;
            immutable_write(&dir,"hotkey-request.json",&bytes)?;
            Some(format!("{:x}",Sha256::digest(&bytes)))
        }else{None};
        Ok(Self { id, dir, launcher_pid, fg, graphics, hotkey_note, hotkey_note_sha, _pwsh, _wrapper })
    }
    fn verify_request(&self) -> Result<()> {
        ordinary_dir(&self.dir)?;
        let path=self.dir.join("request.json");
        let matches=if self.fg {
            read_note::<FgRequestNote>(&path)? == (FgRequestNote {schema:4,request_id:self.id.clone(),
                launcher_pid:self.launcher_pid,fsr_fg:PrivateFsrFg::SdkDefaultDiagnostic2x,
                display_mode:PrivateFgDisplay::Borderless,execution_policy:FgExecutionPolicy::ManualUser,
                graphics:self.graphics.context("Missing admitted DLSS SR profile")?})
        }else{
            read_note::<RequestNote>(&path)? == (RequestNote {
                schema: 1, request_id: self.id.clone(), launcher_pid: self.launcher_pid
            })
        };
        ensure!(matches, "Private supervisor request identity changed");
        let hotkey_path=self.dir.join("hotkey-request.json");
        match (&self.hotkey_note,&self.hotkey_note_sha){
            (Some(expected),Some(sha))=>{
                let _held=pinned_file(&hotkey_path,sha,MAX_NOTE)?;
                let value:crate::hotkeys_io::PrivateHotkeyRequest=read_note(&hotkey_path)?;
                ensure!(&value==expected,"Private hotkey request identity changed");
            }
            (None,None)=>ensure!(!hotkey_path.try_exists()?,"Unexpected private hotkey request"),
            _=>anyhow::bail!("Incomplete private hotkey request binding"),
        }
        Ok(())
    }
    pub(crate) fn command(&self) -> Result<Command> {
        self.verify_request()?;
        let mut cmd = Command::new(PWSH);
        cmd.current_dir(SUPERVISOR_ROOT).args(["-NoLogo", "-NoProfile", "-File"])
            .arg(Path::new(SUPERVISOR_ROOT).join(wrapper_name(self.fg)))
            .arg("-RequestId").arg(&self.id)
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if let Some(sha)=&self.hotkey_note_sha{cmd.arg("-HotkeyRequestSha").arg(sha);}
        for (k, _) in std::env::vars_os() {
            let u = k.to_string_lossy().to_ascii_uppercase();
            if ["ENGINEHOOK_", "LARP_", "VODKA_", "REBORN_NATIVE_", "VISE_", "REBORN_PRIVATE_MENU_"].iter().any(|p| u.starts_with(p)) {
                cmd.env_remove(k);
            }
        }
        Ok(cmd)
    }
    pub(crate) fn cancel(&self) -> Result<()> {
        self.verify_request()?;
        let target = self.dir.join("cancel.request");
        if target.try_exists()? {
            let mut file = exact_file(&target,32)?;
            let mut bytes = Vec::new(); file.read_to_end(&mut bytes)?;
            ensure!(bytes == self.id.as_bytes(), "Private stop identity changed");
            return Ok(());
        }
        immutable_write(&self.dir, "cancel.request", self.id.as_bytes())
    }
    pub(crate) fn finish(&self, exit: ExitStatus) -> Result<Completion> {
        self.verify_request()?;
        let test_name=if self.fg {"Private Native experimental FSR FG test"}else{"Private Native menu test"};
        let f:FinishedNote = read_note(&self.dir.join("finished.json"))
            .context("Private supervisor did not publish its verified restoration result")?;
        ensure!(f.schema == 1 && f.request_id == self.id && f.restored,
            "Private supervisor restoration not verified; inspect its retained recovery receipt");
        let run = match f.run_id.as_deref() {
            None => {
                ensure!(f.status == "refused" && f.receipt_path.is_none() && f.receipt_sha.is_none(),
                    "Private supervisor result has no actual run identity");
                return Ok(Completion::failure(if self.fg {"Private Native experimental FSR FG launch refused by its guard; original data kept"}else{"Private Native menu launch refused by its guard; original data kept"}))
            }
            Some(id) => {
                ensure!(valid_run_id(id), "Invalid private supervisor run id");
                let expected = Path::new(SUPERVISOR_ROOT).join(if self.fg { "fg-runs" } else { "runs" }).join(id);
                ordinary_dir(&expected)?;
                let r:RunNote = read_note(&self.dir.join("run.json"))?;
                ensure!(r.schema == 1 && r.request_id == self.id && r.run_id == id && key(&r.run_dir) == key(&expected),
                    "Private supervisor run identity mismatch");
                expected
            }
        };
        // Never treat a previous policy2 menu recovery as FG restoration proof.
        ensure!(!self.fg || f.status!="recovered", "FG supervisor recovery needs independent verified FG restoration evidence");
        let name = if self.fg { FG_LIVE_RECEIPT } else if f.status == "recovered" { RECOVERY_RECEIPT } else { LIVE_RECEIPT };
        let path = f.receipt_path.context("Private supervisor restoration receipt missing")?;
        ensure!(key(&path) == key(&run.join(name)), "Private supervisor receipt path mismatch");
        let mut receipt = pinned_file(&path, &f.receipt_sha.context("Private supervisor receipt hash missing")?, 16 * 1024 * 1024)?;
        match f.status.as_str() {
            "completed" if exit.success() => Ok(Completion {message:format!("{test_name} finished; restoration verified"), failed:false, cancelled:false}),
            "completed" => Ok(Completion::failure("Private supervisor exited unsuccessfully; restoration verified")),
            "cancelled" => Ok(Completion {message:format!("{test_name} stopped; restoration verified"), failed:false, cancelled:true}),
            "guard-stopped" if self.fg => {
                use std::io::{Seek, SeekFrom};
                // Read from the same pinned, held file, not a new untrusted
                // path. Parsing failure only withholds the diagnostic detail;
                // the original restoration gate above remains authoritative.
                let proof = receipt.seek(SeekFrom::Start(0)).ok()
                    .and_then(|_| serde_json::from_reader::<_, serde_json::Value>(&mut receipt).ok());
                let detail = proof.as_ref().map(|v| fg_stop_detail(v, &self.id, f.run_id.as_deref().unwrap_or("")))
                    .unwrap_or(FG_STOP_UNKNOWN);
                Ok(Completion::failure(&format!("{test_name} {detail}; restoration verified")))
            }
            "guard-stopped" => Ok(Completion::failure(&format!("{test_name} stopped by its resource guard; restoration verified"))),
            "refused" => Ok(Completion::failure(&format!("{test_name} refused; restoration verified"))),
            "recovered" => Ok(Completion::failure(&format!("{test_name} required recovery; restoration verified"))),
            _ => anyhow::bail!("Private Native menu supervisor did not report a verified normal or stopped result"),
        }
    }
}

pub(crate) struct Completion { pub(crate) message: String, pub(crate) failed: bool, pub(crate) cancelled: bool }
impl Completion {
    fn failure(message: &str) -> Self { Self {message:message.into(),failed:true,cancelled:false} }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_hotkey_copy_pin_is_additional_and_exact(){
        let a="0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let b="1123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        assert!(!hotkey_copy_pin_matches(Some(a),None));
        assert!(!hotkey_copy_pin_matches(None,Some(a)));
        assert!(!hotkey_copy_pin_matches(Some(a),Some(b)));
        assert!(!hotkey_copy_pin_matches(Some("invalid"),Some("invalid")));
        assert!(hotkey_copy_pin_matches(Some(a),Some(a)));
    }
    #[test]
    fn fg_stop_details_require_exact_positive_receipt_evidence() {
        let mut q=serde_json::json!({"schemaVersion":1,"requestId":"request","runId":"run",
            "restored":true,"allRestoreVerified":true,"ownedRemaining":0,"actualChildStarted":true,
            "cancelled":false,"guardStopped":false,"exitCode":0,"ownViseMenuRequested":true,
            "actualMenuBootstrap":true,"actualMenuChainAttested":true,"actualOwnAsiLoadedLog":false,
            "menuRefusalLog":false,"menuRowRefusalLog":false});
        assert!(fg_stop_detail(&q,"request","run").contains("without verified Native menu admission"));
        assert_eq!(fg_stop_detail(&q,"wrong","run"),FG_STOP_UNKNOWN);
        q["exitCode"]=serde_json::json!(12);
        assert!(fg_stop_detail(&q,"request","run").contains("nonzero exit code"));
        q["guardStopped"]=serde_json::json!(true);
        assert!(fg_stop_detail(&q,"request","run").contains("specific cause not established"));
        q["reason"]=serde_json::json!("Three samples physical memory below512MiB");
        assert!(fg_stop_detail(&q,"request","run").contains("specific cause not established"));
        q["failure"]=q["reason"].clone();
        assert!(fg_stop_detail(&q,"request","run").contains("physical-memory safety guard"));
        q["reason"]=serde_json::json!("Manual rollback space protection refused");
        q["failure"]=q["reason"].clone();
        assert!(fg_stop_detail(&q,"request","run").contains("specific cause not established"));
        q["executionPolicy"]=serde_json::json!("manual-user");
        assert!(fg_stop_detail(&q,"request","run").contains("rollback disk space"));
        q["reason"]=serde_json::json!("Manual live ownership conflict");
        q["failure"]=q["reason"].clone();
        assert!(fg_stop_detail(&q,"request","run").contains("process-ownership integrity"));
        q["reason"]=serde_json::json!("unexpected");q["failure"]=serde_json::json!("conflicting");
        q["menuRowRefusalLog"]=serde_json::json!(true);
        assert!(fg_stop_detail(&q,"request","run").contains("menu admission was refused"));
        q["restored"]=serde_json::json!(false);
        assert_eq!(fg_stop_detail(&q,"request","run"),FG_STOP_UNKNOWN);
        assert_eq!(fg_stop_detail(&serde_json::Value::Null,"request","run"),FG_STOP_UNKNOWN);
    }
    #[test]
    fn exact_private_request_and_run_names() {
        assert!(valid_request_id("0123456789abcdef0123456789abcdef"));
        assert!(!valid_request_id("0123456789abcdef0123456789abcdeF"));
        assert!(valid_run_id("run-20261231112233456-abcdef01"));
        assert!(!valid_run_id("run-20261231112233456-../aaaaa"));
        assert!(!valid_run_id("run-2026123111223345-abcdef01"));
    }
    #[test]
    fn fg_requires_explicit_borderless_and_exact_v4_graphics_shape() {
        let mut o=Options::default();
        assert!(!review_selection(&o).unwrap());
        o.private_fsr_fg=PrivateFsrFg::SdkDefaultDiagnostic2x;
        assert!(review_selection(&o).is_err());
        o.private_fg_display=PrivateFgDisplay::Windowed;
        assert!(review_selection(&o).is_err());
        o.private_fg_display=PrivateFgDisplay::Borderless;
        assert!(review_selection(&o).is_err(),"missing explicit quality must refuse");
        o.private_fg_quality=Some(PrivateFgQuality::Performance);
        assert!(review_selection(&o).unwrap());
        assert!(o.validate().is_err(),"ordinary Native cannot use private FG request");
        let note=FgRequestNote{schema:4,request_id:"0123456789abcdef0123456789abcdef".into(),launcher_pid:1234,
            fsr_fg:PrivateFsrFg::SdkDefaultDiagnostic2x,display_mode:PrivateFgDisplay::Borderless,
            execution_policy:FgExecutionPolicy::ManualUser,graphics:PrivateFgGraphics::for_quality(PrivateFgQuality::Balanced)};
        let v=serde_json::to_value(note).unwrap();
        assert_eq!(v,serde_json::json!({"schema":4,"requestId":"0123456789abcdef0123456789abcdef","launcherPid":1234,
            "fsrFg":"sdk-default-diagnostic-2x","displayMode":"borderless","executionPolicy":"manual-user",
            "graphics":{"upscaler":"dlss-sr","quality":"balanced","outputWidth":2560,"outputHeight":1440,
                "renderWidth":1505,"renderHeight":847,"renderScalePercent":59}}));
        assert_eq!(PrivateFgGraphics::for_quality(PrivateFgQuality::Performance).render_width,1280);
        assert_eq!(PrivateFgGraphics::for_quality(PrivateFgQuality::Performance).render_height,720);
        assert_eq!(PrivateFgGraphics::for_quality(PrivateFgQuality::Quality).render_width,1706);
        assert_eq!(PrivateFgGraphics::for_quality(PrivateFgQuality::Quality).render_height,960);
        let mut wrong_dim=v.clone();wrong_dim["graphics"]["renderWidth"]=serde_json::json!(1504);
        let changed=serde_json::from_value::<FgRequestNote>(wrong_dim).unwrap();
        assert!(changed.graphics!=PrivateFgGraphics::for_quality(PrivateFgQuality::Balanced));
        assert!(serde_json::from_value::<RequestNote>(v.clone()).is_err());
        let mut missing=v.clone();missing.as_object_mut().unwrap().remove("executionPolicy");
        assert!(serde_json::from_value::<FgRequestNote>(missing).is_err());
        let mut wrong=v;wrong["executionPolicy"]=serde_json::json!("supervised");
        assert!(serde_json::from_value::<FgRequestNote>(wrong).is_err());
        o.private_fsr_fg=PrivateFsrFg::Off;
        assert!(review_selection(&o).is_err(),"Off must preserve the old display mode");
    }
    #[test]
    fn request_wire_shape_is_exact() {
        let q = RequestNote {schema:1,request_id:"0123456789abcdef0123456789abcdef".into(),launcher_pid:1234};
        let v = serde_json::to_value(q).unwrap();
        assert_eq!(v,serde_json::json!({"schema":1,"requestId":"0123456789abcdef0123456789abcdef","launcherPid":1234}));
        assert!(serde_json::from_value::<RequestNote>(serde_json::json!({"schema":1,"requestId":"x","launcherPid":1,"path":"foreign"})).is_err());
    }
}
