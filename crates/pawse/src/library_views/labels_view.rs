use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, EventEmitter, Hsla, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, Pixels, Render, RenderImage, SharedString, Size,
    StatefulInteractiveElement, Styled, StyledImage, Subscription, Window, div, img, px, size,
};
use gpui_component::{
    VirtualListScrollHandle, h_flex,
    scroll::{ScrollableElement, ScrollbarAxis},
    v_flex, v_virtual_list,
};
use nucleo_matcher::{Config, Matcher};

use artist_info::Lookup;

use crate::artist_photos::PhotoTiles;
use crate::fuzzy::fuzzy_sorted;
use crate::label_logos;
use crate::library_service::LibraryEvent;
use crate::library_views::albums_view::{
    OpenLibrarySettings, empty_library, has_music_sources, no_matches,
};
use crate::library_views::artists_grid;
use crate::library_views::cover_grid::{self, GridCovers, MeasuredGrid};
use crate::localization::{LangChanged, tr};
use crate::services::Services;
use crate::settings_store::{LabelsSort, SettingsStore};
use crate::theme_colors::Colors;

#[derive(Clone, Debug)]
pub struct LabelSelectedEvent {
    pub label: music_library::LabelSummary,
}

struct LabelRow {
    summary: music_library::LabelSummary,
    name: SharedString,
    count_label: SharedString,
    /// Cover ids fanned out in the tile.
    tile_covers: Vec<i64>,
}

impl LabelRow {
    fn build(summary: music_library::LabelSummary) -> Self {
        Self {
            count_label: tr().n_albums(summary.album_count).into(),
            name: summary.name.clone().into(),
            tile_covers: summary
                .cover_ids
                .iter()
                .take(artists_grid::FLOW_COVERS)
                .copied()
                .collect(),
            summary,
        }
    }
}

const TOP_PADDING: f32 = 12.;
const LOGO_PX: u32 = 300;
const LOGO_INSET: f32 = 8.;

/// A logo kept whole and centred in the space a fan of covers would take.
fn logo_tile(image: Arc<RenderImage>, width: f32, height: f32, bg: Hsla) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .w(px(width))
        .h(px(height))
        .rounded(px(cover_grid::TILE_RADIUS))
        .bg(bg)
        .child(
            img(image)
                .w(px((width - 2. * LOGO_INSET).max(1.)))
                .h(px((height - 2. * LOGO_INSET).max(1.)))
                .object_fit(ObjectFit::Contain),
        )
        .into_any_element()
}

/// Cover grid geometry, from the measured width.
#[derive(Clone, Copy, PartialEq)]
struct Grid {
    columns: usize,
    tile_width: f32,
    rem: f32,
}

impl Grid {
    fn new(width: f32, rem: f32) -> Self {
        let (columns, tile_width) = cover_grid::grid_metrics(if width > 0. { width } else { 800. });
        Self {
            columns,
            tile_width,
            rem,
        }
    }
}

/// The Labels tab: every record label in the library, like the Artists tab.
pub struct LabelsView {
    labels_all: Vec<music_library::LabelSummary>,
    rows: Vec<LabelRow>,
    filter: String,
    hide_single: bool,
    sort: (LabelsSort, bool),
    covers: GridCovers,
    /// Logos found online, by label name.
    logos: PhotoTiles,
    lookup: Lookup,
    matcher: Matcher,
    is_scanning: bool,
    grid: Grid,
    measured_width: Pixels,
    item_sizes: Rc<Vec<Size<Pixels>>>,
    scroll_handle: VirtualListScrollHandle,
    _subscription: Subscription,
    _lang_subscription: Subscription,
    _settings_observer: Subscription,
}

impl LabelsView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let services = cx.global::<Services>();
        let library_event_bus = services.library_event_bus.clone();
        let lang_event_bus = services.lang_event_bus.clone();
        let library = services.library.clone();
        let is_scanning = library.is_scanning();

        let labels_all = library.labels();
        let covers = GridCovers::new(library.library_access());
        let rows = Self::build_rows(&labels_all);
        let grid = Grid::new(0., 16.);
        let item_sizes = Self::make_item_sizes(rows.len(), grid);

        let subscription =
            cx.subscribe(
                &library_event_bus,
                |this, _, event: &LibraryEvent, cx| match event {
                    LibraryEvent::ScanStarted => {
                        this.is_scanning = true;
                        cx.notify();
                    }
                    LibraryEvent::ScanComplete => {
                        this.is_scanning = false;
                        cx.notify();
                    }
                    LibraryEvent::CatalogChanged => {
                        this.covers.reset();
                        this.reload_source(cx);
                        cx.notify();
                    }
                    _ => {}
                },
            );
        let lang_subscription = cx.subscribe(&lang_event_bus, |this, _, _: &LangChanged, cx| {
            this.recompute_visible(cx);
            cx.notify();
        });

        let (hide_single, sort) = {
            let settings = cx.global::<SettingsStore>();
            (settings.labels_hide_single(), settings.labels_sort())
        };
        let settings_observer = cx.observe_global::<SettingsStore>(|this, cx| {
            let (hide, sort) = {
                let settings = cx.global::<SettingsStore>();
                (settings.labels_hide_single(), settings.labels_sort())
            };
            if hide != this.hide_single || sort != this.sort {
                this.hide_single = hide;
                this.sort = sort;
                this.recompute_visible(cx);
                this.scroll_handle
                    .scroll_to_item(0, gpui::ScrollStrategy::Top);
                cx.notify();
            }
        });

        let mut this = Self {
            labels_all,
            rows,
            hide_single,
            sort,
            covers,
            logos: PhotoTiles::new(LOGO_PX),
            lookup: Lookup::new(),
            filter: String::new(),
            matcher: Matcher::new(Config::DEFAULT),
            is_scanning,
            grid,
            measured_width: px(0.),
            item_sizes,
            scroll_handle: VirtualListScrollHandle::new(),
            _subscription: subscription,
            _lang_subscription: lang_subscription,
            _settings_observer: settings_observer,
        };
        this.recompute_visible(cx);
        this
    }

    fn reload_source(&mut self, cx: &mut Context<Self>) {
        self.labels_all = cx.global::<Services>().library.labels();
        self.recompute_visible(cx);
    }

    fn build_rows(labels: &[music_library::LabelSummary]) -> Vec<LabelRow> {
        labels.iter().cloned().map(LabelRow::build).collect()
    }

    fn covers_mut(&mut self) -> &mut GridCovers {
        &mut self.covers
    }

    /// Look for the logos of the tiles in view, when the internet may be used.
    fn ensure_logos(&mut self, span: std::ops::Range<usize>, cx: &mut Context<Self>) {
        if !cx.global::<SettingsStore>().artist_info_from_internet() {
            return;
        }
        let names = self.rows[span.clone()]
            .iter()
            .map(|row| row.summary.name.as_str());
        let wanted = self.logos.wanted(span.len(), names, cx);
        if wanted.is_empty() {
            return;
        }
        let lookup = self.lookup.clone();
        cx.spawn(async move |this, cx| {
            for name in wanted {
                let photo = {
                    let lookup = lookup.clone();
                    let name = name.clone();
                    cx.background_spawn(async move {
                        let bytes = label_logos::logo_bytes(&lookup, &name, true)?;
                        label_logos::decode(&bytes, LOGO_PX)
                    })
                    .await
                };
                let _ = this.update(cx, |this, cx| {
                    if this.logos.finish(name, photo, cx) {
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// Fetch the large covers of the tiles in view.
    fn ensure_tiles(&mut self, span: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let rows = &self.rows[span];
        let count = rows.iter().map(|row| row.tile_covers.len()).sum();
        let ids = rows.iter().flat_map(|row| row.tile_covers.iter().copied());
        self.covers.ensure(count, ids, cx, Self::covers_mut);
    }

    fn make_item_sizes(label_count: usize, grid: Grid) -> Rc<Vec<Size<Pixels>>> {
        let strip = artists_grid::row_height(grid.tile_width, grid.rem, false);
        let mut sizes = vec![size(px(300.), px(TOP_PADDING))];
        sizes.extend(vec![
            size(px(300.), px(strip));
            label_count.div_ceil(grid.columns)
        ]);
        Rc::new(sizes)
    }

    pub fn set_filter(&mut self, query: &str, cx: &mut Context<Self>) {
        let trimmed = query.trim().to_string();
        if trimmed == self.filter {
            return;
        }
        self.filter = trimmed;
        self.recompute_visible(cx);
        self.scroll_handle
            .scroll_to_item(0, gpui::ScrollStrategy::Top);
        cx.notify();
    }

    fn recompute_visible(&mut self, cx: &mut Context<Self>) {
        let hide_single = self.hide_single;
        let (sort, desc) = self.sort;
        let mut visible: Vec<music_library::LabelSummary> = self
            .labels_all
            .iter()
            .filter(|l| !hide_single || l.album_count > 1)
            .cloned()
            .collect();
        visible.sort_by(|a, b| {
            let by_name = a.name.to_lowercase().cmp(&b.name.to_lowercase());
            let ordering = match sort {
                LabelsSort::Name => by_name,
                LabelsSort::Albums => a.album_count.cmp(&b.album_count).then(by_name),
            };
            if desc { ordering.reverse() } else { ordering }
        });
        let filtered: Vec<music_library::LabelSummary> = if self.filter.is_empty() {
            visible
        } else {
            fuzzy_sorted(
                &mut self.matcher,
                &self.filter,
                visible
                    .iter()
                    .enumerate()
                    .map(|(ix, l)| (ix, l.name.as_str())),
            )
            .into_iter()
            .map(|ix| visible[ix].clone())
            .collect()
        };
        self.rows = Self::build_rows(&filtered);
        self.item_sizes = Self::make_item_sizes(self.rows.len(), self.grid);
    }
}

impl MeasuredGrid for LabelsView {
    fn measured_width(&self) -> Pixels {
        self.measured_width
    }

    fn set_grid_width(&mut self, width: Pixels) {
        self.measured_width = width;
    }
}

impl EventEmitter<LabelSelectedEvent> for LabelsView {}
impl EventEmitter<OpenLibrarySettings> for LabelsView {}

impl Render for LabelsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted_fg = Colors::muted_foreground(cx);
        let fallback_bg = Colors::secondary(cx);
        let list_hover = Colors::list_hover(cx);

        if self.is_scanning && self.labels_all.is_empty() {
            return v_flex()
                .size_full()
                .child(div().px_4().child(tr().scanning.clone()));
        }

        if self.rows.is_empty() {
            if self.labels_all.is_empty() {
                if !has_music_sources(cx) {
                    return empty_library(tr().no_music_sources.clone(), cx);
                }
                return v_flex().size_full().px_4().child(
                    div()
                        .text_color(muted_fg)
                        .child(tr().no_labels_found.clone()),
                );
            }
            return v_flex()
                .size_full()
                .child(no_matches(tr().no_labels_match.clone()));
        }

        let grid = Grid::new(f32::from(self.measured_width), f32::from(window.rem_size()));
        if grid != self.grid {
            self.grid = grid;
            self.item_sizes = Self::make_item_sizes(self.rows.len(), grid);
        }
        let item_sizes = self.item_sizes.clone();
        v_flex()
            .size_full()
            .relative()
            .child(cover_grid::width_probe(cx))
            .child(
                v_virtual_list(
                    cx.entity().clone(),
                    "labels_grid",
                    item_sizes,
                    move |view, visible_range, _window, cx| {
                        let grid = view.grid;
                        let cover_size = (grid.tile_width - 2. * cover_grid::TILE_PAD).max(1.);
                        let (title_h, sub_h) = cover_grid::caption_heights(grid.rem);
                        if let (Some(first), Some(last)) = (
                            visible_range.clone().find(|&ix| ix > 0),
                            visible_range.clone().last(),
                        ) {
                            let start = (first - 1) * grid.columns;
                            let end = (last * grid.columns).min(view.rows.len());
                            if start < end {
                                view.ensure_tiles(start..end, cx);
                                view.ensure_logos(start..end, cx);
                            }
                        }
                        let cache = cx.global::<Services>().cover_art_cache.clone();
                        let mut cache = cache.borrow_mut();
                        visible_range
                            .map(|ix| {
                                if ix == 0 {
                                    return div().w_full().h(px(TOP_PADDING)).into_any_element();
                                }
                                let start = (ix - 1) * grid.columns;
                                let end = (start + grid.columns).min(view.rows.len());
                                let mut strip = h_flex()
                                    .w_full()
                                    .px(px(cover_grid::GRID_PAD_X))
                                    .gap(px(cover_grid::TILE_GAP))
                                    .items_start();
                                for row_ix in start..end {
                                    let row = &view.rows[row_ix];
                                    strip = strip.child(
                                        v_flex()
                                            .id(("label_tile", row_ix))
                                            .w(px(grid.tile_width))
                                            .flex_shrink_0()
                                            .p(px(cover_grid::TILE_PAD))
                                            .gap(px(cover_grid::TILE_TEXT_GAP))
                                            .rounded(px(
                                                cover_grid::TILE_RADIUS + cover_grid::TILE_PAD
                                            ))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(list_hover))
                                            .text_center()
                                            .child(match view.logos.get(&row.summary.name) {
                                                Some(logo) => logo_tile(
                                                    logo,
                                                    cover_size,
                                                    artists_grid::picture_height(cover_size, false),
                                                    fallback_bg,
                                                ),
                                                None => artists_grid::flow_picture(
                                                    &row.tile_covers,
                                                    cover_size,
                                                    fallback_bg,
                                                    muted_fg,
                                                    &mut cache,
                                                ),
                                            })
                                            .child(
                                                div()
                                                    .w_full()
                                                    .h(px(title_h))
                                                    .line_height(px(title_h))
                                                    .overflow_hidden()
                                                    .text_ellipsis()
                                                    .text_sm()
                                                    .child(row.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .h(px(sub_h))
                                                    .line_height(px(sub_h))
                                                    .overflow_hidden()
                                                    .text_ellipsis()
                                                    .whitespace_nowrap()
                                                    .text_xs()
                                                    .text_color(muted_fg)
                                                    .child(row.count_label.clone()),
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(row) = this.rows.get(row_ix) {
                                                    cx.emit(LabelSelectedEvent {
                                                        label: row.summary.clone(),
                                                    });
                                                }
                                            })),
                                    );
                                }
                                strip.into_any_element()
                            })
                            .collect::<Vec<_>>()
                    },
                )
                .track_scroll(&self.scroll_handle)
                .flex_1(),
            )
            .scrollbar(&self.scroll_handle, ScrollbarAxis::Vertical)
    }
}
