use std::{fs, path::{Path, PathBuf}, sync::{Mutex, OnceLock}};

use anyhow::Result;
use tauri::{AppHandle, Manager, Window, image::Image};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{CreateIconFromResourceEx, ICON_BIG, LR_DEFAULTCOLOR, SendMessageW, WM_SETICON},
};

use crate::{Launcher, config::{Config, Theme}, settings};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThemeIcon {
    Tidal,
    Obsidian,
    Void,
}

impl ThemeIcon {
    pub(crate) fn for_theme(theme: Option<&Theme>) -> Self {
        match theme.map(|theme| theme.preset.as_str()) {
            Some("void") => Self::Void,
            None | Some("obsidian") => Self::Obsidian,
            _ => Self::Tidal,
        }
    }

    pub(crate) fn window(self) -> Image<'static> {
        let rgba = match self {
            Self::Tidal => include_bytes!("../../../icons/tidal.rgba"),
            Self::Obsidian => include_bytes!("../../../icons/obsidian.rgba"),
            Self::Void => include_bytes!("../../../icons/void.rgba"),
        };
        Image::new(rgba, 64, 64)
    }

    fn asset(self) -> (&'static str, &'static [u8]) {
        match self {
            Self::Tidal => ("tidal-r2.ico", include_bytes!("../../../icons/tidal.ico")),
            Self::Obsidian => ("obsidian-r2.ico", include_bytes!("../../../icons/obsidian.ico")),
            Self::Void => ("void-r1.ico", include_bytes!("../../../icons/void.ico")),
        }
    }

    pub(crate) fn taskbar(self, window: &Window) {
        // Tauri sets ICON_SMALL. Windows also uses ICON_BIG for task switching
        // and the taskbar. Cache one process-owned handle per theme.
        static TIDAL: OnceLock<Option<usize>> = OnceLock::new();
        static OBSIDIAN: OnceLock<Option<usize>> = OnceLock::new();
        static VOID: OnceLock<Option<usize>> = OnceLock::new();
        let cache = match self { Self::Tidal => &TIDAL, Self::Obsidian => &OBSIDIAN, Self::Void => &VOID };
        let Some(icon) = *cache.get_or_init(|| {
            let (_, bytes) = self.asset();
            let entry = bytes[6..].chunks_exact(16).take(7)
                .find(|entry| entry[0] == 64 && entry[1] == 64)?;
            let length = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
            let offset = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
            let payload = bytes.get(offset..offset.checked_add(length)?)?;
            // The checked range contains one embedded ICO image.
            unsafe { CreateIconFromResourceEx(payload, true, 0x0003_0000, 64, 64, LR_DEFAULTCOLOR) }
                .ok().map(|icon| icon.0 as usize)
        }) else { return };
        let frame = window.clone();
        let _ = window.run_on_main_thread(move || {
            if let Ok(hwnd) = frame.hwnd() {
                // The icon handle remains valid for this process.
                unsafe { SendMessageW(HWND(hwnd.0), WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(icon as isize))) };
            }
        });
    }

    fn shortcut_asset(self, base: &Path) -> Result<PathBuf> {
        let (name, icon) = self.asset();
        let path = base.join("launcher-icons").join(name);
        if !fs::read(&path).is_ok_and(|current| current == icon) {
            settings::atomic_write(&path, icon)?;
        }
        Ok(path)
    }
}

pub(crate) fn sync_desktop(app: &AppHandle) {
    static DESKTOP: Mutex<()> = Mutex::new(());
    let app = app.clone();
    // Serialize shell writes and use the current saved choice once inside the
    // lock. A rapid second theme change cannot leave the older icon on disk.
    std::thread::spawn(move || {
        let _lock = DESKTOP.lock().unwrap_or_else(|error| error.into_inner());
        if let Err(error) = sync_shortcut(&app) {
            eprintln!("Could not update the launcher shortcut icon: {error:#}");
        }
    });
}

fn sync_shortcut(app: &AppHandle) -> Result<()> {
    let desktop = app.path().desktop_dir()?;
    let path = desktop.join(super::shortcut::NAME);
    if !path.is_file() {
        return Ok(());
    }
    let exe = super::instance::launcher_path(app)?;
    let state = app.state::<Launcher>();
    let config = Config::read_saved(&state.base)?;
    let icon = ThemeIcon::for_theme(config.as_ref().map(|config| &config.theme));
    super::shortcut::set_launcher_icon(&path, &exe, || icon.shortcut_asset(&state.base))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_material_has_a_distinct_complete_window_and_shortcut_icon() {
        for (preset, expected) in [("ember", ThemeIcon::Tidal), ("obsidian", ThemeIcon::Obsidian), ("void", ThemeIcon::Void)] {
            let theme = Theme { preset: preset.into(), colors: Default::default() };
            let icon = ThemeIcon::for_theme(Some(&theme));
            assert!(icon == expected);
            let (_, ico) = icon.asset();
            assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 7);
            for size in [16u8, 24, 32, 48, 64, 128, 0] {
                let entry = ico[6..].chunks_exact(16).take(7).find(|e| e[0] == size && e[1] == size).unwrap();
                let length = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
                let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
                assert!(length > 0 && ico.get(offset..offset + length).is_some());
            }
        }
        assert!(ThemeIcon::for_theme(None) == ThemeIcon::Obsidian);
        let (name, _) = ThemeIcon::Void.asset();
        assert_eq!(name, "void-r1.ico");
        assert_eq!(include_bytes!("../../../icons/void.rgba").len(), 64 * 64 * 4);
    }
}

