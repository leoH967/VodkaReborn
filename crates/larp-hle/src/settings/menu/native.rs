//! Adapter for the bundled Windows pause menu. Keep the same choices and save
//! operations as the keyboard menu. No game pointers cross the plugin boundary.
use super::*;
use crate::modules::gameinput::{mnk, remap};
use larp_overlay::settings::Control;
use std::ffi::{CString, c_char};
use std::sync::Mutex;

#[derive(Clone)]
enum Values {
    TracingOff,
    Options(Vec<usize>),
    Index,
    Keys(usize, Vec<Option<u8>>),
    Button(u8),
    Reset,
}

#[derive(Clone)]
struct Entry {
    item: Item,
    values: Values,
    labels: Vec<String>,
}

static ROWS: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

fn describe(s: &State, item: Item) -> Option<(Entry, usize, u32, String)> {
    let row = view::setting(s, item);
    let mut labels = vec![];
    let mut kind = 3;
    let mut index = 0;
    let values = match item {
        Item::Option("menu_key" | "menu_scale") => return None,
        Item::Option(key) => {
            let opt = option(s, key)?;
            let steps = change::Steps::option(s, opt);
            if opt.env.is_some()
                || opt.held().is_some()
                || catalog::kind(opt.def) == catalog::Kind::Fixed
            {
                return None;
            }
            for &i in &steps.order {
                labels.push(view::value(opt, opt.def.choices.get(i).map(|v| v.value)));
            }
            index = steps.at.unwrap_or_default();
            if catalog::kind(opt.def) == catalog::Kind::Switch && labels.len() == 2 {
                kind = 0;
            }
            Values::Options(steps.order)
        }
        Item::Control(Id::Bind(i)) => {
            let Control::Key { text, .. } = row.control else {
                return None;
            };
            labels.push(text);
            let mut keys = vec![None];
            labels.push("Unbound".into());
            for vk in (1..=6)
                .chain(8..=46)
                .chain(48..=57)
                .chain(65..=90)
                .chain(96..=123)
                .chain(186..=192)
                .chain(219..=222)
            {
                if !crate::modules::gameinput::shortcut(vk) {
                    labels.push(mnk::vk_name(vk));
                    keys.push(Some(vk));
                }
            }
            Values::Keys(i, keys)
        }
        Item::Pad(at) if at != catalog::RESET_BUTTONS => {
            let a = change::pad_action(at)?;
            let buttons = change::Layout::read(s).pressing(&a);
            index = buttons.first().copied().unwrap_or_default() as usize;
            labels = (0..super::change::REMAPPED)
                .map(|i| remap::name(i).to_string())
                .collect();
            Values::Button(at)
        }
        Item::Control(Id::ResetDefaults) | Item::Pad(_) => {
            kind = 4;
            Values::Reset
        }
        Item::Control(id) => {
            if controls::fixed(id).is_some() {
                return None;
            }
            index = controls::index(id);
            for i in 0..controls::count(id) {
                match controls::control(id, Some(i), false) {
                    Control::Switch(_) => {
                        kind = 0;
                        labels.push(["Off", "On"][i].into());
                    }
                    Control::Slider { value, .. } | Control::Stepper { value, .. } => {
                        labels.push(value)
                    }
                    _ => return None,
                }
            }
            Values::Index
        }
        Item::Tracing(line) => {
            use larp_gpu::path_tracing;
            use tracing_tab::Line;
            let status = path_tracing::status()?;
            let (steps, switch) = tracing_tab::steps(s, line, &status)?;
            index = steps.at.unwrap_or_default();
            if switch {
                kind = 0;
                labels = vec!["Off".into(), "On".into()];
            } else if line == Line::Profile {
                labels = path_tracing::PROFILES
                    .iter()
                    .map(|p| p.0.to_string())
                    .collect();
            } else {
                return None;
            }
            Values::Index
        }
    };
    if kind == 3 && labels.len() > 128 {
        kind = 1;
    }
    for label in &mut labels {
        if label.trim().is_empty() {
            *label = "Unbound".into();
        }
    }
    if kind != 4 && index >= labels.len() {
        return None;
    }
    let help = match item {
        Item::Option(k) => catalog::words(k).about,
        Item::Control(id) => controls::words(id).1,
        Item::Tracing(line) => tracing_tab::words(line).1,
        Item::Pad(i) => catalog::pad_words(i).about,
    };
    let mut about = help.to_string();
    if let Some(tag) = row.tag {
        about = format!("{}. {}", tag.text, about);
    }
    Some((
        Entry {
            item,
            values,
            labels,
        },
        index,
        kind,
        about,
    ))
}

type Add = extern "C" fn(
    u32,
    *const c_char,
    *const c_char,
    *const c_char,
    *const c_char,
    u32,
    i32,
    *const *const c_char,
    u32,
) -> i32;

fn text(value: &str) -> CString {
    CString::new(
        value
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .scan(0, |len, c| {
                *len += c.len_utf8();
                (*len <= 255).then_some(c)
            })
            .collect::<String>(),
    )
    .unwrap()
}

#[unsafe(no_mangle)]
pub extern "C" fn reborn_pause_build(add: Add) -> i32 {
    let mut rows = Vec::new();
    {
        let guard = crate::settings::state();
        let Some(s) = guard.as_ref() else { return 0 };
        for &tab in Tab::shown() {
            if tab == Tab::PathTracing {
                continue;
            }
            for group in catalog::groups(tab) {
                if tab == Tab::Graphics && group.title == "Experimental" {
                    if larp_gpu::path_tracing::there() {
                        for &line in catalog::groups(Tab::PathTracing)[0].items {
                            if let Some(desc) = describe(s, line) {
                                rows.push((tab.name(), "Path tracing", view::setting(s, line).label.to_string(), desc));
                            }
                        }
                    } else {
                        let entry = Entry {
                            item: Item::Tracing(tracing_tab::Line::Power),
                            values: Values::TracingOff,
                            labels: vec!["Off".into()],
                        };
                        rows.push((tab.name(), "Path tracing", "Path tracing (Restart required)".into(),
                            (entry, 0, 3, "Select a preset in Launcher > Settings > Graphics > Experimental > Path tracing, then restart the game. Requires NVIDIA RTX, DLSS and Ray Reconstruction.".to_owned())));
                    }
                }
                for &item in group.items {
                    if let Some(mut desc) = describe(s, item)
                    {
                        let mut label = view::setting(s, item).label.to_string();
                        let restart = match item {
                            Item::Option(key) => option(s, key).is_some_and(|opt| {
                                matches!(opt.when(s.live), larp_game::settings::When::Start(_))
                            }),
                            Item::Control(id) => controls::next_start(id),
                            _ => false,
                        };
                        if restart {
                            label.push_str(" (Restart required)");
                            desc.3.insert_str(0, "Restart the game to apply changes. ");
                        }
                        rows.push((tab.name(), group.title, label, desc));
                    }
                }
            }
        }
    }
    if rows.is_empty() {
        return 0;
    }
    for (i, (tab, group, label, (entry, index, kind, help))) in rows.iter().enumerate() {
        let strings: Vec<_> = entry.labels.iter().map(|v| text(v)).collect();
        let options: Vec<_> = strings.iter().map(|v| v.as_ptr()).collect();
        if add(
            i as u32,
            text(tab).as_ptr(),
            text(if group.is_empty() { tab } else { group }).as_ptr(),
            text(label).as_ptr(),
            text(help).as_ptr(),
            *kind,
            *index as i32,
            options.as_ptr(),
            options.len() as u32,
        ) == 0
        {
            return 0;
        }
    }
    *ROWS.lock().unwrap_or_else(|e| e.into_inner()) = rows
        .into_iter()
        .map(|(_, _, _, (entry, ..))| entry)
        .collect();
    1
}

fn visible_stamp(s: &State) -> u32 {
    // The plugin polls this while paused. Hash the visibility bits in catalog
    // order without formatting every setting's label and value on each tick.
    let mut hash = 2166136261u32;
    for &tab in Tab::shown() {
        if tab == Tab::PathTracing {
            continue;
        }
        for group in catalog::groups(tab) {
            for &item in group.items {
                hash ^= u32::from(view::visible(s, item));
                hash = hash.wrapping_mul(16777619);
            }
        }
    }
    hash
}

#[unsafe(no_mangle)]
pub extern "C" fn reborn_pause_stamp() -> u32 {
    crate::settings::state().as_ref().map_or(0, visible_stamp)
}

#[unsafe(no_mangle)]
pub extern "C" fn reborn_pause_row_hidden(id: u32) -> i32 {
    let Some(item) = ROWS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(id as usize)
        .map(|entry| entry.item)
    else {
        return 1;
    };
    crate::settings::state()
        .as_ref()
        .map_or(1, |s| i32::from(!view::visible(s, item)))
}

#[unsafe(no_mangle)]
pub extern "C" fn reborn_pause_edit(id: u32, value: i32) -> i32 {
    let Some(entry) = ROWS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(id as usize)
        .cloned()
    else {
        return -1;
    };
    let mut guard = crate::settings::state();
    let Some(s) = guard.as_mut() else { return -1 };
    if !view::visible(s, entry.item) || !change::flush(s) {
        return -1;
    }
    let i = value as usize;
    let edited = match entry.values {
        Values::TracingOff => return -1,
        Values::Reset => change::edit(s, entry.item, Action::Press, Instant::now()),
        Values::Keys(id, keys) => {
            i == 0
                || keys
                    .get(i - 1)
                    .is_some_and(|vk| controls::bind(id, *vk).is_ok())
        }
        Values::Button(row) => {
            if i >= change::REMAPPED {
                return -1;
            }
            change::bind_button(s, row, i);
            true
        }
        Values::Options(order) => {
            let Item::Option(key) = entry.item else {
                return -1;
            };
            let Some(opt) = option(s, key) else { return -1 };
            if order != change::Steps::option(s, opt).order || i >= order.len() {
                return -1;
            }
            if opt.env.is_some() || opt.held().is_some() {
                return -1;
            }
            change::commit(s, entry.item, Some(order[i]));
            true
        }
        Values::Index => {
            if i >= entry.labels.len() {
                return -1;
            }
            if let Item::Tracing(line) = entry.item {
                if let Some(status) = larp_gpu::path_tracing::status() {
                    if tracing_tab::steps(s, line, &status).is_none() {
                        return -1;
                    }
                } else {
                    return -1;
                }
            }
            change::commit(s, entry.item, Some(i));
            true
        }
    };
    if edited { 1 } else { 0 }
}

#[cfg(test)]
#[test]
fn native_page_edits_apply_live_and_survive_reopen_and_reload() {
    if !super::tests::isolated(&[]) {
        return;
    }
    use crate::settings::file;
    use std::sync::atomic::{AtomicI32, AtomicU32, Ordering::Relaxed};
    static ID: AtomicU32 = AtomicU32::new(u32::MAX);
    static VALUE: AtomicI32 = AtomicI32::new(-1);
    static MODE_ID: AtomicU32 = AtomicU32::new(u32::MAX);
    static MODE: AtomicI32 = AtomicI32::new(-1);
    static PT: AtomicU32 = AtomicU32::new(0);
    extern "C" fn collect(
        id: u32, _: *const c_char, group: *const c_char, label: *const c_char,
        _: *const c_char, _: u32, value: i32, _: *const *const c_char, _: u32,
    ) -> i32 {
        // The adapter supplies a valid CString for the duration of the callback.
        let label = unsafe { std::ffi::CStr::from_ptr(label) }.to_bytes();
        if label.starts_with(b"Path tracing (Restart required)") {
            let group = unsafe { std::ffi::CStr::from_ptr(group) }.to_bytes();
            if group == b"Path tracing" && value == 0 {
                PT.fetch_add(1, Relaxed);
            }
        } else if label == b"Yellow tint reduction" {
            ID.store(id, Relaxed);
            VALUE.store(value, Relaxed);
        } else if label.starts_with(b"Upscaling mode") {
            MODE_ID.store(id, Relaxed);
            MODE.store(value, Relaxed);
        }
        1
    }
    let path = std::env::temp_dir().join(format!("reborn-native-{}.ini", std::process::id()));
    std::fs::write(&path, "[picture]\nupscaler = dlss\nupscaler_mode = balanced\ncolor_filter = default\n; keep\n").unwrap();
    let load = || {
        let mut s = super::tests::closed_menu();
        s.path = path.clone();
        s.file = file::File::parse(&std::fs::read_to_string(&path).unwrap());
        s.opts = crate::settings::options(&path, &s.file);
        for opt in &mut s.opts {
            opt.env = None;
            if opt.def.key == "upscaler" {
                assert_eq!(opt.written(), Some(1.0));
            }
        }
        *crate::settings::state() = Some(s);
    };
    let reopen = || {
        VALUE.store(-1, Relaxed);
        MODE.store(-1, Relaxed);
        assert_eq!(reborn_pause_build(collect), 1);
        VALUE.load(Relaxed)
    };
    load();
    let start = reopen();
    if !larp_gpu::path_tracing::there() {
        assert_eq!(PT.load(Relaxed), 1);
    }
    assert!(start >= 0);
    assert_eq!(MODE.load(Relaxed), 2);
    for (index, text) in [(3, "quality"), (4, "ultra quality"), (1, "performance")] {
        assert_eq!(reborn_pause_edit(MODE_ID.load(Relaxed), index), 1);
        reopen();
        assert_eq!(MODE.load(Relaxed), index);
        assert!(std::fs::read_to_string(&path).unwrap().contains(&format!("upscaler_mode = {text}")));
        load();
        reopen();
        assert_eq!(MODE.load(Relaxed), index);
    }
    for step in [1, 2, 3, 1] {
        assert_eq!(reborn_pause_edit(ID.load(Relaxed), start + step), 1);
        assert_eq!(larp_gpu::color_filter::reduction_percent(), (step * 5) as u8);
        assert_eq!(reopen(), start + step);
        load();
        assert_eq!(reopen(), start + step);
    }
    assert!(std::fs::read_to_string(&path).unwrap().contains("; keep"));
    std::fs::remove_file(path).unwrap();
}

#[cfg(test)]
#[test]
fn native_page_has_valid_widgets_for_each_visible_setting() {
    if !super::tests::isolated(&[]) {
        return;
    }
    let mut s = super::tests::closed_menu();
    s.opts = crate::settings::options(&s.path, &s.file);
    let mut total = 0;
    for &tab in Tab::shown() {
        let mut count = 0;
        for group in catalog::groups(tab) {
            for &item in group.items {
                if !view::visible(&s, item) {
                    continue;
                }
                let Some((entry, at, kind, _)) = describe(&s, item) else {
                    assert!(
                        matches!(item, Item::Option("menu_key" | "menu_scale"))
                            || matches!(view::setting(&s, item).control, Control::Fixed(_)),
                        "missing {item:?}"
                    );
                    continue;
                };
                if kind == 3 {
                    assert!(
                        at < entry.labels.len() && entry.labels.len() <= 128,
                        "{item:?}"
                    );
                    assert!(
                        entry.labels.iter().all(|label| !label.trim().is_empty()),
                        "{item:?}"
                    );
                }
                count += 1;
            }
        }
        assert!(count <= 128, "{tab:?} {count}");
        total += count;
    }
    assert!(total > 20 && total <= 512, "{total}");
}

#[cfg(test)]
#[test]
fn native_page_swaps_adaptive_rows_in_place_and_on_reopen() {
    if !super::tests::isolated(&[]) {
        return;
    }
    use std::sync::Mutex;
    static LABELS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    extern "C" fn collect(
        _: u32, _: *const c_char, _: *const c_char, label: *const c_char,
        _: *const c_char, _: u32, _: i32, _: *const *const c_char, _: u32,
    ) -> i32 {
        let label = unsafe { std::ffi::CStr::from_ptr(label) }.to_string_lossy().into_owned();
        LABELS.lock().unwrap().push(label);
        1
    }
    let path = std::env::temp_dir().join(format!("reborn-native-adaptive-{}.ini", std::process::id()));
    std::fs::write(&path, "[picture]\nneural_rendering = on\nneural_rendering_adaptive = on\n").unwrap();
    let mut s = super::tests::closed_menu();
    s.path = path.clone();
    s.file = crate::settings::file::File::parse(&std::fs::read_to_string(&path).unwrap());
    s.opts = crate::settings::options(&path, &s.file);
    for opt in &mut s.opts {
        opt.env = None;
    }
    *crate::settings::state() = Some(s);
    let labels = || {
        LABELS.lock().unwrap().clear();
        assert_eq!(reborn_pause_build(collect), 1);
        LABELS.lock().unwrap().clone()
    };
    let registered = labels();
    let id = |name: &str| registered.iter().position(|row| row == name).unwrap() as u32;
    assert!(id("Adaptive Neural Rendering") < id("Neural Rendering resolution"));
    let check = |enabled: bool, adaptive: bool| {
        let hidden = |name| reborn_pause_row_hidden(id(name)) != 0;
        assert!(!hidden("Yellow tint reduction"));
        assert_eq!(hidden("Adaptive Neural Rendering"), !enabled);
        assert_eq!(hidden("Neural Rendering resolution"), !enabled || adaptive);
        for name in ["Minimum NR resolution", "Maximum NR resolution", "NR target FPS"] {
            assert_eq!(hidden(name), !enabled || !adaptive, "{name}");
        }
    };
    let toggle = |name, on: bool| {
        let before = reborn_pause_stamp();
        let index = id(name);
        let value = ROWS.lock().unwrap()[index as usize].labels.iter()
            .position(|label| label == if on { "On" } else { "Off" }).unwrap();
        assert_eq!(reborn_pause_edit(index, value as i32), 1);
        assert_ne!(before, reborn_pause_stamp());
    };
    check(true, true);
    for on in [false, true, false, true] {
        toggle("Adaptive Neural Rendering", on);
        check(true, on);
        let inactive = if on { "Neural Rendering resolution" } else { "NR target FPS" };
        assert_eq!(reborn_pause_edit(id(inactive), 0), -1);
    }
    toggle("Neural Rendering", false);
    check(false, true);
    toggle("Neural Rendering", true);
    check(true, true);
    assert_eq!(labels(), registered);
    check(true, true);
    std::fs::remove_file(path).unwrap();
}
