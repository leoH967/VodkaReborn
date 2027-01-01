//! Shared F9 footprint. The presenter supplies the refracted scene behind
//! the glass. The thin spectral edge is cached with the telemetry texture.
use super::draw::{left, low, right};
use super::layout::gb;
use super::{PerfView, graph};
use crate::text::{Face, TextStyle, fit, measure};
use crate::{Canvas, Picture, Point, Rect, Rgb, Size, Theme, widgets};

const LABEL: TextStyle = TextStyle::new(Face::Regular, 15.0);
const VALUE: TextStyle = TextStyle::new(Face::SemiBold, 15.0);
const MARGIN: f32 = 25.0;
const END: f32 = 419.0;

fn tidal(t: &Theme) -> bool {
    t.bg == Theme::EMBER.bg
}

fn void_material(t: &Theme) -> bool {
    t.bg == Theme::VOID.bg && t.panel == Theme::VOID.panel
}

fn graphite(t: &Theme) -> bool {
    t.bg == Theme::OBSIDIAN.bg || void_material(t)
}

pub(super) fn glass(size: Size, scale: f32, t: &Theme, opacity: u32) -> Canvas {
    if !tidal(t) && !graphite(t) {
        return widgets::panel(size, scale, t, opacity);
    }
    // Dense HUD text needs a stronger tint over sky and other bright scenes.
    let tint = 70 + (opacity.clamp(40, 100) - 40) / 2;
    let [bg, a, b] = if tidal(t) {
        [0x10141a, 0x404752, 0x14202b]
    } else if void_material(t) {
        [0x000000, 0x151515, 0x080808]
    } else {
        [0x101012, 0x242327, 0x1b1c21]
    };
    Canvas::glass(size, scale, tint, Rgb::hex(bg), Rgb::hex(a), Rgb::hex(b))
}

pub(super) fn finish(mut c: Canvas, t: &Theme, size: Size, r: f32) -> Picture {
    if !tidal(t) && !graphite(t) {
        return widgets::finish(c, t, size, r);
    }
    let scale = c.scale();
    let w = (size.width * scale).round() as i32;
    let h = (size.height * scale).round() as i32;
    let band = (10.0 * scale).ceil() as i32;
    // Only visit the rim. The broad internal reflection and narrow lip
    // have different falloffs, with the light strongest at opposing corners.
    for y in 0..h {
        let v = (y as f32 + 0.5) / scale;
        let dy = v.min(size.height - v);
        let span = if y < band || y >= h - band {
            w
        } else if dy < r {
            (r * scale).ceil() as i32
        } else {
            band
        };
        for x in (0..span).chain(span.max(w - span)..w) {
            let u = (x as f32 + 0.5) / scale;
            let dx = u.min(size.width - u);
            let depth = if dx < r && dy < r {
                r - ((r - dx).powi(2) + (r - dy).powi(2)).sqrt()
            } else {
                dx.min(dy)
            };
            if !(-1.0..10.0).contains(&depth) {
                continue;
            }
            let a = u / size.width;
            let b = v / size.height;
            let spot = |x: f32| (1.0 - x.abs()).max(0.0).powi(2);
            let corner = spot((a + b).min(2.0 - a - b) * 3.0);
            let lip = ((1.9 - depth) * scale + 0.5).clamp(0.0, 1.0);
            let halo = (1.0 - depth.max(0.0) / 10.0).powi(2);
            let (colour, strength) = if tidal(t) {
                let s = if b < 0.5 {
                    a - 0.31 - b
                } else {
                    a - 0.63 + (1.0 - b)
                };
                let ends = (2.0 * b - 1.0).abs();
                let glint = spot(s * 3.3) + 0.65 * spot((s - 0.2) * 8.0);
                let tint = Rgb::hex(0x74eafa)
                    .mix(Rgb::hex(0xa994ff), (s * 9.0).clamp(0.0, 1.0))
                    .mix(Rgb::hex(0xffb591), spot((s - 0.2) * 8.0))
                    .mix(Rgb::hex(0xb89cff), corner);
                let light = (glint * ends + corner).min(1.0);
                (
                    Rgb::hex(0xc2cbd7).mix(tint, light),
                    lip * (0.22 + light * 0.46) + halo * light * 0.26,
                )
            } else if void_material(t) {
                (
                    Rgb::hex(0x969696).mix(Rgb::hex(0xe8e8e8), corner),
                    lip * (0.20 + corner * 0.36) + halo * corner * 0.08,
                )
            } else {
                (
                    Rgb::hex(0xadb1bb).mix(Rgb::hex(0xffd0bb), corner),
                    lip * (0.21 + corner * 0.43) + halo * corner * 0.10,
                )
            };
            c.blend(x, y, colour, strength);
        }
    }
    c.finish(r)
}

/// The two marks have distinct silhouettes. Keep the Tidal diagonal joined
/// and use opaque ink so moving scenery never breaks the fine strokes.
pub(super) fn emblem(c: &mut Canvas, t: &Theme, x: f32, y: f32, w: f32) {
    let mut path = |points: &[(f32, f32)], colour| {
        let points = points
            .iter()
            .map(|&(a, b)| Point::new(x + a * w, y + (b - 0.5) * w * 0.73))
            .collect::<Vec<_>>();
        c.polygon(&points, colour);
        if void_material(t) {
            // Silver edge, black-glass interior, matching the Void launcher mark.
            let count = points.len() as f32;
            let cx = points.iter().map(|p| p.x).sum::<f32>() / count;
            let cy = points.iter().map(|p| p.y).sum::<f32>() / count;
            let inner = points.iter().map(|p| Point::new(cx + (p.x - cx) * 0.58, cy + (p.y - cy) * 0.58)).collect::<Vec<_>>();
            c.polygon(&inner, t.panel);
        }
    };
    if graphite(t) {
        path(
            &[
                (0., 0.),
                (0.34, 0.),
                (0.46, 0.23),
                (0.36, 0.23),
                (0.31, 0.15),
                (0.22, 0.15),
                (0.34, 0.36),
                (0.26, 0.52),
            ],
            t.fg,
        );
        path(
            &[
                (0.39, 0.36),
                (0.45, 0.36),
                (0.64, 0.),
                (0.76, 0.),
                (0.51, 0.54),
            ],
            t.fg,
        );
        path(&[(0.83, 0.), (1., 0.), (0.76, 0.49), (0.68, 0.34)], t.fg);
        path(
            &[
                (0.29, 0.58),
                (0.37, 0.43),
                (0.5, 0.7),
                (0.63, 0.43),
                (0.71, 0.58),
                (0.5, 1.),
            ],
            t.fg,
        );
    } else {
        path(
            &[
                (0., 0.),
                (0.38, 0.),
                (0.5, 0.25),
                (0.64, 0.),
                (1., 0.),
                (0.68, 0.65),
                (0.61, 0.51),
                (0.78, 0.16),
                (0.68, 0.16),
                (0.5, 0.54),
                (0.32, 0.16),
                (0.19, 0.16),
                (0.5, 0.78),
                (0.56, 0.64),
                (0.63, 0.76),
                (0.5, 1.),
            ],
            t.fg,
        );
    }
}

pub(super) fn upscaler(view: &PerfView, name: &str) -> String {
    let Some(([w, _], [ow, _])) = view.render.filter(|&([w, _], [ow, _])| w > 0 && ow > 0) else {
        return name.to_owned();
    };
    // Match the dispatch dimensions within one tile. Custom scales get
    // their actual ratio instead of the nearest named preset.
    let ratio = w as f32 / ow as f32;
    let preset = [
        (1.0, "NATIVE"),
        (0.77, "ULTRA Q"),
        (2.0 / 3.0, "QUALITY"),
        (0.58, "BALANCED"),
        (0.5, "PERF"),
        (1.0 / 3.0, "ULTRA P"),
    ]
    .into_iter()
    .find(|&(scale, _)| (ratio - scale).abs() <= (16.0 / ow as f32).min(0.015));
    match preset {
        Some((_, label)) => format!("{name} {label}"),
        None => format!("{name} {:.0}%", ratio * 100.0),
    }
}

fn graph(c: &mut Canvas, t: &Theme, view: &PerfView) {
    let (samples, threshold) = graph::trace(&view.frames_ms, 288.0);
    if samples.is_empty() {
        return;
    }
    let max = samples.iter().copied().fold(0.0, f32::max).max(threshold);
    let mut points: Vec<_> = samples
        .iter()
        .enumerate()
        .map(|(i, ms)| {
            Point::new(
                259.0 + i as f32 * 160.0 / (samples.len() - 1).max(1) as f32,
                108.0 - ms / max * 17.0,
            )
        })
        .collect();
    if points.len() == 1 {
        c.circle(points[0], 1.3, t.fg);
        return;
    }
    points.extend([Point::new(END, 110.0), Point::new(259.0, 110.0)]);
    c.polygon(&points, t.surface.mix(t.muted, 0.24));
    points.truncate(samples.len());
    c.line(&points, 1.35, t.muted.mix(t.fg, 0.42));
    for (&point, &value) in points.iter().zip(&samples) {
        if value > threshold {
            c.circle(point, 1.45, t.danger);
        }
    }
}

fn capacity(value: Option<(u64, u64)>) -> String {
    match value {
        Some((used, 0)) => format!("{:.1} GB", gb(used)),
        Some((used, total)) => {
            let cap = format!("{:.1}", gb(total));
            format!("{:.1}/{} GB", gb(used), cap.trim_end_matches(".0"))
        }
        None => "-".into(),
    }
}

fn modes(c: &mut Canvas, t: &Theme, view: &PerfView, tint: Rgb) {
    let data = &view.telemetry;
    let nr = if data.adaptive && view.neural_resolution.is_some() {
        "ADAPTIVE NR"
    } else {
        "NR"
    };
    let upscale = data
        .upscaler
        .map(|s| upscaler(view, s))
        .unwrap_or_else(|| "UPSCALE -".into());
    let ratio = view.frame_generation.as_ref().map(|fg| {
        let n = fg.ratio;
        if (n - n.round()).abs() <= 0.15 {
            format!("{n:.0}×")
        } else {
            format!("{n:.1}×")
        }
    });
    let tracing = data.tracing.unwrap_or("OFF").to_ascii_uppercase();
    let entries = [
        (nr, view.neural_resolution.as_deref().unwrap_or("OFF")),
        (upscale.as_str(), ""),
        ("FG", ratio.as_deref().unwrap_or("OFF")),
        ("PT", tracing.as_str()),
    ];
    let width = |style| {
        entries
            .iter()
            .map(|(a, b)| measure(a, style) + measure(b, style))
            .sum::<f32>()
    };
    let mut style = LABEL;
    style.size *= ((END - MARGIN - 52.0) / width(style)).min(1.0);
    let gap = ((END - MARGIN - width(style) - 19.0) / 3.0).max(8.0);
    let mut x = MARGIN;
    for (i, (label, value)) in entries.into_iter().enumerate() {
        if i > 0 {
            c.circle(Point::new(x + gap / 2.0, 211.5), 1.35, t.muted);
            x += gap;
        }
        x = left(c, x, 211.5, label, style, tint);
        if !value.is_empty() {
            x = left(c, x + 6.0, 211.5, value, style, t.fg);
        }
    }
}

pub(super) fn draw(c: &mut Canvas, t: &Theme, view: &PerfView) {
    let tint = if tidal(t) {
        Rgb::hex(0xa8d9dc)
    } else {
        t.muted.mix(t.fg, 0.25)
    };
    let number = |v: Option<f32>| {
        v.filter(|n| n.is_finite())
            .map_or_else(|| "-".into(), |n| format!("{:.0}", n.clamp(0.0, 9999.0)))
    };
    emblem(c, t, MARGIN, 33.0, 27.0);
    left(
        c,
        57.0,
        33.0,
        "REBORN",
        TextStyle::new(Face::Heading, 19.0),
        t.fg,
    );
    let tag = view.telemetry.panel_key.as_deref().map_or_else(
        || "//   TELEMETRY".to_owned(),
        |key| format!("//   {key}   TELEMETRY"),
    );
    right(c, END, 33.0, &tag, LABEL, t.muted);

    let fps = number(view.frame_generation.as_ref().map(|fg| fg.fps).or(view.fps));
    let mut digits = TextStyle::new(Face::Bold, 60.0);
    digits.size *= (72.0 / measure(&fps, digits)).min(1.0);
    let x = c.text(Point::new(MARGIN, 110.0), &fps, digits, t.fg);
    c.text(
        Point::new(MARGIN + x + 6.0, 110.0),
        "FPS",
        TextStyle::new(Face::SemiBold, 19.0),
        t.muted,
    );
    for (y, label, value) in [
        (78.0, "BASE", number(view.fps)),
        (
            103.0,
            "1% LOW",
            view.lows
                .map_or_else(|| "-".into(), |l| low(l.one_percent_ms)),
        ),
    ] {
        let x = left(c, 152.0, y, label, LABEL, t.muted);
        left(c, x + 7.0, y, &value, VALUE, t.fg);
    }
    let ms = view
        .frame_ms
        .filter(|ms| ms.is_finite())
        .map_or_else(|| "-".into(), |ms| format!("{ms:.1} ms"));
    right(c, END, 78.0, &fit(&ms, VALUE, 156.0), VALUE, t.fg);
    graph(c, t, view);
    c.fill(Rect::new(MARGIN, 133.0, END - MARGIN, 1.0), t.line_strong);
    let data = &view.telemetry;
    let percent = |v: Option<f32>| {
        v.filter(|n| n.is_finite())
            .map_or_else(|| "-".into(), |n| format!("{n:.0}%"))
    };
    for (y, a, b, v1, v2) in [
        (
            161.5,
            "GPU",
            "CPU",
            percent(data.gpu_percent),
            percent(data.cpu_percent),
        ),
        (
            186.5,
            "VRAM",
            "RAM",
            capacity(data.vram),
            capacity(data.ram),
        ),
    ] {
        let x = left(c, MARGIN, y, a, LABEL, tint);
        left(c, x + 8.0, y, &fit(&v1, VALUE, 121.0), VALUE, t.fg);
        c.fill(
            Rect::new(174.0, y - 7.0, 1.5, 14.0),
            t.line_strong.mix(t.muted, 0.45),
        );
        let x = left(c, 196.0, y, b, LABEL, tint);
        left(c, x + 8.0, y, &fit(&v2, VALUE, 155.0), VALUE, t.fg);
    }
    if let Some(([_, h], [_, oh])) = view.render {
        let resolution = format!("{h}p > {oh}p");
        right(
            c,
            END,
            161.5,
            &fit(&resolution, LABEL, 132.0),
            LABEL,
            t.muted,
        );
    }
    modes(c, t, view, tint);
}
