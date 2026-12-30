//! The Home tab: rows of suggestions from the library's own history, chosen and
//! ordered by the person.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    Anchor, App, AppContext, Context, Div, ElementId, EventEmitter, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Task,
    Window, div, prelude::FluentBuilder, px,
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
use crate::library_views::item_menu::{MenuTarget, item_menu};
use crate::services::Services;
use crate::settings_store::{HomeSection, SettingsStore, notify_save_error};

const TILE: f32 = 160.;
const GAP: f32 = 16.;
const PAD: f32 = 24.;
/// The most tiles a row ever shows.
const ROW: usize = 12;
/// How long since a play before an album is worth rediscovering.
const FORGOTTEN_SECS: i64 = 60 * 24 * 60 * 60;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_secs() as i64)
}

/// Which albums, by position in `history`, a row shows.
fn pick(section: HomeSection, history: &[Activity], now: i64, seed: u64) -> Vec<usize> {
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
            picked.truncate(ROW * 4);
            picked.shuffle(&mut StdRng::seed_from_u64(seed));
        }
        _ => picked.shuffle(&mut StdRng::seed_from_u64(seed)),
    }
    picked.truncate(ROW);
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

    fn album_tile(
        &self,
        section: HomeSection,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let album = &self.albums[ix];
        let target = MenuTarget::Album(album.id);
        let picked = album.clone();
        self.tile(
            ElementId::NamedInteger(title(section).into(), album.id as u64),
            album.cover_art_id,
            false,
            album.title.clone(),
            album.artist_name.clone(),
            cx,
        )
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(AlbumSelectedEvent {
                album: picked.clone(),
            });
        }))
        .context_menu(move |menu, _, _| item_menu(menu, target))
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
        .context_menu(move |menu, _, _| item_menu(menu, target))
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
            .w(px(TILE))
            .flex_shrink_0()
            .gap_1()
            .cursor_pointer()
            .child(cover_tile(
                image.as_ref(),
                TILE,
                if round { TILE / 2. } else { 8. },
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
        let width = f32::from(window.viewport_size().width) - PAD * 2.;
        let fit = (((width + GAP) / (TILE + GAP)) as usize).clamp(1, ROW);
        let store = cx.global::<SettingsStore>();
        let shown: Vec<HomeSection> = store
            .home_order()
            .into_iter()
            .filter(|&s| store.home_shows(s))
            .collect();
        let cache = cx.global::<Services>().cover_art_cache.clone();
        cache.borrow_mut().fit_large_capacity(fit * shown.len(), cx);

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

        let mut page = v_flex().p(px(PAD)).gap_4().child(head);
        for section in shown {
            let tiles: Vec<gpui::AnyElement> = if section == HomeSection::RandomArtists {
                let mut order: Vec<usize> = (0..self.artists.len()).collect();
                order.shuffle(&mut StdRng::seed_from_u64(self.seed));
                order
                    .into_iter()
                    .take(fit)
                    .map(|ix| self.artist_tile(ix, cx).into_any_element())
                    .collect()
            } else {
                pick(section, &self.history, now(), self.seed)
                    .into_iter()
                    .take(fit)
                    .map(|ix| self.album_tile(section, ix, cx).into_any_element())
                    .collect()
            };
            // A row with nothing to say is left out.
            page = page.when(!tiles.is_empty(), |page| {
                page.child(
                    v_flex()
                        .gap_2()
                        .child(div().text_lg().child(title(section)))
                        .child(h_flex().gap(px(GAP)).items_start().children(tiles)),
                )
            });
        }
        div().id("home").size_full().overflow_y_scroll().child(page)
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
        let row = |section| pick(section, &history, now, 1);
        assert_eq!(row(HomeSection::ContinueListening), [1, 2]);
        assert_eq!(row(HomeSection::MostPlayed), [2, 1]);
        assert_eq!(row(HomeSection::Rediscover), [2]);
        assert_eq!(row(HomeSection::NeverPlayed), [0]);
        assert_eq!(row(HomeSection::RandomAlbums).len(), 3);
    }
}
