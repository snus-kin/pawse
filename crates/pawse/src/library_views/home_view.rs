//! The Home tab: rows of suggestions from the library's own history, chosen and
//! ordered by the person.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{
    Anchor, Animation, AnimationExt, App, AppContext, Bounds, Context, Div, ElementId,
    EventEmitter, InteractiveElement, IntoElement, ParentElement, Pixels, Render,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, canvas, div, ease_in_out,
    prelude::FluentBuilder, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::menu::ContextMenuExt;
use gpui_component::popover::Popover;
use gpui_component::switch::Switch;
use gpui_component::{ActiveTheme, Disableable, Icon, Sizable, h_flex, v_flex};
use music_library::{AlbumSummary, ArtistSummary};
use rand::{SeedableRng, rngs::StdRng, seq::SliceRandom};
use ui_components::cover_thumb::cover_tile;

use crate::library_service::LibraryEvent;
use crate::library_views::activity::{self, Activity, ActivityKind};
use crate::library_views::albums_view::AlbumSelectedEvent;
use crate::library_views::artists_view::ArtistSelectedEvent;
use crate::library_views::cover_grid::{GRID_PAD_X, grid_metrics};
use crate::library_views::item_menu::{MenuTarget, item_menu};
use crate::services::Services;
use crate::settings_store::{HomeSection, SettingsStore, notify_save_error};

const GAP: f32 = 16.;
const PAD: f32 = 24.;
/// How many rows an opened section shows.
const OPEN_ROWS: usize = 5;
/// The pool that "Rediscover" draws from is at least this large.
const POOL: usize = 48;
/// The two lines of text under a cover.
const TEXT_HEIGHT: f32 = 48.;
const GROW: Duration = Duration::from_millis(320);
/// How long since a play before an album is worth rediscovering.
const FORGOTTEN_SECS: i64 = 60 * 24 * 60 * 60;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_secs() as i64)
}

/// Which albums, by position in `history`, a row shows.
fn pick(
    section: HomeSection,
    history: &[Activity],
    now: i64,
    seed: u64,
    limit: usize,
) -> Vec<usize> {
    let mut picked: Vec<usize> = (0..history.len())
        .filter(|&i| {
            let a = history[i];
            match section {
                HomeSection::ContinueListening => a.played > 0,
                HomeSection::MostPlayed => a.plays > 0,
                HomeSection::Rediscover => a.played > 0 && now - a.played > FORGOTTEN_SECS,
                HomeSection::NeverPlayed => a.plays == 0 && a.played == 0,
                HomeSection::RecentlyAdded | HomeSection::RandomAlbums => true,
                HomeSection::RandomArtists => false,
            }
        })
        .collect();
    let newest = |key: fn(&Activity) -> i64, picked: &mut Vec<usize>| {
        picked.sort_by_key(|&i| std::cmp::Reverse(key(&history[i])));
    };
    match section {
        HomeSection::ContinueListening => newest(|a| a.played, &mut picked),
        HomeSection::RecentlyAdded => newest(|a| a.added, &mut picked),
        HomeSection::MostPlayed => newest(|a| a.plays, &mut picked),
        HomeSection::Rediscover => {
            // A changing handful of the old favourites.
            newest(|a| a.plays, &mut picked);
            picked.truncate(limit.max(POOL));
            picked.shuffle(&mut StdRng::seed_from_u64(seed));
        }
        _ => picked.shuffle(&mut StdRng::seed_from_u64(seed)),
    }
    picked.truncate(limit);
    picked
}

fn title(section: HomeSection) -> &'static str {
    match section {
        HomeSection::ContinueListening => "Continue listening",
        HomeSection::RecentlyAdded => "Recently added",
        HomeSection::Rediscover => "Rediscover",
        HomeSection::MostPlayed => "Most played",
        HomeSection::RandomAlbums => "Random albums",
        HomeSection::RandomArtists => "Random artists",
        HomeSection::NeverPlayed => "Never played",
    }
}

pub(super) struct HomeView {
    albums: Vec<AlbumSummary>,
    /// History for each of `albums`.
    history: Vec<Activity>,
    artists: Vec<ArtistSummary>,
    seed: u64,
    /// The width the page was last laid out at.
    width: f32,
    tile: f32,
    /// Rows opened out: whether each still is, and a count that restarts its animation.
    opened: HashMap<HomeSection, (bool, u64)>,
    task: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<AlbumSelectedEvent> for HomeView {}
impl EventEmitter<ArtistSelectedEvent> for HomeView {}

impl HomeView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let library_events = cx.global::<Services>().library_event_bus.clone();
        let subscriptions = [
            cx.subscribe(
                &library_events,
                |this: &mut Self, _, event: &LibraryEvent, cx| {
                    if matches!(event, LibraryEvent::CatalogChanged) {
                        this.reload(cx);
                    }
                },
            ),
            cx.observe_global::<SettingsStore>(|_, cx| cx.notify()),
        ];
        let mut view = Self {
            albums: Vec::new(),
            history: Vec::new(),
            artists: Vec::new(),
            seed: now() as u64,
            width: 0.,
            tile: 160.,
            opened: HashMap::new(),
            task: None,
            _subscriptions: subscriptions,
        };
        view.reload(cx);
        view
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let library = &cx.global::<Services>().library;
        let grouping = cx.global::<SettingsStore>().artists_grouping();
        let (albums, artists) = (library.albums(), library.artists(grouping));
        let repo = library.repo();
        let load = cx
            .background_spawn(async move { activity::albums(repo.as_ref(), ActivityKind::Added) });
        self.task = Some(cx.spawn(async move |this, cx| {
            let found: HashMap<i64, Activity> = load.await;
            this.update(cx, |this, cx| {
                this.history = albums
                    .iter()
                    .map(|album| found.get(&album.id).copied().unwrap_or_default())
                    .collect();
                (this.albums, this.artists) = (albums, artists);
                cx.notify();
            })
            .ok();
        }));
    }

    fn toggle(&mut self, section: HomeSection, cx: &mut Context<Self>) {
        let (open, turn) = self.opened.get(&section).copied().unwrap_or((false, 0));
        let next = (!open, turn + 1);
        self.opened.insert(section, next);
        if open {
            // Forget the hidden tiles once they have slid away.
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(GROW).await;
                this.update(cx, |this, cx| {
                    if this.opened.get(&section) == Some(&next) {
                        this.opened.remove(&section);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    /// One row of suggestions, which its heading opens out into a grid.
    fn section(&self, section: HomeSection, fit: usize, cx: &mut Context<Self>) -> Option<Div> {
        let state = self.opened.get(&section).copied();
        let more = fit * OPEN_ROWS;
        let limit = if state.is_some() { more } else { fit };
        let (tiles, total): (Vec<gpui::AnyElement>, usize) =
            if section == HomeSection::RandomArtists {
                let mut order: Vec<usize> = (0..self.artists.len()).collect();
                order.shuffle(&mut StdRng::seed_from_u64(self.seed));
                let total = order.len();
                let tiles = order
                    .into_iter()
                    .take(limit)
                    .map(|ix| self.artist_tile(ix, cx).into_any_element())
                    .collect();
                (tiles, total)
            } else {
                let mut picked = pick(section, &self.history, now(), self.seed, more);
                let total = picked.len();
                picked.truncate(limit);
                let tiles = picked
                    .into_iter()
                    .map(|ix| self.album_tile(section, ix, cx).into_any_element())
                    .collect();
                (tiles, total)
            };
        if tiles.is_empty() {
            return None;
        }

        let open = state.is_some_and(|(open, _)| open);
        let can_open = total > fit;
        let muted = cx.theme().muted_foreground;
        let heading = h_flex()
            .id(("home-heading", section as usize))
            .gap_3()
            .items_end()
            .child(div().text_lg().child(title(section)))
            .when(can_open, |heading| {
                heading
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle(section, cx)))
                    .child(div().text_sm().text_color(muted).child(if open {
                        "Show less \u{25B4}"
                    } else {
                        "Show more \u{25BE}"
                    }))
            });

        let height = self.tile + TEXT_HEIGHT;
        let grid = h_flex()
            .flex_wrap()
            .items_start()
            .gap(px(GAP))
            .overflow_hidden()
            .children(tiles);
        let grid = match state {
            None => grid.max_h(px(height)).into_any_element(),
            Some((open, turn)) => {
                let rows = limit.min(total).div_ceil(fit) as f32;
                let full = rows * height + (rows - 1.) * GAP;
                let length = if cx.reduce_motion() {
                    Duration::from_millis(1)
                } else {
                    GROW
                };
                grid.with_animation(
                    ElementId::NamedInteger(title(section).into(), turn),
                    Animation::new(length).with_easing(ease_in_out),
                    move |grid, delta| {
                        let shown = if open { delta } else { 1. - delta };
                        // Once fully open, leave the height to the content.
                        if open && delta >= 1. {
                            grid
                        } else {
                            grid.max_h(px(height + (full - height) * shown))
                        }
                    },
                )
                .into_any_element()
            }
        };
        Some(v_flex().gap_2().child(heading).child(grid))
    }

    fn album_tile(
        &self,
        section: HomeSection,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let album = &self.albums[ix];
        let target = if section == HomeSection::ContinueListening {
            MenuTarget::ResumeAlbum(album.id)
        } else {
            MenuTarget::Album(album.id)
        };
        let picked = album.clone();
        self.tile(
            ElementId::NamedInteger(title(section).into(), album.id as u64),
            album.cover_art_id,
            false,
            album.title.clone(),
            album.credit(),
            cx,
        )
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(AlbumSelectedEvent {
                album: picked.clone(),
            });
        }))
        .context_menu(move |menu, _, cx| item_menu(menu, target, cx))
    }

    fn artist_tile(&self, ix: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let artist = &self.artists[ix];
        let target = MenuTarget::Artist(artist.id);
        let picked = artist.clone();
        // One of their albums stands in for a portrait.
        let cover = self
            .albums
            .iter()
            .find(|a| a.artist_id == Some(artist.id))
            .and_then(|a| a.cover_art_id);
        self.tile(
            ElementId::NamedInteger("home-artist".into(), artist.id as u64),
            cover,
            true,
            artist.name.clone(),
            String::new(),
            cx,
        )
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(ArtistSelectedEvent {
                artist: picked.clone(),
            });
        }))
        .context_menu(move |menu, _, cx| item_menu(menu, target, cx))
    }

    fn tile(
        &self,
        id: ElementId,
        cover: Option<i64>,
        round: bool,
        name: String,
        detail: String,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let cache = cx.global::<Services>().cover_art_cache.clone();
        let library = cx.global::<Services>().library.clone();
        let image = cache.borrow_mut().get_large(cover, &library, cx);
        let theme = cx.theme();
        let (muted, muted_fg) = (theme.muted, theme.muted_foreground);
        v_flex()
            .w(px(self.tile))
            .h(px(self.tile + TEXT_HEIGHT))
            .flex_shrink_0()
            .gap_1()
            .cursor_pointer()
            .child(cover_tile(
                image.as_ref(),
                self.tile,
                if round { self.tile / 2. } else { 8. },
                muted,
                muted_fg,
            ))
            .child(div().w_full().text_sm().truncate().child(name))
            .child(
                div()
                    .w_full()
                    .text_xs()
                    .truncate()
                    .text_color(muted_fg)
                    .child(detail),
            )
            .id(id)
    }
}

/// A switch and arrows for each row.
fn customise(cx: &App) -> Div {
    let store = cx.global::<SettingsStore>();
    let order = store.home_order();
    let mut list = v_flex().w(px(280.)).gap_1();
    for (at, section) in order.iter().copied().enumerate() {
        let ix = section as usize;
        let arrow = |id: &'static str, label: &'static str, up: bool, enabled: bool| {
            Button::new((id, ix))
                .xsmall()
                .ghost()
                .label(label)
                .disabled(!enabled)
                .on_click(move |_, _, cx| {
                    let store = cx.global_mut::<SettingsStore>();
                    if let Err(e) = store.move_home_section(section, up) {
                        notify_save_error(cx, e);
                    }
                })
        };
        list = list.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(div().flex_1().text_sm().child(title(section)))
                .child(arrow("home-up", "\u{2191}", true, at > 0))
                .child(arrow("home-down", "\u{2193}", false, at + 1 < order.len()))
                .child(
                    Switch::new(("home-on", ix))
                        .checked(store.home_shows(section))
                        .on_click(move |_, _, cx| {
                            let store = cx.global_mut::<SettingsStore>();
                            if let Err(e) = store.toggle_home_section(section) {
                                notify_save_error(cx, e);
                            }
                        }),
                ),
        );
    }
    list
}

impl Render for HomeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = if self.width > 0. {
            self.width
        } else {
            f32::from(window.viewport_size().width)
        } - PAD * 2.;
        let (fit, tile) = grid_metrics(width + 2. * GRID_PAD_X);
        self.tile = tile;
        let store = cx.global::<SettingsStore>();
        let shown: Vec<HomeSection> = store
            .home_order()
            .into_iter()
            .filter(|&s| store.home_shows(s))
            .collect();
        let cache = cx.global::<Services>().cover_art_cache.clone();
        let opened = self.opened.len() * fit * OPEN_ROWS;
        cache
            .borrow_mut()
            .fit_large_capacity(fit * shown.len() + opened, cx);

        let head = h_flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("home-shuffle")
                    .small()
                    .ghost()
                    .icon(Icon::default().path("icons/shuffle.svg"))
                    .label("Shuffle")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.seed = this.seed.wrapping_add(1);
                        cx.notify();
                    })),
            )
            .child(
                Popover::new("home-customise")
                    .anchor(Anchor::TopRight)
                    .trigger(
                        Button::new("home-customise-trigger")
                            .small()
                            .ghost()
                            .icon(Icon::default().path("icons/settings.svg"))
                            .label("Customise"),
                    )
                    .content(|_, _, cx| customise(cx)),
            );

        // The page keeps its own height, so that it scrolls and isn't squeezed.
        let mut page = v_flex()
            .flex_shrink_0()
            .p(px(PAD))
            .pb(px(PAD * 4.))
            .gap_4()
            .child(head);
        for section in shown {
            // A row with nothing to say is left out.
            if let Some(row) = self.section(section, fit, cx) {
                page = page.child(row);
            }
        }
        let entity = cx.entity();
        let measure = canvas(
            move |bounds: Bounds<Pixels>, _, cx| {
                let width = f32::from(bounds.size.width);
                entity.update(cx, |this, cx| {
                    if (this.width - width).abs() > 0.5 {
                        this.width = width;
                        cx.notify();
                    }
                });
            },
            |_, (), _, _| {},
        )
        .w_full()
        .h(px(0.));
        v_flex().size_full().min_h_0().child(measure).child(
            div()
                .id("home")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(page),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_draw_on_the_history() {
        let played = |played, plays| Activity {
            played,
            plays,
            ..Default::default()
        };
        let now = FORGOTTEN_SECS * 3;
        let history = [played(0, 0), played(now - 1, 2), played(1, 9)];
        let row = |section| pick(section, &history, now, 1, 12);
        assert_eq!(row(HomeSection::ContinueListening), [1, 2]);
        assert_eq!(row(HomeSection::MostPlayed), [2, 1]);
        assert_eq!(row(HomeSection::Rediscover), [2]);
        assert_eq!(row(HomeSection::NeverPlayed), [0]);
        assert_eq!(row(HomeSection::RandomAlbums).len(), 3);
    }
}
