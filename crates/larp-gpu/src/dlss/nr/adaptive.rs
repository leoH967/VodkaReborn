//! Adapt only the NR work surfaces. The meter counts original frames and
//! the existing presenter coalesces resolution edits and owns GPU retirement.
use super::{ACTIVE_SCALE, EVALUATED, SCALE_MAX, SCALE_MIN, scale};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;

static TARGET: AtomicU32 = AtomicU32::new(40);
static MINIMUM: AtomicU32 = AtomicU32::new(25);
static MAXIMUM: AtomicU32 = AtomicU32::new(100);
static CURRENT: AtomicU32 = AtomicU32::new(0);
static CONTROLLER: Mutex<Controller> = Mutex::new(Controller::new());

pub fn ask_adaptive(on: Option<bool>) {
    ENABLED.store(on.unwrap_or(false), Relaxed);
    CURRENT.store(0, Relaxed);
}

/// Adaptive resolution needs the card clock. Without it the busy sample is
/// missing and a capped game can never recover resolution.
pub(crate) fn needs_card_clock() -> bool {
    ENABLED.load(Relaxed)
}

static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn percent(value: f32) -> u32 {
    (value.clamp(SCALE_MIN, SCALE_MAX) * 100.0).round() as u32
}

pub fn ask_min_scale(value: Option<f32>) {
    MINIMUM.store(percent(value.unwrap_or(0.25)), Relaxed);
}

pub fn ask_max_scale(value: Option<f32>) {
    MAXIMUM.store(percent(value.unwrap_or(1.0)), Relaxed);
}

pub fn ask_target_fps(value: Option<u32>) {
    TARGET.store(value.unwrap_or(40).clamp(15, 240), Relaxed);
}

pub(super) fn working_scale() -> f32 {
    if !ENABLED.load(Relaxed) {
        return scale();
    }
    let min = MINIMUM.load(Relaxed);
    let max = MAXIMUM.load(Relaxed).max(min);
    let current = CURRENT.load(Relaxed);
    let initial = if current == 0 { percent(scale()) } else { current };
    initial.clamp(min, max) as f32 / 100.0
}

struct Controller {
    last: u64,
    slow: u8,
    fast: u8,
    cooldown: u8,
}

impl Controller {
    const fn new() -> Self {
        Self { last: 0, slow: 0, fast: 0, cooldown: 0 }
    }

    fn step(&mut self, fps: f64, target: f64, busy: f64, scale: u32, min: u32, max: u32) -> u32 {
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return scale;
        }
        let behind = fps < target * 0.94;
        // A capped game can run exactly at target. Use measured GPU headroom
        // to recover resolution without asking the user to uncap gameplay.
        // An unknown sample is not headroom: NaN would otherwise stay false
        // and pin the scale at the cap.
        let headroom = busy.is_finite() && busy < 78.0;
        let room = fps > target * 1.15 || (fps >= target * 0.98 && headroom);
        self.slow = if behind { self.slow.saturating_add(1) } else { 0 };
        self.fast = if room { self.fast.saturating_add(1) } else { 0 };
        let next = if self.slow >= 2 {
            scale.saturating_sub(5).max(min)
        } else if self.fast >= 5 {
            (scale + 5).min(max)
        } else {
            return scale;
        };
        self.slow = 0;
        self.fast = 0;
        if next != scale {
            self.cooldown = 4;
        }
        next
    }
}

pub(crate) fn observe_performance(fps: f64, busy: f64, elapsed: Duration) {
    if !ENABLED.load(Relaxed) {
        return;
    }
    let mut controller = CONTROLLER.lock().unwrap_or_else(|e| e.into_inner());
    let evaluated = EVALUATED.load(Relaxed);
    let count = evaluated.saturating_sub(controller.last);
    controller.last = evaluated;
    if crate::overlay::paused() || !crate::host::last_present_accepted()
        || !super::reserve_active() || elapsed.as_secs_f64() > 1.5
        || fps < 5.0 || (count as f64) < fps * elapsed.as_secs_f64() * 0.75
    {
        *controller = Controller { last: evaluated, ..Controller::new() };
        return;
    }
    let multiplier = f64::from(crate::dlssfg::observed_multiplier());
    let interval = crate::frame::interval_us();
    let cap = if interval == 0 { f64::INFINITY } else { 1e6 / f64::from(interval) };
    let target = (f64::from(TARGET.load(Relaxed).max(1)) / multiplier).min(cap);
    let current = percent(working_scale());
    if ACTIVE_SCALE.load(Relaxed) != working_scale().to_bits() {
        return;
    }
    let min = MINIMUM.load(Relaxed);
    let max = MAXIMUM.load(Relaxed).max(min);
    let next = controller.step(fps, target, busy, current, min, max);
    if next > current && super::pressured(crate::cardmem::pressure_level(), crate::cardmem::figures()) {
        return;
    }
    if next != current {
        tracing::info!(fps, target, multiplier, current, next, "Adaptive NR resolution change");
    }
    CURRENT.store(next, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_resolution_requires_sustained_load_and_recovers_at_cap() {
        let mut control = Controller::new();
        let mut value = 75;
        let mut tick = |fps, busy| {
            value = control.step(fps, 20.0, busy, value, 50, 100);
            value
        };
        assert_eq!(tick(15.0, 98.0), 75);
        assert_eq!(tick(20.0, 99.0), 75);
        for _ in 0..30 { tick(15.0, 98.0); }
        assert_eq!(tick(16.0, 99.0), 50);
        for _ in 0..100 { tick(20.0, 65.0); }
        assert_eq!(tick(20.0, 65.0), 100);
    }

    #[test]
    fn unknown_gpu_busy_is_not_headroom_but_a_clear_surplus_still_raises() {
        let mut pinned = Controller::new();
        let mut scale = 50;
        for _ in 0..8 {
            scale = pinned.step(20.0, 20.0, f64::NAN, scale, 25, 100);
        }
        assert_eq!(scale, 50);
        let mut rising = Controller::new();
        scale = 50;
        for _ in 0..4 {
            scale = rising.step(24.0, 20.0, f64::NAN, scale, 25, 100);
            assert_eq!(scale, 50);
        }
        assert_eq!(rising.step(24.0, 20.0, f64::NAN, scale, 25, 100), 55);
    }

    #[test]
    fn adaptive_steps_by_five_percent_and_stops_at_the_floor() {
        let mut control = Controller::new();
        let mut scale = 50;
        scale = control.step(15.0, 20.0, 98.0, scale, 25, 100);
        assert_eq!(scale, 50);
        scale = control.step(15.0, 20.0, 98.0, scale, 25, 100);
        assert_eq!(scale, 45);
        for _ in 0..4 {
            scale = control.step(20.0, 20.0, 90.0, scale, 25, 100);
        }
        assert_eq!(scale, 45);
        scale = 30;
        control = Controller::new();
        scale = control.step(15.0, 20.0, 98.0, scale, 25, 100);
        scale = control.step(15.0, 20.0, 98.0, scale, 25, 100);
        assert_eq!(scale, 25);
    }
}
