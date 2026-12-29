//! Adapt only the NR work surfaces. The meter counts original frames and
//! the existing presenter coalesces resolution edits and owns GPU retirement.
use super::{ACTIVE_SCALE, EVALUATED, SCALE_MAX, SCALE_MIN, scale};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;

// Zero is the automatic target. Positive values are saved manual overrides.
static TARGET: AtomicU32 = AtomicU32::new(0);
static MINIMUM: AtomicU32 = AtomicU32::new(40);
static MAXIMUM: AtomicU32 = AtomicU32::new(85);
static CURRENT: AtomicU32 = AtomicU32::new(0);
static CONTROLLER: Mutex<Controller> = Mutex::new(Controller::new());

pub fn ask_adaptive(on: Option<bool>) {
    let mut controller = CONTROLLER.lock().unwrap_or_else(|e| e.into_inner());
    *controller = Controller::new();
    ENABLED.store(on.unwrap_or(true), Relaxed);
    CURRENT.store(0, Relaxed);
}

/// The queue clock helps distinguish GPU load from a CPU stall.
pub(crate) fn needs_card_clock() -> bool {
    ENABLED.load(Relaxed) && super::asked()
}

static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn percent(value: f32) -> u32 {
    (value.clamp(SCALE_MIN, SCALE_MAX) * 100.0).round() as u32
}

pub fn ask_min_scale(value: Option<f32>) {
    MINIMUM.store(percent(value.unwrap_or(0.40)), Relaxed);
}

pub fn ask_max_scale(value: Option<f32>) {
    MAXIMUM.store(percent(value.unwrap_or(0.85)), Relaxed);
}

pub fn ask_target_fps(value: Option<u32>) {
    TARGET.store(value.filter(|v| *v > 0).map_or(0, |v| v.clamp(15, 240)), Relaxed);
}

pub(super) fn working_scale() -> f32 {
    if !ENABLED.load(Relaxed) {
        return scale();
    }
    let min = MINIMUM.load(Relaxed);
    let max = MAXIMUM.load(Relaxed).max(min);
    let current = CURRENT.load(Relaxed);
    let initial = if current == 0 {
        percent(scale())
    } else {
        current
    };
    initial.clamp(min, max) as f32 / 100.0
}

/// A speculative increase is optional. Keep the functioning chain if the
/// replacement cannot be prepared, unless the player has forced a new floor.
pub(super) fn defer_raise(rendered: f32, requested: f32) -> bool {
    let mut control = CONTROLLER.lock().unwrap_or_else(|e| e.into_inner());
    let previous = percent(rendered);
    if !ENABLED.load(Relaxed)
        || rendered >= requested
        || previous < MINIMUM.load(Relaxed)
        || CURRENT
            .compare_exchange(percent(requested), previous, Relaxed, Relaxed)
            .is_err()
    {
        return false;
    }
    control.clear_samples();
    control.retry = 20;
    control.since_raise = u8::MAX;
    true
}

struct Controller {
    // Both counters cover the same interval as the host frame meter.
    last: Option<(u64, u64)>,
    slow: u8,
    severe: u8,
    stable: u8,
    spare: u8,
    cooldown: u8,
    // A size that just missed its target needs stronger evidence before retry.
    retry: u8,
    since_raise: u8,
}

impl Controller {
    const fn new() -> Self {
        Self {
            last: None,
            slow: 0,
            severe: 0,
            stable: 0,
            spare: 0,
            cooldown: 0,
            retry: 0,
            since_raise: u8::MAX,
        }
    }

    fn clear_samples(&mut self) {
        self.slow = 0;
        self.severe = 0;
        self.stable = 0;
        self.spare = 0;
    }

    fn step(
        &mut self,
        ratio: f64,
        busy: f64,
        scale: u32,
        min: u32,
        max: u32,
        pressure: bool,
    ) -> u32 {
        self.since_raise = self.since_raise.saturating_add(1);
        self.retry = self.retry.saturating_sub(1);
        self.cooldown = self.cooldown.saturating_sub(1);
        let consecutive = |n: u8, good: bool| if good { n.saturating_add(1) } else { 0 };
        // Ignore short dips. Sustained misses count even when the queue clock
        // underreports demand. Severe misses get a shorter response time.
        self.severe = consecutive(self.severe, ratio < 0.80);
        // One good sample between misses should not wipe out the trend.
        self.slow = ((self.slow << 1) | u8::from(ratio < 0.98)) & 0b111;
        let on_target = ratio >= 0.98 && !pressure;
        self.stable = consecutive(self.stable, on_target);
        self.spare = consecutive(self.spare, on_target && (ratio >= 1.08 || busy < 88.0));

        let next = if self.severe >= 2 || self.slow.count_ones() >= 2 {
            scale.saturating_sub(5).max(min)
        } else if self.cooldown == 0
            && self.spare >= 4
            && (self.retry == 0 || ratio >= 1.12 || busy < 72.0)
            || self.stable >= 10 && self.retry == 0
        {
            // At a cap the queue clock can report 100% even with spare time.
            // Probe once after sustained target FPS, then back off on a reversal.
            (scale + 5).min(max)
        } else {
            return scale;
        };
        if next != scale {
            if next < scale {
                self.retry = if self.since_raise <= 15 { 45 } else { 10 };
                self.since_raise = u8::MAX;
            } else {
                self.since_raise = 0;
            }
            self.cooldown = 4;
            self.clear_samples();
        }
        next
    }
}

fn foreground() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    // SAFETY: read only the foreground window's process ID.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    pid == std::process::id()
}

// The generation capacity bounds the sample but never supplies missing frames.
fn delivered_fps(base: f64, shown: f64, multiplier: f64) -> f64 {
    shown.clamp(base, base * multiplier)
}

fn target_fps(requested: u32, interval_us: u32, multiplier: f64) -> f64 {
    let cap = if interval_us == 0 { 60.0 } else { (1e6 / f64::from(interval_us)).round() };
    if requested == 0 {
        return cap * multiplier.max(1.0);
    }
    if interval_us == 0 { return f64::from(requested); }
    f64::from(requested).min(cap * multiplier.max(1.0))
}

pub(crate) fn observe_performance(fps: f64, busy: f64, elapsed: Duration) {
    if !ENABLED.load(Relaxed) {
        return;
    }
    let mut controller = CONTROLLER.lock().unwrap_or_else(|e| e.into_inner());
    let evaluated = EVALUATED.load(Relaxed);
    let presented = crate::overlay::perf::presented_count();
    let previous = controller.last.replace((evaluated, presented));
    let seconds = elapsed.as_secs_f64();
    if crate::overlay::paused()
        || !foreground()
        || !crate::host::last_present_accepted()
        || !super::reserve_active()
        || !(0.9..=1.5).contains(&seconds)
        || fps < 5.0
    {
        controller.last = None;
        controller.clear_samples();
        return;
    }
    let Some((old_count, old_shown)) = previous else {
        return;
    };
    let count = evaluated.saturating_sub(old_count);
    let applied = working_scale();
    if (count as f64) < fps * seconds * 0.75 || ACTIVE_SCALE.load(Relaxed) != applied.to_bits() {
        controller.clear_samples();
        return;
    }
    let shown = presented.saturating_sub(old_shown) as f64 / seconds;
    let multiplier = f64::from(crate::dlssfg::output_capacity());
    let delivered = delivered_fps(fps, shown, multiplier);
    let target = target_fps(
        TARGET.load(Relaxed),
        crate::frame::interval_us(),
        multiplier,
    );
    let current = percent(applied);
    let min = MINIMUM.load(Relaxed);
    let max = MAXIMUM.load(Relaxed).max(min);
    let pressure = super::pressured(crate::cardmem::pressure_level(), crate::cardmem::figures());
    let next = controller.step(delivered / target, busy, current, min, max, pressure);
    if next != current {
        tracing::info!(
            fps,
            delivered,
            target,
            multiplier,
            busy,
            current,
            next,
            "Adaptive NR resolution change"
        );
        CURRENT.store(next, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displayed_target_tracks_caps_and_partial_generation() {
        assert_eq!(target_fps(60, 50_000, 2.0), 40.0);
        assert_eq!(target_fps(0, 33_333, 3.0), 90.0);
        assert_eq!(target_fps(0, 16_667, 2.0), 120.0);
        assert_eq!(target_fps(0, 0, 1.0), 60.0);
        assert_eq!(target_fps(70, 16_667, 3.0), 70.0);
        assert_eq!(target_fps(40, 0, 3.0), 40.0);
        assert_eq!(target_fps(40, 50_000, 1.0), 20.0);
        assert_eq!(delivered_fps(20.0, 39.0, 2.0), 39.0);
        assert_eq!(delivered_fps(20.0, 40.0, 1.0), 20.0);
        assert_eq!(delivered_fps(20.0, 48.0, 3.0), 48.0);
    }

    #[test]
    fn failed_increase_preserves_the_active_size_and_respects_user_bounds() {
        ask_adaptive(Some(true));
        CURRENT.store(55, Relaxed);
        assert!(defer_raise(0.50, 0.55));
        assert_eq!(working_scale(), 0.50);
        assert!(CONTROLLER.lock().unwrap().retry >= 20);
        CURRENT.store(55, Relaxed);
        ask_min_scale(Some(0.55));
        assert!(!defer_raise(0.50, 0.55));
        assert_eq!(working_scale(), 0.55);
        ask_min_scale(None);
        assert!(!defer_raise(0.60, 0.55));
        assert!(!defer_raise(0.50, 0.60));
        ask_adaptive(None);
    }

    #[test]
    fn brief_dips_are_ignored_and_a_sustained_shortfall_counts_at_low_busy() {
        let mut c = Controller::new();
        for fps in [18.5, 20.0, 20.0, 18.66, 20.0, 19.8, 20.0] {
            assert_eq!(c.step(fps / 20.0, 99.0, 50, 25, 100, false), 50);
        }
        assert_eq!(c.step(0.96, 46.0, 50, 25, 100, false), 50);
        assert_eq!(c.step(1.0, 46.0, 50, 25, 100, false), 50);
        assert_eq!(c.step(0.96, 46.0, 50, 25, 100, false), 45);
    }

    #[test]
    fn sustained_deficit_reduces_in_five_point_steps_and_respects_floor() {
        let mut c = Controller::new();
        let mut scale = 50;
        for i in 1..=2 {
            scale = c.step(0.92, 97.0, scale, 42, 100, false);
            assert_eq!(scale, if i == 2 { 45 } else { 50 });
        }
        for _ in 0..15 {
            scale = c.step(0.72, 99.0, scale, 42, 100, false);
        }
        assert_eq!(scale, 42);
    }

    #[test]
    fn capped_play_recovers_without_a_perfect_busy_signal_but_respects_pressure() {
        for busy in [99.0, f64::NAN, 82.0] {
            let mut c = Controller::new();
            let mut scale = 40;
            for _ in 0..30 {
                assert_eq!(c.step(1.0, busy, scale, 25, 53, true), scale);
            }
            for _ in 0..50 {
                scale = c.step(0.99, busy, scale, 25, 53, false);
            }
            assert_eq!(scale, 53);
        }
    }

    #[test]
    fn unsuccessful_probe_backs_off_before_repeating() {
        let mut c = Controller::new();
        let mut scale = 40;
        for _ in 0..10 {
            scale = c.step(1.0, 99.0, scale, 25, 100, false);
        }
        assert_eq!(scale, 45);
        for _ in 0..2 {
            scale = c.step(0.9, 99.0, scale, 25, 100, false);
        }
        assert_eq!(scale, 40);
        for _ in 0..35 {
            scale = c.step(1.0, 90.0, scale, 25, 100, false);
        }
        assert_eq!(scale, 40);
        for _ in 0..15 {
            scale = c.step(1.0, 90.0, scale, 25, 100, false);
        }
        assert_eq!(scale, 45);
    }
}
