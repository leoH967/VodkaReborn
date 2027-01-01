//! Startup-only shared profile read: the caller supplies its trusted settings path.
//! Reading never creates, repairs or replaces files; unsupported/invalid stays legacy.
use super::{Map, Renderer};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
const MAX_PROFILE_BYTES: u64 = 64 * 1024;

pub fn sidecar_path(settings_path: &Path, renderer: Renderer) -> PathBuf {
    settings_path.with_file_name(match renderer {
        Renderer::Classic => "reborn-hotkeys-classic.ini",
        Renderer::Native => "reborn-hotkeys-native.ini",
    })
}

pub enum Loaded {
    Absent,
    Valid(Map),
    Refused(String),
}

pub fn read(settings_path: &Path, legacy: &Map) -> Loaded {
    let path = sidecar_path(settings_path, legacy.renderer());
    let file = match std::fs::File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Loaded::Absent,
        Err(e) => return Loaded::Refused(e.to_string()),
    };
    let mut text = String::new();
    if let Err(e) = file.take(MAX_PROFILE_BYTES+1).read_to_string(&mut text) {
        return Loaded::Refused(e.to_string());
    }
    if text.len() as u64 > MAX_PROFILE_BYTES || text.contains('\0') {
        return Loaded::Refused("invalid hotkey profile size/content".into());
    }
    let mut map = legacy.clone();
    match map.load(&text) {
        Ok(()) => Loaded::Valid(map),
        Err(e) => Loaded::Refused(format!("{e:?}")),
    }
}
