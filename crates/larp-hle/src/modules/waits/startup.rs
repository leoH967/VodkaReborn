//! Startup-only file-readiness poll acceleration, from the known call-site
//! list in Zlizz3R/faster-startup v1.2.1 (MIT, 5ce1b988). No readiness
//! condition, title clock, save, scene or rendering queue is changed.
use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SLEEP_IAT: usize = 0x0679_3b98;
const POLL_RETURNS: [usize; 8] = [
    0x1e1_011f, 0x1e1_018f, 0x1e1_01d7, 0x1e1_0287,
    0x1c8_2ba3, 0x1c8_2c00, 0x1de_f27d, 0x576_1a6b,
];
const BOOT_LIMIT: u64 = 8192;
const FAST_STREAK: u8 = 8;
const DEADLINE: Duration = Duration::from_secs(180);
const BLINK: Duration = Duration::from_micros(25);

struct StartupNaps {
    armed: u8,
    began: Instant,
    stopped: AtomicBool,
    shortened: AtomicU64,
}

static NAPS: OnceLock<StartupNaps> = OnceLock::new();

/// Verify the original call and its import thunk; no code is patched.
/// The retail build uses relative calls to the same REX-prefixed jump.
fn call_slot(return_rva: usize, mut read: impl FnMut(usize) -> Option<[u8; 7]>) -> Option<usize> {
    let call = read(return_rva.checked_sub(6)?)?;
    let displacement = |bytes: &[u8]| i32::from_le_bytes(bytes.try_into().unwrap()) as isize;
    if call[..2] == [0xff, 0x15] {
        return return_rva.checked_add_signed(displacement(&call[2..6]));
    }
    if call[1] != 0xe8 { return None; }
    let thunk_rva = return_rva.checked_add_signed(displacement(&call[2..6]))?;
    let thunk = read(thunk_rva)?;
    let prefix = usize::from((0x40..=0x4f).contains(&thunk[0]));
    if thunk[prefix..prefix + 2] != [0xff, 0x25] { return None; }
    thunk_rva.checked_add(6 + prefix)?.checked_add_signed(displacement(&thunk[prefix + 2..prefix + 6]))
}

/// Arm before the mapped title runs, only on the known build and only
/// where each call points to the exact Sleep import.
///
/// # Safety
/// `base` is the mapped main image of `hash`, before title code runs.
pub unsafe fn install_startup_naps(hash: &str, base: usize) {
    if !std::env::var_os("LARP_STARTUP_SHORT_NAPS").is_some_and(|v| v == "1") { return; }
    if !hash.eq_ignore_ascii_case(BUILD) {
        tracing::info!("startup file polls: unsupported build; ordinary waits retained");
        return;
    }
    let size = crate::runtime::image_size(base);
    let read = |rva: usize| {
        use windows_sys::Win32::System::Memory::{
            MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_EXECUTE_READ,
            PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, VirtualQuery,
        };
        if rva.checked_add(7)? > size { return None; }
        let at = base.checked_add(rva)?;
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0
            || info.State != MEM_COMMIT
            || (info.Protect & PAGE_GUARD) != 0
            || (info.Protect & (PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY)) == 0
            || at.checked_add(7)? > (info.BaseAddress as usize).checked_add(info.RegionSize)?
        { return None; }
        // SAFETY: validated mapped executable/readable range in this
        // exact known image, before title execution.
        Some(unsafe { (at as *const [u8; 7]).read_unaligned() })
    };
    let mut armed = 0u8;
    for (i, at) in POLL_RETURNS.into_iter().enumerate() {
        if call_slot(at, read) == Some(SLEEP_IAT) { armed |= 1 << i; }
    }
    tracing::info!(verified = armed.count_ones(), total = POLL_RETURNS.len(),
        "startup file polls: verified optional short naps");
    if armed != 0 {
        let _ = NAPS.set(StartupNaps {
            armed, began: Instant::now(), stopped: AtomicBool::new(false), shortened: AtomicU64::new(0),
        });
    }
}

fn stop(naps: &StartupNaps, reason: &'static str) {
    if !naps.stopped.swap(true, Relaxed) {
        tracing::info!(reason, shortened = naps.shortened.load(Relaxed),
            "startup file polls: ordinary waits restored");
    }
}

pub fn finish_startup_naps() {
    if let Some(naps) = NAPS.get() { stop(naps, "first in-game tick"); }
}

fn eligible(armed: u8, place: usize, ms: u32) -> bool {
    ms == 1 && POLL_RETURNS.iter().position(|&at| at == place).is_some_and(|i| armed & (1 << i) != 0)
}

fn streak_allows(streak: &mut u8) -> bool {
    if *streak >= FAST_STREAK {
        *streak = 0;
        false
    } else {
        *streak += 1;
        true
    }
}

fn within_budget(count: u64) -> Option<u64> {
    (count < BOOT_LIMIT).then(|| count + 1)
}

thread_local! { static STREAK: Cell<u8> = const { Cell::new(0) }; }

pub(super) fn shorten(place: usize, ms: u32) -> bool {
    let Some(naps) = NAPS.get() else { return false };
    if naps.stopped.load(Relaxed) || !eligible(naps.armed, place, ms) { return false; }
    if naps.began.elapsed() >= DEADLINE {
        stop(naps, "startup deadline");
        return false;
    }
    if !STREAK.with(|cell| {
        let mut streak = cell.get();
        let allow = streak_allows(&mut streak);
        cell.set(streak);
        allow
    }) { return false; }
    if naps.shortened.fetch_update(Relaxed, Relaxed, within_budget).is_err() {
        stop(naps, "startup poll budget");
        return false;
    }
    !naps.stopped.load(Relaxed)
}

pub(super) fn brief_nap() {
    let began = Instant::now();
    while began.elapsed() < BLINK { std::hint::spin_loop(); }
    // SAFETY: yield only the calling thread. The original title polling
    // loop still decides when the readiness condition becomes true.
    unsafe { windows_sys::Win32::System::Threading::SwitchToThread() };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_verified_one_millisecond_polls_can_be_shortened() {
        assert!(eligible(1, POLL_RETURNS[0], 1));
        assert!(!eligible(1, POLL_RETURNS[1], 1));
        assert!(!eligible(0, POLL_RETURNS[0], 1));
        assert!(!eligible(u8::MAX, POLL_RETURNS[0], 0));
        assert!(!eligible(u8::MAX, POLL_RETURNS[0], 2));
        assert!(!eligible(u8::MAX, POLL_RETURNS[0] + 1, 1));
        // Known work-producing renderer polling loops are never selected.
        assert!(!eligible(u8::MAX, 0x23ca9f9, 1));
        assert!(!eligible(u8::MAX, 0x21b70a5, 1));
    }

    #[test]
    fn finite_streak_periodically_retains_the_original_wait() {
        let mut streak = 0;
        for _ in 0..2 {
            for _ in 0..FAST_STREAK { assert!(streak_allows(&mut streak)); }
            assert!(!streak_allows(&mut streak));
        }
        assert_eq!(within_budget(BOOT_LIMIT - 1), Some(BOOT_LIMIT));
        assert_eq!(within_budget(BOOT_LIMIT), None);
        assert_eq!(within_budget(u64::MAX), None);
    }

    #[test]
    fn exact_relative_call_and_rex_import_thunk_or_no_arm() {
        // Synthetic instructions, not title bytes.
        let ret = 0x100usize;
        let thunk = 0x200usize;
        let slot = 0x300usize;
        let mut call = [0u8; 7];
        call[1] = 0xe8;
        call[2..6].copy_from_slice(&((thunk - ret) as i32).to_le_bytes());
        let mut jump = [0u8; 7];
        jump[..3].copy_from_slice(&[0x48, 0xff, 0x25]);
        jump[3..7].copy_from_slice(&((slot - thunk - 7) as i32).to_le_bytes());
        let read = |rva| if rva == ret - 6 { Some(call) } else if rva == thunk { Some(jump) } else { None };
        assert_eq!(call_slot(ret, read), Some(slot));
        assert_eq!(call_slot(ret + 1, read), None);
        jump[2] = 0x15; // call, not tail jump
        assert_eq!(call_slot(ret, |rva| if rva == ret - 6 { Some(call) } else { Some(jump) }), None);
        let mut direct = [0u8; 7];
        direct[..2].copy_from_slice(&[0xff, 0x15]);
        direct[2..6].copy_from_slice(&((slot - ret) as i32).to_le_bytes());
        assert_eq!(call_slot(ret, |rva| (rva == ret - 6).then_some(direct)), Some(slot));
        assert_eq!(call_slot(4, |_| Some(direct)), None);
    }
}