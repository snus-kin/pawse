mod paint;
pub mod settings;

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use audio_output::SignalTap;
use gpui::{
    AppContext, Bounds, ClickEvent, Context, EventEmitter, Font, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, Render, StatefulInteractiveElement, Styled, Subscription, Task,
    Window, canvas, div,
};
use gpui_component::ActiveTheme;
use spectrum::meters::{Meters, trigger};
use spectrum::{Analyzer, MAX_WINDOW, Settings};

use crate::frame_grid;
use crate::services::Services;
use crate::settings_store::{MeterModule, MeterOptions, SettingsStore, SpectrumFrameRate};
use crate::theme_colors::Colors;

const IDLE_POLL: Duration = Duration::from_millis(250);
const LATENCY_REFRESH: Duration = Duration::from_secs(3);
const HIDDEN_AFTER: Duration = Duration::from_secs(1);
const POINTS: usize = 512;
/// Enough for the most buckets the spectrogram offers.
const SPECTROGRAM_POINTS: usize = 768;
const RELEASE_SECONDS: f32 = 0.16;

const SCOPE_POINTS: usize = 256;
const SCOPE_TRACES: usize = 48;
const SPECTROGRAM_RATE: f32 = 50.;
const SPECTROGRAM_HISTORY: usize = 1_600;
const SPECTROGRAM_RANGE: (f32, f32) = (-78., -18.);

/// The bar runs along the bottom edge and takes this share of the view.
pub struct Block {
    min: f32,
    share: f32,
    max: f32,
}

pub const BAR: Block = Block {
    min: 72.,
    share: 0.17,
    max: 180.,
};

/// The bar while one module is expanded.
pub const EXPANDED: Block = Block {
    min: 72.,
    share: 0.5,
    max: 520.,
};

/// A click expanded a module or put the bar back.
pub struct ExpandedChanged;

impl Block {
    pub fn fit(&self, stack: f32, keep: f32) -> Option<f32> {
        let height = (stack * self.share)
            .clamp(self.min, self.max)
            .min(stack - keep);
        (height >= self.min).then_some(height)
    }
}

/// What the painter reads: the meters and the newest stretch of the signal.
struct Feed {
    analyzer: Analyzer,
    /// Unsmoothed, so the spectrogram stays sharp whatever the spectrum shows.
    fine: Analyzer,
    buckets: usize,
    meters: Meters,
    left: Vec<f32>,
    right: Vec<f32>,
    rate: u32,
    spectrogram: VecDeque<Vec<u8>>,
    /// Scope sweeps still glowing, oldest first, each with its age in seconds.
    traces: VecDeque<(f32, Vec<f32>)>,
    sweep_debt: f32,
}

impl Feed {
    fn new() -> Self {
        let mut analyzer = Analyzer::new();
        analyzer.set_points(POINTS);
        let mut fine = Analyzer::new();
        fine.set_points(SPECTROGRAM_POINTS);
        Self {
            analyzer,
            fine,
            buckets: usize::from(MeterOptions::default().spectrogram_buckets),
            meters: Meters::default(),
            left: vec![0.; MAX_WINDOW],
            right: vec![0.; MAX_WINDOW],
            rate: 44_100,
            spectrogram: VecDeque::with_capacity(SPECTROGRAM_HISTORY),
            traces: VecDeque::with_capacity(SCOPE_TRACES),
            sweep_debt: 0.,
        }
    }

    /// Takes in the last `fresh` frames of the buffers as not yet metered.
    fn hear(&mut self, rate: u32, fresh: usize) {
        self.rate = rate;
        let from = MAX_WINDOW - fresh.min(MAX_WINDOW);
        self.meters
            .process(rate, &self.left[from..], &self.right[from..]);
        let len = spectrum::window_len(rate);
        let tail = self.left[MAX_WINDOW - len..]
            .iter()
            .zip(&self.right[MAX_WINDOW - len..]);
        for (slot, (l, r)) in self.analyzer.signal_tail_mut(rate).iter_mut().zip(tail) {
            *slot = (l + r) / 2.;
        }
        let tail = self.left[MAX_WINDOW - len..]
            .iter()
            .zip(&self.right[MAX_WINDOW - len..]);
        for (slot, (l, r)) in self.fine.signal_tail_mut(rate).iter_mut().zip(tail) {
            *slot = (l + r) / 2.;
        }
    }

    fn scroll(&mut self, columns: usize) {
        if columns == 0 {
            return;
        }
        let levels = self.fine.levels();
        let (floor, ceiling) = SPECTROGRAM_RANGE;
        let buckets = self.buckets;
        let column: Vec<u8> = (0..buckets)
            .map(|band| {
                let from = band * levels.len() / buckets;
                let to = ((band + 1) * levels.len() / buckets).max(from + 1);
                let db = levels[from..to].iter().copied().fold(floor, f32::max);
                (((db - floor) / (ceiling - floor)).clamp(0., 1.) * 255.) as u8
            })
            .collect();
        for _ in 0..columns {
            if self.spectrogram.len() == SPECTROGRAM_HISTORY {
                self.spectrogram.pop_front();
            }
            self.spectrogram.push_back(column.clone());
        }
    }

    /// Ages the scope's traces and, when one is due, draws a new one.
    fn sweep(&mut self, dt: f32, options: MeterOptions) {
        let fade = f32::from(options.scope_persistence_ms) / 1_000.;
        for (age, _) in &mut self.traces {
            *age += dt;
        }
        self.sweep_debt += dt * f32::from(options.scope_sweeps.max(1));
        if self.sweep_debt < 1. {
            return;
        }
        self.sweep_debt = self.sweep_debt.fract();

        let span = ((self.rate as f32 * f32::from(options.scope_ms) / 1_000.) as usize)
            .clamp(2, MAX_WINDOW / 4);
        let from = MAX_WINDOW - span * 3;
        let mono: Vec<f32> = self.left[from..]
            .iter()
            .zip(&self.right[from..])
            .map(|(l, r)| (l + r) / 2.)
            .collect();
        let start = trigger(&mono, self.rate, span);
        let trace = (0..SCOPE_POINTS)
            .map(|i| mono[start + i * (span - 1) / (SCOPE_POINTS - 1)])
            .collect();

        // After three time constants a trace can no longer be seen.
        self.traces.retain(|(age, _)| *age < fade * 3.);
        if self.traces.len() == SCOPE_TRACES {
            self.traces.pop_front();
        }
        self.traces.push_back((0., trace));
    }

    fn is_settled(&self) -> bool {
        self.analyzer.is_settled(true)
            && self.fine.is_settled(true)
            && self.meters.is_quiet()
            && self
                .traces
                .iter()
                .all(|(_, trace)| trace.iter().all(|s| s.abs() < 1e-4))
            && self.spectrogram.iter().flatten().all(|&level| level == 0)
    }
}

pub struct MetersView {
    feed: Feed,
    /// The module that has the whole bar to itself.
    expanded: Option<MeterModule>,
    bounds: Bounds<Pixels>,
    modules: Vec<MeterModule>,
    options: MeterOptions,
    period: Duration,
    window_active: bool,
    tap: Option<Arc<SignalTap>>,
    /// The tap position already metered.
    heard_to: Option<u64>,
    wanted: bool,
    scroll_debt: f32,
    last_tick: Instant,
    painted_at: Instant,
    idle: bool,
    latency_at: Option<Instant>,
    frames: Option<Task<()>>,
    _settings_subscription: Subscription,
}

impl MetersView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings_subscription =
            cx.observe_global::<SettingsStore>(|this: &mut Self, cx| this.apply_settings(cx));
        let mut view = Self {
            feed: Feed::new(),
            expanded: None,
            bounds: Bounds::default(),
            modules: Vec::new(),
            options: MeterOptions::default(),
            period: frame_grid::FAST,
            window_active: true,
            tap: None,
            heard_to: None,
            wanted: false,
            scroll_debt: 0.,
            last_tick: Instant::now(),
            painted_at: Instant::now(),
            idle: false,
            latency_at: None,
            frames: None,
            _settings_subscription: settings_subscription,
        };
        view.apply_settings(cx);
        view
    }

    pub fn set_wanted(&mut self, wanted: bool, cx: &mut Context<Self>) {
        if self.wanted == wanted {
            return;
        }
        self.wanted = wanted;
        if wanted {
            self.last_tick = Instant::now();
            self.painted_at = self.last_tick;
            self.idle = false;
            self.frames = Some(cx.spawn(async move |this, cx| {
                loop {
                    let Ok(wait) = this.update(cx, |view, cx| view.tick(cx)) else {
                        return;
                    };
                    cx.background_executor().timer(wait).await;
                }
            }));
        } else {
            self.frames = None;
            if let Some(tap) = self.tap.take() {
                tap.set_active(false);
            }
            self.heard_to = None;
        }
    }

    pub fn expanded(&self) -> Option<MeterModule> {
        self.expanded
    }

    fn click(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.expanded = match self.expanded {
            Some(_) => None,
            None => paint::module_at(
                &self.modules,
                f32::from(self.bounds.size.width),
                f32::from(position.x - self.bounds.origin.x),
            ),
        };
        cx.emit(ExpandedChanged);
        cx.notify();
    }

    fn apply_settings(&mut self, cx: &mut Context<Self>) {
        let store = cx.global::<SettingsStore>();
        self.feed.analyzer.set_settings(Settings {
            smoothing_octaves: store.spectrum_smoothing().octaves(),
            tilt_db_per_octave: store.spectrum_tilt().db_per_octave(),
            release_seconds: RELEASE_SECONDS,
        });
        self.feed.fine.set_settings(Settings {
            smoothing_octaves: 1. / 48.,
            tilt_db_per_octave: store.spectrum_tilt().db_per_octave(),
            release_seconds: 0.05,
        });
        self.period = match store.spectrum_frame_rate() {
            SpectrumFrameRate::HighRefresh => frame_grid::FASTEST,
            SpectrumFrameRate::Smooth => frame_grid::FAST,
            SpectrumFrameRate::Efficient => frame_grid::SLOW,
        };
        let (modules, options) = (store.meter_modules(), store.meter_options());
        self.feed
            .meters
            .set_vu_rise(f32::from(options.vu_rise_ms) / 1_000.);
        let buckets = usize::from(options.spectrogram_buckets).clamp(1, SPECTROGRAM_POINTS);
        if self.feed.buckets != buckets {
            self.feed.buckets = buckets;
            self.feed.spectrogram.clear();
        }
        if self.modules != modules || self.options != options {
            (self.modules, self.options) = (modules, options);
            if self.expanded.is_some_and(|m| !self.modules.contains(&m)) {
                self.expanded = None;
                cx.emit(ExpandedChanged);
            }
            cx.notify();
        }
    }

    fn sync_tap(&mut self, cx: &mut Context<Self>) {
        let tap = cx.global::<Services>().player.signal_tap();
        let same = match (&tap, &self.tap) {
            (Some(new), Some(old)) => Arc::ptr_eq(new, old),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        if let Some(old) = self.tap.take() {
            old.set_active(false);
        }
        if let Some(new) = &tap {
            new.set_active(true);
        }
        self.tap = tap;
        self.heard_to = None;
        self.latency_at = None;
    }

    fn refresh_latency(&mut self, cx: &mut Context<Self>) {
        let Some(tap) = &self.tap else {
            return;
        };
        if self
            .latency_at
            .is_some_and(|at| at.elapsed() < LATENCY_REFRESH)
        {
            return;
        }
        let output = cx.global::<Services>().output.clone();
        if !Arc::ptr_eq(tap, &output.signal_tap()) {
            return;
        }
        self.latency_at = Some(Instant::now());
        cx.background_spawn(async move { output.refresh_tap_latency() })
            .detach();
    }

    fn tick(&mut self, cx: &mut Context<Self>) -> Duration {
        self.sync_tap(cx);
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32().min(0.25);
        self.last_tick = now;
        let feed = &mut self.feed;
        let heard = self
            .tap
            .as_ref()
            .and_then(|tap| tap.read(&mut feed.left, &mut feed.right));
        if heard.is_none() && self.feed.is_settled() {
            self.idle = true;
            return IDLE_POLL;
        }
        if std::mem::take(&mut self.idle) {
            self.painted_at = now;
        }
        if now.duration_since(self.painted_at) > HIDDEN_AFTER {
            cx.notify();
            return IDLE_POLL;
        }
        match heard {
            Some((rate, end)) => {
                self.refresh_latency(cx);
                // The estimate of what is heard can step back a little: never
                // meter the same frames twice.
                let from = self.heard_to.unwrap_or(end);
                self.feed.hear(rate, end.saturating_sub(from) as usize);
                self.heard_to = Some(from.max(end));
            }
            None => {
                self.feed.left.fill(0.);
                self.feed.right.fill(0.);
                self.feed.meters.silence(dt);
            }
        }
        let rate = heard.map(|(rate, _)| rate);
        self.feed.analyzer.update(rate, dt);
        self.feed.fine.update(rate, dt);
        self.scroll_debt += dt * SPECTROGRAM_RATE;
        let columns = self.scroll_debt as usize;
        self.scroll_debt -= columns as f32;
        self.feed.scroll(columns);
        self.feed.sweep(dt, self.options);
        cx.notify();
        let period = if cx.reduce_motion() {
            frame_grid::SLOWEST
        } else if self.window_active {
            self.period
        } else {
            self.period.max(frame_grid::FAST)
        };
        frame_grid::wait(period, Duration::ZERO)
    }
}

impl EventEmitter<ExpandedChanged> for MetersView {}

impl Drop for MetersView {
    fn drop(&mut self) {
        if let Some(tap) = self.tap.take() {
            tap.set_active(false);
        }
    }
}

impl Render for MetersView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window_active = window.is_window_active();
        let palette = paint::Palette {
            accent: Colors::primary(cx),
            fg: Colors::foreground(cx),
            muted: Colors::muted_foreground(cx),
        };
        let font = Font {
            family: cx.theme().mono_font_family.clone(),
            ..window.text_style().font()
        };
        let measure = cx.entity();
        let entity = cx.entity();
        let root = div()
            .id("meters")
            .size_full()
            .cursor_pointer()
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                this.click(event.position(), cx);
            }));
        root.child(
            canvas(
                move |bounds: Bounds<Pixels>, _, cx| {
                    measure.update(cx, |this, _| {
                        this.painted_at = Instant::now();
                        this.bounds = bounds;
                    });
                },
                move |bounds, (), window, cx| {
                    entity.update(cx, |this, cx| {
                        paint::draw(
                            &this.feed,
                            this.expanded
                                .as_ref()
                                .map_or(&this.modules[..], std::slice::from_ref),
                            this.options,
                            palette,
                            &font,
                            bounds,
                            window,
                            cx,
                        );
                    });
                },
            )
            .size_full(),
        )
    }
}
