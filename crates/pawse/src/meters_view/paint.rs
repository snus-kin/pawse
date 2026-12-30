use gpui::{
    App, Bounds, ContentMask, Font, Hsla, PathBuilder, Pixels, Rgba, SharedString, TextAlign,
    TextRun, Window, fill, point, px, size,
};
use spectrum::meters::{Column, HISTORY, VU_REFERENCE_DB};
use spectrum::{MAX_WINDOW, position};

use super::Feed;
use crate::settings_store::{MeterModule, MeterOptions};

const GAP: f32 = 4.;
const MAX_COLUMNS: f32 = 800.;
const STEREO_FRAMES: usize = 1_024;
const SPECTRUM_RANGE: (f32, f32) = (-12., -96.);
const VU_RANGE: (f32, f32) = (-20., 3.);
const VU_SWEEP: f32 = 0.8;

#[derive(Clone, Copy)]
pub struct Palette {
    pub accent: Hsla,
    pub fg: Hsla,
    pub muted: Hsla,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn weight(module: MeterModule) -> f32 {
    match module {
        MeterModule::Waveform | MeterModule::Spectrogram | MeterModule::Spectrum => 3.,
        MeterModule::Vu | MeterModule::Oscilloscope => 2.,
        MeterModule::Stereometer => 1.4,
        MeterModule::Loudness => 1.2,
    }
}

/// Splits the width between the modules in proportion to their weights.
fn columns(modules: &[MeterModule], width: f32) -> impl Iterator<Item = (MeterModule, f32, f32)> {
    let total: f32 = modules.iter().map(|&m| weight(m)).sum();
    let free = (width - GAP * modules.len().saturating_sub(1) as f32).max(0.);
    let mut x = 0.;
    modules.iter().map(move |&module| {
        let w = free * weight(module) / total;
        let at = x;
        x += w + GAP;
        (module, at, w)
    })
}

/// The module under `x`, a distance from the bar's left edge.
pub fn module_at(modules: &[MeterModule], width: f32, x: f32) -> Option<MeterModule> {
    columns(modules, width)
        .find(|&(_, at, w)| x >= at && x < at + w)
        .map(|(module, ..)| module)
}

struct Painter<'a> {
    origin: gpui::Point<Pixels>,
    palette: Palette,
    options: MeterOptions,
    font: &'a Font,
    window: &'a mut Window,
    cx: &'a mut App,
}

pub fn draw(
    feed: &Feed,
    modules: &[MeterModule],
    options: MeterOptions,
    palette: Palette,
    font: &Font,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let mut painter = Painter {
        origin: bounds.origin,
        palette,
        options,
        font,
        window,
        cx,
    };
    for (module, x, w) in columns(modules, width) {
        let area = Area {
            x,
            y: 0.,
            w,
            h: height,
        };
        if area.w < 8. || area.h < 8. {
            continue;
        }
        painter.rect(area.x, area.y, area.w, area.h, palette.fg.opacity(0.035));
        let mask = ContentMask {
            bounds: painter.bounds(area.x, area.y, area.w, area.h),
        };
        painter.masked(mask, |p| match module {
            MeterModule::Waveform => p.waveform(feed, area),
            MeterModule::Spectrogram => p.spectrogram(feed, area),
            MeterModule::Spectrum => p.spectrum(feed, area),
            MeterModule::Stereometer => p.stereometer(feed, area),
            MeterModule::Loudness => p.loudness(feed, area),
            MeterModule::Vu => p.vu(feed, area),
            MeterModule::Oscilloscope => p.oscilloscope(feed, area),
        });
    }
}

/// Red for lows, green for mids and blue for highs, mixed by their share.
fn band_color(column: &Column) -> Hsla {
    // Highs carry far less energy than lows, so weigh them up to show at all.
    let [low, mid, high] = [
        column.bands[0].sqrt(),
        column.bands[1].sqrt() * 1.6,
        column.bands[2].sqrt() * 2.6,
    ];
    let top = low.max(mid).max(high).max(f32::EPSILON);
    let channel = |v: f32| 0.2 + 0.8 * (v / top).powi(2);
    Rgba {
        r: channel(low),
        g: channel(mid),
        b: channel(high),
        a: 1.,
    }
    .into()
}

impl Painter<'_> {
    fn bounds(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(
            point(self.origin.x + px(x), self.origin.y + px(y)),
            size(px(w), px(h)),
        )
    }

    fn masked(&mut self, mask: ContentMask<Pixels>, paint: impl FnOnce(&mut Painter)) {
        let Painter {
            origin,
            palette,
            options,
            font,
            window,
            cx,
        } = self;
        window.with_content_mask(Some(mask), |window| {
            paint(&mut Painter {
                origin: *origin,
                palette: *palette,
                options: *options,
                font,
                window,
                cx,
            });
        });
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Hsla) {
        let bounds = self.bounds(x, y, w, h);
        self.window.paint_quad(fill(bounds, color));
    }

    fn path(&mut self, mut builder: PathBuilder, points: &[(f32, f32)], color: Hsla, close: bool) {
        let origin = self.origin;
        let at = |(x, y): (f32, f32)| point(origin.x + px(x), origin.y + px(y));
        let Some((&first, rest)) = points.split_first() else {
            return;
        };
        builder.move_to(at(first));
        for &p in rest {
            builder.line_to(at(p));
        }
        if close {
            builder.close();
        }
        if let Ok(path) = builder.build() {
            self.window.paint_path(path, color);
        }
    }

    fn line(&mut self, points: &[(f32, f32)], width: f32, color: Hsla) {
        self.path(PathBuilder::stroke(px(width)), points, color, false);
    }

    /// Text centred on `(x, y)`.
    fn text(&mut self, text: impl Into<SharedString>, x: f32, y: f32, size: f32, color: Hsla) {
        let text = text.into();
        let run = TextRun {
            len: text.len(),
            font: self.font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = self
            .window
            .text_system()
            .shape_line(text, px(size), &[run], None);
        let height = size * 1.3;
        let at = point(
            self.origin.x + px(x) - line.width() / 2.,
            self.origin.y + px(y - height / 2.),
        );
        if let Err(e) = line.paint(at, px(height), TextAlign::Left, None, self.window, self.cx) {
            log::debug!("meters: label paint failed: {e}");
        }
    }

    fn waveform(&mut self, feed: &Feed, a: Area) {
        let mid = a.y + a.h / 2.;
        // Widen the slices if the history is too short to reach across.
        let step = (f32::from(self.options.waveform_zoom.max(1)) / 2.).max(a.w / HISTORY as f32);
        let count = (a.w / step) as usize + 1;
        for (i, column) in feed.meters.columns().rev().take(count).enumerate() {
            let x = a.x + a.w - (i + 1) as f32 * step;
            let top = mid - column.max.clamp(-1., 1.) * a.h / 2.;
            let bottom = mid - column.min.clamp(-1., 1.) * a.h / 2.;
            let color = if self.options.waveform_bands {
                band_color(column)
            } else {
                self.palette.accent
            };
            self.rect(x, top, step, (bottom - top).max(1.), color);
        }
    }

    fn spectrogram(&mut self, feed: &Feed, a: Area) {
        const STEPS: u8 = 12;
        // Very wide views get wider columns, which bounds the work and always fits.
        let cell = f32::from(self.options.spectrogram_column.max(1)).max(a.w / MAX_COLUMNS);
        let bands = feed.buckets;
        let row = a.h / bands as f32;
        let count = (a.w / cell) as usize + 1;
        for (i, column) in feed.spectrogram.iter().rev().take(count).enumerate() {
            let x = a.x + a.w - (i + 1) as f32 * cell;
            let shade = |band: usize| (u16::from(column[band]) * u16::from(STEPS) / 255) as u8;
            // One quad for each run of equal shade, not one for each cell.
            let mut from = 0;
            while from < column.len() {
                let level = shade(from);
                let mut to = from + 1;
                while to < column.len() && shade(to) == level {
                    to += 1;
                }
                if level > 0 {
                    let t = f32::from(level) / f32::from(STEPS);
                    let hot = ((t - 0.65) / 0.35).clamp(0., 1.);
                    let color = self.palette.accent.blend(self.palette.fg.opacity(hot));
                    self.rect(
                        x,
                        a.y + a.h - to as f32 * row,
                        cell,
                        (to - from) as f32 * row,
                        color.opacity((t * 1.3).min(1.)),
                    );
                }
                from = to;
            }
        }
    }

    fn spectrum(&mut self, feed: &Feed, a: Area) {
        let (top, floor) = SPECTRUM_RANGE;
        let y = |db: f32| a.y + ((top - db) / (top - floor)).clamp(0., 1.) * a.h;
        for (hz, label) in [(100., "100"), (1_000., "1k"), (10_000., "10k")] {
            let x = a.x + a.w * position(hz);
            self.rect(x, a.y, 1., a.h, self.palette.fg.opacity(0.08));
            self.text(label, x, a.y + 8., 9., self.palette.muted);
        }
        let freqs = feed.analyzer.frequencies();
        let trace = |values: &[f32]| -> Vec<(f32, f32)> {
            freqs
                .iter()
                .zip(values)
                .map(|(&hz, &db)| (a.x + a.w * position(hz), y(db)))
                .collect()
        };
        let mut outline = trace(feed.analyzer.levels());
        let curve = outline.len();
        outline.extend([(a.x + a.w, a.y + a.h), (a.x, a.y + a.h)]);
        let shade = self.palette.accent.opacity(0.28);
        self.path(PathBuilder::fill(), &outline, shade, true);
        self.line(&outline[..curve], 1.4, self.palette.accent);
        if self.options.spectrum_peaks {
            let peaks = trace(feed.analyzer.peaks());
            self.line(&peaks, 0.9, self.palette.fg.opacity(0.36));
        }
    }

    fn stereometer(&mut self, feed: &Feed, a: Area) {
        let footer = 12.;
        let (cx, cy) = (a.x + a.w / 2., a.y + (a.h - footer) / 2.);
        let radius = (a.w.min(a.h - footer) / 2. - 2.).max(1.);
        let guide = self.palette.fg.opacity(0.12);
        let d = radius * std::f32::consts::FRAC_1_SQRT_2;
        self.line(&[(cx - d, cy - d), (cx + d, cy + d)], 1., guide);
        self.line(&[(cx + d, cy - d), (cx - d, cy + d)], 1., guide);
        let from = MAX_WINDOW - STEREO_FRAMES;
        let dot = self.palette.accent.opacity(0.7);
        for (&l, &r) in feed.left[from..].iter().zip(&feed.right[from..]).step_by(2) {
            // Mono stands upright, and quiet material is scaled up to be seen.
            let (side, up) = ((r - l) / 2., (l + r) / 2.);
            let length = side.hypot(up);
            if length > 1e-4 {
                let gain = if self.options.stereo_linear {
                    radius
                } else {
                    radius * length.min(1.).sqrt() / length
                };
                self.rect(
                    cx + side * gain - 0.75,
                    cy - up * gain - 0.75,
                    1.5,
                    1.5,
                    dot,
                );
            }
        }
        let y = a.y + a.h - footer / 2.;
        let half = a.w / 2. - 6.;
        self.rect(cx - half, y - 1., half * 2., 2., guide);
        self.rect(cx - 0.5, y - 4., 1., 8., guide);
        let at = cx + feed.meters.correlation() * half;
        self.rect(at - 1.5, y - 4., 3., 8., self.palette.accent);
    }

    fn loudness(&mut self, feed: &Feed, a: Area) {
        let bar = (a.w * 0.12).clamp(3., 10.);
        for (i, db) in feed.meters.peak_db().into_iter().enumerate() {
            let x = a.x + 6. + i as f32 * (bar + 2.);
            let floor = f32::from(self.options.loudness_floor_db).min(-1.);
            let level = (1. - db / floor).clamp(0., 1.);
            let h = (a.h - 8.) * level;
            let color = if db > -1. {
                gpui::red()
            } else {
                self.palette.accent
            };
            self.rect(x, a.y + 4., bar, a.h - 8., self.palette.fg.opacity(0.07));
            self.rect(x, a.y + a.h - 4. - h, bar, h, color);
        }
        let left = 6. + bar * 2. + 2.;
        let x = a.x + left + (a.w - left) / 2.;
        let read = |lufs: f32| -> SharedString {
            if lufs < -70. {
                "—".into()
            } else {
                format!("{lufs:.1}").into()
            }
        };
        for (i, (label, value)) in [
            ("LUFS M", feed.meters.momentary_lufs()),
            ("LUFS S", feed.meters.short_term_lufs()),
        ]
        .into_iter()
        .enumerate()
        {
            let y = a.y + a.h * (0.2 + 0.45 * i as f32);
            self.text(label, x, y, 8.5, self.palette.muted);
            self.text(read(value), x, y + 15., 13., self.palette.fg);
        }
    }

    fn vu(&mut self, feed: &Feed, a: Area) {
        // The meters read against -18 dBFS; move that to the chosen reference.
        let offset = VU_REFERENCE_DB - f32::from(self.options.vu_reference_db);
        let dial = a.w / 2.;
        let labelled = dial >= 110. && a.h >= 90.;
        for (i, (level, name)) in feed.meters.vu().into_iter().zip(["L", "R"]).enumerate() {
            let level = level + offset;
            let cx = a.x + dial * (i as f32 + 0.5);
            let cy = a.y + a.h - 18.;
            // Fit the whole arc and its labels inside this channel's half.
            let margin = if labelled { 16. } else { 6. };
            let radius = ((dial / 2. - margin) / VU_SWEEP.sin())
                .min(a.h - 18. - margin - 4.)
                .max(4.);
            let at = |vu: f32, r: f32| {
                let (sin, cos) = vu_angle(vu).sin_cos();
                (cx + sin * r, cy - cos * r)
            };
            let arc = |from: f32, to: f32| -> Vec<(f32, f32)> {
                (0..=24)
                    .map(|step| at(vu_at(from + (to - from) * step as f32 / 24.), radius))
                    .collect()
            };
            let zero = vu_position(0.);
            self.line(&arc(0., zero), 1.5, self.palette.fg.opacity(0.45));
            self.line(&arc(zero, 1.), 3.5, gpui::red());
            for (mark, label) in [
                (-20., Some("20")),
                (-10., Some("10")),
                (-7., None),
                (-5., Some("5")),
                (-3., None),
                (0., Some("0")),
                (3., Some("+3")),
            ] {
                let color = if mark >= 0. {
                    gpui::red()
                } else {
                    self.palette.muted
                };
                self.line(&[at(mark, radius), at(mark, radius + 4.)], 1., color);
                if let Some(label) = label.filter(|_| labelled) {
                    let (x, y) = at(mark, radius + 11.);
                    self.text(label, x, y, 8., color);
                }
            }
            let needle = if level > VU_RANGE.1 {
                gpui::red()
            } else {
                self.palette.accent
            };
            self.line(&[(cx, cy), at(level, radius - 2.)], 1.5, needle);
            self.rect(cx - 3., cy - 3., 6., 6., self.palette.fg.opacity(0.6));
            self.text(name, cx, a.y + a.h - 7., 9., self.palette.muted);
        }
        self.text("VU", a.x + dial, a.y + a.h - 7., 9., self.palette.muted);
    }

    fn oscilloscope(&mut self, feed: &Feed, a: Area) {
        let mid = a.y + a.h / 2.;
        self.rect(a.x, mid, a.w, 1., self.palette.fg.opacity(0.1));
        let fade = f32::from(self.options.scope_persistence_ms) / 1_000.;
        let newest = feed.traces.len().saturating_sub(1);
        for (i, (age, samples)) in feed.traces.iter().enumerate() {
            let (glow, width) = if i == newest {
                (1., 1.4)
            } else if fade > 0. {
                (0.45 * (-age / fade).exp(), 1.)
            } else {
                continue;
            };
            let last = (samples.len().max(2) - 1) as f32;
            let trace: Vec<(f32, f32)> = samples
                .iter()
                .enumerate()
                .map(|(x, sample)| {
                    let y = mid - sample.clamp(-1., 1.) * a.h / 2.;
                    (a.x + x as f32 / last * a.w, y)
                })
                .collect();
            self.line(&trace, width, self.palette.accent.opacity(glow));
        }
    }
}

/// Where a reading sits on the dial, 0 to 1. A real VU dial is linear in
/// voltage, which spreads out the top of the range.
fn vu_position(vu: f32) -> f32 {
    let volts = |db: f32| 10f32.powf(db / 20.);
    ((volts(vu) - volts(VU_RANGE.0)) / (volts(VU_RANGE.1) - volts(VU_RANGE.0))).clamp(0., 1.)
}

/// The reading at a position on the dial.
fn vu_at(position: f32) -> f32 {
    let volts = |db: f32| 10f32.powf(db / 20.);
    20. * (volts(VU_RANGE.0) + position * (volts(VU_RANGE.1) - volts(VU_RANGE.0))).log10()
}

/// The needle's angle from upright, in radians.
fn vu_angle(vu: f32) -> f32 {
    (vu_position(vu) * 2. - 1.) * VU_SWEEP
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_finds_the_module_under_it() {
        let modules = [MeterModule::Waveform, MeterModule::Spectrum];
        assert_eq!(module_at(&modules, 604., 10.), Some(MeterModule::Waveform));
        assert_eq!(module_at(&modules, 604., 600.), Some(MeterModule::Spectrum));
        assert_eq!(module_at(&modules, 604., 302.), None);
    }

    #[test]
    fn modules_fill_the_width_without_overlapping() {
        let placed: Vec<_> = columns(&MeterModule::ALL, 1_200.).collect();
        assert_eq!(placed.len(), MeterModule::ALL.len());
        for pair in placed.windows(2) {
            assert!((pair[0].1 + pair[0].2 + GAP - pair[1].1).abs() < 1e-3);
        }
        let (_, x, w) = placed[placed.len() - 1];
        assert!((x + w - 1_200.).abs() < 1e-2);
    }
}
