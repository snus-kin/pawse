use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Context, EventEmitter, Image, InteractiveElement, IntoElement, ParentElement, Pixels, Render,
    SharedString, Size, StatefulInteractiveElement, Styled, Subscription, Window, div, px, size,
};
use gpui_component::{
    VirtualListScrollHandle, h_flex,
    scroll::{ScrollableElement, ScrollbarAxis},
    v_flex, v_virtual_list,
};
use nucleo_matcher::{Config, Matcher};
use ui_components::cover_thumb::cover_thumb;

use crate::fuzzy::fuzzy_sorted;
use crate::library_service::LibraryEvent;
use crate::library_views::albums_view::{
    OpenLibrarySettings, empty_library, has_music_sources, no_matches,
};
use crate::library_views::cover_grid::{self, MeasuredGrid};
use crate::localization::{LangChanged, tr};
use crate::services::Services;
use crate::settings_store::SettingsStore;
use crate::theme_colors::Colors;

#[derive(Clone, Debug)]
pub struct LabelSelectedEvent {
    pub label: music_library::LabelSummary,
}

struct LabelRow {
    summary: music_library::LabelSummary,
    name: SharedString,
    count_label: SharedString,
    cover: Option<Arc<Image>>,
}

impl LabelRow {
    fn build(
        summary: music_library::LabelSummary,
        cache: &mut crate::cover_art_cache::CoverArtCache,
        library: &crate::library_service::LibraryService,
    ) -> Self {
        let cover = summary
            .cover_ids
            .iter()
            .find_map(|&id| cache.get_small(Some(id), library));
        Self {
            count_label: tr().n_albums(summary.album_count).into(),
            name: summary.name.clone().into(),
            summary,
            cover,
        }
    }
}

const TOP_PADDING: f32 = 12.;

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
        let rows = {
            let mut cache = services.cover_art_cache.borrow_mut();
            Self::build_rows(&labels_all, &mut cache, &library)
        };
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

        let hide_single = cx.global::<SettingsStore>().labels_hide_single();
        let settings_observer = cx.observe_global::<SettingsStore>(|this, cx| {
            let hide = cx.global::<SettingsStore>().labels_hide_single();
            if hide != this.hide_single {
                this.hide_single = hide;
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

    fn build_rows(
        labels: &[music_library::LabelSummary],
        cache: &mut crate::cover_art_cache::CoverArtCache,
        library: &crate::library_service::LibraryService,
    ) -> Vec<LabelRow> {
        labels
            .iter()
            .map(|label| LabelRow::build(label.clone(), cache, library))
            .collect()
    }

    fn make_item_sizes(label_count: usize, grid: Grid) -> Rc<Vec<Size<Pixels>>> {
        let strip = cover_grid::row_height(grid.tile_width, grid.rem, true);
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
        let visible: Vec<music_library::LabelSummary> = self
            .labels_all
            .iter()
            .filter(|l| !hide_single || l.album_count > 1)
            .cloned()
            .collect();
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
        let services = cx.global::<Services>();
        let library = services.library.clone();
        let mut cache = services.cover_art_cache.borrow_mut();
        self.rows = Self::build_rows(&filtered, &mut cache, &library);
        drop(cache);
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
                                            .child(cover_thumb(
                                                row.cover.as_ref(),
                                                cover_size,
                                                cover_grid::TILE_RADIUS,
                                                fallback_bg,
                                                muted_fg,
                                            ))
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
