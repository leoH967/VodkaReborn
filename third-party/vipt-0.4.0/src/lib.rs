//! VIPT 0.4.0, integrated into Vodka Reborn from noasden/VIPT tag v0.4.0
 //! (04050fd6e499cd8962dada684a4a975eaad2716d; GPL-3.0-only).
 //! This library attaches only to Reborn's own graphics APIs when selected.
mod clock;
mod drawn;
mod full_pt;
mod guides;
mod hook;
mod host;
mod list;
mod maps;
mod names;
mod ngx;
mod numbers;
mod part;
mod root;
mod rt;
mod watch;

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::{Acquire, Release}};

pub(crate) const SETTINGS: &str = "settings.txt";
static FOLDER: OnceLock<PathBuf> = OnceLock::new();
static ACTIVE: AtomicBool = AtomicBool::new(false);
fn mirrors_are_half() -> bool { false } // LMB-only option, not Reborn.
pub(crate) fn folder() -> Option<PathBuf> { FOLDER.get().cloned() }
pub fn active() -> bool { ACTIVE.load(Acquire) }
pub use full_pt::menu::{Status, status, turn, side_by_side, take, PROFILES, hotkeys_ready, hotkey};

/// Called once before Reborn creates its graphics device or starts native mods.
/// A partially installed hook is not safe to retry; fail before starting gameplay.
pub fn initialize(dir: PathBuf) -> Result<(), &'static str> {
    if active() { return Ok(()) }
    if std::env::var("VODKA_PT_FULL").as_deref() == Ok("1") {
        return Err("Refusing two path tracing engines in one run");
    }
    if !dir.is_absolute() || !dir.is_dir() || !dir.join(SETTINGS).is_file() {
        return Err("VIPT 0.4.0 settings folder is missing");
    }
    if std::env::var("LARP_NAME_OBJECTS").as_deref() != Ok("1") {
        return Err("VIPT 0.4.0 needs named host graphics objects");
    }
    FOLDER.set(dir).map_err(|_| "VIPT 0.4.0 already attempted initialization")?;
    full_pt::load_initial_settings();
    let device = watch::begin();
    let denoiser = ngx::begin();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), device, denoiser, "Reborn VIPT integration");
    if !(device && denoiser) { return Err("VIPT 0.4.0 could not attach to the Reborn graphics APIs") }
    ACTIVE.store(true, Release);
    Ok(())
}