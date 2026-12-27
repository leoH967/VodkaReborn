//! Shared profile and display helpers for the F10 path tracing tab.
use super::*;
use std::path::PathBuf;

/// Of the path tracing, as its pack is named.
pub(super) const VERSION: &str = "0.3.4";
/// The pictures the launcher can start the game with: its word for each, a name,
/// a line, and from which part of the shown size on it is that one.
pub(super) const PICTURES: [(&str, &str, &str, f32); 4] = [
    ("performance", "Performance", "Half size, most FPS", 0.0),
    ("balanced", "Balanced", "58 % size, more FPS", 0.54),
    ("quality", "Quality", "67 % size, recommended", 0.62),
    ("dlaa", "DLAA", "Full size, for 12 GB cards", 0.95),
];
/// The VODKA settings the launcher can start the game with: its word for each, and a name.
pub(super) const LOOKS: [(&str, &str); 2] = [("pathtracing", "Optimised"), ("mine", "Your own")];
/// What sets them apart.
pub(super) const DLAA_MOST: u32 = 4_980_736;

/// The launcher that started this game and can do it again.
pub(super) fn launcher() -> Option<PathBuf> {
    std::env::var_os("VODKA_PT_LAUNCHER").map(PathBuf::from).filter(|p| p.is_absolute() && p.is_file())
}

/// Which of [`LOOKS`] this game was started with; `None` if there is no choice.
pub(super) fn look() -> Option<usize> {
    let word = std::env::var("VODKA_PT_SETTINGS").ok().filter(|_| launcher().is_some())?;
    LOOKS.iter().position(|l| l.0 == word)
}

/// Whether the launcher starts this picture with its large program, which takes
/// more memory: DLAA, and at 4K all but Performance.
pub(super) fn large(which: usize, sizes: Option<[u32; 4]>) -> bool {
    const PART: [f32; 4] = [0.25, 0.34, 0.4475, 1.0];
    PICTURES[which].0 == "dlaa" || sizes.is_some_and(|[_, _, w, h]| (w * h) as f32 * PART[which] > 2_097_152.0)
}

/// What is said of a picture, for this screen.
pub(super) fn line_of(which: usize, sizes: Option<[u32; 4]>) -> String {
    let (key, _, line, _) = PICTURES[which];
    match line.split_once(',') {
        Some((size, _)) if key != "dlaa" && large(which, sizes) => format!("{size}, for 12 GB cards"),
        _ => line.to_owned(),
    }
}

/// Which of [`PICTURES`] this size is.
pub(super) fn picture(sizes: Option<[u32; 4]>) -> Option<usize> {
    let [w, _, shown, _] = sizes.filter(|s| s.iter().all(|v| *v != 0))?;
    let part = w as f32 / shown as f32;
    PICTURES.iter().rposition(|p| part >= p.3)
}

/// Starts the launcher, which waits for this game to be gone, then closes the
/// game as its window's own button does.
pub(super) fn relaunch(profile: &str, picture: &str, look: Option<usize>) -> Result<(), String> {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading as th, UI::WindowsAndMessaging as wm};
    let script = launcher().ok_or("the launcher was not found")?;
    let window = pointer::foreground().ok_or("the game is not in front")?;
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let shell = format!("{root}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe");
    let look = look.map_or(String::new(), |i| format!(" -Settings {}", LOOKS[i].0));
    let line = format!(
        "\"{shell}\" -NoProfile -ExecutionPolicy Bypass -File \"{}\" -Preset {profile} -Image {picture}{look} -NoWait -After {}",
        script.display(),
        std::process::id()
    );
    tracing::info!(%line, "PT full: starting again");
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    // SAFETY: a writable, ended command line; plain structures, and the handles
    // it gives are closed here. It gets none of ours, so the log is let go of.
    unsafe {
        let start = th::STARTUPINFOW { cb: size_of::<th::STARTUPINFOW>() as u32, ..std::mem::zeroed() };
        let mut made = std::mem::zeroed::<th::PROCESS_INFORMATION>();
        use std::ptr::null;
        if th::CreateProcessW(null(), line.as_mut_ptr(), null(), null(), 0, th::CREATE_NEW_CONSOLE, null(), null(), &start, &mut made) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        CloseHandle(made.hThread);
        CloseHandle(made.hProcess);
        wm::PostMessageW(window, wm::WM_CLOSE, 0, 0);
    }
    Ok(())
}

#[test]
fn a_size_tells_its_picture() {
    let of = |w, h| picture(Some([w, h, 2560, 1440])).map(|i| PICTURES[i].0);
    assert_eq!(of(1280, 720), Some("performance"));
    assert_eq!(of(1488, 840), Some("balanced"));
    assert_eq!(of(1712, 960), Some("quality"));
    assert_eq!(of(2560, 1440), Some("dlaa"));
    assert_eq!(picture(Some([0, 0, 0, 0])), None);
    let heavy = |w, h| [0, 1, 2, 3].map(|i| large(i, Some([1, 1, w, h])));
    assert_eq!(heavy(2560, 1440), [false, false, false, true]);
    assert_eq!(heavy(3440, 1440), [false, false, true, true]);
    assert_eq!(heavy(3840, 2160), [false, true, true, true]);
    assert_eq!(line_of(2, Some([1, 1, 2560, 1440])), PICTURES[2].2);
    assert_eq!(line_of(2, Some([1, 1, 3840, 2160])), "67 % size, for 12 GB cards");
}

#[test]
fn tracing_leaves_f1_available() {
    if !super::tests::isolated(&[("VODKA_PT_FULL", "1")]) { return; }
    use crate::modules::gameinput::path_tracing_key;
    assert!(!path_tracing_key(0x70));
    assert!(path_tracing_key(0x71) && path_tracing_key(0x72));
}
