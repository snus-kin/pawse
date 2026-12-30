use std::sync::Arc;
use std::time::{Duration, Instant};

use audio_engine::EngineEvent;
use gpui::ImageSource;
use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, App, AppContext, BoxShadow, ClickEvent, Context, Div, Entity,
    EventEmitter, Hsla, Image, ImageFormat, InteractiveElement, IntoElement, MouseMoveEvent,
    ParentElement, Pixels, Render, RenderImage, SharedString, Size, StatefulInteractiveElement,
    Styled, StyledImage, Subscription, Task, Transformation, Window, canvas, div, ease_out_quint,
    img, point, px, quadratic, size, svg,
};
use gpui_component::h_flex;
use gpui_component::tooltip::Tooltip;

use crate::cover_art_cache::drop_atlas_tile;
use crate::cover_backdrop;
use crate::cover_volume::CoverVolume;
use crate::footer::{ToggleLyricsEvent, ToggleQueueEvent};
use crate::library_service::LibraryEvent;
use crate::localization::tr;
use crate::meters_view::{self, ExpandedChanged, MetersView};
use crate::now_playing::{NavigateToAlbumRequested, NavigateToArtistRequested};
use crate::playback_status::StatusChanged;
use crate::services::Services;
use crate::settings_store::SettingsStore;
use crate::snow::{Cap, SnowView};
use crate::theme_colors::Colors;
use crate::track_progress_slider::TrackProgressSlider;

pub const COVER_RADIUS: f32 = 12.;
const COVER_MARGIN: f32 = 40.;
const COVER_MIN_SIDE: f32 = 120.;
const COVER_TEXT_GAP: f32 = 16.;
const COVER_TEXT_LINE: f32 = 30.;
const COVER_PROGRESS_GAP: f32 = 14.;
const COVER_PROGRESS_H: f32 = 16.;
const COVER_PROGRESS_W_FRAC: f32 = 0.75;
const COVER_GROUP_DROP: f32 = 28.;
const COVER_CTRL_SIZE: f32 = 36.;
const COVER_CTRL_ICON: f32 = 22.;
const COVER_PLAY_SIZE: f32 = 40.;
const COVER_PLAY_ICON: f32 = 32.;
const COVER_AUX_SIZE: f32 = 34.;
const COVER_AUX_ICON: f32 = 22.;
const COVER_BAR_H: f32 = 44.;
const COVER_BAR_GAP: f32 = 16.;
const CONTROLS_HIDE_DELAY: Duration = Duration::from_secs(3);
const CONTROLS_SLIDE_IN: Duration = Duration::from_millis(320);
const CONTROLS_SLIDE_OUT: Duration = Duration::from_millis(200);
const COVER_SLIDE: Duration = Duration::from_millis(300);
const COVER_SLIDE_GAP: f32 = 40.;
const COVER_SHADOW_BLUR: f32 = 28.;
const FULL_SCREEN_SHADOW_BLUR: f32 = 16.;
const REMOTE_COVER_MAX: u32 = 2048;

pub struct CoverModeView {
    track_title: SharedString,
    artists: Vec<(i64, SharedString)>,
    artists_track_id: Option<i64>,
    album_id: Option<i64>,
    cover_art_id: Option<i64>,
    track_path: Option<String>,
    large_cover: Option<Arc<RenderImage>>,
    full_cover: Option<Arc<RenderImage>>,
    cover_aspect: Option<f32>,
    prev_large_cover: Option<Arc<RenderImage>>,
    prev_full_cover: Option<Arc<RenderImage>>,
    sliding: bool,
    slide_forward: bool,
    slide_seq: u64,
    queue_index: Option<usize>,
    active: bool,
    chrome_visible: bool,
    measured: Size<Pixels>,
    is_playing: bool,
    controls_shown: bool,
    controls_from: f32,
    controls_at: Instant,
    controls_hide_at: Instant,
    controls_hide_task: Option<Task<()>>,
    show_artist: bool,
    show_progress: bool,
    show_controls: bool,
    show_meters: bool,
    show_lyrics: bool,
    show_queue: bool,
    controls_held: bool,
    meters: Entity<MetersView>,
    show_snow: bool,
    snow: Entity<SnowView>,
    /// The cover is filling the view after a click.
    zoomed: bool,
    cover_volume: Entity<CoverVolume>,
    progress: Entity<TrackProgressSlider>,
    _full_cover_task: Option<Task<()>>,
    remote_cover_task: Option<Task<()>>,
    remote_cover_wanted: bool,
    _slide_task: Option<Task<()>>,
    _engine_subscription: Subscription,
    _status_subscription: Subscription,
    _library_subscription: Subscription,
    _settings_subscription: Subscription,
    _meters_subscription: Subscription,
}

#[derive(Clone, Copy)]
struct BarColors {
    fg: Hsla,
    accent: Hsla,
    hover: Hsla,
    play_bg: Hsla,
    play_hover: Hsla,
    play_fg: Hsla,
}

impl EventEmitter<NavigateToAlbumRequested> for CoverModeView {}
impl EventEmitter<NavigateToArtistRequested> for CoverModeView {}
impl EventEmitter<ToggleLyricsEvent> for CoverModeView {}
impl EventEmitter<ToggleQueueEvent> for CoverModeView {}

pub(crate) fn sniff_image_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        Some(ImageFormat::Jpeg)
    } else if bytes.starts_with(b"\x89PNG") {
        Some(ImageFormat::Png)
    } else if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some(ImageFormat::Webp)
    } else if bytes.starts_with(b"GIF8") {
        Some(ImageFormat::Gif)
    } else if bytes.starts_with(b"BM") {
        Some(ImageFormat::Bmp)
    } else {
        None
    }
}

fn image_aspect(bytes: &[u8]) -> Option<f32> {
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    if w == 0 || h == 0 {
        return None;
    }
    Some(w as f32 / h as f32)
}

pub(crate) struct FullCoverSource {
    source: Option<(String, bool)>,
    remote: Option<(i64, String)>,
}

pub(crate) type LoadedCover = Option<(Arc<RenderImage>, Option<f32>)>;

impl FullCoverSource {
    pub(crate) fn of(cover_art_id: i64, cx: &App) -> Self {
        let source = cx
            .global::<Services>()
            .library
            .get_cover_art_source(cover_art_id);
        let remote = source.as_ref().and_then(|(path, _)| {
            music_library::remote::parse_cover_source(path)
                .map(|(source_id, key)| (source_id, key.to_string()))
        });
        Self { source, remote }
    }

    pub(crate) fn is_remote(&self) -> bool {
        self.remote.is_some()
    }

    /// The cover as stored at its source, undecoded.
    pub(crate) fn bytes(self, track_path: Option<String>, cx: &App) -> Task<Option<Vec<u8>>> {
        let Self { source, remote } = self;
        let is_remote = remote.is_some();
        let media = cx.global::<Services>().remote_media.clone();
        let load = move || fetch_bytes(remote, source, &media, track_path.as_deref());
        if is_remote {
            cx.background_executor().spawn(net_runtime::unblock(load))
        } else {
            cx.background_executor().spawn(async move { load() })
        }
    }

    pub(crate) fn load(self, track_path: Option<String>, cx: &App) -> Task<LoadedCover> {
        let Self { source, remote } = self;
        let is_remote = remote.is_some();
        let media = cx.global::<Services>().remote_media.clone();
        let renderer = cx.svg_renderer();
        let load = move || {
            let bytes = fetch_bytes(remote, source, &media, track_path.as_deref())?;
            let format = sniff_image_format(&bytes)?;
            let aspect = image_aspect(&bytes);
            let image = match crate::cover_art_cache::decode_transparent(&bytes) {
                Some(image) => image,
                None => Image::from_bytes(format, bytes)
                    .to_image_data(renderer)
                    .ok()?,
            };
            Some((image, aspect))
        };
        if is_remote {
            cx.background_executor().spawn(net_runtime::unblock(load))
        } else {
            cx.background_executor().spawn(async move { load() })
        }
    }
}

fn fetch_bytes(
    remote: Option<(i64, String)>,
    source: Option<(String, bool)>,
    media: &crate::remote_media::RemoteMedia,
    track_path: Option<&str>,
) -> Option<Vec<u8>> {
    let fetched = remote.and_then(|(source_id, key)| {
        media
            .cover(source_id, &key, REMOTE_COVER_MAX)
            .inspect_err(|e| log::warn!("cover view: server cover {key}: {e:?}"))
            .ok()
    });
    match fetched {
        Some(bytes) => Some(bytes),
        None => music_indexer::metadata::load_cover_from_source(source, track_path),
    }
}

pub(crate) fn cover_layer(
    thumb: Option<Arc<RenderImage>>,
    full: Option<Arc<RenderImage>>,
    w: f32,
    h: f32,
    radius: f32,
    placeholder_bg: Hsla,
    placeholder_fg: Hsla,
) -> Div {
    div()
        .relative()
        .w(px(w))
        .h(px(h))
        .rounded(px(radius))
        .overflow_hidden()
        .bg(placeholder_bg)
        .map(|d| match (thumb, full) {
            (Some(thumb), Some(full)) => d
                .child(
                    img(thumb)
                        .size_full()
                        .rounded(px(radius))
                        .object_fit(gpui::ObjectFit::Cover),
                )
                .child(
                    img(full)
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded(px(radius))
                        .object_fit(gpui::ObjectFit::Contain),
                ),
            (Some(thumb), None) => d.child(
                img(thumb)
                    .size_full()
                    .rounded(px(radius))
                    .object_fit(gpui::ObjectFit::Cover),
            ),
            (None, Some(full)) => d.child(
                img(full)
                    .size_full()
                    .rounded(px(radius))
                    .object_fit(gpui::ObjectFit::Contain),
            ),
            (None, None) => d.flex().items_center().justify_center().child(
                svg()
                    .path("icons/placeholder-notes.svg")
                    .size(px(placeholder_icon_size(w, h)))
                    .text_color(placeholder_fg),
            ),
        })
}

fn placeholder_icon_size(w: f32, h: f32) -> f32 {
    const STEP: f32 = 24.;
    ((w.min(h) * 0.5 / STEP).round() * STEP).max(STEP)
}

struct StackInputs {
    avail_w: f32,
    avail_h: f32,
    meters: Option<&'static meters_view::Block>,
    show_text: bool,
    show_progress_bar: bool,
    bar_max: f32,
    text_h: f32,
}

#[derive(Debug, PartialEq)]
struct StackLayout {
    strip_h: Option<f32>,
    drop: f32,
    max_w: f32,
    cover_w: f32,
    cover_h: f32,
}

fn stack_layout(
    avail_w: f32,
    avail_h: f32,
    aspect: Option<f32>,
    meters: Option<&meters_view::Block>,
    under: f32,
    under_max: f32,
    show_text: bool,
) -> StackLayout {
    let strip =
        meters.and_then(|block| block.fit(avail_h, COVER_MARGIN * 2. + under_max + COVER_MIN_SIDE));
    let (margin_v, drop) = if show_text {
        (COVER_MARGIN, COVER_GROUP_DROP)
    } else {
        (COVER_MARGIN, 0.)
    };
    let max_w = (avail_w - COVER_MARGIN * 2.).max(COVER_MIN_SIDE);
    let max_h = (avail_h - strip.unwrap_or(0.) - margin_v * 2. - under).max(COVER_MIN_SIDE);
    let (cover_w, cover_h) = fit_cover_box(aspect, max_w, max_h);
    StackLayout {
        strip_h: strip,
        drop,
        max_w,
        cover_w,
        cover_h,
    }
}

/// Shrinks the box, keeping its shape, to a picture `natural_w` wide.
fn cap_to_natural((w, h): (f32, f32), natural_w: f32) -> (f32, f32) {
    let scale = if natural_w > 0. && natural_w < w {
        natural_w / w
    } else {
        1.
    };
    (w * scale, h * scale)
}

fn fit_cover_box(aspect: Option<f32>, max_w: f32, max_h: f32) -> (f32, f32) {
    match aspect {
        Some(a) if a.is_finite() && a > 0. => {
            let mut w = max_w;
            let mut h = w / a;
            if h > max_h {
                h = max_h;
                w = h * a;
            }
            (w, h)
        }
        _ => {
            let s = max_w.min(max_h);
            (s, s)
        }
    }
}

impl CoverModeView {
    pub fn new(
        cover_volume: Entity<CoverVolume>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let engine_event_bus = cx.global::<Services>().engine_event_bus.clone();
        let engine_subscription = cx.subscribe(
            &engine_event_bus,
            |this, _, event: &EngineEvent, cx| match event {
                EngineEvent::Playing => {
                    this.is_playing = true;
                    cx.notify();
                }
                EngineEvent::Paused => {
                    this.is_playing = false;
                    cx.notify();
                }
                EngineEvent::TrackEnded | EngineEvent::Stopped => {
                    this.is_playing = false;
                    cx.notify();
                }
                _ => {}
            },
        );

        let playback_status = cx.global::<Services>().playback_status.clone();
        let status_subscription = cx.subscribe(
            &playback_status,
            |this, status, event: &StatusChanged, cx| {
                if status.read(cx).track_id().is_none() {
                    this.clear(cx);
                    cx.notify();
                } else if event.track_changed {
                    this.populate_current(true, cx);
                }
            },
        );

        let library_event_bus = cx.global::<Services>().library_event_bus.clone();
        let library_subscription =
            cx.subscribe(&library_event_bus, |this, _, event: &LibraryEvent, cx| {
                if let LibraryEvent::CatalogChanged = event {
                    this.populate_current(false, cx);
                }
            });

        let progress = cx.new(|cx| TrackProgressSlider::new(window, cx));

        let settings = cx.global::<SettingsStore>();
        let show_artist = settings.cover_show_artist();
        let show_progress = settings.cover_show_progress();
        let show_controls = settings.cover_show_controls();
        let show_meters = settings.spectrum_visible() && !settings.meter_modules().is_empty();
        let show_snow = settings.cover_snow();
        let settings_subscription = cx.observe_global::<SettingsStore>(|this: &mut Self, cx| {
            let settings = cx.global::<SettingsStore>();
            let vals = (
                settings.cover_show_artist(),
                settings.cover_show_progress(),
                settings.cover_show_controls(),
                settings.spectrum_visible() && !settings.meter_modules().is_empty(),
                settings.cover_snow(),
            );
            let current = (
                this.show_artist,
                this.show_progress,
                this.show_controls,
                this.show_meters,
                this.show_snow,
            );
            if vals != current {
                (
                    this.show_artist,
                    this.show_progress,
                    this.show_controls,
                    this.show_meters,
                    this.show_snow,
                ) = vals;
                cx.notify();
            }
        });
        let meters = cx.new(MetersView::new);
        let snow = cx.new(SnowView::new);
        let meters_subscription =
            cx.subscribe(&meters, |_, _, _: &ExpandedChanged, cx| cx.notify());

        let is_playing = cx
            .global::<Services>()
            .is_playing
            .load(std::sync::atomic::Ordering::Relaxed);

        Self {
            track_title: SharedString::default(),
            artists: Vec::new(),
            artists_track_id: None,
            album_id: None,
            cover_art_id: None,
            track_path: None,
            large_cover: None,
            full_cover: None,
            cover_aspect: None,
            prev_large_cover: None,
            prev_full_cover: None,
            sliding: false,
            slide_forward: true,
            slide_seq: 0,
            queue_index: None,
            active: false,
            chrome_visible: true,
            measured: size(px(0.), px(0.)),
            is_playing,
            controls_shown: false,
            controls_from: 0.,
            controls_at: Instant::now(),
            controls_hide_at: Instant::now(),
            controls_hide_task: None,
            show_artist,
            show_progress,
            show_controls,
            show_meters,
            show_lyrics: false,
            show_queue: false,
            controls_held: false,
            meters,
            show_snow,
            snow,
            zoomed: false,
            cover_volume,
            progress,
            _full_cover_task: None,
            remote_cover_task: None,
            remote_cover_wanted: false,
            _slide_task: None,
            _engine_subscription: engine_subscription,
            _status_subscription: status_subscription,
            _library_subscription: library_subscription,
            _settings_subscription: settings_subscription,
            _meters_subscription: meters_subscription,
        }
    }

    pub fn chrome_visible(&self) -> bool {
        self.chrome_visible
    }

    pub fn controls_shown(&self) -> bool {
        self.controls_shown
    }

    pub fn controls_progress(&self, cx: &App) -> f32 {
        let target = if self.controls_shown { 1. } else { 0. };
        if cx.reduce_motion() {
            return target;
        }
        let span = (target - self.controls_from).abs();
        if span <= f32::EPSILON {
            return target;
        }
        let full = if self.controls_shown {
            CONTROLS_SLIDE_IN
        } else {
            CONTROLS_SLIDE_OUT
        };
        let duration = full.as_secs_f32() * span;
        let elapsed = self.controls_at.elapsed().as_secs_f32();
        if elapsed >= duration {
            return target;
        }
        let delta = elapsed / duration;
        let eased = if self.controls_shown {
            ease_out_quint()(delta)
        } else {
            quadratic(delta)
        };
        self.controls_from + (target - self.controls_from) * eased
    }

    pub fn set_panels(&mut self, lyrics: bool, queue: bool) {
        self.show_lyrics = lyrics;
        self.show_queue = queue;
    }

    pub fn meters(&self) -> &Entity<MetersView> {
        &self.meters
    }

    pub fn snow(&self) -> &Entity<SnowView> {
        &self.snow
    }

    pub fn strip_height(&self, window: &Window, cx: &App) -> Option<f32> {
        let inputs = self.stack_inputs(self.avail(window), cx);
        let under_max = inputs.bar_max + inputs.text_h;
        stack_layout(
            inputs.avail_w,
            inputs.avail_h,
            self.cover_aspect,
            inputs.meters,
            under_max,
            under_max,
            inputs.show_text,
        )
        .strip_h
    }

    fn avail(&self, window: &Window) -> Size<Pixels> {
        if self.measured.width > px(0.) {
            self.measured
        } else {
            window.viewport_size()
        }
    }

    fn stack_inputs(&self, avail: Size<Pixels>, cx: &App) -> StackInputs {
        let has_track = !self.track_title.is_empty();
        let show_text = has_track && !self.chrome_visible;
        let show_progress_bar = show_text && self.show_progress;
        let meters =
            (self.show_meters && has_track && cx.global::<Services>().player.has_signal_tap())
                .then(|| match self.meters.read(cx).expanded() {
                    Some(_) => &meters_view::EXPANDED,
                    None => &meters_view::BAR,
                });
        let bar_max = if self.chrome_visible {
            0.
        } else {
            COVER_BAR_GAP + COVER_BAR_H
        };
        let text_h = if show_text {
            COVER_TEXT_GAP
                + COVER_TEXT_LINE
                + if show_progress_bar {
                    COVER_PROGRESS_GAP + COVER_PROGRESS_H
                } else {
                    0.
                }
        } else {
            0.
        };
        StackInputs {
            avail_w: f32::from(avail.width),
            avail_h: f32::from(avail.height),
            meters,
            show_text,
            show_progress_bar,
            bar_max,
            text_h,
        }
    }

    pub fn toggle_chrome(&mut self, cx: &mut Context<Self>) {
        self.chrome_visible = !self.chrome_visible;
        self.reset_controls();
        cx.notify();
    }

    pub fn handle_mouse_move(&mut self, held: bool) {
        if !self.active || self.chrome_visible || !self.controls_shown {
            return;
        }
        self.controls_held = held;
        self.controls_hide_at = Instant::now() + CONTROLS_HIDE_DELAY;
    }

    fn reveal_controls(&mut self, cx: &mut Context<Self>) {
        if !self.active || self.chrome_visible {
            return;
        }
        self.controls_hide_at = Instant::now() + CONTROLS_HIDE_DELAY;
        self.set_controls_shown(true, cx);
        if self.controls_hide_task.is_none() {
            self.spawn_controls_hide(cx);
        }
    }

    pub fn release_hold(&mut self) {
        self.controls_held = false;
    }

    fn reset_controls(&mut self) {
        self.controls_shown = false;
        self.controls_held = false;
        self.controls_from = 0.;
        self.controls_at = Instant::now();
        self.controls_hide_task = None;
    }

    fn set_controls_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.controls_shown == shown {
            return;
        }
        self.controls_from = self.controls_progress(cx);
        self.controls_shown = shown;
        self.controls_at = Instant::now();
        cx.notify();
    }

    fn spawn_controls_hide(&mut self, cx: &mut Context<Self>) {
        self.controls_hide_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(remaining) = this.update(cx, |view, cx| {
                    if view.controls_held || view.cover_volume.read(cx).is_expanded() {
                        view.controls_hide_at = Instant::now() + CONTROLS_HIDE_DELAY;
                    }
                    view.controls_hide_at
                        .saturating_duration_since(Instant::now())
                }) else {
                    return;
                };
                if !remaining.is_zero() {
                    cx.background_executor().timer(remaining).await;
                    continue;
                }
                let _ = this.update(cx, |view, cx| {
                    if view.active {
                        view.set_controls_shown(false, cx);
                    }
                    view.controls_hide_task = None;
                });
                return;
            }
        }));
    }

    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if !active {
            self.zoomed = false;
        }
        if self.active == active {
            return;
        }
        self.active = active;
        self.chrome_visible = true;
        self.reset_controls();
        if active {
            self.populate_current(false, cx);
        } else {
            self._full_cover_task = None;
            self.release_full_cover(cx);
            self.end_cover_slide(cx);
            self.meters
                .update(cx, |meters, cx| meters.set_wanted(false, cx));
            self.snow.update(cx, |snow, _| snow.clear());
        }
        cx.notify();
    }

    fn on_play_click(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(playing) = crate::services::toggle_play_pause(cx) {
            self.is_playing = playing;
            cx.notify();
        }
    }

    fn on_prev_click(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        crate::services::play_previous(cx);
    }

    fn on_next_click(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        crate::services::play_next(cx);
    }

    fn on_lyrics_click(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(ToggleLyricsEvent {
            show: !self.show_lyrics,
        });
    }

    fn on_queue_click(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(ToggleQueueEvent {
            show: !self.show_queue,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn bar_button(
        id: &'static str,
        icon: &'static str,
        label: SharedString,
        flipped: bool,
        btn_size: f32,
        icon_size: f32,
        bg: Option<Hsla>,
        hover: Hsla,
        fg: Hsla,
        handler: fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .size(px(btn_size))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .when_some(bg, |d, c| d.bg(c))
            .hover(move |s| s.bg(hover))
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .on_click(cx.listener(handler))
            .child(
                svg()
                    .path(icon)
                    .size(px(icon_size))
                    .when(flipped, |s| {
                        s.with_transformation(Transformation::scale(size(-1.0, 1.0)))
                    })
                    .text_color(fg),
            )
    }

    fn controls_row(
        &self,
        colors: BarColors,
        play_icon: &'static str,
        play_label: SharedString,
        show_controls: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let lyrics_fg = if self.show_lyrics {
            colors.accent
        } else {
            colors.fg
        };
        let queue_fg = if self.show_queue {
            colors.accent
        } else {
            colors.fg
        };
        h_flex()
            .h(px(COVER_BAR_H))
            .items_center()
            .child(div().flex_1())
            .when(show_controls, |d| {
                d.child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_2()
                        .child(Self::bar_button(
                            "cm_prev",
                            "icons/next.svg",
                            tr().previous.clone(),
                            true,
                            COVER_CTRL_SIZE,
                            COVER_CTRL_ICON,
                            None,
                            colors.hover,
                            colors.fg,
                            Self::on_prev_click,
                            cx,
                        ))
                        .child(Self::bar_button(
                            "cm_play",
                            play_icon,
                            play_label,
                            false,
                            COVER_PLAY_SIZE,
                            COVER_PLAY_ICON,
                            Some(colors.play_bg),
                            colors.play_hover,
                            colors.play_fg,
                            Self::on_play_click,
                            cx,
                        ))
                        .child(Self::bar_button(
                            "cm_next",
                            "icons/next.svg",
                            tr().next.clone(),
                            false,
                            COVER_CTRL_SIZE,
                            COVER_CTRL_ICON,
                            None,
                            colors.hover,
                            colors.fg,
                            Self::on_next_click,
                            cx,
                        )),
                )
            })
            .child(
                h_flex()
                    .flex_1()
                    .items_center()
                    .justify_end()
                    .gap_1()
                    .child(
                        div()
                            .relative()
                            .size(px(COVER_AUX_SIZE))
                            .child(self.cover_volume.clone()),
                    )
                    .child(Self::bar_button(
                        "cm_lyrics",
                        "icons/s2-lyrics.svg",
                        tr().lyrics.clone(),
                        false,
                        COVER_AUX_SIZE,
                        COVER_AUX_ICON,
                        None,
                        colors.hover,
                        lyrics_fg,
                        Self::on_lyrics_click,
                        cx,
                    ))
                    .child(Self::bar_button(
                        "cm_queue",
                        "icons/s2-queue.svg",
                        tr().queue.clone(),
                        false,
                        COVER_AUX_SIZE,
                        COVER_AUX_ICON,
                        None,
                        colors.hover,
                        queue_fg,
                        Self::on_queue_click,
                        cx,
                    )),
            )
    }

    fn populate_current(&mut self, animate: bool, cx: &mut Context<Self>) {
        if !self.active {
            return;
        }
        let services = cx.global::<Services>();
        let queue = services.playback_queue.borrow();
        let Some(track) = queue.current_track() else {
            drop(queue);
            self.clear(cx);
            cx.notify();
            return;
        };
        let track_id = track.id;
        let title = track.title.clone();
        let cover = track.cover_art_id;
        let album_id = track.album_id;
        let path = track.path.clone();
        let index = queue.current_index();
        drop(queue);
        self.track_title = title.into();
        self.album_id = album_id;
        self.track_path = Some(path);
        self.artists_track_id = Some(track_id);
        self.artists = services
            .library
            .unique_track_artists(track_id)
            .into_iter()
            .map(|(id, name)| (id, SharedString::from(name)))
            .collect();
        let (cache, library) = (services.cover_art_cache.clone(), services.library.clone());
        let new_thumb = cache.borrow_mut().get_large(cover, &library, cx);
        if self.cover_art_id != cover {
            if animate && (self.large_cover.is_some() || self.full_cover.is_some()) {
                self.start_cover_slide(index, cx);
            } else {
                self.release_full_cover(cx);
            }
            self.cover_art_id = cover;
            self.large_cover = new_thumb;
            self.load_full_cover(cx);
        } else {
            self.large_cover = new_thumb;
            if self.full_cover.is_none() {
                self.load_full_cover(cx);
            }
        }
        self.queue_index = index;
        cx.notify();
    }

    fn start_cover_slide(&mut self, new_index: Option<usize>, cx: &mut Context<Self>) {
        self.release_prev_cover(cx);
        self.prev_large_cover = self.large_cover.take();
        self.prev_full_cover = self.full_cover.take();
        self.slide_forward = match (self.queue_index, new_index) {
            (Some(old), Some(new)) => new >= old,
            _ => true,
        };
        self.slide_seq = self.slide_seq.wrapping_add(1);
        self.sliding = true;
        self._slide_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COVER_SLIDE).await;
            let _ = this.update(cx, |view, cx| {
                view.sliding = false;
                view._slide_task = None;
                view.release_prev_cover(cx);
                cx.notify();
            });
        }));
    }

    fn end_cover_slide(&mut self, cx: &mut Context<Self>) {
        self.sliding = false;
        self._slide_task = None;
        self.release_prev_cover(cx);
    }

    fn release_prev_cover(&mut self, cx: &mut Context<Self>) {
        self.prev_large_cover = None;
        if let Some(old) = self.prev_full_cover.take() {
            drop_atlas_tile(old, cx);
        }
    }

    fn release_full_cover(&mut self, cx: &mut Context<Self>) {
        self.cover_aspect = None;
        if let Some(old) = self.full_cover.take() {
            drop_atlas_tile(old, cx);
        }
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.track_title = SharedString::default();
        self.artists.clear();
        self.artists_track_id = None;
        self.album_id = None;
        self.cover_art_id = None;
        self.track_path = None;
        self.large_cover = None;
        self.queue_index = None;
        self.release_full_cover(cx);
        self.end_cover_slide(cx);
        self._full_cover_task = None;
    }

    fn load_full_cover(&mut self, cx: &mut Context<Self>) {
        self._full_cover_task = None;
        let Some(id) = self.cover_art_id else {
            return;
        };
        let source = FullCoverSource::of(id, cx);
        let is_remote = source.is_remote();
        if is_remote && self.remote_cover_task.is_some() {
            self.remote_cover_wanted = true;
            return;
        }
        let load = source.load(self.track_path.clone(), cx);
        let task = cx.spawn(async move |this, cx| {
            let loaded = load.await;
            let _ = this.update(cx, |view, cx| {
                if is_remote {
                    view.remote_cover_task = None;
                } else {
                    view._full_cover_task = None;
                }
                if let Some((image, aspect)) = loaded
                    && view.active
                    && view.cover_art_id == Some(id)
                    && view.full_cover.is_none()
                {
                    view.full_cover = Some(image);
                    view.cover_aspect = aspect;
                    cx.notify();
                }
                if is_remote
                    && std::mem::take(&mut view.remote_cover_wanted)
                    && view.active
                    && view.full_cover.is_none()
                {
                    view.load_full_cover(cx);
                }
            });
        });
        if is_remote {
            self.remote_cover_task = Some(task);
        } else {
            self._full_cover_task = Some(task);
        }
    }
}

impl Render for CoverModeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let avail = self.avail(window);
        let StackInputs {
            avail_w,
            avail_h,
            meters,
            show_text,
            show_progress_bar,
            bar_max,
            text_h,
        } = self.stack_inputs(avail, cx);

        let album_id = self.album_id;
        let title_color = Colors::foreground(cx);
        let artist_color = Colors::muted_foreground(cx);
        let thumb_img = self.large_cover.clone();
        let full_img = self.full_cover.clone();
        let placeholder_bg = Colors::secondary(cx);
        let placeholder_fg = Colors::muted_foreground(cx);

        let show_artist = self.show_artist;
        let show_controls = self.show_controls;
        let bar_colors = BarColors {
            fg: title_color,
            accent: Colors::primary(cx),
            hover: cover_backdrop::inset_bg(Colors::muted(cx), cover_backdrop::veil_factor(cx)),
            play_bg: Colors::primary(cx),
            play_hover: Colors::primary_hover(cx),
            play_fg: Colors::primary_foreground(cx),
        };
        let (play_icon, play_label) = if self.is_playing {
            ("icons/pause.svg", tr().pause.clone())
        } else {
            ("icons/play.svg", tr().play.clone())
        };

        let controls_t = self.controls_progress(cx);
        let settled = if self.controls_shown {
            controls_t >= 1.
        } else {
            controls_t <= 0.
        };
        if !settled {
            window.request_animation_frame();
        }
        let show_bar = !self.chrome_visible && controls_t > 0.;
        let bar_reserve = if show_bar { bar_max * controls_t } else { 0. };
        let StackLayout {
            strip_h,
            drop,
            max_w,
            cover_w,
            cover_h,
        } = stack_layout(
            avail_w,
            avail_h,
            self.cover_aspect,
            meters,
            bar_reserve + text_h,
            bar_max + text_h,
            show_text,
        );
        // Never draw a picture larger than it is: one image pixel to one screen pixel.
        let (cover_w, cover_h) = match &self.full_cover {
            Some(image) => cap_to_natural(
                (cover_w, cover_h),
                image.size(0).width.0 as f32 / window.scale_factor(),
            ),
            None => (cover_w, cover_h),
        };
        let progress_w = (cover_w * COVER_PROGRESS_W_FRAC).max(COVER_MIN_SIDE);
        let zoom = self
            .zoomed
            .then(|| self.full_cover.clone().or_else(|| self.large_cover.clone()))
            .flatten()
            .map(|image| {
                let size = image.size(0);
                let aspect = size.width.0 as f32 / size.height.0.max(1) as f32;
                let (w, h) =
                    fit_cover_box(Some(aspect), avail_w - COVER_MARGIN, avail_h - COVER_MARGIN);
                div()
                    .id("cm-cover-zoom")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::black().opacity(0.92))
                    .occlude()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.zoomed = false;
                        cx.notify();
                    }))
                    .child(img(ImageSource::Render(image)).w(px(w)).h(px(h)))
            });
        let wanted = self.active && strip_h.is_some();
        self.meters
            .update(cx, |meters, cx| meters.set_wanted(wanted, cx));
        let snowing =
            self.active && self.show_snow && self.is_playing && !self.track_title.is_empty();
        let cap = self.snow.update(cx, |snow, cx| {
            snow.set_falling(snowing && snow.in_season(), cx);
            snow.cap()
        });
        let capped = |cover: Div| Cap::over(cap.as_ref(), cover, cover_w, cover_h, COVER_MARGIN);

        let shadow = vec![BoxShadow {
            color: gpui::black().opacity(0.5),
            offset: point(px(0.), px(18.)),
            blur_radius: px(if self.chrome_visible {
                COVER_SHADOW_BLUR
            } else {
                FULL_SCREEN_SHADOW_BLUR
            }),
            spread_radius: px(0.),
            inset: false,
        }];

        let bar = show_bar.then(|| {
            let row = self.controls_row(bar_colors, play_icon, play_label, show_controls, cx);
            div()
                .relative()
                .flex_shrink_0()
                .w(px(max_w))
                .h(px(bar_reserve))
                .when(strip_h.is_some() && controls_t < 1., |d| {
                    d.overflow_hidden()
                })
                .child(
                    row.absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(-COVER_BAR_H * (1. - controls_t)))
                        .opacity(controls_t),
                )
        });

        let cover_square = if self.sliding {
            let forward = self.slide_forward;
            let slide_gap = (avail_w - cover_w) / 2. + COVER_SLIDE_GAP;
            let page = cover_w + slide_gap;
            let seq = self.slide_seq;
            let outgoing = cover_layer(
                self.prev_large_cover.clone(),
                self.prev_full_cover.clone(),
                cover_w,
                cover_h,
                COVER_RADIUS,
                placeholder_bg,
                placeholder_fg,
            )
            .shadow(shadow.clone());
            let incoming = cover_layer(
                thumb_img,
                full_img,
                cover_w,
                cover_h,
                COVER_RADIUS,
                placeholder_bg,
                placeholder_fg,
            )
            .shadow(shadow.clone());
            let (first, second) = if forward {
                (outgoing, incoming)
            } else {
                (incoming, outgoing)
            };
            div().relative().w(px(cover_w)).h(px(cover_h)).child(
                div()
                    .absolute()
                    .top_0()
                    .h(px(cover_h))
                    .flex()
                    .flex_row()
                    .gap(px(slide_gap))
                    .child(capped(first).flex_shrink_0())
                    .child(capped(second).flex_shrink_0())
                    .with_animation(
                        ("cm-cover-slide", seq),
                        Animation::new(COVER_SLIDE).with_easing(ease_out_quint()),
                        move |strip, delta| {
                            let left = if forward {
                                -page * delta
                            } else {
                                -page * (1.0 - delta)
                            };
                            strip.left(px(left))
                        },
                    ),
            )
        } else {
            capped(
                cover_layer(
                    thumb_img,
                    full_img,
                    cover_w,
                    cover_h,
                    COVER_RADIUS,
                    placeholder_bg,
                    placeholder_fg,
                )
                .shadow(shadow),
            )
        };

        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .on_mouse_move(cx.listener(|this, _: &MouseMoveEvent, _, cx| this.reveal_controls(cx)))
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .pt(px(drop))
                    .when_some(strip_h, |d, height| d.pb(px(height)))
                    .child(
                        div()
                            .id("cm-cover")
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.zoomed = true;
                                cx.notify();
                            }))
                            .child(cover_square),
                    )
                    .when(show_text, |d| {
                        let mut row = h_flex()
                            .px(px(COVER_MARGIN))
                            .items_center()
                            .gap_2()
                            .max_w(px(avail_w))
                            .overflow_hidden()
                            .child({
                                let title_inner = div()
                                    .flex_shrink_0()
                                    .text_xl()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(title_color)
                                    .child(self.track_title.clone());
                                if let Some(aid) = album_id {
                                    div()
                                        .id("cm_title")
                                        .flex_shrink_0()
                                        .cursor_pointer()
                                        .border_b(px(1.))
                                        .hover(move |s| s.border_color(title_color))
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            cx.emit(NavigateToAlbumRequested { album_id: aid });
                                        }))
                                        .child(title_inner)
                                        .into_any_element()
                                } else {
                                    title_inner.into_any_element()
                                }
                            });
                        if show_artist && !self.artists.is_empty() {
                            row = row.child(
                                div()
                                    .flex_shrink_0()
                                    .text_xl()
                                    .text_color(artist_color)
                                    .child("\u{b7}"),
                            );
                            let mut artists = h_flex().flex_shrink_0().items_center();
                            for (i, (artist_id, name)) in self.artists.iter().enumerate() {
                                if i > 0 {
                                    artists = artists.child(
                                        div().text_xl().text_color(artist_color).child(", "),
                                    );
                                }
                                let artist_id = *artist_id;
                                artists = artists.child(
                                    div()
                                        .id(("cm_artist", artist_id as u64))
                                        .text_xl()
                                        .text_color(artist_color)
                                        .cursor_pointer()
                                        .border_b(px(1.))
                                        .hover(move |s| s.border_color(artist_color))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.emit(NavigateToArtistRequested {
                                                artist_id,
                                                track_id: this.artists_track_id,
                                            });
                                        }))
                                        .child(name.clone()),
                                );
                            }
                            row = row.child(artists);
                        }
                        d.child(row.mt(px(COVER_TEXT_GAP)))
                    })
                    .when(show_progress_bar, |d| {
                        d.child(
                            div()
                                .mt(px(COVER_PROGRESS_GAP))
                                .w(px(progress_w))
                                .child(self.progress.read(cx).slider()),
                        )
                    })
                    .when_some(bar, |d, b| d.child(b)),
            )
            .child({
                let entity = cx.entity();
                canvas(
                    move |bounds, window, cx| {
                        if entity.read(cx).measured != bounds.size {
                            entity.update(cx, |this, _| this.measured = bounds.size);
                            window.on_next_frame(move |_, cx| {
                                entity.update(cx, |_, cx| cx.notify());
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full()
            })
            .when_some(zoom, |d, overlay| d.child(overlay))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_small_picture_is_not_blown_up() {
        assert_eq!(super::cap_to_natural((800., 800.), 500.), (500., 500.));
        assert_eq!(super::cap_to_natural((400., 200.), 500.), (400., 200.));
    }

    use super::{meters_view, sniff_image_format, stack_layout};
    use gpui::ImageFormat;

    #[test]
    fn the_meter_bar_shortens_the_view_and_is_left_out_when_cramped() {
        let layout = stack_layout(1400., 900., Some(1.), Some(&meters_view::BAR), 0., 0., true);
        let height = layout.strip_h.expect("room for the bar");
        let shorter = stack_layout(1400., 900. - height, Some(1.), None, 0., 0., true);
        assert_eq!(
            (layout.cover_w, layout.cover_h),
            (shorter.cover_w, shorter.cover_h)
        );
        assert_eq!(
            stack_layout(
                1400.,
                300.,
                Some(1.),
                Some(&meters_view::BAR),
                76.,
                76.,
                true
            ),
            stack_layout(1400., 300., Some(1.), None, 76., 76., true)
        );
    }

    #[test]
    fn sniffs_known_formats() {
        assert!(matches!(
            sniff_image_format(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(ImageFormat::Jpeg)
        ));
        assert!(matches!(
            sniff_image_format(b"\x89PNG\r\n\x1a\n"),
            Some(ImageFormat::Png)
        ));
        assert!(matches!(
            sniff_image_format(b"RIFF\x10\x00\x00\x00WEBPVP8 "),
            Some(ImageFormat::Webp)
        ));
        assert!(matches!(
            sniff_image_format(b"GIF89a"),
            Some(ImageFormat::Gif)
        ));
        assert!(matches!(
            sniff_image_format(b"BM\x36\x00"),
            Some(ImageFormat::Bmp)
        ));
    }

    #[test]
    fn rejects_unknown_and_truncated() {
        assert!(sniff_image_format(b"").is_none());
        assert!(sniff_image_format(b"hello world").is_none());
        assert!(sniff_image_format(b"RIFF\x10\x00\x00\x00WAVE").is_none());
        assert!(sniff_image_format(b"RIFF\x10\x00WEBP").is_none());
        assert!(sniff_image_format(&[0x89]).is_none());
    }
}
