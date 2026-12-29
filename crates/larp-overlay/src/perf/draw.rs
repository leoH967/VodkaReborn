use super::layout::{Block, COLUMN_GAP, LABEL, Layout, PAD, POOL_GAP, POOL_LABEL_X, ROW, TITLE, VALUE, gb, pool_rows};
use super::{FrameGeneration, Lows, Vram, graph};
use crate::text::{Face, TextStyle, baseline, fit, measure};
use crate::{Canvas, Picture, Point, Rect, Rgb, Theme, widgets};

impl Layout<'_> {
    pub fn draw(self, t: &Theme, scale: f32, opacity: u32) -> Picture {
        let compact = matches!(self.blocks.first(), Some((_, Block::Capsule(_))));
        let mut canvas = super::capsule::glass(self.size, scale, t, opacity);
        for (r, block) in self.blocks {
            let y = r.center().y;
            match block {
                Block::Capsule(view) => super::capsule::draw(&mut canvas, t, view),
                Block::Header(version) => {
                    super::capsule::emblem(&mut canvas, t, r.x, y, ROW);
                    let brand = TextStyle::new(Face::SemiBold, 15.0);
                    let end = left(&mut canvas, r.x + ROW + 7.0, y, "Vodka Reborn", brand, t.fg);
                    let version = fit(version, VALUE, r.right() - end - 10.0);
                    right(&mut canvas, r.right(), y, &version, VALUE, t.muted);
                }
                Block::Rate { displayed, real } => rate(&mut canvas, t, r, displayed, real),
                Block::Resolution(render, fg) => resolution(&mut canvas, t, r, render, fg),
                Block::Graph(view) => graph::draw(&mut canvas, t, r, view),
                Block::Lows(lows) => trio(&mut canvas, t, r, lows),
                Block::Limiter { heading, tip, urgent } => {
                    let strip = Rect::new(6.0, r.y, r.width - 12.0, r.height);
                    let tint = if urgent { t.warn } else { t.accent };
                    canvas.frost(strip, 12.0, t.surface.mix(tint, 0.07), t.panel);
                    canvas.rim(strip, 12.0, t.line_strong, t.line);
                    canvas.rounded(Rect::new(8.0, r.y + 11.0, 2.5, r.height - 22.0), 1.25, tint);
                    let mut middle = r.y + 9.0 + ROW / 2.0;
                    for line in heading {
                        left(&mut canvas, PAD, middle, &line, TITLE, if urgent { t.warn } else { t.fg });
                        middle += ROW;
                    }
                    for line in tip {
                        left(&mut canvas, PAD, middle, &line, LABEL, t.muted);
                        middle += ROW;
                    }
                }
                Block::Meter { label, value, fraction, warn } => {
                    let bar = Rect::new(r.x + 106.0, y - 2.5, r.width - 106.0 - 72.0, 5.0);
                    if let Some(f) = fraction.filter(|f| f.is_finite()) {
                        widgets::meter(&mut canvas, t, bar, f.clamp(0.0, 1.0), label == "GPU");
                    }
                    left(&mut canvas, r.x, y, label, LABEL, t.muted);
                    let colour = if warn { t.warn } else { t.fg };
                    right(&mut canvas, r.right(), y, &fit(&value, VALUE, 62.0), VALUE, colour);
                }
                Block::Line { label, value, warn } => {
                    let end = left(&mut canvas, r.x, y, label, LABEL, t.muted);
                    let width = if label.is_empty() { r.width } else { r.right() - end - 10.0 };
                    let colour = if warn { t.warn } else { t.fg };
                    right(&mut canvas, r.right(), y, &fit(&value, VALUE, width), VALUE, colour);
                }
                Block::Memory(vram) => memory(&mut canvas, t, r, vram),
                Block::Divider => canvas.fill(r, t.line),
            }
        }
        super::capsule::finish(canvas, t, self.size, if compact { 26.0 } else { 19.0 })
    }
}

pub(super) fn left(c: &mut Canvas, x: f32, y: f32, text: &str, style: TextStyle, colour: Rgb) -> f32 {
    x + c.text(Point::new(x, baseline(y, style)), text, style, colour)
}

pub(super) fn right(c: &mut Canvas, x: f32, y: f32, text: &str, style: TextStyle, colour: Rgb) -> f32 {
    let start = x - measure(text, style);
    left(c, start, y, text, style, colour);
    start
}

fn rate(c: &mut Canvas, t: &Theme, r: Rect, displayed: f32, real: Option<f32>) {
    let units = TextStyle::new(Face::Bold, 14.0);
    let base = TextStyle::new(Face::Bold, 24.0);
    let digits = |fps: f32| format!("{:.0}", fps.clamp(0.0, 9999.0));
    let displayed = digits(displayed);
    let mut right_edge = r.right();
    let baseline_y = r.bottom() - 5.0;
    if let Some(real) = real {
        // Keep the rendered rate anchored to the right as displayed FPS
        // crosses powers of ten. The divider separates the two readouts.
        let real = digits(real);
        let label = "Base FPS";
        let width = measure(label, LABEL).max(measure("9999", base));
        let centre = r.right() - width / 2.0;
        left(c, centre - measure(label, LABEL) / 2.0, r.y + 8.0, label, LABEL, t.muted);
        left(c, centre - measure(&real, base) / 2.0, r.bottom() - 10.0, &real, base, t.fg);
        let split = r.right() - width - 13.0;
        c.fill(Rect::new(split, r.y + 3.0, 1.0, r.height - 6.0), t.line_strong);
        right_edge = split - 12.0;
    }
    let mut style = TextStyle::new(Face::Bold, 47.0);
    let space = right_edge - r.x - 7.0 - measure("FPS", units);
    style.size *= (space / measure(&displayed, style)).min(1.0);
    let width = c.text(Point::new(r.x, baseline_y), &displayed, style, t.fg);
    c.text(Point::new(r.x + width + 7.0, baseline_y), "FPS", units, t.accent_ink(t.surface));
}

pub(super) fn low(ms: f32) -> String {
    if ms.is_finite() && ms > 0.0 {
        format!("{:.0}", (1000.0 / ms).min(9999.0))
    } else {
        "-".to_owned()
    }
}

fn badge(fg: &FrameGeneration) -> String {
    let backend = if fg.backend.is_empty() { "Frame gen" } else { &fg.backend };
    let ratio = fg.ratio;
    let nearest = ratio.round();
    if (nearest - 0.15..=nearest + 0.15).contains(&ratio) {
        format!("{backend} {nearest:.0}x")
    } else {
        format!("{backend} {ratio:.1}x")
    }
}

fn resolution(c: &mut Canvas, t: &Theme, r: Rect, render: Option<([u32; 2], [u32; 2])>, fg: Option<&FrameGeneration>) {
    let y = r.center().y;
    let mut end = r.right();
    if let Some(fg) = fg {
        let width = if render.is_some() { r.width * 0.4 } else { r.width };
        let value = fit(&badge(fg), VALUE, width - 15.0);
        let w = measure(&value, VALUE) + 15.0;
        let chip = Rect::new(end - w, r.y - 1.0, w, r.height + 2.0);
        let fill = t.panel.mix(t.accent, 0.12);
        c.surface(chip, chip.height / 2.0, fill);
        right(c, end - 7.5, y, &value, VALUE, t.accent_ink(fill));
        end = chip.x - 8.0;
    }
    if let Some(([w, h], [ow, oh])) = render {
        let from = fit(&format!("{w}×{h}"), VALUE, (end - r.x) * 0.5);
        let x = left(c, r.x, y, &from, VALUE, t.fg);
        left(c, x, y, &fit(&format!(" to {ow}×{oh}"), LABEL, end - x), LABEL, t.muted);
    }
}

fn trio(c: &mut Canvas, t: &Theme, r: Rect, lows: Lows) {
    let labels = ["1% low", "0.1% low", "Peak / 60 s"];
    let figures = [low(lows.one_percent_ms), low(lows.tenth_percent_ms), format!("{:.1} ms", lows.longest_ms)];
    let width = r.width / 3.0;
    let style = TextStyle::new(Face::Bold, 17.0);
    for (i, (label, value)) in labels.into_iter().zip(figures).enumerate() {
        let x = r.x + width * i as f32;
        let middle = x + width / 2.0;
        if i > 0 {
            c.fill(Rect::new(x - 0.5, r.y + 4.0, 1.0, r.height - 8.0), t.line);
        }
        let value = fit(&value, style, width - 6.0);
        left(c, middle - measure(label, LABEL) / 2.0, r.y + ROW / 2.0, label, LABEL, t.muted);
        left(c, middle - measure(&value, style) / 2.0, r.bottom() - ROW / 2.0, &value, style, t.fg);
    }
}

fn memory(c: &mut Canvas, t: &Theme, r: Rect, vram: &Vram) {
    let y = r.y + ROW / 2.0;
    left(c, r.x, y, "VRAM", LABEL, t.muted);
    let target = vram.target.filter(|&n| n > 0).unwrap_or(vram.budget);
    let of = if target > 0 { format!(" of {:.1} GB", gb(target)) } else { " GB".into() };
    let end = right(c, r.right(), y, &of, LABEL, t.muted);
    let colour = if target > 0 && vram.used > target { t.warn } else { t.fg };
    right(c, end, y, &format!("{:.1}", gb(vram.used)), VALUE, colour);

    let bar = Rect::new(r.x, r.y + ROW + 6.0, r.width, 8.0);
    widgets::vram_bar(c, t, bar, vram);
    let mut index = 0;
    let mut y = bar.bottom() + 8.0 + ROW / 2.0;
    for row in pool_rows(&vram.pools, r.width) {
        let column = if row.len() == 1 { r.width } else { (r.width - COLUMN_GAP) / 2.0 };
        let mut x = r.x;
        for pool in row {
            let colour = widgets::segment_colour(t, index, vram.pools.len());
            c.rounded(Rect::new(x, y - 4.0, 8.0, 8.0), 2.0, colour);
            let amount = fit(&format!("{:.1}", gb(pool.bytes)), VALUE, column * 0.5);
            let end = right(c, x + column, y, &amount, VALUE, t.fg);
            let label = fit(&pool.name, LABEL, end - x - POOL_LABEL_X - POOL_GAP);
            left(c, x + POOL_LABEL_X, y, &label, LABEL, t.muted);
            index += 1;
            x += column + COLUMN_GAP;
        }
        y += ROW + 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_digit_rate_keeps_the_side_column_inside_the_padding() {
        let theme = Theme::EMBER;
        let mut canvas = Canvas::new(crate::Size::new(280.0, 40.0), 1.0, theme.bg);
        rate(&mut canvas, &theme, Rect::new(PAD, 0.0, 280.0 - 2.0 * PAD, 40.0), 1248.0, Some(312.0));
        let picture = canvas.finish(0.0);
        let rows = picture.pixels.chunks_exact(280);
        for row in rows {
            assert!(row[264..].iter().all(|pixel| *pixel == theme.bg.0));
        }
        // The base rate remains in its own right-hand column.
        let ink = |x| picture.pixels.chunks_exact(280).skip(18).any(|row| row[x] != theme.bg.0);
        assert!((250..264).any(ink));
    }

    #[test]
    fn generation_badge_snaps_near_whole_multipliers() {
        let badge_for = |backend: &str, ratio| badge(&FrameGeneration { backend: backend.into(), ratio, fps: 124.0 });
        for ratio in [1.85, 2.0, 2.15] {
            assert_eq!(badge_for("DLSS", ratio), "DLSS 2x");
        }
        assert_eq!(badge_for("FSR", 3.0), "FSR 3x");
        assert_eq!(badge_for("DLSS", 3.99), "DLSS 4x");
        assert_eq!(badge_for("XeSS", 1.6), "XeSS 1.6x");
        assert_eq!(badge_for("", 2.0), "Frame gen 2x");
    }
}
