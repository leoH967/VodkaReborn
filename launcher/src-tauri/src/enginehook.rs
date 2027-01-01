//! Optional EngineHook adapter. Classic remains the default and unchanged.
//! Reviewed upstream: GPL-3.0-or-later EngineHook 3.2, dfd0ad8ef48d512ccb2f67bd3d5d20b14c5ddcca,
//! https://git.gtahub.st/EngineHook/EngineHook (launcher/disk.rs, host config/layout,
//! texture_store/stamp.rs, enginehook-settings/file.rs and vendor build pins).
use crate::config::{Config, GAME_EXE};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    process::Command,
};

mod native_update;
pub(crate) mod native_base_install;
mod variant_revision;
mod owned_menu_stage;
mod full_known;
mod product_graphics;
mod shared_saves;
mod restart_quality;
mod native_title_aggregate;
mod product_provider;
mod product_probe;
pub use product_graphics::{ProductGraphicsRequest, ProductGraphicsProfile, ProductQuality};
#[cfg(all(windows, feature = "native-menu-private-review"))]
pub(crate) mod private_menu_review;

const VERSION: &str = "3.2";
const PIN: &str = "dfd0ad8ef48d512ccb2f67bd3d5d20b14c5ddcca";
// Exact independently reviewed stock host; a self-authored receipt never
// authorizes a different executable. Not a Reborn candidate/public variant pin.
// Both are independently reviewed builds of the same pinned stock source.
// Fresh prerequisite setup uses BASE_HOST_SHA; a verified legacy owner stays
// accepted, without replacing its executable, OWNER, READY or converted data.
const LEGACY_BASE_HOST_SHA: &str = "0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c";
const BASE_HOST_SHA: &str = "c4781b74ba03edf65ead8604f05da1f1a02fc609587193ad04eada744e76f343";

fn reviewed_stock_host(hash: &str) -> bool {
    matches!(hash, LEGACY_BASE_HOST_SHA | BASE_HOST_SHA)
}
fn stock_host_matches(receipt: &str, actual: &str) -> bool {
    reviewed_stock_host(receipt) && receipt == actual
}
const BASE_NOTICES: &[(&str, &str)] = &[
    ("licenses/EngineHook/LICENSE", "3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),
    ("licenses/EngineHook/NOTICE", "1d563a966ca5d826c049dfd4927e2f489573f09e3f304a0005c53e29e6c547cd"),
    ("licenses/EngineHook/THIRD-PARTY-NOTICES.txt", "4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),
    ("licenses/D3D12/LICENSE.txt", "c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),
    ("licenses/DirectStorage/LICENSE.txt", "bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),
    ("licenses/DirectStorage/NOTICES.txt", "f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),
    ("licenses/FidelityFX/license.md", "32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),
];
const SHA: &str = "e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993";
const BLAKE: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const GIB: u64 = 1 << 30;
const CONVERSION: u64 = 190 * GIB;
const RESERVE: u64 = 30 * GIB;
const PACKAGE: &str = "reborn-enginehook-package.json";
const OWNER: &str = "reborn-enginehook-workspace.json";
const READY: &str = "reborn-enginehook-prepared.json";
/// Historical audit only. Its presence never grants prepared/compatible/warm
/// status; the canonical READY file is still the data-readiness gate.
const SETUP_CONVERTED_ONLY: &str = "reborn-native-setup-converted-only.json";
const STAMP_VERSION: &str = "version texture-units-2 coarsest-stream";
const VENDORS: &[(&str, &str)] = &[
    (
        "D3D12/D3D12Core.dll",
        "156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df",
    ),
    (
        "D3D12/d3d12SDKLayers.dll",
        "c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd",
    ),
    (
        "dstorage.dll",
        "7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d",
    ),
    (
        "dstoragecore.dll",
        "7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8",
    ),
    (
        "amd_fidelityfx_loader_dx12.dll",
        "e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb",
    ),
    (
        "amd_fidelityfx_upscaler_dx12.dll",
        "aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace",
    ),
];

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Resolution {
    #[default]
    #[serde(rename = "1440p")]
    P1440,
    #[serde(rename = "1080p")]
    P1080,
    #[serde(rename = "2160p")]
    P2160,
}
impl Resolution {
    fn key(self) -> &'static str {
        match self {
            Self::P1440 => "1440p",
            Self::P1080 => "1080p",
            Self::P2160 => "2160p",
        }
    }
    fn dimensions(self)->(u32,u32){ match self { Self::P1080=>(1920,1080),Self::P1440=>(2560,1440),Self::P2160=>(3840,2160) } }
    fn from_saved(s:&str)->Option<Self>{match s{"1080p"=>Some(Self::P1080),"1440p"=>Some(Self::P1440),"2160p"=>Some(Self::P2160),_=>None}}
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Upscaler {
    Fsr4,
    Rockstar,
    Native,
}
impl Upscaler {
    fn key(self) -> &'static str {
        match self {
            Self::Fsr4 => "fsr",
            Self::Rockstar => "rockstar",
            Self::Native => "native",
        }
    }
}
// The actual Native settings parser accepts these two present modes. This
// preference is renderer-local and intentionally unrelated to Classic VSync.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NativePresentMode { Tearing, Vsync }
impl NativePresentMode {
    fn key(self) -> &'static str {
        match self { Self::Tearing => "tearing", Self::Vsync => "vsync" }
    }
}

/// Normal Native startup, independent from the private FG preview and
/// Classic's display preferences. Host ENGINEHOOK_FULLSCREEN uses 1 or 0.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NativeDisplayMode {
    #[default]
    Borderless,
    Windowed,
}
impl NativeDisplayMode {
    fn startup_env(self) -> &'static str {
        match self { Self::Borderless => "1", Self::Windowed => "0" }
    }
}

/// Mirror the exact Native host cap.rs file grammar, including custom
/// decimal caps with up to three fractional digits, without using floats.
fn valid_native_fps_cap(value: &str) -> bool {
    if matches!(value, "auto" | "uncapped") { return true; }
    let (whole, part) = value.split_once('.').unwrap_or((value, "0"));
    let digits = |s: &str, max: usize| (1..=max).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole, 4) || !digits(part, 3) { return false; }
    let (Ok(integer), Ok(fraction)) = (whole.parse::<u32>(), part.parse::<u32>()) else { return false; };
    let milli = integer * 1000 + fraction * 10_u32.pow((3-part.len()) as u32);
    (20_000..=1_000_000).contains(&milli)
}

/// Typed capability keys for the same actual Native preferences in both
/// main Settings and the Native Quick Settings. Private reviews stay empty.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum NativeConfigField { TextureDetail, PresentMode, FpsCap, DisplayMode, ConsoleProfile, GraphicsPreset, TitleKnob }

// These requests are usable only in the separately compiled private review
// launcher; ordinary Native validation refuses an experimental FG override.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub enum PrivateFsrFg {
    #[default]
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "sdk-default-diagnostic-2x")]
    SdkDefaultDiagnostic2x,
}
impl PrivateFsrFg { fn is_off(&self) -> bool { *self == Self::Off } }
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PrivateFgDisplay {
    #[default]
    Preserve,
    Windowed,
    Borderless,
}
impl PrivateFgDisplay { fn is_preserve(&self) -> bool { *self == Self::Preserve } }
// Private, startup-only verified distinct DLSS SR profiles. Keep the
// ordinary renderer resolution/upscaler/scale preferences independent.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PrivateFgQuality { Performance, Balanced, Quality }
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub enum PrivateFgUpscaler { #[serde(rename = "dlss-sr")] DlssSr }
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrivateFgGraphics {
    upscaler: PrivateFgUpscaler,
    quality: PrivateFgQuality,
    output_width: u32,
    output_height: u32,
    render_width: u32,
    render_height: u32,
    render_scale_percent: u8,
}
impl PrivateFgGraphics {
    fn for_quality(quality: PrivateFgQuality) -> Self {
        // Exact EngineHook f32-multiply/truncate dimensions at 1440p. The
        // 59/67 tags denote 1/1.7 and 1/1.5, not integer-percent rounding.
        let (render_scale_percent,render_width,render_height)=match quality {
            PrivateFgQuality::Performance => (50,1280,720),
            PrivateFgQuality::Balanced => (59,1505,847),
            PrivateFgQuality::Quality => (67,1706,960),
        };
        Self{upscaler:PrivateFgUpscaler::DlssSr,quality,output_width:2560,output_height:1440,
            render_width,render_height,render_scale_percent}
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Options {
    pub root: PathBuf,
    pub resolution: Resolution,
    pub upscaler: Upscaler,
    pub render_scale: u8,
    /// Native-only preference from both main Settings and Native Quick
    /// Settings; absent means retain the player's saved Native texture detail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_texture_detail: Option<u8>,
    pub conversion_threads: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_present_mode: Option<NativePresentMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_fps_cap: Option<String>,
    pub native_display_mode: NativeDisplayMode,
    /// Ordered explicit Native-only title aggregate edits against the exact saved revision.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) native_title_aggregate_edits: Vec<native_title_aggregate::Edit>,
    /// Future product profile selection; intentionally never a private FG
    /// override and absent from ordinary persisted defaults.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_graphics: Option<ProductGraphicsRequest>,
    /// One-shot explicit user transition away from the owned DLSS alias.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_provider_transition: Option<product_graphics::NativeProviderTransition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) native_restart_quality_choice:Option<restart_quality::Choice>,
    /// One-start explicit resolution of a visible shared-save conflict. Never persist.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_shared_save_resolution:Option<shared_saves::Resolution>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_shared_save_resolution_revision:Option<String>,
    /// Explicit read-only Play review only; never persisted or used to spawn.
    #[serde(skip_serializing_if = "not_private_menu_review")]
    pub inspect_shared_save_conflict:bool,
    /// Explicit pre-publication test scope, never a production approval.
    #[serde(skip_serializing_if = "not_private_menu_review")]
    pub candidate_test: bool,
    /// User-selected exact archive for ordinary managed Update, never persisted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_native_candidate_archive: Option<PathBuf>,
    /// One read-only verification of the installed local provider stage.
    /// Never persist this flag, nor infer activation from its result.
    #[serde(skip_serializing_if = "not_private_menu_review")]
    pub inspect_product_provider: bool,
    pub allow_low_memory_smoke: bool,
    /// One-launch explicit consent. Never persist this with Native preferences.
    pub apply_settings: bool,
    /// Opaque revision of the exact verified workspace/runtime/INI bytes
    /// observed when the user's Native draft was opened. Mandatory for an
    /// explicit apply; never derive from a newly refreshed snapshot blindly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_settings_revision: Option<String>,
    #[serde(skip_serializing_if = "PrivateFsrFg::is_off")]
    pub private_fsr_fg: PrivateFsrFg,
    #[serde(skip_serializing_if = "PrivateFgDisplay::is_preserve")]
    pub private_fg_display: PrivateFgDisplay,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private_fg_quality: Option<PrivateFgQuality>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            root: PathBuf::new(),
            resolution: Resolution::P1440,
            upscaler: Upscaler::Fsr4,
            render_scale: 50,
            native_texture_detail: None,
            conversion_threads: 1,
            native_present_mode: None,
            native_fps_cap: None,
            native_display_mode: NativeDisplayMode::default(),
            native_title_aggregate_edits: Vec::new(),
            product_graphics: None,
            native_provider_transition: None,
            native_restart_quality_choice:None,
            native_shared_save_resolution:None,
            native_shared_save_resolution_revision:None,
            inspect_shared_save_conflict:false,
            candidate_test: false,
            local_native_candidate_archive: None,
            inspect_product_provider: false,
            allow_low_memory_smoke: false,
            apply_settings: false,
            expected_settings_revision: None,
            private_fsr_fg: PrivateFsrFg::Off,
            private_fg_display: PrivateFgDisplay::Preserve,
            private_fg_quality: None,
        }
    }
}
impl Options {
    fn validate(&self) -> Result<()> {
        ensure!(self.private_fsr_fg.is_off() && self.private_fg_display.is_preserve() && self.private_fg_quality.is_none(),
            "Experimental FSR frame generation is available only in the verified private review launcher");
        native_title_aggregate::validate_edits(&self.native_title_aggregate_edits)?;
        ensure!(self.native_title_aggregate_edits.is_empty()||self.apply_settings,
            "Native title edits require explicit Apply");
        ensure!(self.native_shared_save_resolution.is_some()==self.native_shared_save_resolution_revision.is_some()
            &&self.native_shared_save_resolution_revision.as_deref().is_none_or(valid_review_sha)
            &&!(self.inspect_shared_save_conflict&&self.native_shared_save_resolution.is_some()),
            "Invalid or stale shared-save conflict choice");
        ensure!(self.native_restart_quality_choice.as_ref().is_none_or(|c|valid_review_sha(&c.request_sha256)),
            "Invalid Native next-launch quality request identity");
        ensure!(self.expected_settings_revision.as_deref().is_none_or(valid_review_sha),
            "Invalid Native settings revision");
        ensure!(self.native_provider_transition.is_none() || (self.apply_settings && self.product_graphics.is_none()),
            "Stock provider transition requires explicit Apply and no DLSS request");
        ensure!(self.local_native_candidate_archive.is_none()||self.candidate_test,
            "Local Native candidate import requires explicit candidate test scope");
        // A typed request is not approval; checked() requires the actual
        // managed runtime pin, local provider, sole menu and owned probe.
        ensure!(
            [50, 59, 67, 77, 100].contains(&self.render_scale),
            "Unsupported Native render scale"
        );
        ensure!(
            self.upscaler != Upscaler::Rockstar || self.render_scale == 67,
            "Rockstar upscale is fixed at 67%"
        );
        ensure!(
            self.upscaler != Upscaler::Native || self.render_scale == 100,
            "Native scale is fixed at 100%"
        );
        ensure!(
            self.native_texture_detail.is_none_or(|v| [50, 60, 70, 80, 90, 100].contains(&v)),
            "Unsupported Native texture detail"
        );
        ensure!(
            self.native_fps_cap.as_deref().is_none_or(valid_native_fps_cap),
            "Unsupported Native FPS cap (20ÔÇô1000, auto or uncapped)"
        );
        ensure!(
            self.conversion_threads == 1,
            "The monitored preview requires one conversion worker"
        );
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Prepare,
    Prewarm,
    #[serde(rename = "full-known")]
    FullKnown,
    Update,
    Play,
    Benchmark,
}
impl Action {
    /// Manual Native Play is ordinary user gameplay, not a benchmark,
    /// preparation or update transaction. Never stop it on benchmark
    /// resource thresholds; retain normal game errors and owned Stop.
    pub fn uses_supervised_resource_limits(self) -> bool {
        self != Self::Play
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capability {
    feature: &'static str,
    status: &'static str,
    detail: &'static str,
}
fn capabilities() -> Vec<Capability> {
    [
        (
            "Native rendering",
            "experimental",
            "Direct3D 12 with in-game ray tracing. Hardware testing is in progress.",
        ),
        (
            "Stock temporal upscaling",
            "available",
            "Native 100%, Rockstar 67%, or FSR4 subject to device support.",
        ),
        (
            "Native in-game menu",
            "available",
            "Press F10 in Native for graphics, display, overlay and gameplay settings.",
        ),
        (
            "VISE / Classic native menu",
            "classicOnly",
            "Open Pause ÔåÆ Vodka Reborn in Classic. Native runs without DLL or ASI mods.",
        ),
        (
            "DLSS Super Resolution",
            "notIntegrated",
            "Native SR provider not bundled.",
        ),
        (
            "DLSS 5 Neural Rendering (RTX 50 Series)",
            "notIntegrated",
            "Official Blackwell route requires an authorized SDK/provider and validated hardware. No active Native model.",
        ),
        (
            "Community Neural Rendering (RTX 20/30/40)",
            "notIntegrated",
            "Separate experimental community runtime route; genuine device/API capability and rendering validation pending.",
        ),
        (
            "Adaptive NR",
            "notIntegrated",
            "Adaptive resolution policy checkpointed; an active verified NR provider and real frame counters are required.",
        ),
        (
            "Ray Reconstruction",
            "classicOnly",
            "No native RR integration.",
        ),
        (
            "Path tracing",
            "classicOnly",
            "Upstream title RT is not path tracing.",
        ),
        ("Frame generation / MFG", "notIntegrated", "No stock Native FG/MFG. Future RTX 50 support requires a genuine provider with verified frame capacities."),
        (
            "HDR / ultrawide",
            "notIntegrated",
            "Upstream incomplete; preview is SDR.",
        ),
        (
            "Mods / saves",
            "isolated",
            "No mods loaded; separate saves and settings.",
        ),
    ]
    .into_iter()
    .map(|(feature, status, detail)| Capability {
        feature,
        status,
        detail,
    })
    .collect()
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Package {
    schema_version: u32,
    version: String,
    source_commit: String,
    flavour: String,
    origin: String,
    enginehook_sha256: String,
    rust_version: String,
}
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Owner {
    schema_version: u32,
    source_commit: String,
    enginehook_sha256: String,
    game_dir: PathBuf,
    title_sha256: String,
}
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Prepared {
    schema_version: u32,
    owner: Owner,
    asset_dir: String,
    stamp_sha256: String,
    manifest_bytes: u64,
    store_bytes: u64,
}
#[derive(Debug)]
pub struct Paths {
    pub root: PathBuf,
    pub runtime: PathBuf,
    data: PathBuf,
    cache: PathBuf,
    temp: PathBuf,
    config: PathBuf,
    game: PathBuf,
}
impl Paths {
    fn new(root: &Path, game: &Path) -> Self {
        Self {
            root: root.into(),
            runtime: root.join("runtime"),
            data: root.join("data"),
            cache: root.join("cache"),
            temp: root.join("temp"),
            config: root.join("reborn-enginehook.toml"),
            game: game.into(),
        }
    }
    fn converted(&self) -> PathBuf {
        self.cache.join("enginehook")
    }
    pub fn logs(&self) -> PathBuf {
        self.data.join("logs")
    }
}
fn key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    s.strip_prefix(r"\\?\")
        .unwrap_or(&s)
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}
fn contains(a: &Path, b: &Path) -> bool {
    let (a, b) = (key(a), key(b));
    b == a || b.strip_prefix(&a).is_some_and(|s| s.starts_with('\\'))
}
fn intersects(a: &Path, b: &Path) -> bool {
    contains(a, b) || contains(b, a)
}
fn no_reparse(p: &Path) -> Result<()> {
    match fs::symlink_metadata(p) {
        Ok(m) => {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                ensure!(
                    m.file_attributes() & 0x400 == 0,
                    "Reparse point refused: {}",
                    p.display()
                );
            }
            ensure!(
                !m.file_type().is_symlink(),
                "Symlink refused: {}",
                p.display()
            );
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("Inspect {}", p.display())),
    }
    Ok(())
}
// Parse only an ordinary drive-letter absolute path, independent of platform.
// Never accept UNC, device/verbatim, drive-relative or traversal aliases.
fn workspace_drive_name(path: &str) -> Result<String> {
    let b = path.as_bytes();
    ensure!(b.len() >= 3 && b[0].is_ascii_alphabetic()
        && b[1] == b':' && matches!(b[2], b'\\' | b'/'),
        "Choose an absolute workspace on a fixed local drive");
    let tail = path[3..].trim_end_matches(['\\', '/']);
    ensure!(!tail.is_empty(), "Do not use a drive root itself");
    for part in tail.split(['\\', '/']) {
        ensure!(!part.is_empty() && !matches!(part, "." | "..")
            && !part.ends_with(['.', ' '])
            && !part.chars().any(|ch| ch.is_control() || matches!(ch, ':' | '\'' | '"' | '<' | '>' | '|' | '?' | '*')),
            "Invalid workspace path component");
        // Windows DOS device names remain reserved even with an extension.
        let stem = part.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
        let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
            || ["COM", "LPT"].iter().any(|prefix| stem.strip_prefix(*prefix)
                .is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "┬╣" | "┬▓" | "┬│")));
        ensure!(!device, "Reserved Windows device name in workspace path");
    }
    Ok(format!("{}:\\", b[0].to_ascii_uppercase() as char))
}

fn fixed_local_root(root: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use windows::{Win32::Storage::FileSystem::GetDriveTypeW, core::HSTRING};
        let drive = workspace_drive_name(root.to_str().context("Non-Unicode workspace path")?)?;
        let drive_path = Path::new(&drive);
        let drive_key = key(drive_path);
        ensure!(
            unsafe { GetDriveTypeW(&HSTRING::from(drive.as_str())) } == 3,
            "Native workspace must be on a fixed local drive"
        );
        ensure!(key(&drive_path.canonicalize()?) == drive_key,
            "Workspace drive resolves to another volume");
        for p in root.ancestors().take_while(|p| contains(drive_path, p)) {
            no_reparse(p)?;
            if p.exists() {
                ensure!(p.is_dir(), "Workspace ancestor is not a directory");
                let resolved = p.canonicalize()?;
                ensure!(contains(drive_path, &resolved) && key(&resolved) == key(p),
                    "Workspace resolves outside the selected drive or uses an alias");
                for f in [".git", "CACHEDIR.TAG", ".rustc_info.json"] {
                    ensure!(
                        !p.join(f).exists(),
                        "Workspace must not be inside a checkout or build folder"
                    );
                }
            }
            if key(p) == drive_key { break; }
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = root;
        anyhow::bail!("Native is Windows-only")
    }
}
fn scan_tree(p: &Path) -> Result<u64> {
    no_reparse(p)?;
    if !p.exists() {
        return Ok(0);
    }
    let m = p.metadata()?;
    if m.is_file() {
        return Ok(m.len());
    }
    ensure!(m.is_dir(), "Unexpected workspace file type");
    let mut n = 0u64;
    for e in fs::read_dir(p)? {
        n = n.saturating_add(scan_tree(&e?.path())?);
    }
    Ok(n)
}
/// Validate the whole cache once, retaining the matching converted store's size
/// for estimating a resumed preparation. Non-converted shader/driver files do
/// not count toward the converted-data estimate.
fn scan_cache(cache: &Path) -> Result<u64> {
    no_reparse(cache)?;
    if !cache.exists() {
        return Ok(0);
    }
    ensure!(cache.is_dir(), "Unexpected Native cache path type");
    let converted = cache.join("enginehook");
    let mut stored = 0;
    for entry in fs::read_dir(cache)? {
        let child = entry?.path();
        let size = scan_tree(&child)?;
        if key(&child) == key(&converted) {
            stored = size;
        }
    }
    Ok(stored)
}

// Only the independently pinned paired Classic candidate may be nested
// under the managed Native root. The existing Classic verifier validates
// actual executable/title SHA, immutable copy receipts, ordinary ancestry,
// single-link data/bindings and its exact independently staged copy.
fn paired_classic_overlap(base:&Path,c:&Config,p:&Paths)->Result<Option<(PathBuf,PathBuf)>>{
    let data=&c.paths.data_dir;
    if !data.is_absolute()||!intersects(&p.root,data){return Ok(None)}
    let (variant,_)=candidate_data_pin(p)?;
    let stage=p.root.join("candidate-review").join(&variant.sha256[..16]);
    let expected=stage.join("classic-shared-data");
    if key(data)!=key(&expected){return Ok(None)}
    ensure!(shared_saves::classic_hotkey_identity(base,c)?.is_some(),
        "Independently verified paired Classic candidate profile is required");
    let bindings=crate::bindings::resolve_path(&c.paths.bindings,&c.paths.game_dir,data,base);
    ensure!(key(&data.canonicalize()?)==key(&expected)&&
        c.paths.bindings.is_absolute()&&key(&c.paths.bindings)==key(&bindings)&&
        contains(&stage,&bindings)&&key(&bindings.canonicalize()?)==key(&bindings),
        "Paired Classic candidate data or bindings do not match their exact verified paths");
    // Validate the separate Native copy receipt and paths even before an
    // import: its selected executable need not already be active.
    let mut native=Paths::new(&p.root,&p.game);
    isolate_candidate_data(&mut native)?;
    for q in [&native.data,&native.temp,&native.config,&native.cache,&native.runtime]{
        ensure!(!intersects(data,q)&&!intersects(&bindings,q),
            "Paired Classic candidate overlaps Native writable/runtime/cache files");
    }
    Ok(Some((data.clone(),bindings)))
}
fn check_paths(base: &Path, c: &Config, o: &Options) -> Result<(Paths,u64)> {
    o.validate()?;
    fixed_local_root(&o.root)?;
    ensure!(
        c.paths.game_dir.is_absolute() && c.paths.game_dir.is_dir(),
        "Game folder must be an existing absolute path"
    );
    let canonical = c.paths.game_dir.canonicalize()?;
    // The title/adapter sees an ordinary absolute Windows path. Canonicalize
    // first for collision safety, then strip only the local drive's verbatim
    // prefix. Do not turn UNC/device paths into ordinary arbitrary paths.
    #[cfg(windows)]
    let game = {
        let s = canonical.to_str().context("Non-Unicode title path")?;
        let plain = s.strip_prefix(r"\\?\").unwrap_or(s);
        let bytes = plain.as_bytes();
        ensure!(
            bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && bytes[2] == b'\\',
            "Native title must be on a local drive"
        );
        PathBuf::from(plain)
    };
    #[cfg(not(windows))]
    let game = canonical;
    let mut p = Paths::new(&o.root, &game);
    let protected = [
        game.as_path(),
        base,
        c.paths.larp_exe.parent().unwrap_or(Path::new("")),
        &c.paths.data_dir,
        &c.paths.cache_dir,
        &c.paths.bindings,
        &c.paths.mods_dir,
        &c.paths.shader_replace,
    ];
    let paired=if o.candidate_test{paired_classic_overlap(base,c,&p)?}else{None};
    for (index,q) in protected.into_iter().enumerate().filter(|(_,q)| q.is_absolute()) {
        let resolved = q.canonicalize().unwrap_or_else(|_| q.to_owned());
        // Slots only, not a generic exception for the matching pathname:
        // game, launcher, Classic exe parent/cache/mods/shaders stay protected
        // even when a malformed config aliases them to this exact path.
        if let Some((data,bindings))=paired.as_ref(){
            let allowed=match index{3=>Some(data),5=>Some(bindings),_=>None};
            if allowed.is_some_and(|allowed|key(q)==key(allowed)&&key(&resolved)==key(allowed)){continue}
        }
        ensure!(
            !intersects(&p.root, q) && !intersects(&p.root, &resolved),
            "Native path overlaps Classic/game: {}",
            q.display()
        );
    }
    for dir in [&p.runtime, &p.data, &p.temp] {
        scan_tree(dir)?;
    }
    let stored=scan_cache(&p.cache)?;
    for name in [OWNER, READY, "reborn-enginehook.toml"] {
        no_reparse(&p.root.join(name))?;
    }
    if o.candidate_test{
        isolate_candidate_data(&mut p)?;
    }
    Ok((p,stored))
}
fn sha(p: &Path) -> Result<String> {
    no_reparse(p)?;
    let mut f = fs::File::open(p).with_context(|| format!("Read {}", p.display()))?;
    let mut h = Sha256::new();
    let mut b = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut b)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T> {
    no_reparse(p)?;
    ensure!(p.metadata()?.len() <= 65536, "Oversized receipt");
    serde_json::from_slice(&fs::read(p)?)
        .with_context(|| format!("Invalid receipt {}", p.display()))
}
fn write_json<T: Serialize>(p: &Path, obj: &T) -> Result<()> {
    no_reparse(p)?;
    crate::settings::atomic_write(p, &serde_json::to_vec_pretty(obj)?)
}

fn check_title(p: &Paths) -> Result<()> {
    let exe = p.game.join(GAME_EXE);
    ensure!(
        exe.metadata()?.len() == 120181760 && sha(&exe)? == SHA,
        "Native needs the supported game 1.0.2.1 executable"
    );
    ensure!(
        p.game
            .join("data/ttdb/graphics/ttdb_graphics.ttpf")
            .metadata()?
            .len()
            == 34411776,
        "Required graphics title file missing or wrong length"
    );
    for name in [
        "anim.rpf",
        "appdata0.rpf",
        "audio.rpf",
        "common.rpf",
        "data.rpf",
        "levels.rpf",
        "movies.rpf",
        "navmeshes.rpf",
        "packs.rpf",
        "script.rpf",
        "shaders.rpf",
        "textures.rpf",
    ] {
        let file = p.game.join(name);
        let mut b = [0u8; 4];
        fs::File::open(&file)
            .with_context(|| format!("Required archive {}", file.display()))?
            .read_exact(&mut b)?;
        ensure!(&b == b"9FPR", "Archive has invalid header: {name}");
    }
    Ok(())
}
fn check_package(p: &Paths) -> Result<Package> {
    let pkg: Package = read_json(&p.runtime.join(PACKAGE))
        .context("Pinned NVIDIA package is not staged in the Native runtime folder")?;
    ensure!(
        pkg.schema_version == 1
            && pkg.version == VERSION
            && pkg.source_commit == PIN
            && pkg.flavour == "nvidia"
            && pkg.origin == "pinned-source-build"
            && pkg.rust_version == "1.100.1",
        "Native package receipt does not match reviewed source"
    );
    ensure!(
        stock_host_matches(&pkg.enginehook_sha256, &sha(&p.runtime.join("enginehook.exe"))?),
        "Native executable does not match the exact reviewed stock host"
    );
    for (name, h) in VENDORS {
        ensure!(
            sha(&p.runtime.join(name))? == *h,
            "Vendor file hash mismatch: {name}"
        );
    }
    for &(lic, digest) in BASE_NOTICES {
        ensure!(sha(&p.runtime.join(lic))? == digest, "Native license/notice mismatch: {lic}");
    }
    // The stock preview may not silently gain a proxy, ASI, unlocker, or extra
    // loadable DLL. Future renderer packages require an explicit new contract.
    for dir in [&p.runtime, &p.runtime.join("D3D12")] {
        for e in fs::read_dir(dir)? {
            let file = e?.path();
            let ext = file
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ["dll", "asi", "exe"].contains(&ext.as_str()) {
                let rel = file
                    .strip_prefix(&p.runtime)?
                    .to_string_lossy()
                    .replace('\\', "/");
                ensure!(
                    rel.eq_ignore_ascii_case("enginehook.exe")
                        || VENDORS.iter().any(|(n, _)| rel.eq_ignore_ascii_case(n)),
                    "Unexpected runtime executable/DLL in stock package: {rel}"
                );
            }
        }
    }
    Ok(pkg)
}
fn owner(p: &Paths, pkg: &Package) -> Owner {
    Owner {
        schema_version: 1,
        source_commit: pkg.source_commit.clone(),
        enginehook_sha256: pkg.enginehook_sha256.clone(),
        game_dir: p.game.clone(),
        title_sha256: SHA.into(),
    }
}
fn existing_owner(p: &Paths, own: &Owner) -> Result<bool> {
    let file = p.root.join(OWNER);
    if file.exists() {
        ensure!(
            read_json::<Owner>(&file)? == *own,
            "Workspace belongs to a different package or title. Keep that checkpoint and choose a new workspace."
        );
        return Ok(true);
    }
    for d in [&p.data, &p.cache, &p.temp] {
        ensure!(
            !d.exists() || fs::read_dir(d)?.next().is_none(),
            "Existing Native data has no matching Reborn owner receipt: {}",
            d.display()
        );
    }
    ensure!(
        !p.root.join(READY).exists(),
        "Preparation receipt has no owner"
    );
    Ok(false)
}
fn asset_dir(s: &str) -> bool {
    s == "assets"
        || s.strip_prefix("assets-")
            .is_some_and(|x| x.len() == 16 && x.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn valid_stamp(s: &str) -> bool {
    let mut l = s.lines();
    l.next() == Some(STAMP_VERSION)
        && l.next().is_some_and(|i| i == format!("image {BLAKE}"))
        && l.any(|t| t.starts_with("store "))
}
fn stamp_info(p: &Paths, name: &str, own: &Owner) -> Result<Prepared> {
    ensure!(asset_dir(name), "Unexpected asset store name");
    let d = p.converted().join(name);
    let stamp = d.join("complete.stamp");
    no_reparse(&d)?;
    no_reparse(&stamp)?;
    ensure!(
        stamp.metadata()?.len() <= 4 * 1024 * 1024 && valid_stamp(&fs::read_to_string(&stamp)?),
        "Asset stamp does not match title/converter"
    );
    let manifest = d.join("store.manifest");
    no_reparse(&manifest)?;
    let meta = manifest.metadata()?;
    let mut header = [0u8; 64];
    fs::File::open(&manifest)?.read_exact(&mut header)?;
    // Documented EngineHook 3.2 table header: count, expected data length,
    // generation. Check basic final-store structure; EngineHook itself checks
    // the full record checksum and every store identity, never bypassed.
    let (generation, length) = final_manifest(&header, meta.len())?;
    let data = d.join(if generation == 0 {
        "store.data".into()
    } else {
        format!("store-{generation}.data")
    });
    no_reparse(&data)?;
    let data = data.metadata()?;
    ensure!(
        data.is_file() && data.len() == length,
        "Asset store incomplete or mismatched generation"
    );
    Ok(Prepared {
        schema_version: 1,
        owner: own.clone(),
        asset_dir: name.into(),
        stamp_sha256: sha(&stamp)?,
        manifest_bytes: meta.len(),
        store_bytes: data.len(),
    })
}

fn final_manifest(header: &[u8; 64], manifest_bytes: u64) -> Result<(u64, u64)> {
    let u32_at = |n: usize| u32::from_le_bytes(header[n..n + 4].try_into().unwrap());
    let u64_at = |n: usize| u64::from_le_bytes(header[n..n + 8].try_into().unwrap());
    ensure!(
        &header[..8] == b"EHASSETM" && u32_at(8) == 1 && u32_at(12) & 1 != 0,
        "Not a final Native asset manifest"
    );
    let count = u64_at(16);
    ensure!(
        count > 0 && count.checked_mul(56).and_then(|n| n.checked_add(64)) == Some(manifest_bytes),
        "Invalid asset manifest record count"
    );
    let length = u64_at(24);
    ensure!(length > 0, "Empty asset data");
    Ok((u64_at(48), length))
}

fn prepared(p: &Paths, own: &Owner) -> bool {
    let Ok(r) = read_json::<Prepared>(&p.root.join(READY)) else {
        return false;
    };
    r.schema_version == 1
        && r.owner == *own
        && stamp_info(p, &r.asset_dir, own).is_ok_and(|x| x == r)
}
fn completed_prepared_record(p: &Paths, own: &Owner) -> Result<Prepared> {
    let mut records = Vec::new();
    for e in fs::read_dir(p.converted())? {
        let e = e?;
        if let Some(name) = e.file_name().to_str()
            && asset_dir(name)
            && let Ok(stamp) = stamp_info(p, name, own)
        {
            records.push(stamp);
        }
    }
    ensure!(
        records.len() == 1,
        "No unique completed Native asset store. Partial conversion retained."
    );
    Ok(records.pop().expect("one checked completed store"))
}
fn mark_prepared(p: &Paths, own: &Owner) -> Result<()> {
    write_json(&p.root.join(READY), &completed_prepared_record(p,own)?)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pressure {
    pub total_ram: u64,
    pub free_ram: u64,
    pub free_commit: u64,
    pub free_disk: u64,
}
pub fn pressure(root: &Path) -> Result<Pressure> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::{
            Win32::{
                Storage::FileSystem::GetDiskFreeSpaceExW,
                System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            },
            core::PCWSTR,
        };
        let mut m = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        unsafe {
            GlobalMemoryStatusEx(&mut m)?;
        }
        let there = root
            .ancestors()
            .find(|p| p.is_dir())
            .context("No workspace ancestor")?;
        let wide: Vec<u16> = there.as_os_str().encode_wide().chain([0]).collect();
        let mut f = 0;
        unsafe {
            GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut f), None, None)?;
        }
        Ok(Pressure {
            total_ram: m.ullTotalPhys,
            free_ram: m.ullAvailPhys,
            free_commit: m.ullAvailPageFile,
            free_disk: f,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = root;
        anyhow::bail!("Windows only")
    }
}
impl Pressure {
    /// Managed data-only verification has the same hard emergency reserve
    /// as its bounded supervised child, not a conversion/warm admission.
    /// The caller must derive verify_only_update from the *actual compatible
    /// compiled managed release or Migration*, never a request flag.
    fn blockers_for_plan(self,o:&Options,remaining:u64,action:Action,verify_only_update:bool)->Vec<String>{
        if action==Action::Update&&verify_only_update{
            // No 32-GiB hardware recommendation opt-in or 6/8-GiB
            // preparation startup floor for a verified read-only update.
            // Keep the actual existing live memory/commit/disk emergency
            // guard. Migration::stage separately verifies exact package
            // copy/unpack reserve and all immutable owner/data receipts.
            self.stop_reason().into_iter().map(str::to_owned).collect()
        }else{self.blockers_for(o,remaining,action)}
    }
    fn blockers_for(self, o: &Options, remaining: u64, action: Action) -> Vec<String> {
        if action.uses_supervised_resource_limits() {
            self.blockers(o, remaining)
        } else {
            // Prepared-data/ownership checks and real atomic-write errors
            // still apply. The conversion reserve is advisory in gameplay.
            Vec::new()
        }
    }
    fn blockers(self, o: &Options, remaining: u64) -> Vec<String> {
        let mut b = Vec::new();
        if self.total_ram < 30 * GIB && !o.allow_low_memory_smoke {
            b.push("Native recommends 32 GB system RAM; explicit monitored low-memory opt-in required.".into());
        }
        if self.free_ram < 6 * GIB {
            b.push("Need at least 6 GiB free physical RAM before starting.".into());
        }
        if self.free_commit < 8 * GIB {
            b.push("Need at least 8 GiB available commit before starting.".into());
        }
        if self.free_disk < remaining.saturating_add(RESERVE) {
            b.push(format!(
                "Need about {} GiB conversion space plus a 30 GiB workspace reserve.",
                remaining.div_ceil(GIB)
            ));
        }
        b
    }
    pub fn stop_reason(self) -> Option<&'static str> {
        if self.free_disk < RESERVE {
            Some("Free Native workspace reserve fell below 30 GiB")
        } else if self.free_ram < 5 * GIB / 2 {
            Some("Free physical RAM fell below 2.5 GiB")
        } else if self.free_commit < 4 * GIB {
            Some("Available system commit fell below 4 GiB")
        } else {
            None
        }
    }
}
/// The Native player settings are authoritative after the first run. These are
/// the stock 3.2 defaults for absent keys, and the real effective upscale
/// ratio rather than a stale saved FSR percentage in Native/Rockstar modes.
/// Unknown or out-of-launcher choices are shown, never silently replaced.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservedSettings {
    resolution: String,
    upscaler: String,
    render_scale: Option<u8>,
    raw_render_scale: String,
    fsr4_model: String,
    // Never expose an arbitrary private path to the launcher frontend.
    // Native stock/candidate measurements must select the shipped DLLs.
    #[serde(skip)]
    external_fidelityfx_dir: bool,
    fps_cap: String,
    present_mode: String,
    texture_detail: String,
    conversion_threads: String,
    hdr: String,
    launcher_representable: bool,
}

fn setting_body(raw: &str) -> &str {
    let mut quoted = false;
    for (i, ch) in raw.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            '#' if !quoted => return &raw[..i],
            _ => {}
        }
    }
    raw
}
fn parse_settings(text: &str) -> Result<BTreeMap<&str, &str>> {
    let mut map = BTreeMap::new();
    for raw in text.trim_start_matches('\u{feff}').lines() {
        let body = setting_body(raw).trim();
        if body.is_empty() {
            continue;
        }
        let (key, value) = body
            .split_once('=')
            .context("Malformed Native settings; not overwritten")?;
        let key = key.trim();
        ensure!(!key.is_empty(), "Empty Native settings key");
        ensure!(
            map.insert(key, value.trim()).is_none(),
            "Repeated Native setting {key}; not overwritten"
        );
    }
    Ok(map)
}
fn percent(s: &str) -> Option<u8> {
    s.trim_end_matches('%').trim().parse().ok()
}
fn valid_saved_scale(s: &str) -> bool {
    percent(s).is_some_and(|n| [50, 59, 67, 77, 100].contains(&n))
}
/// The reviewed EngineHook resolver trims the configured value and uses the
/// executable's directory only when it is empty. Accept absent/empty or a
/// properly quoted empty/whitespace value, never any external/relative path.
fn stock_fidelityfx_dir(raw: &str) -> bool {
    raw.is_empty()
        || raw
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .is_some_and(|v| v.trim().is_empty())
}

impl ObservedSettings {
    fn parse(text: &str) -> Result<Self> {
        let map = parse_settings(text)?;
        let value = |key: &str, fallback: &str| {
            map.get(key)
                .map(|s| (*s).to_owned())
                .unwrap_or_else(|| fallback.to_owned())
        };
        let resolution = value("internal_resolution", "1440p");
        let upscaler = match value("upscaler", "native").as_str() {
            "fsr" => "fsr4".to_owned(),
            raw => raw.to_owned(),
        };
        let raw_render_scale = value("render_scale", "67");
        let render_scale = match upscaler.as_str() {
            "native" => Some(100),
            "rockstar" => Some(67),
            "fsr4" if valid_saved_scale(&raw_render_scale) => percent(&raw_render_scale),
            _ => None,
        };
        let present_mode = value("present", "tearing");
        let fps_cap = value("fps_cap", "60");
        let external_fidelityfx_dir = !stock_fidelityfx_dir(&value("fsr4_dll_dir", ""));
        let launcher_representable = matches!(resolution.as_str(), "1080p" | "1440p" | "2160p")
            && valid_saved_scale(&raw_render_scale)
            && render_scale.is_some()
            && matches!(present_mode.as_str(), "tearing" | "vsync")
            && valid_native_fps_cap(&fps_cap)
            && !external_fidelityfx_dir;
        Ok(Self {
            resolution,
            upscaler,
            render_scale,
            raw_render_scale,
            fsr4_model: value("fsr4_model", "auto"),
            external_fidelityfx_dir,
            fps_cap,
            present_mode,
            texture_detail: value("texture_detail", "100"),
            conversion_threads: value("conversion_threads", "auto"),
            hdr: value("hdr", "off"),
            launcher_representable,
        })
    }

    fn require_stock_safe(&self) -> Result<()> {
        ensure!(
            !self.external_fidelityfx_dir,
            "External Native FidelityFX DLL directory is preserved but not allowed in the verified stock/candidate runtime. Clear fsr4_dll_dir explicitly or select a separately verified external runtime."
        );
        // 4K/5K are real F10 stock choices even though the launcher's
        // constrained preview picker cannot show them. Preserve them.
        ensure!(
            matches!(
                self.resolution.as_str(),
                "1080p" | "1440p" | "2160p" | "2880p"
            ),
            "Unknown Native F10 resolution; preserved. Explicitly select a supported value to apply."
        );
        ensure!(
            matches!(self.upscaler.as_str(), "native" | "rockstar" | "fsr4")
                && valid_saved_scale(&self.raw_render_scale),
            "Unknown Native F10 upscaler/scale; preserved. Explicitly select a supported value to apply."
        );
        ensure!(
            self.conversion_threads.parse::<u8>().ok() == Some(1),
            "Native F10 conversion workers are not 1; preserved. Explicitly apply one worker for the monitored preview."
        );
        ensure!(
            self.hdr == "off",
            "Native HDR setting preserved; explicitly apply SDR for this stock preview."
        );
        ensure!(
            matches!(self.fsr4_model.as_str(), "auto" | "int8" | "int8-lite"),
            "Unknown Native F10 FSR model; preserved. Correct it in Native settings."
        );
        ensure!(valid_native_fps_cap(&self.fps_cap),
            "Unknown Native FPS cap; preserved. Correct it in Native settings.");
        ensure!(matches!(self.present_mode.as_str(), "tearing" | "vsync"),
            "Unknown Native present mode; preserved. Correct it in Native settings.");
        ensure!(
            self.texture_detail
                .parse::<u8>()
                .ok()
                .is_some_and(|n| [50, 60, 70, 80, 90, 100].contains(&n)),
            "Unknown Native texture detail; preserved. Correct it in Native settings."
        );
        Ok(())
    }
}
// Read-only hotkey scope. Reuse the same title, package, workspace owner and
// selected-variant verification as Play; never prepare or alter files here.
// The binding directory is explicit because private Play copies the verified
// baseline bindings into its fresh run but keeps its own hotkey sidecar apart.
#[derive(Clone,Debug)]
pub(crate) struct PrivateHotkeyScope {
    pub(crate) route:&'static str,
    pub(crate) wrapper_sha:&'static str,
    pub(crate) guard_sha:&'static str,
}
pub(crate) fn classic_candidate_hotkey_identity(base:&Path,c:&Config)->Result<Option<String>>{
    shared_saves::classic_hotkey_identity(base,c)
}
pub(crate) fn hotkey_target(base:&Path,c:&Config,o:&Options)->Result<(PathBuf,PathBuf,Option<String>,PathBuf,Option<PrivateHotkeyScope>)>{
    #[cfg(all(windows,feature="native-menu-private-review"))]
    { private_menu_review::hotkey_target(base,c,o) }
    #[cfg(not(all(windows,feature="native-menu-private-review")))]
    {
        let (p,_)=check_paths(base,c,o)?;
        check_title(&p)?;
        let package=check_package(&p)?;
        let own=owner(&p,&package);
        ensure!(existing_owner(&p,&own)?&&p.data.is_dir(),"Native workspace is not prepared by Reborn");
        let selected=selected_native_runtime(&p,&own,prepared(&p,&own),o.candidate_test)?;
        Ok((p.data.join("enginehook-settings.ini"),selected.path.join("enginehook.exe"),read_settings_file(&p)?,p.data.clone(),None))
    }
}
#[cfg(not(all(windows,feature="native-menu-private-review")))]
pub(crate) fn product_hotkey_scope(base:&Path,c:&Config,o:&Options)
    ->Result<Option<crate::hotkeys_io::ProductHotkeyScope>>{
    let mut effective=o.clone();
    if effective.product_graphics.is_none()&&effective.native_provider_transition.is_none(){
        let (p,_)=check_paths(base,c,o)?;
        if let Some(saved)=read_settings_file(&p)?{
            if let Some(q)=product_graphics::configured_owned_quality(&p,&saved){
                effective.product_graphics=Some(product_graphics::saved_off_request(q, product_graphics::configured_owned_resolution(&saved).context("Saved product resolution missing")?));
            }
        }
    }
    if effective.product_graphics.is_none(){return Ok(None);}
    let t=checked(base,c,&effective)?;
    let candidate=t.product_candidate.context("Verified product hotkey scope missing")?;
    let copy=if effective.candidate_test{Some(candidate_data_pin(&t.p)?.1.copy_plan_sha256.to_string())}else{None};
    candidate.hotkey_scope(copy).map(Some)
}
/// Read only the actual profile used by the current marked Native runtime's
/// genuine accepted achievement report. No arbitrary path or Classic fallback.
pub(crate) fn native_trophies(base:&Path,c:&Config,root:PathBuf,candidate_test:bool)->Result<crate::trophies::Trophies>{
    #[cfg(all(windows,feature="native-menu-private-review"))]
    {let _=(base,c,root,candidate_test);return Ok(crate::trophies::Trophies::waiting_native());}
    #[cfg(not(all(windows,feature="native-menu-private-review")))]
    {
        let o=Options{root,candidate_test,..Options::default()};
        let (p,_)=check_paths(base,c,&o)?;check_title(&p)?;
        let package=check_package(&p)?;let own=owner(&p,&package);
        if !existing_owner(&p,&own)?||!prepared(&p,&own){return Ok(crate::trophies::Trophies::waiting_native())}
        let selected=selected_native_runtime(&p,&own,true,candidate_test)?;
        let Some(variant)=selected.variant.filter(|v|v.managed.is_some())else{return Ok(crate::trophies::Trophies::waiting_native())};
        let marker=variant.build_marker;
        let Some(build)=marker.strip_prefix("REBORN-NATIVE-BUILD-ID:")
            .or_else(||marker.strip_prefix("REBORN-NATIVE-LOWMEM-BUILD-ID:"))
            .and_then(|v|v.strip_suffix(';')) else{return Ok(crate::trophies::Trophies::waiting_native())};
        ensure!(!build.is_empty()&&build.len()<=64&&build.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.".contains(&b)),"Invalid Native trophy build identity");
        let native_title=p.data.join("saves").join("7952987A");
        let shared=shared_saves::Scope::plan(&p,&own,&selected,c,&o)?;
        let read_scope=|profile:PathBuf,kind:&'static str|->Result<crate::trophies::Trophies>{
        for ancestor in native_title.ancestors().chain(profile.ancestors()){no_reparse(ancestor)?;}
        if !profile.is_dir()||!native_title.is_dir(){return Ok(crate::trophies::Trophies::waiting_native())}
        let canonical=profile.canonicalize()?;
        let canonical=canonical.to_str().context("Non-Unicode trophy scope")?.to_lowercase();
        let digest=format!("{:x}",Sha256::digest(canonical.as_bytes()));
        let proof=native_title.join(format!("reborn-native-trophy-scope-{digest}-{build}.v1"));
        no_reparse(&proof)?;
        if !proof.try_exists()?{return Ok(crate::trophies::Trophies::waiting_native())}
        let proof_meta=fs::symlink_metadata(&proof)?;
        ensure!(proof_meta.is_file()&&proof_meta.len()<=1024,"Invalid Native trophy scope receipt");
        candidate_single_link_files(&proof)?;
        let expected=format!("REBORN-NATIVE-TROPHY-SCOPE-V1\nkind={kind}\nscope_sha256={digest}\ntitle=7952987A\ntitle_image={BLAKE}\nbuild_id={marker}\nreport_observed=1\n");
        let mut actual=Vec::new();fs::File::open(&proof)?.take(1025).read_to_end(&mut actual)?;
        ensure!(actual.as_slice()==expected.as_bytes(),"Native trophy origin receipt does not match the current verified runtime/profile");
        let file=profile.join("achievements.json");no_reparse(&file)?;
        let m=fs::symlink_metadata(&file).context("Verified Native trophy file is missing")?;
        ensure!(m.is_file()&&m.len()<=1<<20,"Invalid recorded Native trophy file");
        candidate_single_link_files(&file)?;
        crate::trophies::list_native_verified(&file,kind)
        };
        if let Some(scope)=shared.as_ref(){
            Ok(scope.with_trophy_parent(&p,&selected,|profile|read_scope(profile,"shared"))?
                .unwrap_or_else(crate::trophies::Trophies::waiting_native))
        }else{read_scope(native_title.clone(),"native")}
    }
}
fn read_settings_file(p: &Paths) -> Result<Option<String>> {
    let ini = p.data.join("enginehook-settings.ini");
    no_reparse(&ini)?;
    match ini.metadata() {
        Ok(m) => {
            ensure!(
                m.is_file() && m.len() <= 1024 * 1024,
                "Unexpected Native settings file; not overwritten"
            );
            Ok(Some(fs::read_to_string(&ini)?))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
/// None means leave the existing file byte-for-byte unchanged. The launcher
/// is not the owner of F10 changes. An explicit apply is a one-operation
/// consent and should not persist across launches.
fn desired_settings(old: Option<&str>, o: &Options) -> Result<Option<String>> {
    if let Some(old) = old
        && !o.apply_settings
    {
        ObservedSettings::parse(old)?.require_stock_safe()?;
        return Ok(None);
    }
    let new = update_settings(old.unwrap_or(""), o)?;
    ObservedSettings::parse(&new)?.require_stock_safe()?;
    Ok((old != Some(new.as_str())).then_some(new))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum NativeProductProbeScope { Production, Candidate }

fn inspected_product_scope(prepared:bool, managed:bool, candidate_requested:bool, candidate_scope:bool)
    ->Option<NativeProductProbeScope>{
    if !prepared||!managed||candidate_requested!=candidate_scope{return None;}
    Some(if candidate_requested{NativeProductProbeScope::Candidate}else{NativeProductProbeScope::Production})
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    root: PathBuf,
    package_version: Option<String>,
    package_commit: Option<String>,
    package_verified: bool,
    prepared: bool,
    can_prepare: bool,
    can_play: bool,
    // Independent exact current managed update/import admission. Warm
    // updates retain can_prepare-like thresholds; verify-only does not.
    can_update: bool,
    blockers: Vec<String>,
    warnings: Vec<String>,
    required_conversion_bytes: u64,
    free_disk_bytes: Option<u64>,
    system_ram_bytes: Option<u64>,
    free_ram_bytes: Option<u64>,
    free_commit_bytes: Option<u64>,
    gpu_name: Option<String>,
    vram_bytes: Option<u64>,
    capabilities: Vec<Capability>,
    observed_settings: Option<ObservedSettings>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    native_config_fields: Vec<NativeConfigField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    native_title_aggregate: Option<native_title_aggregate::View>,
    #[serde(skip_serializing_if = "Option::is_none")]
    native_settings_scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    native_settings_revision: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    native_product_graphics_profiles: Vec<ProductGraphicsProfile>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    native_product_probe_profiles: Vec<ProductGraphicsProfile>,
    // Explicit inspected ordinary/candidate scope, not GPU approval.
    #[serde(skip_serializing_if = "Option::is_none")]
    native_product_probe_scope: Option<NativeProductProbeScope>,
    #[serde(skip_serializing_if = "not_private_menu_review")]
    native_candidate_test_scope:bool,
    #[serde(skip_serializing_if = "not_private_menu_review")]
    native_candidate_test_available:bool,
    #[serde(skip_serializing_if = "not_private_menu_review")]
    native_shared_save_available:bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    native_shared_save_conflict:Option<shared_saves::ConflictInspection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    native_shared_save_conflict_error:Option<String>,
    /// The saved exact owned alias/profile, not runtime admission.
    #[serde(skip_serializing_if = "Option::is_none")]
    native_product_configured_quality: Option<ProductQuality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    native_restart_quality:Option<restart_quality::View>,
    #[serde(skip_serializing_if = "Option::is_none")]
    native_restart_quality_error:Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    native_product_provider: Option<product_provider::LocalProviderStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    native_product_extended_provider:Option<product_provider::LocalProviderStatus>,
    native_full_known_available: bool,
    native_update_available: bool,
    native_rollback_available: bool,
    #[serde(skip_serializing_if = "not_private_menu_review")]
    private_menu_review: bool,
    #[serde(skip_serializing_if = "not_private_menu_review")]
    private_fsr_fg_review_available: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    private_fsr_fg_quality_profiles: Vec<PrivateFgGraphics>,
}
fn not_private_menu_review(value: &bool) -> bool { !*value }
/// A source identity can produce different release profiles; never select
/// low-memory/LTO alternatives using the source commit alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum NativeBuildProfile {
    Release,
    ReleaseLowmem,
}
impl NativeBuildProfile {
    fn key(self)->&'static str {
        match self {Self::Release=>"release", Self::ReleaseLowmem=>"release-lowmem"}
    }
}
/// Only genuine end-to-end independently reviewed runtime + gameplay proofs
/// may add a compiled pin. Personal/local build receipts cannot add entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ApprovedNativeVariant {
    activation_scheme:variant_revision::Scheme,
    commit: &'static str,
    source_tree: &'static str,
    sha256: &'static str,
    native_profile: NativeBuildProfile,
    build_marker: &'static str,
    build_receipt_sha256: &'static str,
    package_receipt_sha256: &'static str,
    vendor_manifest_sha256: &'static str,
    vendor_files: &'static [(&'static str,&'static str)],
    heap_headroom: bool,
    dropped_headroom: bool,
    ram_scratch: bool,
    managed: Option<native_update::ManagedRelease>,
    managed_latest: bool,
}
// No profile is approved by this source-only review.
const APPROVED_NATIVE_VARIANTS: &[ApprovedNativeVariant] = &[
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",sha256:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:64b53a15a639-20270101064929;",
        build_receipt_sha256:"617b907ea6bfc1dbd93ec92de85515d368283de51090670ae14383e71295e3fc",package_receipt_sha256:"15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7",vendor_manifest_sha256:"74d7e6e4e0c788edc99ac905a41b219aec8e87e6db5981c93fdeb4c6e5b72d93",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","0101feb8c351a2fca8b7518a849511a3b6709a5afead887351567450bc5d388d"),("native-product-capability.exe","f68cc14760b3c118c033fba3daa1bc66fe6bf17e84a6ece1b00d1cd16e0016dc"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.0",archive_sha256:"3950e048a14ce9461a04a2253dc353bebc366b55718c8d39b65571cf1a6c59a1",archive_bytes:11689003,stock_sha256:"0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:false,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",sha256:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:64b53a15a639-20270101064929;",
        build_receipt_sha256:"47a8b387c33935f8e132131e9043834ea7a2627cf6071f87a86f9f38f13fc2d7",package_receipt_sha256:"f4f207978c5d79651d5ec73705dcc80440c63d8368b0fdfef8a0db32970af506",vendor_manifest_sha256:"74d7e6e4e0c788edc99ac905a41b219aec8e87e6db5981c93fdeb4c6e5b72d93",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","0101feb8c351a2fca8b7518a849511a3b6709a5afead887351567450bc5d388d"),("native-product-capability.exe","f68cc14760b3c118c033fba3daa1bc66fe6bf17e84a6ece1b00d1cd16e0016dc"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.0",archive_sha256:"143fb0a17b2e649bf44e4f1f1b94a3e2726d399c6d490b682c7a2c6d9163f0a3",archive_bytes:11689362,stock_sha256:"c4781b74ba03edf65ead8604f05da1f1a02fc609587193ad04eada744e76f343",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:false,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",sha256:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:64b53a15a639-20270101064929;",
        build_receipt_sha256:"617b907ea6bfc1dbd93ec92de85515d368283de51090670ae14383e71295e3fc",package_receipt_sha256:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",vendor_manifest_sha256:"48b3175c8f2787ebc7329cee8d13aec1449dfe6e2443bdaa202a1eae7d927102",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e"),("native-product-capability.exe","0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.2",archive_sha256:"97b06023125b8ecf554d0a86e183c828916381deca5f890e4526305020c6d957",archive_bytes:12057257,stock_sha256:"0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:false,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",sha256:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:64b53a15a639-20270101064929;",
        build_receipt_sha256:"47a8b387c33935f8e132131e9043834ea7a2627cf6071f87a86f9f38f13fc2d7",package_receipt_sha256:"44fbd440744f0c41dd00a598c957f0a29e3c43995dd3e9d3a52ca74459012d30",vendor_manifest_sha256:"48b3175c8f2787ebc7329cee8d13aec1449dfe6e2443bdaa202a1eae7d927102",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e"),("native-product-capability.exe","0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.2",archive_sha256:"f70f08c7da104aaff5b4328d25d839bf13820ec8f4f48bc9f5cf442ee149c7cd",archive_bytes:12057605,stock_sha256:"c4781b74ba03edf65ead8604f05da1f1a02fc609587193ad04eada744e76f343",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:false,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"ebb480437154af57d11ab709cf7ec220810f25f3",source_tree:"714cd22a448583036b651d1c7fd59f74fd04f1fc",sha256:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:ebb480437154-20270101192719;",
        build_receipt_sha256:"41546729028dc8dd204951c6e929e3d623accde5025a45f852e7655da802b06d",package_receipt_sha256:"15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7",vendor_manifest_sha256:"74d7e6e4e0c788edc99ac905a41b219aec8e87e6db5981c93fdeb4c6e5b72d93",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","0101feb8c351a2fca8b7518a849511a3b6709a5afead887351567450bc5d388d"),("native-product-capability.exe","f68cc14760b3c118c033fba3daa1bc66fe6bf17e84a6ece1b00d1cd16e0016dc"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.0",archive_sha256:"3950e048a14ce9461a04a2253dc353bebc366b55718c8d39b65571cf1a6c59a1",archive_bytes:11689003,stock_sha256:"0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:false,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"ebb480437154af57d11ab709cf7ec220810f25f3",source_tree:"714cd22a448583036b651d1c7fd59f74fd04f1fc",sha256:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:ebb480437154-20270101192719;",
        build_receipt_sha256:"47a8b387c33935f8e132131e9043834ea7a2627cf6071f87a86f9f38f13fc2d7",package_receipt_sha256:"f4f207978c5d79651d5ec73705dcc80440c63d8368b0fdfef8a0db32970af506",vendor_manifest_sha256:"74d7e6e4e0c788edc99ac905a41b219aec8e87e6db5981c93fdeb4c6e5b72d93",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","0101feb8c351a2fca8b7518a849511a3b6709a5afead887351567450bc5d388d"),("native-product-capability.exe","f68cc14760b3c118c033fba3daa1bc66fe6bf17e84a6ece1b00d1cd16e0016dc"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.0",archive_sha256:"143fb0a17b2e649bf44e4f1f1b94a3e2726d399c6d490b682c7a2c6d9163f0a3",archive_bytes:11689362,stock_sha256:"c4781b74ba03edf65ead8604f05da1f1a02fc609587193ad04eada744e76f343",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:false,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"ebb480437154af57d11ab709cf7ec220810f25f3",source_tree:"714cd22a448583036b651d1c7fd59f74fd04f1fc",sha256:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:ebb480437154-20270101192719;",
        build_receipt_sha256:"41546729028dc8dd204951c6e929e3d623accde5025a45f852e7655da802b06d",package_receipt_sha256:"0b666ca3552ae068c59a1cf6db4e05cbcaeb287a512fb70b28a0096927e00879",vendor_manifest_sha256:"48b3175c8f2787ebc7329cee8d13aec1449dfe6e2443bdaa202a1eae7d927102",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e"),("native-product-capability.exe","0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.3",archive_sha256:"6c909349a406e2570db0fdb9802ee17b37c29949e10912975f5b375df05d2e01",archive_bytes:12058174,stock_sha256:"0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:true,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"ebb480437154af57d11ab709cf7ec220810f25f3",source_tree:"714cd22a448583036b651d1c7fd59f74fd04f1fc",sha256:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:ebb480437154-20270101192719;",
        build_receipt_sha256:"617b907ea6bfc1dbd93ec92de85515d368283de51090670ae14383e71295e3fc",package_receipt_sha256:"15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7",vendor_manifest_sha256:"74d7e6e4e0c788edc99ac905a41b219aec8e87e6db5981c93fdeb4c6e5b72d93",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","0101feb8c351a2fca8b7518a849511a3b6709a5afead887351567450bc5d388d"),("native-product-capability.exe","f68cc14760b3c118c033fba3daa1bc66fe6bf17e84a6ece1b00d1cd16e0016dc"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.0",archive_sha256:"3950e048a14ce9461a04a2253dc353bebc366b55718c8d39b65571cf1a6c59a1",archive_bytes:11689003,stock_sha256:"0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:false,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"ebb480437154af57d11ab709cf7ec220810f25f3",source_tree:"714cd22a448583036b651d1c7fd59f74fd04f1fc",sha256:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:ebb480437154-20270101192719;",
        build_receipt_sha256:"41546729028dc8dd204951c6e929e3d623accde5025a45f852e7655da802b06d",package_receipt_sha256:"f4f207978c5d79651d5ec73705dcc80440c63d8368b0fdfef8a0db32970af506",vendor_manifest_sha256:"74d7e6e4e0c788edc99ac905a41b219aec8e87e6db5981c93fdeb4c6e5b72d93",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","0101feb8c351a2fca8b7518a849511a3b6709a5afead887351567450bc5d388d"),("native-product-capability.exe","f68cc14760b3c118c033fba3daa1bc66fe6bf17e84a6ece1b00d1cd16e0016dc"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.0",archive_sha256:"143fb0a17b2e649bf44e4f1f1b94a3e2726d399c6d490b682c7a2c6d9163f0a3",archive_bytes:11689362,stock_sha256:"c4781b74ba03edf65ead8604f05da1f1a02fc609587193ad04eada744e76f343",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:false,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"ebb480437154af57d11ab709cf7ec220810f25f3",source_tree:"714cd22a448583036b651d1c7fd59f74fd04f1fc",sha256:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:ebb480437154-20270101192719;",
        build_receipt_sha256:"617b907ea6bfc1dbd93ec92de85515d368283de51090670ae14383e71295e3fc",package_receipt_sha256:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",vendor_manifest_sha256:"48b3175c8f2787ebc7329cee8d13aec1449dfe6e2443bdaa202a1eae7d927102",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e"),("native-product-capability.exe","0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.3",archive_sha256:"97b06023125b8ecf554d0a86e183c828916381deca5f890e4526305020c6d957",archive_bytes:12057257,stock_sha256:"0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:false,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"ebb480437154af57d11ab709cf7ec220810f25f3",source_tree:"714cd22a448583036b651d1c7fd59f74fd04f1fc",sha256:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:ebb480437154-20270101192719;",
        build_receipt_sha256:"41546729028dc8dd204951c6e929e3d623accde5025a45f852e7655da802b06d",package_receipt_sha256:"121fca88bc59914d6b94d2bb040edacfe702c97221e1109b466a2e664be28a7a",vendor_manifest_sha256:"48b3175c8f2787ebc7329cee8d13aec1449dfe6e2443bdaa202a1eae7d927102",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e"),("native-product-capability.exe","0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.3",archive_sha256:"1f9384a55f3a5d6a8d3a2e81dbad9860f3fe13fcd40f368513d8a10dcb33c967",archive_bytes:12058173,stock_sha256:"c4781b74ba03edf65ead8604f05da1f1a02fc609587193ad04eada744e76f343",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:true,
    },
];
// Separately reviewed candidate build/package identity only. Populate from
// actual marked artifact and read-only migration evidence, not title approval.
// Public build leaves this table empty. Its scope never becomes production.
#[cfg(not(feature="native-v121-hotfix-review"))]
const CANDIDATE_TEST_NATIVE_VARIANTS: &[ApprovedNativeVariant] = &[];
#[cfg(feature="native-v121-hotfix-review")]
const CANDIDATE_TEST_NATIVE_VARIANTS: &[ApprovedNativeVariant] = &[
    ApprovedNativeVariant{managed_latest:false,..APPROVED_NATIVE_VARIANTS[0]},
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",sha256:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:64b53a15a639-20270101064929;",
        build_receipt_sha256:"617b907ea6bfc1dbd93ec92de85515d368283de51090670ae14383e71295e3fc",package_receipt_sha256:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",vendor_manifest_sha256:"48b3175c8f2787ebc7329cee8d13aec1449dfe6e2443bdaa202a1eae7d927102",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e"),("native-product-capability.exe","0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.2",archive_sha256:"97b06023125b8ecf554d0a86e183c828916381deca5f890e4526305020c6d957",archive_bytes:12057257,stock_sha256:"0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:false,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"9f9662a8b925b82021b254dbf6f87d47be8ebd38",source_tree:"f5c31dd52cc6de6dee3ece8156bf393829acb766",sha256:"8b1d410a10a6e4f00e2553c92efc0111bad0d9220abd2965f44d85bd095fc824",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:9f9662a8b925-20270101185803;",
        build_receipt_sha256:"5ce33415d45d0b539644a6709b29301b461aa249aa3b1afb2beb2dbe85586225",package_receipt_sha256:"1ee8c2844d09bbebdc4f1ed03869b710bcef065e753c6fa09d5be6e7363ad8e0",vendor_manifest_sha256:"48b3175c8f2787ebc7329cee8d13aec1449dfe6e2443bdaa202a1eae7d927102",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e"),("native-product-capability.exe","0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.2",archive_sha256:"5a305e8e967ef0e5e338044e4110c135e6f51199424bd554ae0ec3f529a8956b",archive_bytes:12063488,stock_sha256:"0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:true,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",sha256:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:64b53a15a639-20270101064929;",
        build_receipt_sha256:"47a8b387c33935f8e132131e9043834ea7a2627cf6071f87a86f9f38f13fc2d7",package_receipt_sha256:"44fbd440744f0c41dd00a598c957f0a29e3c43995dd3e9d3a52ca74459012d30",vendor_manifest_sha256:"48b3175c8f2787ebc7329cee8d13aec1449dfe6e2443bdaa202a1eae7d927102",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e"),("native-product-capability.exe","0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.2",archive_sha256:"f70f08c7da104aaff5b4328d25d839bf13820ec8f4f48bc9f5cf442ee149c7cd",archive_bytes:12057605,stock_sha256:"c4781b74ba03edf65ead8604f05da1f1a02fc609587193ad04eada744e76f343",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:false,
    },
ApprovedNativeVariant {
        activation_scheme:variant_revision::Scheme::Package3,
        commit:"9f9662a8b925b82021b254dbf6f87d47be8ebd38",source_tree:"f5c31dd52cc6de6dee3ece8156bf393829acb766",sha256:"8b1d410a10a6e4f00e2553c92efc0111bad0d9220abd2965f44d85bd095fc824",
        native_profile:NativeBuildProfile::ReleaseLowmem,build_marker:"REBORN-NATIVE-LOWMEM-BUILD-ID:9f9662a8b925-20270101185803;",
        build_receipt_sha256:"5ce33415d45d0b539644a6709b29301b461aa249aa3b1afb2beb2dbe85586225",package_receipt_sha256:"ee9423088a890a369504a5a51ff6d593abb355be6d44b70282b7815547303a29",vendor_manifest_sha256:"48b3175c8f2787ebc7329cee8d13aec1449dfe6e2443bdaa202a1eae7d927102",
        vendor_files:&[("amd_fidelityfx_loader_dx12.dll","e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),("amd_fidelityfx_upscaler_dx12.dll","aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),("D3D12/D3D12Core.dll","156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df"),("D3D12/d3d12SDKLayers.dll","c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd"),("dstorage.dll","7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d"),("dstoragecore.dll","7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8"),("licenses/AMD/FidelityFX-SDK.txt","32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb"),("licenses/EngineHook/LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),("licenses/EngineHook/NOTICE","fd939c472d69d598501579c16a5672cd9dff020e7482fc5cf7bf4774c629d04c"),("licenses/EngineHook/third-party-notices.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),("licenses/Microsoft/Agility-SDK.txt","c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),("licenses/Microsoft/DirectStorage-NOTICES.txt","f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90"),("licenses/Microsoft/DirectStorage-SDK.txt","bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803"),("native-product-capability-extended.exe","3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e"),("native-product-capability.exe","0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db"),("own-menu/VISE/licenses/VISE.txt","7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("own-menu/VISE/plugins/reborn-settings.asi","c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("own-menu/VISE/profiles/1.0.2.1.json","d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("own-menu/VISE/profiles/natives.1.0.2.1.json","3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("own-menu/VISE/reborn-native-menu-attestation.txt","6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("own-menu/VISE/reborn-native-menu.manifest","1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f"),("own-menu/VISE/vise_core.dll","e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("own-menu/VISE/vise_kelvaroq_hook.dll","ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("own-menu/VISE/vise.ini","5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d")],
        heap_headroom:false,dropped_headroom:false,ram_scratch:false,
        managed:Some(native_update::ManagedRelease{delivery:native_update::PackageDelivery::LocalStockVendorsV1,tag:"v1.2.2",archive_sha256:"09c9a19486e6ab803de4cfb10504835cc2d1f7b0e2dbd08b9dffb07367484fa6",archive_bytes:12063490,stock_sha256:"c4781b74ba03edf65ead8604f05da1f1a02fc609587193ad04eada744e76f343",conversion_contract:native_update::CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 12,48,49 facts-stores 0f,10,11",prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None}),
        managed_latest:true,
    },
];
fn launch_variants(candidate_test:bool)->&'static [ApprovedNativeVariant]{
    if candidate_test{CANDIDATE_TEST_NATIVE_VARIANTS}else{APPROVED_NATIVE_VARIANTS}
}
fn approved_rollback_variant(request:&ActiveNativeVariant,candidate_test:bool)->Result<ApprovedNativeVariant>{
    // Ordinary production rollback cannot turn an isolated candidate pin
    // into ordinary Play. Candidate-mode rollback may restore an actual
    // previously approved production selection, but never the converse.
    let mut pins=APPROVED_NATIVE_VARIANTS.to_vec();
    if candidate_test{for &v in CANDIDATE_TEST_NATIVE_VARIANTS{if !pins.iter().any(|p|ApprovedNativeVariant{managed_latest:v.managed_latest,..*p}==v){pins.push(v);}}}
    approved_native_variant(request,&pins)
}
// Test-only copy provenance is compiled independently after staging a real
// copy of the user's small data/settings/save, never the converted cache.
#[derive(Clone,Copy)]
struct CandidateDataPin {
    host_sha256:&'static str,
    stock_sha256:&'static str,
    // Historical legacy-only copies were bound to actual host identity.
    // A new stock/package test must explicitly bind its own exact receipt.
    package_receipt_sha256:Option<&'static str>,
    copy_plan_sha256:&'static str,
}
#[cfg(not(feature="native-v121-hotfix-review"))]
const CANDIDATE_TEST_DATA_PINS:&[CandidateDataPin]=&[];
#[cfg(feature="native-v121-hotfix-review")]
const CANDIDATE_TEST_DATA_PINS:&[CandidateDataPin]=&[
    CandidateDataPin{host_sha256:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",stock_sha256:"0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c",package_receipt_sha256:Some("15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7"),copy_plan_sha256:"7d44f29818583885e9460ad56a9e07199155f0124abd1277b603ef4b81f80039"},
    CandidateDataPin{host_sha256:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",stock_sha256:"0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c",package_receipt_sha256:Some("76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2"),copy_plan_sha256:"7d44f29818583885e9460ad56a9e07199155f0124abd1277b603ef4b81f80039"},
    CandidateDataPin{host_sha256:"8b1d410a10a6e4f00e2553c92efc0111bad0d9220abd2965f44d85bd095fc824",stock_sha256:"0c40126833d420f1cb6e0fe3927a54180fd8dde7685b6d47e2fc1cbd1db8316c",package_receipt_sha256:Some("1ee8c2844d09bbebdc4f1ed03869b710bcef065e753c6fa09d5be6e7363ad8e0"),copy_plan_sha256:"e25d3bf648c187654fbc60c0b11f43f8402fdf1fc11c42ae2846d4e474bd34f4"},
];
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct CandidateDataReceipt {
    schema_version:u32,
    host_sha256:String,
    initial_copy_manifest_sha256:String,
    copied_existing_save:bool,
    source_preserved:bool,
    separate_writable_data:bool,
    no_hardlinks:bool,
}
fn candidate_data_pin(p:&Paths)->Result<(ApprovedNativeVariant,CandidateDataPin)>{
    let stock = check_package(p)?;
    let variant=native_update::target(CANDIDATE_TEST_NATIVE_VARIANTS, &stock.enginehook_sha256)?
        .context("No actual candidate pre-release runtime compiled in this launcher")?;
    let mut matches=CANDIDATE_TEST_DATA_PINS.iter().copied().filter(|pin|
        pin.host_sha256==variant.sha256 && pin.stock_sha256==stock.enginehook_sha256 &&
        match pin.package_receipt_sha256 {
            Some(receipt)=>valid_review_sha(receipt)&&receipt==variant.package_receipt_sha256,
            None=>pin.stock_sha256==LEGACY_BASE_HOST_SHA,
        });
    let pin=matches.next().context("No independently staged candidate data copy")?;
    ensure!(matches.next().is_none()&&valid_review_sha(pin.host_sha256)&&valid_review_sha(pin.copy_plan_sha256),
        "Ambiguous or invalid candidate copy pin");
    Ok((variant,pin))
}
fn candidate_single_link_files(p:&Path)->Result<u64>{
    no_reparse(p)?;
    if !p.exists(){return Ok(0);}
    let m=fs::symlink_metadata(p)?;
    if m.is_dir(){
        let mut count=0;
        for e in fs::read_dir(p)?{count+=candidate_single_link_files(&e?.path())?;}
        return Ok(count);
    }
    ensure!(m.is_file(),"Unexpected candidate data object");
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        #[repr(C)]
        struct Info {attrs:u32,creation:[u32;2],access:[u32;2],write:[u32;2],
            volume:u32,size_high:u32,size_low:u32,links:u32,index_high:u32,index_low:u32}
        #[link(name="kernel32")]
        unsafe extern "system" {fn GetFileInformationByHandle(handle:*mut std::ffi::c_void,info:*mut Info)->i32;}
        let file=fs::File::open(p)?;
        let mut info=std::mem::MaybeUninit::<Info>::zeroed();
        ensure!(unsafe{GetFileInformationByHandle(file.as_raw_handle(),info.as_mut_ptr())}!=0,
            "Cannot verify independently copied candidate data file");
        let info=unsafe{info.assume_init()};
        ensure!(info.links==1&&info.attrs&0x400==0,"Candidate data contains a linked or reparse file");
    }
    #[cfg(not(windows))]
    anyhow::bail!("Native candidate copy validation requires Windows");
    #[cfg(windows)]
    Ok(m.len())
}
fn isolate_candidate_data(p:&mut Paths)->Result<()> {
    let (variant,pin)=candidate_data_pin(p)?;
    let parent=p.root.join("candidate-review");
    let path=parent.join(&variant.sha256[..16]);
    no_reparse(&parent)?;no_reparse(&path)?;
    ensure!(path.is_dir(),"Stage the dedicated small candidate data copy before testing");
    let receipt=path.join("candidate-data-copy.json");
    ensure!(sha(&receipt)?.eq_ignore_ascii_case(pin.copy_plan_sha256),"Candidate data copy receipt differs");
    let r:CandidateDataReceipt=read_json(&receipt)?;
    ensure!(r.schema_version==1&&r.host_sha256==variant.sha256
        &&valid_review_sha(&r.initial_copy_manifest_sha256)&&r.copied_existing_save&&r.source_preserved
        &&r.separate_writable_data&&r.no_hardlinks,"Unverified candidate data copy");
    let initial_manifest=path.join("candidate-data-initial-manifest.json");
    ensure!(sha(&initial_manifest)?.eq_ignore_ascii_case(&r.initial_copy_manifest_sha256),
        "Candidate initial copy manifest differs from the immutable receipt");
    candidate_single_link_files(&initial_manifest)?;
    let data=path.join("data");let temp=path.join("temp");let config=path.join("reborn-enginehook.toml");
    ensure!(data.is_dir()&&temp.is_dir(),"Candidate writable data/temp not staged");
    let bytes=candidate_single_link_files(&data)?.saturating_add(candidate_single_link_files(&temp)?);
    ensure!(bytes<=2*GIB,"Candidate writable copy must not include converted caches");
    candidate_single_link_files(&receipt)?;candidate_single_link_files(&config)?;
    ensure!(!intersects(&data,&p.data)&&!intersects(&data,&p.cache)&&!intersects(&temp,&p.temp),
        "Candidate writable paths overlap actual user data");
    p.data=data;p.temp=temp;p.config=config;
    Ok(())
}
fn verify_candidate_copy_again(p:&Paths,options:&Options)->Result<()> {
    if !options.candidate_test{return Ok(());}
    let mut current=Paths::new(&p.root,&p.game);
    isolate_candidate_data(&mut current)?;
    ensure!(current.data==p.data&&current.temp==p.temp&&current.config==p.config&&current.cache==p.cache,
        "Candidate copied profile changed after preflight");
    Ok(())
}
const ACTIVE_VARIANT: &str = "reborn-enginehook-active-variant.json";
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ActiveNativeVariant {
    schema_version: u32,
    source_commit: String,
    enginehook_sha256: String,
    native_profile: NativeBuildProfile,
    #[serde(default,skip_serializing_if="Option::is_none")]
    package_receipt_sha256:Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VerifiedVariantPackage {
    schema_version: u32,
    stock_source: String,
    stock_engine_hook_sha256: String,
    candidate_source_commit: String,
    candidate_source_tree: String,
    enginehook_sha256: String,
    native_profile: NativeBuildProfile,
    build_marker: String,
    build_receipt_sha256: String,
    vendor_manifest_sha256: String,
    flavour: String,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Deserialize,Serialize)]
#[serde(rename_all="kebab-case")]
enum NativeCacheProofKind{Warmed,VerifiedOnly}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VerifiedVariantCache {
    schema_version: u32,
    commit: String,
    artifact_sha256: String,
    native_profile: NativeBuildProfile,
    package_receipt_sha256: String,
    stock_owner_sha256: String,
    stock_ready_sha256: String,
    cache_proof_completed: bool,
    #[serde(default,skip_serializing_if="Option::is_none")]
    proof_kind:Option<NativeCacheProofKind>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    warm_complete:Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SelectedNativeRuntime {
    path: PathBuf,
    variant: Option<ApprovedNativeVariant>,
}
impl ApprovedNativeVariant {
    fn revision_pin(&self)->variant_revision::Pin<'_>{
        variant_revision::Pin{scheme:self.activation_scheme,commit:self.commit,host_sha256:self.sha256,
            profile:self.native_profile.key(),package_sha256:self.package_receipt_sha256,managed:self.managed.is_some()}
    }
}
fn approved_native_variant(
    requested: &ActiveNativeVariant,
    allowed: &[ApprovedNativeVariant],
) -> Result<ApprovedNativeVariant> {
    let marker=variant_revision::Marker{schema:requested.schema_version,commit:&requested.source_commit,
        host_sha256:&requested.enginehook_sha256,profile:requested.native_profile.key(),
        package_sha256:requested.package_receipt_sha256.as_deref()};
    let pins=allowed.iter().map(ApprovedNativeVariant::revision_pin).collect::<Vec<_>>();
    let index=variant_revision::unique_match(marker,&pins)?;
    Ok(allowed[index])
}
fn variant_dir_name(a:&ApprovedNativeVariant)->Result<String>{
    a.revision_pin().directory()
}
fn valid_review_sha(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())}
fn selected_native_runtime(p: &Paths, own: &Owner, ready: bool,candidate_test:bool) -> Result<SelectedNativeRuntime> {
    let marker = p.root.join(ACTIVE_VARIANT);
    no_reparse(&marker)?;
    if !marker.exists() {
        return Ok(SelectedNativeRuntime { path: p.runtime.clone(), variant: None });
    }
    ensure!(ready, "Stock Native data must be prepared before selecting a Reborn runtime");
    let request: ActiveNativeVariant = read_json(&marker)?;
    let approved = approved_native_variant(&request, launch_variants(candidate_test))?;
    verify_variant_selection(p, own, &approved)
}
fn verify_variant_selection(p: &Paths, own: &Owner, approved: &ApprovedNativeVariant) -> Result<SelectedNativeRuntime> {
    let variants = p.root.join("runtime-variants");
    no_reparse(&variants)?;
    let runtime = variants.join(variant_dir_name(approved)?);
    verify_variant_package(&runtime, own, approved)?;
    if approved.managed.is_some() {
        native_update::compatible(own, approved)?;
        native_update::validate_installed_files(&runtime, approved)?;
    }
    let cache:VerifiedVariantCache=read_json(&runtime.join("reborn-compatible-cache-verified.json"))?;
    let verify_only=approved.managed.is_some_and(|release|release.reuse_verify_only_v1);
    let protocol=if verify_only{
        cache.schema_version==3&&cache.proof_kind==Some(NativeCacheProofKind::VerifiedOnly)&&cache.warm_complete==Some(false)
    }else{
        (cache.schema_version==2&&cache.proof_kind.is_none()&&cache.warm_complete.is_none())
            ||(cache.schema_version==3&&cache.proof_kind==Some(NativeCacheProofKind::Warmed)&&cache.warm_complete==Some(true))
    };
    ensure!(protocol&&cache.native_profile==approved.native_profile&&
        cache.package_receipt_sha256==approved.package_receipt_sha256&&
        cache.cache_proof_completed && cache.commit == approved.commit &&
        cache.artifact_sha256 == approved.sha256 &&
        cache.stock_owner_sha256 == sha(&p.root.join(OWNER))? &&
        cache.stock_ready_sha256 == sha(&p.root.join(READY))?,
        "Reborn Native profile cache verification is absent or stale; restore stock selection explicitly");
    Ok(SelectedNativeRuntime {path:runtime,variant:Some(*approved)})
}
fn verify_variant_package(runtime: &Path, own: &Owner, approved: &ApprovedNativeVariant) -> Result<()> {
    ensure!(approved.source_tree.len()==40&&approved.source_tree.bytes().all(|b|b.is_ascii_hexdigit())&&
        [approved.sha256,approved.build_receipt_sha256,approved.package_receipt_sha256,approved.vendor_manifest_sha256].iter().all(|s|valid_review_sha(s))&&
        approved.build_marker.starts_with(match approved.native_profile{
            NativeBuildProfile::Release=>"REBORN-NATIVE-BUILD-ID:",
            NativeBuildProfile::ReleaseLowmem=>"REBORN-NATIVE-LOWMEM-BUILD-ID:",
        })&&approved.vendor_files.len()>=10,"Invalid compiled Native build/profile identity");
    scan_tree(runtime)?;
    ensure!(runtime.is_dir(), "Selected Reborn Native profile not staged");
    let package_file=runtime.join("reborn-native-candidate.json");
    ensure!(sha(&package_file)?==approved.package_receipt_sha256&&
        sha(&runtime.join("reborn-native-build-receipt.json"))?==approved.build_receipt_sha256&&
        sha(&runtime.join("reborn-native-vendors.json"))?==approved.vendor_manifest_sha256,
        "Native profile package/build/vendor receipt mismatch");
    let package: VerifiedVariantPackage = read_json(&package_file)?;
    ensure!(package.schema_version == 2 && package.stock_source == PIN &&
        package.stock_engine_hook_sha256 == own.enginehook_sha256 &&
        package.candidate_source_commit == approved.commit && package.candidate_source_tree==approved.source_tree &&
        package.enginehook_sha256 == approved.sha256 && package.native_profile==approved.native_profile &&
        package.build_marker==approved.build_marker && package.build_receipt_sha256==approved.build_receipt_sha256 &&
        package.vendor_manifest_sha256==approved.vendor_manifest_sha256 &&
        package.flavour == "nvidia", "Reborn Native package receipt does not match the reviewed profile");
    ensure!(sha(&runtime.join("enginehook.exe"))? == approved.sha256, "Reborn Native executable hash mismatch");
    // Per-profile compiled vendor hashes, never the stock Agility SDK's
    // version or a receipt-supplied arbitrary set of executables.
    let mut vendor_names=std::collections::BTreeSet::new();
    for (file,digest) in approved.vendor_files {
        let rel=Path::new(file);
        ensure!(!rel.is_absolute()&&rel.components().all(|c|matches!(c,std::path::Component::Normal(_)))&&
            !file.contains(['\\',':'])&&valid_review_sha(digest)&&vendor_names.insert(file.to_ascii_lowercase()),
            "Unsafe compiled Native profile file identity");
        ensure!(sha(&runtime.join(file))? == *digest, "Reborn Native profile file mismatch: {file}");
    }
    for required in ["d3d12/d3d12core.dll","d3d12/d3d12sdklayers.dll","dstorage.dll","dstoragecore.dll",
        "amd_fidelityfx_loader_dx12.dll","amd_fidelityfx_upscaler_dx12.dll","licenses/enginehook/license",
        "licenses/enginehook/notice","licenses/enginehook/third-party-notices.txt"] {
        ensure!(vendor_names.contains(required),"Missing compiled Native profile file pin: {required}");
    }
    for dir in [runtime, &runtime.join("D3D12")] {
        for e in fs::read_dir(dir)? {
            let file=e?.path();
            let ext=file.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
            if ["dll","asi","exe"].contains(&ext.as_str()) {
                let rel=file.strip_prefix(runtime)?.to_string_lossy().replace('\\',"/");
                ensure!(rel.eq_ignore_ascii_case("enginehook.exe") || vendor_names.contains(&rel.to_ascii_lowercase()),
                  "Unexpected executable in reviewed Reborn Native profile: {rel}");
            }
        }
    }
    Ok(())
}


/// Opaque, domain-separated scope for an ordinary verified workspace.
/// The root and title are already canonicalized/checked for local scope;
/// owner and selected runtime identity were independently verified.
fn native_settings_scope(p: &Paths, own: &Owner, selected: &SelectedNativeRuntime) -> String {
    let mut hash = Sha256::new();
    hash.update(b"reborn-native-settings-scope-v1\0");
    let root = key(&p.root);
    let game = key(&own.game_dir);
    let runtime = key(&selected.path);
    let data=key(&p.data);let config=key(&p.config);
    let (commit, tree, executable, profile, package) = if let Some(v) = selected.variant {
        (v.commit, v.source_tree, v.sha256, v.native_profile.key(), v.package_receipt_sha256)
    } else {
        (own.source_commit.as_str(), "", own.enginehook_sha256.as_str(), "stock", "")
    };
    for field in [root.as_str(), game.as_str(), own.source_commit.as_str(),
        own.enginehook_sha256.as_str(), own.title_sha256.as_str(), runtime.as_str(),
        commit, tree, executable, profile, package,data.as_str(),config.as_str()] {
        hash.update((field.len() as u64).to_le_bytes());
        hash.update(field.as_bytes());
    }
    format!("{:x}", hash.finalize())
}

fn native_settings_revision(scope: &str, saved: Option<&str>) -> String {
    let mut hash = Sha256::new();
    hash.update(b"reborn-native-settings-revision-v1\0");
    hash.update(scope.as_bytes());
    if let Some(text) = saved {
        // Distinguish missing from a present empty file; retain exact UTF-8
        // bytes, including BOM, newline/CRLF and trailing space.
        hash.update(b"\x01");
        hash.update((text.len() as u64).to_le_bytes());
        hash.update(text.as_bytes());
    } else {
        hash.update(b"\x00");
    }
    format!("{:x}", hash.finalize())
}

fn verify_expected_native_settings(o: &Options, scope: &str, old: Option<&str>) -> Result<()> {
    if o.apply_settings {
        ensure!(o.expected_settings_revision.is_some(),
            "Reload Native settings before applying an edit; the saved-settings revision is required");
    }
    if let Some(expected) = &o.expected_settings_revision {
        ensure!(expected.eq_ignore_ascii_case(&native_settings_revision(scope, old)),
            "Native settings or workspace/runtime changed since this edit. Reload or review the pending draft before applying.");
    }
    Ok(())
}

struct Checked {
    p: Paths,
    selected_runtime: SelectedNativeRuntime,
    product_candidate: Option<product_graphics::ProductCandidate>,
    candidate_test:bool,
    own: Owner,
    existing: bool,
    prepared: bool,
    pressure: Pressure,
    remaining: u64,
    settings_file: Option<String>,
}
fn platform_blockers(hw: &crate::hardware::Hardware) -> Vec<String> {
    let mut b = Vec::new();
    if hw.vendor_id != Some(0x10de) {
        b.push("Only the experimental NVIDIA source package is staged for this preview.".into());
    }
    #[cfg(all(windows, target_arch = "x86_64"))]
    if !std::is_x86_feature_detected!("avx2") {
        b.push("Native requires AVX2.".into());
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    b.push("Native requires 64-bit x86 Windows.".into());
    b
}
/// Ordinary source-only provider setup never installs a runtime, edits a
/// title/profile or bypasses the actual prepared owner. These are the same
/// path, title, package and prepared-store checks used by Native Play.
pub(crate) fn validate_ordinary_provider_workspace(base:&Path,c:&Config,root:PathBuf)->Result<Paths>{
    let o=Options{root,..Options::default()};
    let (p,_)=check_paths(base,c,&o)?;
    check_title(&p)?;
    let pkg=check_package(&p)?;
    let own=owner(&p,&pkg);
    ensure!(existing_owner(&p,&own)?&&prepared(&p,&own),"Prepare the exact Native workspace first");
    Ok(p)
}
pub(crate) struct HistoricalProviderInputs{
    pub nvidia_sdk:PathBuf,pub amd_sdk:PathBuf,pub model:PathBuf,pub effect:PathBuf,
    pub fg_loader:Option<PathBuf>,pub fg_effect:Option<PathBuf>,
}
pub(crate) fn verified_historical_provider_inputs(p:&Paths)->Result<Option<HistoricalProviderInputs>>{
    // Same exact owned workspace used by ordinary setup. Not product
    // activation; only an authenticated existing source directory.
    let Some(local)=product_provider::verify_historical_base(p)? else{return Ok(None);};
    let root=p.root.join("local-providers").join(product_provider::HISTORICAL_BASE_DIR);
    ensure!(local.sr_dir==root.join("sr"),"Historical source path differs");
    let fg=local.fg_dir;
    Ok(Some(HistoricalProviderInputs{
        nvidia_sdk:root.join("sdk/nvidia"),amd_sdk:root.join("sdk/amd"),
        model:local.sr_dir.join("nvngx_dlss.dll"),effect:local.sr_dir.join("amd_fidelityfx_upscaler_dx12.dll"),
        fg_loader:fg.as_ref().map(|d|d.join("amd_fidelityfx_loader_dx12.dll")),
        fg_effect:fg.as_ref().map(|d|d.join("amd_fidelityfx_framegeneration_dx12.dll")),
    }))
}
pub(crate) fn prebuilt_provider_setup_enabled()->bool{product_provider::prebuilt::enabled()}
pub(crate) fn prepare_prebuilt_provider(app:&tauri::AppHandle,base:&Path,c:&Config,p:&Paths,launcher:&Path,classic:&Path,include_fsr2x:bool)->Result<Option<bool>>{
    product_provider::prebuilt::install(app,base,c,p,launcher,classic,include_fsr2x)
}
pub(crate) fn verify_ordinary_provider_setup(p:&Paths)->Result<Option<bool>>{
    // Preparation is only exact files plus actual new user attestation.
    // It never grants current GPU capability or a product approval.
    Ok(product_provider::verify_installed(p)?.map(|local|local.fg_dir.is_some()))
}

/// Verify the exact selected Extended Dynamic recipe only. An old Extended
/// stage is preserved, but cannot satisfy this new explicit setup request.
pub(crate) fn verify_extended_dynamic_provider_setup(p:&Paths)->Result<Option<bool>>{
    Ok(product_provider::verify_extended_dynamic(p)?.map(|local|local.fg_dir.is_some()))
}

fn checked(base: &Path, c: &Config, o: &Options) -> Result<Checked> {
    let (p, scanned_converted) = check_paths(base, c, o)?;
    check_title(&p)?;
    let pkg = check_package(&p)?;
    let own = owner(&p, &pkg);
    let existing = existing_owner(&p, &own)?;
    let ready = existing && prepared(&p, &own);
    let selected_runtime=selected_native_runtime(&p,&own,ready,o.candidate_test)?;
    let product_candidate=if let Some(request)=o.product_graphics {
        ensure!(ready,"Prepare Native data before selecting a product DLSS profile");
        let variant=selected_runtime.variant.context("No approved managed Native runtime selected for product graphics")?;
        let local=product_provider::verify_installed_for(&p,request.quality.family())?.context("Verified local distinct DLSS provider setup for requested mode missing")?;
        Some(product_graphics::ProductCandidate::prepare(&p,&selected_runtime.path,variant,local,request,o.native_display_mode,o.candidate_test)?)
    }else{None};
    // Only count resumed data in this exact matching workspace. Upstream
    // independently validates its store and never receives a bypass flag.
    let stored = if existing { scanned_converted } else { 0 };
    let remaining = if ready {
        0
    } else {
        CONVERSION.saturating_sub(stored)
    };
    let pressure = pressure(&p.root)?;
    let settings_file = read_settings_file(&p)?;
    Ok(Checked {
        p,
        selected_runtime,
        product_candidate,
        candidate_test:o.candidate_test,
        own,
        existing,
        prepared: ready,
        pressure,
        remaining,
        settings_file,
    })
}
pub fn status(base: &Path, c: &Config, o: &Options) -> Status {
    let hw = crate::hardware::detect();
    let mut s=Status{root:o.root.clone(),package_version:None,package_commit:None,package_verified:false,prepared:false,can_prepare:false,can_play:false,can_update:false,
        blockers:platform_blockers(&hw),
        warnings:vec![
            "Experimental NVIDIA preview, not hardware-validated. No claims of image quality/performance or feature parity.".into(),
            "The local source-build receipt and file hashes are checked, not an upstream signature.".into(),
            "FSR4 Performance needs device support; no automatic substitution or Classic fallback.".into(),
            "Classic menus, graphics settings and mods remain separate; saves use isolated storage unless shared-save startup is verified.".into()],
        required_conversion_bytes:CONVERSION,free_disk_bytes:None,system_ram_bytes:None,free_ram_bytes:None,free_commit_bytes:None,
        gpu_name:hw.gpu.clone(),vram_bytes:hw.vram_bytes.map(|v|v as u64),capabilities:capabilities(), observed_settings:None, native_config_fields:Vec::new(), native_title_aggregate:None, native_settings_scope:None, native_settings_revision:None, native_product_graphics_profiles:Vec::new(), native_product_probe_profiles:Vec::new(), native_product_probe_scope:None, native_candidate_test_scope:false, native_candidate_test_available:false, native_shared_save_available:false, native_shared_save_conflict:None, native_shared_save_conflict_error:None, native_product_configured_quality:None,native_restart_quality:None,native_restart_quality_error:None,native_product_provider:None, native_product_extended_provider:None, native_full_known_available:false, native_update_available:false, native_rollback_available:false, private_menu_review:false, private_fsr_fg_review_available:false, private_fsr_fg_quality_profiles:Vec::new()};
    if let Some(v) = s.vram_bytes
        && v <= 10 * GIB
    {
        s.warnings
            .push("10 GiB or less dedicated VRAM: native memory demand not yet validated.".into());
    }
    if let Ok(p) = pressure(&o.root) {
        s.free_disk_bytes = Some(p.free_disk);
        s.system_ram_bytes = Some(p.total_ram);
        s.free_ram_bytes = Some(p.free_ram);
        s.free_commit_bytes = Some(p.free_commit);
    }
    // A separately built private review launcher never fabricates a stock/managed workspace receipt.
    #[cfg(all(windows, feature = "native-menu-private-review"))]
    { private_menu_review::status(base, c, o, s) }
    #[cfg(not(all(windows, feature = "native-menu-private-review")))]
    {
    // Availability is a verified compiled candidate and isolated data plan,
    // not a gameplay result or current provider capability.
    if !CANDIDATE_TEST_NATIVE_VARIANTS.is_empty(){
        let mut test=Paths::new(&o.root,&c.paths.game_dir);
        s.native_candidate_test_available=fixed_local_root(&o.root).is_ok()
            &&isolate_candidate_data(&mut test).is_ok();
    }
    // Before explicit opt-in, permit read-only *discovery*, not ordinary
    // operations or a writable settings scope. Validate the actual pair and
    // every other protected path through the exact candidate check first.
    if !o.candidate_test&&s.native_candidate_test_available&&c.paths.data_dir.is_absolute()
        &&intersects(&o.root,&c.paths.data_dir){
        let p=Paths::new(&o.root,&c.paths.game_dir);
        if matches!(paired_classic_overlap(base,c,&p),Ok(Some(_))){
            let mut discovery=o.clone();discovery.candidate_test=true;
            if check_paths(base,c,&discovery).is_ok(){
                s.warnings.push("This launcher points at independently copied candidate Classic and Native profiles. Opt in to candidate testing before importing or playing; ordinary Native actions are disabled.".into());
                return s;
            }
        }
    }
    match checked(base, c, o) {
        Ok(t) => {
            s.package_verified = true;
            if let Some(variant)=t.selected_runtime.variant {
                s.package_version=Some(format!("{VERSION} Reborn"));
                s.package_commit=Some(variant.commit.into());
            }else{
                s.package_version=Some(VERSION.into());
                s.package_commit=Some(PIN.into());
            }
            s.prepared = t.prepared;
            s.native_candidate_test_scope=o.candidate_test && s.native_candidate_test_available;
            s.native_shared_save_available=shared_saves::available(&t.selected_runtime,&t.own,o.candidate_test);
            if s.native_shared_save_available{
                s.warnings.push(if o.candidate_test{"Shared saves candidate: startup checks the independently copied Classic profile, never the original.".into()}
                    else{"Shared saves: startup verifies the exact current Classic core and protects the shared connected save folder; renderer settings stay separate.".into()});
                if let Some(capability)=s.capabilities.iter_mut().find(|c|c.feature=="Mods / saves"){
                    capability.detail="Shared save startup validation available. Native renderer settings remain separate.".into();
                }
            }
            if o.inspect_shared_save_conflict{
                match shared_saves::Scope::plan(&t.p,&t.own,&t.selected_runtime,c,o)
                    .and_then(|scope|scope.context("Shared-save validation is not available")?.inspect(&t.p,&t.selected_runtime)){
                    Ok(inspection)=>s.native_shared_save_conflict=Some(inspection),
                    Err(error)=>s.native_shared_save_conflict_error=Some(error.to_string()),
                }
            }
            if s.native_candidate_test_scope{
                s.warnings.push("Pre-release Native candidate test. Actual title results are not production approval.".into());
            }
            let scope = native_settings_scope(&t.p, &t.own, &t.selected_runtime);
            s.native_settings_scope = Some(scope.clone());
            s.native_settings_revision = Some(native_settings_revision(&scope, t.settings_file.as_deref()));
            if t.prepared{
                match restart_quality::Pending::load(&t.p){
                    Ok(Some(pending))=>s.native_restart_quality=Some(pending.view(&t.p,&scope,t.settings_file.as_deref())),
                    Ok(None)=>{},
                    Err(error)=>s.native_restart_quality_error=Some(error.to_string()),
                }
            }
            if o.inspect_product_provider {
                s.native_product_probe_scope=inspected_product_scope(t.prepared,t.selected_runtime.variant.is_some(),o.candidate_test,s.native_candidate_test_scope);
                // Large local authorized DLL/SDK hashes are deliberately an
                // explicit status request, not repeated on every normal UI
                // refresh. No writes and no GPU/provider process starts.
                let (mut inspection,prepared_provider)=product_provider::inspect_status(&t.p);
                if let (Some(v),Some(local))=(t.selected_runtime.variant,prepared_provider){
                    s.native_product_probe_profiles=product_graphics::candidate_profiles(&t.p,&t.selected_runtime.path,v,&local,o.candidate_test).unwrap_or_default();
                    inspection.alias_needs_apply=t.settings_file.as_deref().is_some_and(|text|product_graphics::provider_alias_needs_apply(&t.p,text,&local));
                }
                s.native_product_provider=Some(inspection);
                // Separate extended recipe; a missing/refused extended stage
                // never hides or substitutes the existing P/B/Q stage.
                let (mut inspection,extended)=product_provider::inspect_status_for(&t.p,product_provider::ProviderFamily::Extended);
                if let (Some(v),Some(local))=(t.selected_runtime.variant,extended){
                    s.native_product_probe_profiles.extend(product_graphics::candidate_profiles(&t.p,&t.selected_runtime.path,v,&local,o.candidate_test).unwrap_or_default());
                    inspection.alias_needs_apply=t.settings_file.as_deref().is_some_and(|text|product_graphics::provider_alias_needs_apply(&t.p,text,&local));
                }
                s.native_product_extended_provider=Some(inspection);
            }
            let update_release = native_update::available_release(&t);
            s.native_update_available = update_release.is_some();
            s.native_rollback_available = native_update::rollback_available(&t.p, &t.own,o.candidate_test);
            s.required_conversion_bytes = t.remaining;
            // Readiness for prepared manual Play is independent of supervised
            // preparation/benchmark admission. Keep genuine integrity errors.
            let strict_pressure = t.pressure.blockers_for(o, t.remaining, Action::Prepare);
            let play_pressure = t.pressure.blockers_for(o, t.remaining, Action::Play);
            if let Some(text) = t.settings_file.as_deref() {
                match ObservedSettings::parse(text) {
                    Ok(mut observed) => {
                        if let Some(q)=product_graphics::configured_owned_quality(&t.p,text){
                                // Internal Temporal key is fsr; actual owned
                                // provider setup is DLSS SR. This is configured
                                // readback only, never current GPU/title proof.
                                s.native_product_configured_quality=Some(q);
                                observed.upscaler="dlss-sr".into();
                                observed.launcher_representable=false; // independent product picker only
                        }
                        if !observed.launcher_representable && s.native_product_configured_quality.is_none() {
                            s.warnings.push("Native F10 saved a choice outside the launcher picker. It will be kept unless you explicitly apply new settings.".into());
                        }
                        s.observed_settings = Some(observed);
                    }
                    Err(e) => s.blockers.push(format!("{e:#}")),
                }
            }
            // Actual readback from the exact scoped Native INI. A missing or
            // changed catalog may make these extra settings unavailable, never
            // infer a console from the legacy console_profile annotation alone.
            let catalog=native_title_aggregate::Catalog::for_runtime(&t.selected_runtime);
            if t.prepared&&let Some(catalog)=catalog&&let Some(saved)=t.settings_file.as_deref(){
                match catalog.view(saved){Ok(view)=>s.native_title_aggregate=Some(view),Err(e)=>s.warnings.push(format!("Native title aggregate settings preserved: {e:#}"))}
            }
            // Verified workspace/readback independently determines editable settings.
            // Refused graphics transitions block Play, not unrelated rows.
            let common_ready = s.blockers.is_empty();
            if common_ready {
                s.native_config_fields = vec![NativeConfigField::TextureDetail, NativeConfigField::PresentMode,
                    NativeConfigField::FpsCap, NativeConfigField::DisplayMode];
                if let Some(view)=&s.native_title_aggregate{
                    s.native_config_fields.push(NativeConfigField::GraphicsPreset);
                    if !view.title_knobs.is_empty(){s.native_config_fields.push(NativeConfigField::TitleKnob);}
                    if !view.console_profiles.is_empty(){s.native_config_fields.push(NativeConfigField::ConsoleProfile);}
                }
                // No verified product local-provider admission exists here
                // yet; its private preparation status is not equivalent.
                s.native_product_graphics_profiles =
                    product_graphics::reviewed_product_profiles(t.selected_runtime.variant, None);
            }
            match desired_checked_settings(&t.p,t.settings_file.as_deref(),o,t.product_candidate.as_ref(),&t.selected_runtime){
                Ok(next)=>{
                    if !o.native_title_aggregate_edits.is_empty()&&verify_expected_native_settings(o,&scope,t.settings_file.as_deref()).is_ok()
                        &&let Some(catalog)=catalog&&let Some(view)=&mut s.native_title_aggregate
                        &&let Some(preview)=next.as_deref().or(t.settings_file.as_deref()){
                        match catalog.read(preview){Ok(value)=>view.preview=Some(value),Err(e)=>s.blockers.push(format!("{e:#}"))}
                    }
                }
                Err(e)=>s.blockers.push(format!("{e:#}")),
            }
            // Expose the fresh revision even on conflict so the frontend can
            // offer explicit review/rebase. Do not hide its available controls
            // or overwrite a pending draft merely because this guard refused.
            if let Err(e) = verify_expected_native_settings(o, &scope, t.settings_file.as_deref()) {
                s.blockers.push(format!("{e:#}"));
            }
            let common_ready = s.blockers.is_empty();
            s.can_prepare = common_ready && strict_pressure.is_empty();
            // New package-qualified production selection must have an
            // authenticated deployable menu even on stock SR. Read-only
            // preflight never stages files; update/rollback remain separate.
            let menu_issue=if t.prepared&&t.selected_runtime.variant.is_some_and(|v|v.activation_scheme==variant_revision::Scheme::Package3){
                match product_graphics::verified_own_menu(&t.p,&t.selected_runtime,o.candidate_test){
                    Ok(Some(_))=>None,
                    Ok(None)=>Some("Package-qualified Native runtime is missing its verified own-menu pin".to_owned()),
                    Err(error)=>Some(error.to_string()),
                }
            }else{None};
            s.can_play = common_ready && s.prepared && play_pressure.is_empty()&&menu_issue.is_none();
            if let Some(release)=update_release{
                let update_pressure=t.pressure.blockers_for_plan(o,t.remaining,Action::Update,release.reuse_verify_only_v1);
                s.can_update=common_ready&&s.prepared&&!o.apply_settings&&update_pressure.is_empty();
                // Main blockers remain about Prepare/Play; genuine update
                // pressure refusals are visible without disabling Play.
                for warning in update_pressure{s.warnings.push(format!("Native update: {warning}"));}
            }
            if let Some(issue)=menu_issue{s.blockers.push(issue);}
            // The main blocker list describes the next primary action:
            // Prepare when no data exists; Play when already prepared.
            if s.prepared {
                s.blockers.extend(play_pressure);
                for warning in &strict_pressure {
                    s.warnings.push(format!("Preparation/benchmark: {warning} Manual Play is not stopped at this threshold."));
                }
            } else {
                s.blockers.extend(strict_pressure);
            }
            s.native_full_known_available = s.can_prepare && s.can_play && full_known::available(&t);
            if s.can_prepare && !s.prepared {
                s.warnings
                    .push("Prepare the native conversion before Play or Benchmark.".into());
            }
        }
        Err(e) => {
            s.blockers.push(format!("{e:#}"));
            // A broken/unloadable current artifact must not hide a proven
            // previous runtime. Verify the canonical stock owner and readiness
            // independently before offering explicit rollback.
            if o.root.join(ACTIVE_VARIANT).is_file() && let Ok((p, own)) = rollback_inputs(base, c, o) {
                s.native_rollback_available = native_update::rollback_available(&p, &own,o.candidate_test);
            }
        }
    }
    s
    }
}

fn config_text(p: &Paths) -> Result<String> {
    fn literal(p: &Path) -> Result<String> {
        let s = p.to_str().context("Non-Unicode configuration path")?;
        ensure!(
            !s.contains(['\'', '\n', '\r', '\0']),
            "Invalid configuration path"
        );
        Ok(format!("'{s}'"))
    }
    Ok(format!(
        "[paths]\ngame_dir = {}\ndata_dir = {}\ncache_dir = {}\n",
        literal(&p.game)?,
        literal(&p.data)?,
        literal(&p.cache)?
    ))
}
fn update_settings(old: &str, o: &Options) -> Result<String> {
    o.validate()?;
    let mut values = BTreeMap::from([
        ("internal_resolution", o.resolution.key().to_string()),
        ("upscaler", o.upscaler.key().into()),
        ("render_scale", o.render_scale.to_string()),
        ("conversion_threads", o.conversion_threads.to_string()),
        ("hdr", "off".into()),
    ]);
    if let Some(detail) = o.native_texture_detail {
        values.insert("texture_detail", detail.to_string());
    }
    if let Some(mode) = o.native_present_mode {
        values.insert("present", mode.key().into());
    }
    if let Some(cap) = &o.native_fps_cap {
        values.insert("fps_cap", cap.clone());
    }
    let mut seen = BTreeSet::new();
    let mut out = String::new();
    for raw in old.trim_start_matches('\u{feff}').lines() {
        let body = raw.trim();
        if body.is_empty() || body.starts_with('#') {
            out.push_str(raw);
        } else {
            let (k, _) = body
                .split_once('=')
                .context("Malformed Native settings; not overwritten")?;
            let k = k.trim();
            ensure!(
                seen.insert(k.to_string()),
                "Repeated Native setting {k}; not overwritten"
            );
            if let Some(v) = values.remove(k) {
                out.push_str(&format!("{k} = {v}"));
            } else {
                out.push_str(raw);
            }
        }
        out.push('\n');
    }
    for (k, v) in values {
        out.push_str(&format!("{k} = {v}\n"));
    }
    // Keep full initial texture detail, and preserve any later explicit F10 selection.
    if !seen.contains("texture_detail") && o.native_texture_detail.is_none() {
        out.push_str("texture_detail = 100\n");
    }
    if !seen.contains("fsr4_model") {
        out.push_str("fsr4_model = auto\n");
    }
    if !seen.contains("fps_cap") && o.native_fps_cap.is_none() {
        out.push_str("fps_cap = 60\n");
    }
    Ok(out)
}
fn compose_title_aggregate(old:Option<&str>,desired:Option<String>,o:&Options,selected:&SelectedNativeRuntime)->Result<Option<String>>{
    if o.native_title_aggregate_edits.is_empty(){return Ok(desired)}
    ensure!(o.apply_settings&&o.expected_settings_revision.is_some(),"Native title aggregate edits require the exact existing revision");
    let old=old.context("Prepare and start Native once before changing its title aggregate settings")?;
    let catalog=native_title_aggregate::Catalog::for_runtime(selected).context("No independently exported title aggregate catalog for the exact Native runtime")?;
    // Compose on the already checked desired stock/product file. Never clear
    // the selected DLSS alias or write unrelated profile/provider preferences.
    let updated=catalog.apply(desired.as_deref().unwrap_or(old),&o.native_title_aggregate_edits)?;
    Ok((updated!=old).then_some(updated))
}
fn desired_checked_settings(p:&Paths,old:Option<&str>,o:&Options,candidate:Option<&product_graphics::ProductCandidate>,selected:&SelectedNativeRuntime)->Result<Option<String>>{
    let desired=if let Some(c)=candidate{c.preview_settings(old,o)?}
    else{product_graphics::desired_stock_or_clear_owned_alias(p,old,o)?};
    compose_title_aggregate(old,desired,o,selected)
}
fn configure(p: &Paths, own: &Owner, selected: &SelectedNativeRuntime, existing: bool, o: &Options,
    product:Option<&product_graphics::ProductLaunchPlan>) -> Result<()> {
    // Re-read under the operation lock; status is advisory, never a cached
    // copy of the player's F10 settings to write back.
    let old = read_settings_file(p)?;
    let scope = native_settings_scope(p, own, selected);
    verify_expected_native_settings(o, &scope, old.as_deref())?;
    let desired=if let Some(product)=product{product.desired_settings(old.as_deref(),o)?}
        else{product_graphics::desired_stock_or_clear_owned_alias(p,old.as_deref(),o)?};
    let update=compose_title_aggregate(old.as_deref(),desired,o,selected)?;
    for dir in [&p.root, &p.data, &p.cache, &p.temp] {
        fs::create_dir_all(dir)?;
        no_reparse(dir)?;
    }
    let wanted = config_text(p)?;
    if p.config.exists() {
        ensure!(
            fs::read_to_string(&p.config)? == wanted,
            "Existing isolated Native config differs; not overwritten"
        );
    } else {
        crate::settings::atomic_write(&p.config, wanted.as_bytes())?;
    }
    if !existing {
        write_json(&p.root.join(OWNER), own)?;
    }
    let ini = p.data.join("enginehook-settings.ini");
    no_reparse(&ini)?;
    if let Some(new) = update {
        // Avoid replacing an edit made while preflight was running.
        ensure!(
            read_settings_file(p)? == old,
            "Native F10 settings changed during preflight; try again."
        );
        crate::settings::atomic_write(&ini, new.as_bytes())?;
    }
    Ok(())
}
pub struct Plan {
    pub paths: Paths,
    selected_runtime: SelectedNativeRuntime,
    product_candidate: Option<product_graphics::ProductCandidate>,
    admitted_product: Option<product_graphics::ProductLaunchPlan>,
    own_menu:Option<product_graphics::OwnMenuBinding>,
    shared_saves:Option<shared_saves::Scope>,
    product_runtime_observation: product_graphics::ProductRuntimeObservation,
    pending_restart_quality:Option<restart_quality::Pending>,
    own: Owner,
    existing: bool,
    options: Options,
    pub action: Action,
    pub command: Option<Command>,
    remaining: u64,
    migration: Option<native_update::Migration>,
    full_known: Option<full_known::Session>,
    setup_prewarm_skipped: bool,
}
impl Plan {
    #[cfg(windows)]
    pub fn admit_product_with_probe(&mut self,installation:&mut crate::instance::Installation,
        cancelled:impl FnMut()->Result<()>)->Result<Option<String>> {
        let Some(candidate)=self.product_candidate.as_ref() else{return Ok(None);};
        ensure!(self.action==Action::Play,"Product graphics require ordinary Native Play");
        verify_candidate_copy_again(&self.paths,&self.options)?;
        ensure!(existing_owner(&self.paths,&self.own)?==self.existing
            &&selected_native_runtime(&self.paths,&self.own,self.existing&&prepared(&self.paths,&self.own),self.options.candidate_test)?==self.selected_runtime,
            "Native workspace/runtime changed before product capability verification");
        candidate.verify_current(&self.paths,&self.selected_runtime.path)?;
        let proof=product_probe::run_owned(candidate.probe_path(&self.selected_runtime.path),
            candidate.local_dir(),candidate.quality(),candidate.resolution(),candidate.extent_probe(),installation,cancelled)?;
        let admitted=candidate.admit(&proof,self.options.native_display_mode)?;
        candidate.verify_current(&self.paths,&self.selected_runtime.path)?;
        #[cfg(not(feature="native-menu-private-review"))]
        {
            let copy=if self.options.candidate_test{Some(candidate_data_pin(&self.paths)?.1.copy_plan_sha256.to_string())}else{None};
            let scope=candidate.hotkey_scope(copy)?;
            let ini=read_settings_file(&self.paths)?;
            crate::hotkeys_io::verify_product_hotkey_launch(&scope,
                &self.paths.data.join("enginehook-settings.ini"),
                &self.selected_runtime.path.join("enginehook.exe"),ini.as_deref(),&self.paths.data)?;
        }
        let command=self.command.as_mut().context("Missing Native product Play command")?;
        for (key,_) in std::env::vars_os(){
            let upper=key.to_string_lossy().to_ascii_uppercase();
            if upper!="REBORN_NATIVE_THEME"&&["REBORN_","VISE_","NGX_","NVSDK_","DLSS_","FFX_","D3D12_","DXVK_"].iter().any(|v|upper.starts_with(v)){
                command.env_remove(key);
            }
        }
        command.envs(admitted.environment()?);
        let menu=self.own_menu.context("Verified own Native menu required for product Play")?;
        menu.verify_for_runtime(&self.paths,&self.selected_runtime,self.options.candidate_test)?;
        menu.environment(command);
        // Availability is a pinned local candidate set, not a future GPU
        // approval. Revalidate actual local closure and actual selected mode
        // on the subsequent owned Play before it can change the saved alias.
        let modes=product_graphics::restart_quality_modes(&self.paths,&self.selected_runtime,self.options.candidate_test,candidate.resolution());
        if !modes.is_empty(){
            command.env("REBORN_NATIVE_RESTART_QUALITY_SCOPE",native_settings_scope(&self.paths,&self.own,&self.selected_runtime));
            command.env("REBORN_NATIVE_RESTART_QUALITY_MODES",modes.join(","));
        }
        let capability_note=candidate.capability_receipt_note(&proof);
        self.admitted_product=Some(admitted);
        Ok(Some(capability_note))
    }
    // Write only after the shared runner/installation guard has been acquired.
    pub fn configure(&mut self) -> Result<()> {
        verify_candidate_copy_again(&self.paths,&self.options)?;
        if let Some(menu)=self.own_menu{menu.verify_for_runtime(&self.paths,&self.selected_runtime,self.options.candidate_test)?;}
        let p = pressure(&self.paths.root)?;
        let b = p.blockers_for_plan(&self.options,self.remaining,self.action,self.verify_only_update());
        ensure!(b.is_empty(), "{}", b.join(" "));
        ensure!(
            existing_owner(&self.paths, &self.own)? == self.existing,
            "Workspace owner changed during preflight"
        );
        ensure!(selected_native_runtime(&self.paths,&self.own,self.existing&&prepared(&self.paths,&self.own),self.options.candidate_test)? == self.selected_runtime,
            "Native runtime selection changed during preflight");
        if let Some(candidate)=self.product_candidate.as_ref(){
            ensure!(self.admitted_product.is_some(),"Actual owned product capability probe required before settings writes");
            candidate.verify_current(&self.paths,&self.selected_runtime.path)?;
        }
        let scope = native_settings_scope(&self.paths, &self.own, &self.selected_runtime);
        let old=read_settings_file(&self.paths)?;
        verify_expected_native_settings(&self.options, &scope,old.as_deref())?;
        if self.action==Action::Play{
            match (self.pending_restart_quality.as_ref(),self.options.native_restart_quality_choice.as_ref()){
                (Some(pending),Some(choice))=>pending.verify(&self.paths,&scope,old.as_deref(),choice)?,
                (None,None)=>ensure!(restart_quality::Pending::load(&self.paths)?.is_none(),
                    "A Native next-launch quality request appeared; review it before Play"),
                _=>anyhow::bail!("Native next-launch request state changed; review before Play"),
            }
        }
        if self.action == Action::Prewarm {
            ensure!(self.existing && prepared(&self.paths, &self.own),
                "Native data must still be prepared before optional shader prewarm");
        }
        if self.action == Action::FullKnown {
            ensure!(self.existing && prepared(&self.paths, &self.own) && !self.options.apply_settings,
                "Full-known precompile needs already prepared Native data and saved graphics settings");
            ensure!(fs::read_to_string(&self.paths.config)? == config_text(&self.paths)?,
                "Existing isolated Native config differs; full-known precompile not started");
            let settings = read_settings_file(&self.paths)?.context("Prepared Native settings missing")?;
            ObservedSettings::parse(&settings)?.require_stock_safe()?;
            // Same runner/installation lease as the managed updater. Do not
            // run configure's possible file/settings writes for this action.
            self.full_known.as_mut().context("Missing full-known plan")?.arm(&self.paths,&self.own)?;
            return Ok(());
        }
        if self.action == Action::Update {
            ensure!(self.existing && prepared(&self.paths, &self.own) && !self.options.apply_settings,
                "Apply pending graphics changes separately before updating Native");
            ensure!(fs::read_to_string(&self.paths.config)? == config_text(&self.paths)?,
                "Existing isolated Native config differs; update not started");
            let settings = read_settings_file(&self.paths)?.context("Prepared Native settings missing")?;
            self.migration.as_ref().context("Missing Native update plan")?.require_saved_settings(&self.paths,&settings)?;
            return Ok(());
        }
        // Product/provider env scrubbing has already completed. Verify and
        // arm this independent shared save route only on owned Play.
        if let Some(shared)=self.shared_saves.as_ref(){
            ensure!(self.action==Action::Play,"Shared saves only apply on ordinary Play");
            shared.arm(&self.paths,&self.selected_runtime,self.command.as_mut().context("Missing Native Play command")?)?;
        }
        // Owned normal Play only. A package-qualified menu is installed
        // atomically from the authenticated immutable runtime, after the
        // owned provider probe, under this installation/runner lease.
        // Previous menus/logs are preserved; unknown files refuse Play.
        // Legacy candidate overlays retain their exact previous behavior.
        if self.action==Action::Play && let Some(menu)=self.own_menu{
            menu.deploy_for_runtime(&self.paths,&self.selected_runtime,self.options.candidate_test)?;
        }
        configure(&self.paths,&self.own,&self.selected_runtime,self.existing,&self.options,self.admitted_product.as_ref())?;
        if let (Some(pending),Some(choice))=(self.pending_restart_quality.as_ref(),self.options.native_restart_quality_choice.as_ref()){
            if choice.decision.applies(){
                let committed=read_settings_file(&self.paths)?.context("Committed Native next-launch settings missing")?;
                ensure!(product_graphics::configured_owned_quality(&self.paths,&committed)==Some(pending.quality()),
                    "Native next-launch quality settings did not commit as requested; pending request preserved");
            }
            pending.consume(&self.paths,choice)?;
        }
        Ok(())
    }
    pub fn stage_update(&mut self, cancelled: impl FnMut() -> Result<()>) -> Result<()> {
        verify_candidate_copy_again(&self.paths,&self.options)?;
        let verify_only=self.verify_only_update();
        if let Some(migration) = &mut self.migration {
            migration.stage(&self.paths, &self.own, cancelled)?;
            // Staging may copy a pinned package (or take time). Recheck
            // hard headroom after staging, before the read-only child.
            // The active runtime selection remains untouched on refusal.
            if verify_only{
                let b=pressure(&self.paths.root)?.blockers_for_plan(&self.options,self.remaining,Action::Update,true);
                ensure!(b.is_empty(),"{}",b.join(" "));
            }
        }
        Ok(())
    }
    /// Actual title provider/evaluation receipts from the owned process.
    /// Not a benchmark threshold and never synthetic display FPS.
    pub fn observe_product_output(&mut self,line:&str)->Option<String>{
        let product=self.admitted_product.as_ref()?;
        self.product_runtime_observation.observe(product,line)
    }
    pub fn product_runtime_summary(&self)->Option<String>{
        let product=self.admitted_product.as_ref()?;
        Some(self.product_runtime_observation.summary(product))
    }
    pub fn consume_native_output(&mut self, line: &str) -> Result<()> {
        if let Some(migration) = &mut self.migration { migration.consume_output(line)?; }
        if let Some(full) = &mut self.full_known { full.consume(line)?; }
        Ok(())
    }
    pub fn verify_only_update(&self)->bool{self.migration.as_ref().is_some_and(|m|m.verify_only())}
    pub fn full_known_summary(&self)->Option<String>{self.full_known.as_ref()?.summary()}
    pub fn verify_full_known_preserved(&self)->Result<()>{
        self.full_known.as_ref().context("Missing full-known plan")?.unchanged(&self.paths,&self.own)
    }
    /// The ordinary stock setup already warms pipelines by default. Only
    /// this exact reviewed stock route can recognize its native progress-window
    /// cancellation after all mandatory conversion/shader stages have ended.
    pub fn setup_pipeline_skip_supported(&self)->bool {
        self.action==Action::Prepare && !self.options.candidate_test
            && self.selected_runtime.variant.is_none()
            && native_update::reviewed_stock_setup_rules(&self.own).is_some()
    }
    pub fn setup_prewarm_skipped(&self)->bool { self.setup_prewarm_skipped }
    /// Separate from normal prewarm completion. Do not call on outer Stop,
    /// failed/forced/safety exits, earlier cancellation, or an unowned process.
    pub fn complete_skipped_setup(&mut self,progress:(u64,u64),
        mut check_cancelled:impl FnMut()->Result<()>, seal:impl FnOnce()->Result<()>)->Result<()> {
        ensure!(self.setup_pipeline_skip_supported(),"Optional Native setup skip is not reviewed for this runtime");
        check_cancelled()?;
        check_title(&self.paths)?;
        ensure!(owner(&self.paths,&check_package(&self.paths)?)==self.own
            &&existing_owner(&self.paths,&self.own)?
            &&native_update::marker(&self.paths)?.is_none(),
            "Native title, stock runtime or workspace changed during setup");
        ensure!(!prepared(&self.paths,&self.own), "Native data is already marked ready");
        let ready=completed_prepared_record(&self.paths,&self.own)?;
        let proof=native_update::SetupConvertedOnly::capture(&self.paths,&self.own,&ready,progress)?;
        check_cancelled()?;
        // Linearize final conversion-only readiness with the existing Stop
        // gate. The stock owner and any active-runtime marker are untouched.
        seal()?;
        proof.finish(&self.paths,&self.own,&ready)?;
        self.setup_prewarm_skipped=true;
        Ok(())
    }
    pub fn complete(&self, success: bool, done: bool, cancelled: bool,
        check_cancelled: impl FnMut() -> Result<()>, seal_activation: impl FnOnce() -> Result<()>) -> Result<()> {
        if self.action == Action::FullKnown {
            return self.full_known.as_ref().context("Missing full-known plan")?
                .finish(&self.paths,&self.own,success,done,cancelled,check_cancelled);
        }
        ensure!(
            !cancelled,
            "Native stopped; partial conversion retained"
        );
        ensure!(success, "Native exited unsuccessfully");
        if self.action == Action::Update {
            let migration=self.migration.as_ref().context("Missing Native update plan")?;
            ensure!(migration.verify_only()||done,"Native update did not complete candidate prewarm; previous runtime remains selected");
            migration.activate(&self.paths, &self.own, check_cancelled, seal_activation)?;
        } else if self.action == Action::Prewarm {
            ensure!(done, "Native prewarm did not complete");
            ensure!(existing_owner(&self.paths, &self.own)? && prepared(&self.paths, &self.own),
                "Native preparation receipt is no longer valid; recheck prepared data");
        } else if self.action == Action::Prepare {
            ensure!(
                done,
                "Native did not report full preparation; partial conversion retained"
            );
            mark_prepared(&self.paths, &self.own)?;
        }
        Ok(())
    }
}
fn native_theme(preset: &str) -> &'static str {
    match preset {
        "ember" | "tidal" => "tidal",
        "obsidian" => "obsidian",
        "void" => "void",
        // Inactive legacy themes and invalid IDs use the readable OLED palette.
        _ => "void",
    }
}

pub fn prepare_plan(base: &Path, c: &Config, o: &Options, action: Action) -> Result<Plan> {
    ensure!(!o.inspect_shared_save_conflict,"Shared-save conflict inspection is read-only; start with an explicit reviewed choice");
    let b = platform_blockers(&crate::hardware::detect());
    ensure!(b.is_empty(), "{}", b.join(" "));
    // An already configured owned DLSS route is not a stock FSR4 route.
    // Infer only the saved quality; FG is session-only and defaults Off.
    // Full local provider revalidation and owned probe still run before Play.
    let mut effective = o.clone();
    if action==Action::Play && effective.product_graphics.is_none()
        && effective.native_provider_transition.is_none(){
        let (p,_)=check_paths(base,c,o)?;
        if let Some(saved)=read_settings_file(&p)? {
            if let Some(quality)=product_graphics::configured_owned_quality(&p,&saved) {
                effective.product_graphics=Some(product_graphics::saved_off_request(quality, product_graphics::configured_owned_resolution(&saved).context("Saved product resolution missing")?));
            }
        }
    }
    ensure!(effective.native_restart_quality_choice.is_none()||action==Action::Play&&effective.expected_settings_revision.is_some(),
        "Next-launch quality decision requires ordinary Native Play and an exact reviewed settings revision");
    // The exact pending choice, not a frontend-supplied quality or a saved
    // stock default, owns this separate transaction. Do not combine it with
    // unrelated dirty settings or an explicit provider-family change.
    let applying_restart=effective.native_restart_quality_choice.as_ref().is_some_and(|c|c.decision.applies());
    if applying_restart{
        ensure!(!effective.apply_settings&&effective.native_provider_transition.is_none()&&effective.native_title_aggregate_edits.is_empty(),
            "Apply or discard other Native settings separately before accepting a queued DLSS quality");
        effective.product_graphics=None;
    }
    let o=&effective;
    ensure!(o.local_native_candidate_archive.is_none()||action==Action::Update,
        "Select the local Native candidate archive only for managed Update");
    ensure!(!o.candidate_test||!CANDIDATE_TEST_NATIVE_VARIANTS.is_empty(),
        "No actual reviewed Native test candidate is compiled in this launcher");
    let mut t = checked(base, c, o)?;
    if action==Action::Prepare && !t.prepared && t.own.enginehook_sha256==BASE_HOST_SHA {
        ensure!(native_update::target(launch_variants(o.candidate_test),BASE_HOST_SHA)?.is_some(),
            "No compatible managed Reborn Native update is available for this stock runtime; do not prepare the full converted cache yet.");
    }
    let scope = native_settings_scope(&t.p, &t.own, &t.selected_runtime);
    verify_expected_native_settings(o, &scope, t.settings_file.as_deref())?;
    let pending_restart_quality=if action==Action::Play{
        let pending=restart_quality::Pending::load(&t.p)?;
        match (pending.as_ref(),effective.native_restart_quality_choice.as_ref()){
            (Some(pending),Some(choice))=>{
                pending.verify(&t.p,&scope,t.settings_file.as_deref(),choice)?;
                if choice.decision.applies(){
                    ensure!(effective.expected_settings_revision.is_some(),"Review the exact current Native settings revision before accepting queued quality");
                    ensure!(t.prepared,"Prepare the verified Native runtime first");
                    let mut request=product_graphics::saved_off_request(pending.quality(),t.settings_file.as_deref().and_then(product_graphics::configured_owned_resolution).context("Saved product resolution missing")?);
                    request.frame_generation=choice.frame_generation.context("Select the actual target Frame Generation mode before Play")?;
                    let variant=t.selected_runtime.variant.context("No verified managed Native runtime for queued quality")?;
                    let local=product_provider::verify_installed_for(&t.p,request.quality.family())?
                        .context("The selected queued quality's licensed local provider is unavailable; request retained")?;
                    t.product_candidate=Some(product_graphics::ProductCandidate::prepare(&t.p,&t.selected_runtime.path,variant,local,request,effective.native_display_mode,effective.candidate_test)?);
                    effective.product_graphics=Some(request);effective.apply_settings=true;
                }
            }
            (None,None)=>{},
            _=>anyhow::bail!("Review the queued Native DLSS quality request before Play; none is applied automatically"),
        }
        pending
    }else{None};
    let o=&effective;
    verify_expected_native_settings(o, &scope, t.settings_file.as_deref())?;
    ensure!(t.product_candidate.is_none()||action==Action::Play,"Product graphics apply through ordinary Native Play; select a stock profile for preparation/update/benchmark");
    ensure!(o.native_title_aggregate_edits.is_empty()||action==Action::Play&&t.prepared,
        "Native title aggregate settings apply only on a prepared ordinary Native Play");
    desired_checked_settings(&t.p,t.settings_file.as_deref(),o,t.product_candidate.as_ref(),&t.selected_runtime)?;
    let verify_only_update=action==Action::Update
        &&native_update::available_release(&t).is_some_and(|release|release.reuse_verify_only_v1);
    let b = t.pressure.blockers_for_plan(o,t.remaining,action,verify_only_update);
    ensure!(b.is_empty(), "{}", b.join(" "));
    ensure!(
        action == Action::Prepare || t.prepared,
        "Prepare Native data before Play, Benchmark, Update or optional prewarm"
    );
    let full_known = if action == Action::FullKnown {
        ensure!(!o.apply_settings,"Apply graphics choices separately before full-known precompile");
        Some(full_known::Session::plan(&t)?)
    } else { None };
    let migration = if action == Action::Update {
        ensure!(!o.apply_settings, "Apply pending graphics changes separately before updating Native");
        let plan=native_update::Migration::plan(&t,o.local_native_candidate_archive.clone())?;
        ensure!(plan.verify_only()==verify_only_update,"Native update verification protocol changed during admission");
        Some(plan)
    } else { None };
    // Independent menu admission on actual managed Play, including stock
    // Native/FSR4/Rockstar. No DLSS/FG capability is inferred from this.
    let own_menu=if action==Action::Play{
        product_graphics::verified_own_menu(&t.p,&t.selected_runtime,o.candidate_test)?
    }else{None};
    ensure!(t.product_candidate.is_none()||own_menu.is_some(),
        "Product Play requires the actual sealed own-menu package");
    if action==Action::Play&&t.selected_runtime.variant.is_some_and(|v|v.activation_scheme==variant_revision::Scheme::Package3){
        ensure!(own_menu.is_some(),"Package-qualified Native Play requires its authenticated own-menu pin");
    }
    let shared_saves=if action==Action::Play{
        shared_saves::Scope::plan(&t.p,&t.own,&t.selected_runtime,c,o)?
    }else{
        ensure!(o.native_shared_save_resolution.is_none(),"Shared save conflict resolution only applies on Play");
        None
    };
    let p = t.p;
    // Preparation always uses canonical stock and stock receipts; a reviewed
    // Reborn runtime shares the completed cache only after normal prewarm proof.
    let run_runtime=if let Some(ref m) = migration { &m.runtime }
        else if action==Action::Prepare { &p.runtime }else{ &t.selected_runtime.path };
    let mut command=crate::platform::command(run_runtime.join("enginehook.exe"));
    command.current_dir(run_runtime);
    for (key, _) in std::env::vars_os() {
        let upper = key.to_string_lossy().to_ascii_uppercase();
        if ["ENGINEHOOK_", "LARP_", "VODKA_", "REBORN_NATIVE_", "REBORN_SHARED_"]
            .iter()
            .any(|k| upper.starts_with(k))
        {
            command.env_remove(key);
        }
    }
    command
        .env("ENGINEHOOK_HOME", &p.data)
        .env("ENGINEHOOK_CACHE_DIR", &p.cache)
        .env("ENGINEHOOK_GAME_DIR", &p.game)
        .env("ENGINEHOOK_CONFIG", &p.config)
        // User-selected Reborn palette; the stock runtime ignores this variable.
        .env("REBORN_NATIVE_THEME", native_theme(&c.theme.preset))
        .env("TEMP", &p.temp)
        .env("TMP", &p.temp);
    command
        .arg(match action {
            Action::Prepare | Action::Prewarm | Action::FullKnown | Action::Update => "prewarm",
            Action::Play => "play",
            Action::Benchmark => "benchmark",
        })
        .arg(p.game.join(GAME_EXE));
    if action == Action::Update {
        // The exact reviewed artifact must expose the read-only reuse mode.
        // Never fall back to ordinary (potentially converting) prewarm.
        command.arg("--reuse-existing");
        if migration.as_ref().is_some_and(|m|m.verify_only()){
            command.arg("--verify-only");
        }
    }
    if action == Action::FullKnown {
        // Optional full-known must not use the potentially converting
        // standalone full-known CLI. Both independently reviewed flags.
        command.arg("--reuse-existing").arg("--full-known");
    }
    if action == Action::Play {
        // Only exact sole own-menu closure omits no-mods. Selecting a
        // stock provider doesn't grant additional generic mod or FG access.
        if let Some(menu)=own_menu{
            for (k,_) in std::env::vars_os(){
                let upper=k.to_string_lossy().to_ascii_uppercase();
                if upper!="REBORN_NATIVE_THEME"&&["REBORN_","VISE_","NGX_","NVSDK_","DLSS_","FFX_","D3D12_","DXVK_"]
                    .iter().any(|prefix|upper.starts_with(prefix)){command.env_remove(k);}
            }
            menu.environment(&mut command);
        }else{command.arg("--no-mods");}
        // For ordinary Native gameplay only; never inherit an unrelated
        // process/pad option, never write Classic preferences.
        command.env("ENGINEHOOK_FULLSCREEN", o.native_display_mode.startup_env());
        if let Some(value) = c.profiles.get(&c.active_profile)
            .and_then(|profile| profile.settings.get("overlay_opacity"))
            .and_then(|s| s.trim_end_matches('%').parse::<u32>().ok())
        {
            command.env("LARP_OVERLAY_OPACITY", value.clamp(40, 100).to_string());
        }
    }
    if action!=Action::Prepare && let Some(variant)=migration.as_ref().map(|m| m.approved).or(t.selected_runtime.variant) {
        if variant.heap_headroom { command.env("REBORN_NATIVE_HEADROOM_MIB","2048"); }
        if variant.dropped_headroom { command.env("REBORN_NATIVE_VRAM_HEADROOM_MIB","2048"); }
        if variant.ram_scratch { command.env("REBORN_NATIVE_RAM_SCRATCH","1"); }
    }
    Ok(Plan {
        paths: p,
        selected_runtime:t.selected_runtime,
        product_candidate:t.product_candidate,
        admitted_product:None,
        own_menu,
        shared_saves,
        product_runtime_observation:product_graphics::ProductRuntimeObservation::default(),
        pending_restart_quality,
        own: t.own,
        existing: t.existing,
        options: o.clone(),
        action,
        command: Some(command),
        remaining: t.remaining,
        migration,
        full_known,
        setup_prewarm_skipped:false,
    })
}
fn rollback_inputs(base: &Path, c: &Config, o: &Options) -> Result<(Paths, Owner)> {
    let (p, _) = check_paths(base, c, o)?;
    check_title(&p)?;
    let package = check_package(&p)?;
    let own = owner(&p, &package);
    ensure!(existing_owner(&p, &own)? && prepared(&p, &own), "No valid prepared Native workspace for rollback");
    Ok((p, own))
}
pub fn rollback_runtime(base: &Path, c: &Config, o: &Options, launcher: &Path) -> Result<()> {
    let (paths, _) = check_paths(base, c, o)?;
    let _lease = crate::instance::lock_install_pair(&paths.runtime, launcher)?;
    let (p, own) = rollback_inputs(base, c, o)?;
    ensure!(p.root == paths.root, "Native workspace changed during rollback");
    native_update::rollback(&p, &own,o.candidate_test)
}

/// Trusted stock stdout only, and only for initial setup. The pinned stock
/// prewarm prints these counts from its pipeline wait callback *after* required
/// pieces, textures and translated-shader preparation. Native window Cancel
/// ends that callback with a distinct line. An outer Cancel/failure is never
/// accepted by the runner merely because this evidence exists.
#[derive(Default)]
pub(crate) struct SetupPipelineEvidence {
    progress:Option<(u64,u64)>,
    skipped:bool,
    invalid:bool,
}
impl SetupPipelineEvidence {
    /// Returns true on the first confirmed optional-pipeline progress line.
    pub(crate) fn observe(&mut self,line:&str)->bool {
        if line=="pipelines      cancelled (stopped); the next launch resumes where it left off" {
            if self.skipped||self.progress.is_none(){self.invalid=true;}
            self.skipped=true;
            return false;
        }
        if line.starts_with("pipelines      list not saved:")
            ||line.contains("preparation    stopped;")
            ||self.skipped&&prewarm_done(line) {
            self.invalid=true;
            return false;
        }
        let Some((a,b))=line.strip_prefix("pipelines        ").and_then(|s|s.split_once(" / ")) else{return false;};
        let number=|s:&str| if !s.is_empty()&&s.bytes().all(|c|c.is_ascii_digit()){s.parse::<u64>().ok()}else{None};
        let (Some(done),Some(total))=(number(a),number(b)) else{return false;};
        if total==0||done>total||self.skipped{self.invalid=true;return false;}
        let first=self.progress.is_none()&&!self.invalid;
        self.progress=Some((done,total));
        first
    }
    pub(crate) fn skipped_after_conversion(&self)->Option<(u64,u64)> {
        if self.skipped&&!self.invalid{self.progress}else{None}
    }
}

/// Prewarm cancellation can exit 0; only the full completion line is evidence.
pub fn prewarm_done(s: &str) -> bool {
    s.starts_with("prewarm        done in ") && s.contains("(pieces ") && s.contains("pipelines ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_revision_binds_workspace_and_exact_ini_snapshot() {
        let p=Paths::new(Path::new(r"D:\Native"),Path::new(r"E:\Game"));
        let own=Owner{schema_version:1,source_commit:"stock".into(),
            enginehook_sha256:"hash".into(),game_dir:p.game.clone(),title_sha256:"title".into()};
        let selected=SelectedNativeRuntime{path:p.runtime.clone(),variant:None};
        let scope=native_settings_scope(&p,&own,&selected);
        let missing=native_settings_revision(&scope,None);
        let empty=native_settings_revision(&scope,Some(""));
        assert_ne!(missing,empty);
        let old="texture_detail = 100\r\n";
        let revision=native_settings_revision(&scope,Some(old));
        for changed in ["texture_detail = 90\r\n","texture_detail = 100\n",
                        "\u{feff}texture_detail = 100\r\n","texture_detail = 100 \r\n"] {
            assert_ne!(revision,native_settings_revision(&scope,Some(changed)));
        }
        let alternate=Paths::new(Path::new(r"F:\Native"),Path::new(r"E:\Game"));
        assert_ne!(scope,native_settings_scope(&alternate,&own,&selected));
        let mut other=own.clone();other.title_sha256="other".into();
        assert_ne!(scope,native_settings_scope(&p,&other,&selected));
        let other_runtime=SelectedNativeRuntime{path:p.root.join("other"),variant:None};
        assert_ne!(scope,native_settings_scope(&p,&own,&other_runtime));
        let mut o=Options::default();
        assert!(verify_expected_native_settings(&o,&scope,Some(old)).is_ok());
        o.apply_settings=true;
        assert!(verify_expected_native_settings(&o,&scope,Some(old)).is_err());
        o.expected_settings_revision=Some(revision);
        assert!(verify_expected_native_settings(&o,&scope,Some(old)).is_ok());
        assert!(verify_expected_native_settings(&o,&scope,Some("texture_detail = 90\r\n")).is_err());
        assert!(verify_expected_native_settings(&o,&scope,None).is_err());
        assert!(verify_expected_native_settings(&o,&native_settings_scope(&alternate,&own,&selected),Some(old)).is_err());
        o.expected_settings_revision=Some(missing);
        assert!(verify_expected_native_settings(&o,&scope,None).is_ok());
        assert!(verify_expected_native_settings(&o,&scope,Some("")).is_err());
        o.expected_settings_revision=Some("bad".into());
        assert!(o.validate().is_err());
    }
    #[test]
    fn product_profile_request_does_not_make_normal_runtime_approved() {
        let mut o = Options::default();
        assert!(o.product_graphics.is_none());
        o.product_graphics = Some(serde_json::from_value(serde_json::json!({
            "upscaler":"dlss-sr","quality":"balanced","frameGeneration":"off"
        })).unwrap());
        assert!(o.validate().is_ok()); // typed shape only, not product approval
        assert!(product_graphics::reviewed_product_profiles(None, None).is_empty());
    }
    #[test]
    fn explicit_scaler_modes() {
        let mut o = Options::default();
        assert_eq!(o.render_scale, 50);
        assert!(o.validate().is_ok());
        o.upscaler = Upscaler::Rockstar;
        assert!(o.validate().is_err());
        o.render_scale = 67;
        assert!(o.validate().is_ok());
        o.upscaler = Upscaler::Native;
        assert!(o.validate().is_err());
        o.render_scale = 100;
        assert!(o.validate().is_ok());
        o.conversion_threads = 2;
        assert!(o.validate().is_err());
    }
    #[test]
    fn fixed_workspace_drive_grammar() {
        for (path, drive) in [
            (r"D:\Reborn-Native", "D:\\"),
            (r"e:\Games\Reborn Native", "E:\\"),
            ("C:/Users/Leo/Reborn Native/", "C:\\"),
            ("Z:/Native-õ©ûþòî", "Z:\\"),
        ] {
            assert_eq!(workspace_drive_name(path).unwrap(), drive, "{path}");
        }
        for path in [
            "", "Native", "D:", r"D:Native", "D:\\", "E:/",
            r"\\server\share\Native", r"\\?\D:\Native", r"\\.\D:\Native",
            r"E:\Native\..\Game", r"F:\.\Native", r"E:\Native\\other",
            r"E:\Native\file:stream", r"E:\Native\bad.",
            r"E:\Native\bad ", r"E:\Native\CON.txt", r"E:\AUX",
            r"E:\folder\LPT1.dat", r"E:\folder\COM┬╣.txt",
            "E:/Native/invalid'path", "E:/Native/invalid?path",
        ] {
            assert!(workspace_drive_name(path).is_err(), "accepted {path}");
        }
        assert!(Options::default().root.as_os_str().is_empty());
    }

    #[test]
    fn volume_generalization_preserves_collision_boundaries() {
        assert!(intersects(Path::new(r"E:\Games"), Path::new(r"e:\games\Reborn")));
        assert!(!intersects(Path::new(r"E:\Native"), Path::new(r"E:\Native-other")));
        assert!(!intersects(Path::new(r"E:\Native"), Path::new(r"D:\Native")));
        assert!(intersects(Path::new(r"\\?\C:\Game"), Path::new(r"c:\Game\Native")));
    }

    #[test]
    fn classic_paths_separate() {
        assert!(intersects(
            Path::new(r"D:\Reborn"),
            Path::new(r"d:\REBORN\cache")
        ));
        assert!(!intersects(
            Path::new(r"D:\Reborn"),
            Path::new(r"D:\Reborn-Native")
        ));
        assert!(intersects(
            Path::new(r"\\?\D:\Reborn"),
            Path::new(r"d:\reborn\data")
        ));
    }
    #[test]
    fn manual_play_does_not_inherit_supervised_resource_limits() {
        let o = Options::default();
        // Even a tiny free-RAM, commit and disk sample is not a
        // benchmark-based admission threshold for prepared gameplay.
        // Real I/O errors, prepared+owner checks, and Stop remain.
        let low = Pressure { total_ram:16 * GIB, free_ram:GIB,
            free_commit:GIB, free_disk:RESERVE-1 };
        assert!(!Action::Play.uses_supervised_resource_limits());
        assert!(low.blockers_for(&o, 0, Action::Play).is_empty());
        for action in [Action::Prepare, Action::Prewarm, Action::FullKnown,
                       Action::Update, Action::Benchmark] {
            assert!(action.uses_supervised_resource_limits());
            assert_eq!(low.blockers_for(&o, 0, action), low.blockers(&o, 0));
            assert!(!low.blockers_for(&o, 0, action).is_empty());
        }
        assert!(low.stop_reason().is_some());
    }
    #[test]
    fn verified_only_update_does_not_need_conversion_memory_opt_in(){
        let o=Options::default();
        assert!(!o.allow_low_memory_smoke);
        let small=Pressure{total_ram:16*GIB,free_ram:3*GIB,free_commit:5*GIB,free_disk:RESERVE+GIB};
        assert!(small.blockers_for_plan(&o,CONVERSION,Action::Update,true).is_empty());
        assert!(!small.blockers_for_plan(&o,0,Action::Update,false).is_empty());
        for action in [Action::Prepare,Action::Prewarm,Action::FullKnown,Action::Benchmark]{
            assert_eq!(small.blockers_for_plan(&o,0,action,true),small.blockers_for(&o,0,action));
            assert!(!small.blockers_for_plan(&o,0,action,true).is_empty());
        }
        // Same actual emergency floor as the existing child supervisor;
        // not permission to proceed with unsafe storage/physical/commit.
        let boundary=Pressure{free_ram:5*GIB/2,free_commit:4*GIB,free_disk:RESERVE,..small};
        assert!(boundary.blockers_for_plan(&o,0,Action::Update,true).is_empty());
        for pressure in [Pressure{free_ram:5*GIB/2-1,..small},
                         Pressure{free_commit:4*GIB-1,..small},Pressure{free_disk:RESERVE-1,..small}]{
            assert!(!pressure.blockers_for_plan(&o,0,Action::Update,true).is_empty());
        }
    }
    #[test]
    fn low_ram_opt_in_does_not_disable_resource_guards() {
        let mut o = Options::default();
        let safe = Pressure {
            total_ram: 16 * GIB,
            free_ram: 7 * GIB,
            free_commit: 10 * GIB,
            free_disk: 220 * GIB,
        };
        assert!(!safe.blockers(&o, CONVERSION).is_empty());
        o.allow_low_memory_smoke = true;
        assert!(safe.blockers(&o, CONVERSION).is_empty());
        assert!(
            !Pressure {
                free_ram: 6 * GIB - 1,
                ..safe
            }
            .blockers(&o, CONVERSION)
            .is_empty()
        );
        assert!(
            Pressure {
                free_disk: RESERVE - 1,
                ..safe
            }
            .stop_reason()
            .is_some()
        );
        assert!(
            Pressure {
                free_ram: 5 * GIB / 2 - 1,
                ..safe
            }
            .stop_reason()
            .is_some()
        );
        assert!(
            Pressure {
                free_commit: 4 * GIB - 1,
                ..safe
            }
            .stop_reason()
            .is_some()
        );
    }
    #[test]
    fn settings_preserve_unmanaged_choices() {
        let o = Options::default();
        let s = update_settings("texture_detail = 90\nunknown = keep\n#comment\n", &o).unwrap();
        for part in [
            "texture_detail = 90",
            "unknown = keep",
            "render_scale = 50",
            "upscaler = fsr",
            "conversion_threads = 1",
        ] {
            assert!(s.contains(part));
        }
        assert!(update_settings("upscaler = fsr\nupscaler = native\n", &o).is_err());
        assert!(
            update_settings("", &o)
                .unwrap()
                .contains("texture_detail = 100")
        );
    }
    #[test]
    fn explicit_shared_native_texture_preference_preserves_existing_until_apply() {
        let old = "texture_detail = 90\nupscaler = fsr\nrender_scale = 50\nconversion_threads = 1\nhdr = off\n";
        let mut o = Options::default();
        assert!(o.native_texture_detail.is_none());
        assert!(desired_settings(Some(old), &o).unwrap().is_none());
        o.native_texture_detail = Some(60);
        // A preference change is staged; actual file update requires explicit
        // apply confirmation. The previous saved Native setting stays intact.
        assert!(desired_settings(Some(old), &o).unwrap().is_none());
        o.apply_settings = true;
        let next = desired_settings(Some(old), &o).unwrap().unwrap();
        assert_eq!(parse_settings(&next).unwrap()["texture_detail"], "60");
        let readback = ObservedSettings::parse(&next).unwrap();
        assert_eq!(readback.texture_detail, "60");
        assert!(desired_settings(Some(&next), &o).unwrap().is_none());
        let first = desired_settings(None, &o).unwrap().unwrap();
        assert_eq!(parse_settings(&first).unwrap()["texture_detail"], "60");
        o.native_texture_detail = None;
        assert_eq!(parse_settings(&update_settings(old, &o).unwrap()).unwrap()["texture_detail"], "90");
        assert_eq!(parse_settings(&update_settings("", &o).unwrap()).unwrap()["texture_detail"], "100");
        o.native_texture_detail = Some(55);
        assert!(o.validate().is_err());
        assert!(desired_settings(Some(old), &o).is_err());
    }
    #[test]
    fn explicit_native_present_mode_is_separate_and_preserves_saved_native_value() {
        let old = "present = tearing\nupscaler = fsr\nrender_scale = 50\nconversion_threads = 1\nhdr = off\n";
        let mut o = Options::default();
        assert_eq!(ObservedSettings::parse(old).unwrap().present_mode, "tearing");
        assert!(desired_settings(Some(old), &o).unwrap().is_none());
        o.native_present_mode = Some(NativePresentMode::Vsync);
        assert!(desired_settings(Some(old), &o).unwrap().is_none());
        o.apply_settings = true;
        let next = desired_settings(Some(old), &o).unwrap().unwrap();
        assert_eq!(parse_settings(&next).unwrap()["present"], "vsync");
        assert_eq!(ObservedSettings::parse(&next).unwrap().present_mode, "vsync");
        assert!(desired_settings(Some(&next), &o).unwrap().is_none());
        let first = desired_settings(None, &o).unwrap().unwrap();
        assert_eq!(parse_settings(&first).unwrap()["present"], "vsync");
        o.native_present_mode = None;
        assert_eq!(parse_settings(&update_settings(old, &o).unwrap()).unwrap()["present"], "tearing");
        assert_eq!(ObservedSettings::parse(&update_settings("", &o).unwrap()).unwrap().present_mode, "tearing");
        assert!(ObservedSettings::parse("present = unsupported\n").unwrap().require_stock_safe().is_err());
        assert_eq!(serde_json::to_string(&NativePresentMode::Tearing).unwrap(), "\"tearing\"");
        assert!(serde_json::from_str::<NativePresentMode>("\"off\"").is_err());
    }
    #[test]
    fn native_fps_cap_matches_actual_host_file_grammar() {
        for good in ["auto","uncapped","20","20.001","59.94","60","71.991","60.5","1000","1000.000"] {
            assert!(valid_native_fps_cap(good),"{good}");
        }
        for bad in ["19","19.999","1000.001","0","-60","+60","60fps","",".","60.",".5","60.1234","6e1","Auto","99999999999"," 60","60 "] {
            assert!(!valid_native_fps_cap(bad),"{bad:?}");
        }
        let mut o = Options::default();
        let old = "fps_cap = 59.94\nupscaler = fsr\nrender_scale = 50\nconversion_threads = 1\nhdr = off\n";
        assert!(desired_settings(Some(old), &o).unwrap().is_none());
        o.native_fps_cap = Some("uncapped".into());
        assert!(desired_settings(Some(old), &o).unwrap().is_none());
        o.apply_settings = true;
        let new = desired_settings(Some(old), &o).unwrap().unwrap();
        assert_eq!(parse_settings(&new).unwrap()["fps_cap"], "uncapped");
        assert_eq!(ObservedSettings::parse(&new).unwrap().fps_cap, "uncapped");
        assert!(desired_settings(Some(&new), &o).unwrap().is_none());
        assert_eq!(parse_settings(&desired_settings(None, &o).unwrap().unwrap()).unwrap()["fps_cap"], "uncapped");
        o.native_fps_cap = None;
        assert_eq!(parse_settings(&update_settings(old, &o).unwrap()).unwrap()["fps_cap"], "59.94");
        assert_eq!(parse_settings(&update_settings("", &o).unwrap()).unwrap()["fps_cap"], "60");
        o.native_fps_cap = Some("9999".into());
        assert!(o.validate().is_err());
    }

    #[test]
    fn product_inspection_scope_is_explicit_and_never_crosses_review_contexts() {
        use NativeProductProbeScope::*;
        assert_eq!(inspected_product_scope(true,true,false,false),Some(Production));
        assert_eq!(inspected_product_scope(true,true,true,true),Some(Candidate));
        for (prepared,managed,requested,scope) in [
            (false,true,false,false),(true,false,false,false),
            (true,true,true,false),(true,true,false,true),
        ] {assert_eq!(inspected_product_scope(prepared,managed,requested,scope),None);}
        assert_eq!(serde_json::to_value(Production).unwrap(),serde_json::json!("production"));
        assert_eq!(serde_json::to_value(Candidate).unwrap(),serde_json::json!("candidate"));
    }

    #[test]
    fn normal_native_borderless_default_and_explicit_windowed_roundtrip() {
        assert_eq!(Options::default().native_display_mode, NativeDisplayMode::Borderless);
        let o:Options=serde_json::from_value(serde_json::json!({"nativeDisplayMode":"windowed"})).unwrap();
        assert_eq!(o.native_display_mode, NativeDisplayMode::Windowed);
        assert_eq!(o.native_display_mode.startup_env(), "0");
        assert_eq!(NativeDisplayMode::Borderless.startup_env(), "1");
        assert_eq!(serde_json::to_value(&o).unwrap()["nativeDisplayMode"], "windowed");
        assert!(serde_json::from_value::<Options>(serde_json::json!({"nativeDisplayMode":"exclusive"})).is_err());
    }
    #[test]
    fn f10_changes_are_authoritative_without_explicit_apply() {
        let old = "defaults = 2\r\ninternal_resolution = 2160p # F10\r\nupscaler = fsr\r\nrender_scale = 59%\r\nfps_cap = 90\r\nfsr4_model = int8-lite\r\ntexture_detail = 80\r\nconversion_threads = 1\r\nhdr = off\r\n";
        let o = Options::default();
        let seen = ObservedSettings::parse(old).unwrap();
        assert_eq!(seen.resolution, "2160p");
        assert_eq!(seen.upscaler, "fsr4");
        assert_eq!(seen.render_scale, Some(59));
        assert_eq!(seen.raw_render_scale, "59%");
        assert!(!seen.launcher_representable);
        assert!(desired_settings(Some(old), &o).unwrap().is_none());
    }
    #[test]
    fn native_activation_is_compile_time_profile_pinned_not_receipt_trust() {
        let mut approved=ApprovedNativeVariant{
            activation_scheme:variant_revision::Scheme::Legacy2,
            commit:"0123456789abcdef0123456789abcdef01234567",source_tree:"test-tree",sha256:"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            native_profile:NativeBuildProfile::Release,build_marker:"test-marker",build_receipt_sha256:"test-build",
            package_receipt_sha256:"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",vendor_manifest_sha256:"test-vendors",vendor_files:&[],
            heap_headroom:false,dropped_headroom:false,ram_scratch:false,managed:None,managed_latest:false,
        };
        let mut request=ActiveNativeVariant{schema_version:2,source_commit:approved.commit.into(),enginehook_sha256:approved.sha256.into(),native_profile:NativeBuildProfile::Release,package_receipt_sha256:None};
        assert_eq!(approved_native_variant(&request,&[approved]).unwrap(),approved);
        assert!(approved_native_variant(&request,&[]).is_err());
        assert!(approved_native_variant(&request,&[approved,approved]).is_err());
        assert_eq!(variant_dir_name(&approved).unwrap(),"0123456789ab-release");
        request.native_profile=NativeBuildProfile::ReleaseLowmem;
        assert!(approved_native_variant(&request,&[approved]).is_err());
        approved.native_profile=NativeBuildProfile::ReleaseLowmem;
        assert_eq!(approved_native_variant(&request,&[approved]).unwrap(),approved);
        assert_eq!(variant_dir_name(&approved).unwrap(),"0123456789ab-release-lowmem");
        request.enginehook_sha256="different".into();
        assert!(approved_native_variant(&request,&[approved]).is_err());
        request.enginehook_sha256=approved.sha256.into();
        request.schema_version=1;
        assert!(approved_native_variant(&request,&[approved]).is_err());
        assert_eq!(APPROVED_NATIVE_VARIANTS.len(),6);
        assert!(!APPROVED_NATIVE_VARIANTS[0].managed_latest&&!APPROVED_NATIVE_VARIANTS[1].managed_latest);
        assert_eq!(APPROVED_NATIVE_VARIANTS[2].package_receipt_sha256,"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2");
        assert_eq!(APPROVED_NATIVE_VARIANTS[3].package_receipt_sha256,"44fbd440744f0c41dd00a598c957f0a29e3c43995dd3e9d3a52ca74459012d30");
        assert_eq!(APPROVED_NATIVE_VARIANTS[0].sha256,"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd");
        assert_eq!(APPROVED_NATIVE_VARIANTS[0].package_receipt_sha256,"15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7");
        assert_eq!(APPROVED_NATIVE_VARIANTS[0].managed.unwrap().stock_sha256,LEGACY_BASE_HOST_SHA);
        assert_eq!(APPROVED_NATIVE_VARIANTS[1].sha256,"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd");
        assert_eq!(APPROVED_NATIVE_VARIANTS[1].package_receipt_sha256,"f4f207978c5d79651d5ec73705dcc80440c63d8368b0fdfef8a0db32970af506");
        assert_eq!(APPROVED_NATIVE_VARIANTS[1].managed.unwrap().stock_sha256,BASE_HOST_SHA);
        assert_eq!(CANDIDATE_TEST_NATIVE_VARIANTS.is_empty(),!cfg!(feature="native-v121-hotfix-review"));
        assert_eq!(CANDIDATE_TEST_DATA_PINS.is_empty(),!cfg!(feature="native-v121-hotfix-review"));
    }

    #[test]
    fn cache_scan_counts_converted_data_only_but_validates_other_files() {
        let root=std::env::temp_dir().join(format!("reborn-native-cache-scan-{}",std::process::id()));
        assert!(!root.exists());
        assert_eq!(scan_cache(&root).unwrap(),0);
        std::fs::create_dir(&root).unwrap();
        let converted=root.join("enginehook");
        std::fs::create_dir(&converted).unwrap();
        let a=converted.join("store.data");
        let b=root.join("other.data");
        std::fs::write(&a,[1u8;7]).unwrap();
        std::fs::write(&b,[2u8;13]).unwrap();
        assert_eq!(scan_cache(&root).unwrap(),7);
        std::fs::remove_file(&a).unwrap();
        std::fs::remove_file(&b).unwrap();
        std::fs::remove_dir(&converted).unwrap();
        std::fs::remove_dir(&root).unwrap();
    }

    #[test]
    fn native_neural_routes_are_distinct_and_never_claim_active_support() {
        let caps=capabilities();
        let official=caps.iter().find(|c| c.feature.contains("RTX 50 Series")).unwrap();
        let community=caps.iter().find(|c| c.feature.contains("RTX 20/30/40")).unwrap();
        assert_eq!(official.status,"notIntegrated");
        assert_eq!(community.status,"notIntegrated");
        assert_ne!(official.feature,community.feature);
    }
    #[test]
    fn native_theme_passes_only_reviewed_reborn_palettes() {
        assert_eq!(native_theme("ember"), "tidal");
        assert_eq!(native_theme("obsidian"), "obsidian");
        assert_eq!(native_theme("void"), "void");
        assert_eq!(native_theme("paper"), "void");
        assert_eq!(native_theme("arbitrary"), "void");
    }
    #[test]
    fn explicit_apply_updates_only_managed_selections() {
        let old = "internal_resolution = 2160p\nupscaler = native\nrender_scale = 50\nconversion_threads = 1\nhdr = off\nfps_cap = 90\ntexture_detail = 80\nfsr4_model = int8-lite\ntitle.water_lighting = high\n";
        let observed = ObservedSettings::parse(old).unwrap();
        assert_eq!(observed.render_scale, Some(100));
        let mut o = Options::default();
        o.apply_settings = true;
        let s = desired_settings(Some(old), &o).unwrap().unwrap();
        for part in [
            "internal_resolution = 1440p",
            "upscaler = fsr",
            "render_scale = 50",
            "fps_cap = 90",
            "texture_detail = 80",
            "fsr4_model = int8-lite",
            "title.water_lighting = high",
        ] {
            assert!(s.contains(part), "missing {part}");
        }
    }
    #[test]
    fn safety_blockers_never_silently_overwrite_f10_values() {
        let old = "conversion_threads = auto\nhdr = on\nupscaler = native\n";
        let mut o = Options::default();
        let observed = ObservedSettings::parse(old).unwrap();
        assert_eq!(observed.conversion_threads, "auto");
        assert_eq!(observed.hdr, "on");
        assert!(desired_settings(Some(old), &o).is_err());
        o.apply_settings = true;
        let s = desired_settings(Some(old), &o).unwrap().unwrap();
        assert!(s.contains("conversion_threads = 1") && s.contains("hdr = off"));
        o.apply_settings = false;
        assert!(desired_settings(Some(&s), &o).unwrap().is_none());
        assert!(
            desired_settings(None, &o)
                .unwrap()
                .unwrap()
                .contains("render_scale = 50")
        );
        assert!(
            desired_settings(Some("conversion_threads = 1\nupscaler = unsupported\n"), &o).is_err()
        );
    }

    #[test]
    fn stock_path_guard_refuses_external_fidelityfx_without_mutating_player_settings() {
        let base = "conversion_threads = 1\nupscaler = fsr\nrender_scale = 50\n";
        let mut o = Options::default();
        for suffix in ["", "fsr4_dll_dir = \n", "fsr4_dll_dir = \"\" # comment\n", "fsr4_dll_dir = \"   \"\n"] {
            let old = format!("{base}{suffix}");
            let observed = ObservedSettings::parse(&old).unwrap();
            assert!(!observed.external_fidelityfx_dir);
            assert!(desired_settings(Some(&old), &o).unwrap().is_none());
        }
        for dir in ["D:/outside", "\"D:/my#upscaler\"", ".", "\".\"", "\"", "'D:/unknown'"] {
            let old = format!("{base}fsr4_dll_dir = {dir}\n");
            let observed = ObservedSettings::parse(&old).unwrap();
            assert!(observed.external_fidelityfx_dir);
            assert!(!observed.launcher_representable);
            assert!(desired_settings(Some(&old), &o).is_err());
            o.apply_settings = true;
            assert!(desired_settings(Some(&old), &o).is_err(),
                "explicit stock settings apply must preserve and refuse the unsupported directory");
            o.apply_settings = false;
        }
        assert!(ObservedSettings::parse(&format!("{base}fsr4_dll_dir=\nfsr4_dll_dir=D:/outside\n")).is_err());
    }

    #[test]
    fn final_asset_manifest_requires_matching_length_and_generation() {
        let mut h = [0u8; 64];
        h[..8].copy_from_slice(b"EHASSETM");
        h[8..12].copy_from_slice(&1u32.to_le_bytes());
        h[12..16].copy_from_slice(&1u32.to_le_bytes());
        h[16..24].copy_from_slice(&2u64.to_le_bytes());
        h[24..32].copy_from_slice(&8192u64.to_le_bytes());
        h[48..56].copy_from_slice(&3u64.to_le_bytes());
        assert_eq!(final_manifest(&h, 64 + 2 * 56).unwrap(), (3, 8192));
        assert!(final_manifest(&h, 64 + 56).is_err());
        h[12..16].copy_from_slice(&0u32.to_le_bytes());
        assert!(final_manifest(&h, 64 + 2 * 56).is_err());
    }

    #[test]
    fn initial_setup_skip_requires_trusted_optional_stage_and_terminal_line() {
        let cancelled="pipelines      cancelled (stopped); the next launch resumes where it left off";
        let mut trace=SetupPipelineEvidence::default();
        assert!(!trace.observe("shaders          4 / 8"));
        assert!(trace.skipped_after_conversion().is_none());
        assert!(!trace.observe(cancelled));
        assert!(trace.skipped_after_conversion().is_none());
        let mut trace=SetupPipelineEvidence::default();
        assert!(trace.observe("pipelines        4 / 8"));
        assert!(!trace.observe("pipelines        5 / 8"));
        assert!(trace.skipped_after_conversion().is_none());
        assert!(!trace.observe(cancelled));
        assert_eq!(trace.skipped_after_conversion(),Some((5,8)));
        assert!(!trace.observe("pipelines        6 / 8"));
        assert!(trace.skipped_after_conversion().is_none());
        for line in ["pipelines      list not saved: failed","preparation    stopped; the next launch resumes where it left off"] {
            let mut trace=SetupPipelineEvidence::default();
            assert!(trace.observe("pipelines        0 / 8"));
            trace.observe(line);
            trace.observe(cancelled);
            assert!(trace.skipped_after_conversion().is_none());
        }
        let mut trace=SetupPipelineEvidence::default();
        assert!(!trace.observe("pipelines        9 / 8"));
        trace.observe(cancelled);
        assert!(trace.skipped_after_conversion().is_none());
    }
    #[test]
    fn partial_prewarm_is_not_completion() {
        assert!(!prewarm_done("prewarm        dry run done in 1.0 s"));
        assert!(!prewarm_done("prewarm        cancelled"));
        assert!(prewarm_done(
            "prewarm        done in 1.0 s (pieces 0.0 s, textures 0.0 s, shaders 0.0 s, pipelines 0.0 s)"
        ));
        assert!(valid_stamp(&format!(
            "{STAMP_VERSION}\nimage {BLAKE}\nstore 1122334455667788 x.ttpf\n"
        )));
        assert!(!valid_stamp(&format!(
            "{STAMP_VERSION}\nimage other\nstore 1122334455667788 x.ttpf\n"
        )));
        assert!(!asset_dir("../assets"));
        assert!(asset_dir("assets-1234567890abcdef"));
    }
}

/// A Native-specific job object, not the Classic window/stop protocol. Assign
/// the initially suspended process before any children can be created. The
/// reviewed EngineHook classes are EngineHookPreparation and sgaWindowClass.
#[cfg(windows)]
pub struct Job {
    handle: std::os::windows::io::OwnedHandle,
    sent: std::collections::HashSet<isize>,
}
#[cfg(windows)]
impl Job {
    fn raw(&self) -> windows::Win32::Foundation::HANDLE {
        use std::os::windows::io::AsRawHandle;
        windows::Win32::Foundation::HANDLE(self.handle.as_raw_handle())
    }
    pub fn spawn(
        cmd: Command,
        lease: &mut crate::instance::Installation,
    ) -> Result<(Self, std::process::Child)> {
        Self::spawn_owned(cmd,lease,false)
    }
    // Ordinary local provider setup requires a real visible user console.
    // No input redirection or automated terms acceptance.
    pub fn spawn_local_provider_console(cmd:Command,lease:&mut crate::instance::Installation)
        ->Result<(Self,std::process::Child)>{
        Self::spawn_owned(cmd,lease,true)
    }
    #[cfg(feature = "native-sr-private-review")]
    pub fn spawn_private_console(
        cmd: Command,
        lease: &mut crate::instance::Installation,
    ) -> Result<(Self, std::process::Child)> {
        Self::spawn_owned(cmd,lease,true)
    }
    fn spawn_owned(
        mut cmd: Command,
        lease: &mut crate::instance::Installation,
        private_console: bool,
    ) -> Result<(Self, std::process::Child)> {
        use std::os::windows::{
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
            process::CommandExt,
        };
        use windows::Win32::{
            Foundation::HANDLE,
            System::{
                Diagnostics::ToolHelp::{
                    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
                    Thread32Next,
                },
                JobObjects::{
                    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                    SetInformationJobObject,
                },
                Threading::{
                    CREATE_NEW_CONSOLE, CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread,
                    THREAD_SUSPEND_RESUME,
                },
            },
        };
        let h = unsafe { CreateJobObjectW(None, windows::core::PCWSTR::null())? };
        let job = Self {
            handle: unsafe { OwnedHandle::from_raw_handle(h.0) },
            sent: Default::default(),
        };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        unsafe {
            SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            )?;
        }
        use std::process::Stdio;
        if private_console {
            // User must type into an ordinary newly-created console; no IPC
            // pipe or inherited redirected input may convey acceptance.
            cmd.creation_flags(CREATE_NEW_CONSOLE.0 | CREATE_SUSPENDED.0);
        } else {
            cmd.creation_flags(CREATE_NO_WINDOW.0 | CREATE_SUSPENDED.0)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
        }
        let mut child = lease.spawn(cmd).context("Starting isolated Native renderer")?;
        if let Err(e) = unsafe { AssignProcessToJobObject(h, HANDLE(child.as_raw_handle())) } {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e).context("Native process-tree supervision unavailable");
        }
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)? };
        let _snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot.0) };
        let mut entry = THREADENTRY32 {
            dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        unsafe {
            Thread32First(snapshot, &mut entry)?;
        }
        while entry.th32OwnerProcessID != child.id() {
            entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
            unsafe {
                Thread32Next(snapshot, &mut entry)?;
            }
        }
        let th = unsafe { OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID)? };
        let _th = unsafe { OwnedHandle::from_raw_handle(th.0) };
        ensure!(
            unsafe { ResumeThread(th) } != u32::MAX,
            "Cannot resume isolated Native renderer"
        );
        Ok((job, child))
    }
    pub fn active(&self) -> Result<bool> {
        use windows::Win32::System::JobObjects::{
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation,
            QueryInformationJobObject,
        };
        let mut a = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        unsafe {
            QueryInformationJobObject(
                Some(self.raw()),
                JobObjectBasicAccountingInformation,
                (&raw mut a).cast(),
                std::mem::size_of_val(&a) as u32,
                None,
            )?;
        }
        Ok(a.ActiveProcesses != 0)
    }
    pub fn kill(&self) -> Result<()> {
        unsafe {
            windows::Win32::System::JobObjects::TerminateJobObject(self.raw(), 1)?;
        }
        Ok(())
    }
    pub fn request_close(&mut self) {
        use std::os::windows::io::{FromRawHandle, OwnedHandle};
        use windows::{
            Win32::{
                Foundation::{HWND, LPARAM, WPARAM},
                System::{
                    JobObjects::IsProcessInJob,
                    Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
                },
                UI::WindowsAndMessaging::{
                    EnumWindows, GA_ROOTOWNER, GetAncestor, GetClassNameW,
                    GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
                },
            },
            core::BOOL,
        };
        extern "system" fn visit(hwnd: HWND, param: LPARAM) -> BOOL {
            // SAFETY: synchronous EnumWindows, valid Job borrow; never
            // dereference a foreign window or signal a process outside our job.
            let job = unsafe { &mut *(param.0 as *mut Job) };
            if job.sent.contains(&(hwnd.0 as isize)) {
                return true.into();
            }
            let mut class = [0u16; 64];
            let n = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;
            if !["EngineHookPreparation", "sgaWindowClass"]
                .iter()
                .any(|s| class[..n].iter().copied().eq(s.encode_utf16()))
            {
                return true.into();
            }
            if unsafe { GetAncestor(hwnd, GA_ROOTOWNER) } != hwnd {
                return true.into();
            }
            let mut pid = 0;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            if let Ok(h) = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
                let _handle = unsafe { OwnedHandle::from_raw_handle(h.0) };
                let mut member = BOOL::default();
                if unsafe { IsProcessInJob(h, Some(job.raw()), &mut member) }.is_ok()
                    && member.as_bool()
                    && unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
                {
                    job.sent.insert(hwnd.0 as isize);
                }
            }
            true.into()
        }
        unsafe {
            let _ = EnumWindows(Some(visit), LPARAM(self as *mut Job as isize));
        }
    }
}

#[cfg(test)]
mod dual_stock_identity_tests {
    use super::*;
    #[test]
    fn only_exact_reviewed_stock_receipt_and_bytes_are_accepted() {
        assert!(stock_host_matches(LEGACY_BASE_HOST_SHA, LEGACY_BASE_HOST_SHA));
        assert!(stock_host_matches(BASE_HOST_SHA, BASE_HOST_SHA));
        assert!(!stock_host_matches(LEGACY_BASE_HOST_SHA, BASE_HOST_SHA));
        assert!(!stock_host_matches(BASE_HOST_SHA, LEGACY_BASE_HOST_SHA));
        assert!(!stock_host_matches("unreviewed", "unreviewed"));
    }
}
