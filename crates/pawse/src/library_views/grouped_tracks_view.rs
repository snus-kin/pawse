use crate::track_list::track_plays;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use audio_engine::EngineEvent;
use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, App, ClickEvent, Context, Div, ElementId, Entity, EventEmitter, FontWeight, Hsla,
    Image, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point, Render,
    SharedString, Size, Stateful, StatefulInteractiveElement, Styled, Subscription, Window,
    anchored, deferred, div, point, px, rems, size, svg,
};
use gpui_component::{
    VirtualListScrollHandle, h_flex,
    scroll::{ScrollableElement, ScrollbarAxis},
    tooltip::Tooltip,
    v_flex, v_virtual_list,
};

use crate::artist_card::{ArtistCards, Card, HEADER_HEIGHT, card_header};
use crate::cover_art_cache::CoverArtCache;
use crate::theme_colors::Colors;
use crate::track_list::{
    LIKE_ROW_GROUP, RowButtonColors, TrackRowBase, add_to_playlist_button, add_to_queue_button,
    append_album_to_queue, append_tracks_to_queue, fmt_track_num, like_button, track_duration,
};
use nucleo_matcher::{Config, Matcher};
use ui_components::cover_thumb::cover_thumb;

use crate::fuzzy::fuzzy_scored;
use crate::library_service::{LibraryEvent, LibraryService};
use crate::library_views::albums_view::no_matches;
use crate::library_views::cover_grid::{self, MeasuredGrid};
use crate::library_views::item_menu::{MenuTarget, item_menu};
use crate::library_views::release_type::{Release, STORE_KEY};
use crate::library_views::track_row::{TITLE_MIN_WIDTH, artist_column, guest_credits};
use crate::localization::{LangChanged, tr};
use crate::now_playing::{NavigateToAlbumRequested, NavigateToArtistRequested};
use crate::services::Services;
use crate::settings_store::SettingsStore;
use gpui_component::menu::ContextMenuExt as _;
use music_library::{ArtistGrouping, GenreSort, SoundGenres};

const TRACK_ROW_HEIGHT: f32 = 36.;
const ALBUM_COVER_SIZE: f32 = 60.;
const QUEUE_BTN_SIZE: f32 = 34.;
const QUEUE_ICON_SIZE: f32 = 20.;
const ALBUM_MENU_WIDTH: f32 = 240.;
const PAGE_HEADER_HEIGHT: f32 = 48.;
const ALBUM_HEADER_HEIGHT: f32 = 84.;
const DISC_HEADER_HEIGHT: f32 = 32.;
const DISC_HEADER_GAP: f32 = 24.;

#[derive(Clone, Debug)]
struct TrackRow {
    base: TrackRowBase,
    track_num_str: SharedString,
    disc_number: i32,
    credit: SharedString,
}

impl TrackRow {
    fn from_track(track: &music_library::Track, credits: &HashMap<i64, SharedString>) -> Self {
        Self {
            base: TrackRowBase::from_track(track),
            track_num_str: fmt_track_num(track.track_number),
            disc_number: track.disc_number,
            credit: credits.get(&track.id).cloned().unwrap_or_default(),
        }
    }
}

#[derive(Clone, Debug)]
struct AlbumGroup {
    album_id: Option<i64>,
    album_title: SharedString,
    artist: Option<(i64, SharedString)>,
    /// Artist page: the other artists of a joint release, as "with Y".
    with: Option<SharedString>,
    /// Genre view: each album artist, when there are several.
    credited: Vec<(i64, SharedString)>,
    year_label: Option<SharedString>,
    cover: Option<Arc<Image>>,
    has_credits: bool,
    tracks: Vec<TrackRow>,
    /// Indices of `tracks` in the flat artist-wide list (used as playback queue index).
    global_indices: Vec<usize>,
}

#[derive(Clone)]
struct AlbumMenu {
    album_id: i64,
    anchor: Point<Pixels>,
}

struct AlbumMeta {
    title: SharedString,
    artist: Option<(i64, SharedString)>,
    /// Every album artist, for the "with" line on an artist's page.
    artists: Vec<String>,
    credited: Vec<(i64, SharedString)>,
}

#[derive(Clone)]
enum ItemKind {
    PageHeader,
    AlbumHeader(usize),
    DiscHeader(SharedString, bool),
    Track(usize, usize),
    /// Artist page: a release-type heading.
    TypeHeader(SharedString),
    /// Artist page: one row of cover tiles (indices into `groups`).
    Strip(Vec<usize>),
}

/// Cover grid geometry for the artist page, from the measured width.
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

/// What the artist page needs to lay out its release sections.
struct ReleaseLayout<'a> {
    partial: &'a HashSet<i64>,
    show_full: bool,
    grid: Grid,
    release_kinds: &'a HashMap<String, String>,
    /// Various Artists: sections are years, not release types.
    by_year: bool,
    /// A label's page: one run of albums, no headings.
    flat: bool,
}

const RELEASE_HEADER_HEIGHT: f32 = 44.;

enum Scope {
    Artist {
        id: i64,
        grouping: ArtistGrouping,
    },
    Genre {
        key: String,
        sort: GenreSort,
        desc: bool,
        sound: Option<SoundGenres<'static>>,
    },
    /// A record label's albums, laid out like a genre's.
    Label {
        name: String,
    },
}

impl Scope {
    fn fetch(&self, library: &LibraryService) -> Vec<Rc<music_library::Track>> {
        let tracks = match self {
            Scope::Artist { id, grouping } => library.tracks_by_artist(*id, *grouping),
            Scope::Genre {
                key,
                sort,
                desc,
                sound,
            } => library.tracks_by_genre(key, *sort, *desc, sound.as_ref()),
            Scope::Label { name } => library.tracks_by_label(name),
        };
        tracks.into_iter().map(Rc::new).collect()
    }

    fn is_genre(&self) -> bool {
        matches!(self, Scope::Genre { .. })
    }

    /// Pages that mix artists, so each album says whose it is.
    fn shows_artist(&self) -> bool {
        matches!(self, Scope::Genre { .. } | Scope::Label { .. })
    }

    fn is_label(&self) -> bool {
        matches!(self, Scope::Label { .. })
    }

    fn wants_card(&self) -> bool {
        matches!(self, Scope::Artist { id, .. } if *id != music_library::NO_METADATA_ARTIST_ID)
    }

    fn credits(
        &self,
        title: &str,
        tracks: &[Rc<music_library::Track>],
        library: &LibraryService,
    ) -> HashMap<i64, SharedString> {
        match self {
            Scope::Artist {
                grouping: ArtistGrouping::AlbumArtist,
                ..
            } => guest_credits(library, tracks, Some(title)),
            Scope::Artist { .. } => HashMap::new(),
            Scope::Genre { .. } | Scope::Label { .. } => guest_credits(library, tracks, None),
        }
    }
}

pub struct GroupedTracksView {
    scope: Scope,
    title: SharedString,
    tracks_all: Vec<Rc<music_library::Track>>,
    albums: HashMap<i64, AlbumMeta>,
    credits: HashMap<i64, SharedString>,
    haystacks: Vec<String>,
    groups: Vec<AlbumGroup>,
    items: Vec<ItemKind>,
    item_sizes: Rc<Vec<Size<Pixels>>>,
    scroll_handle: VirtualListScrollHandle,
    filter: String,
    matcher: Matcher,
    current_track_id: Option<i64>,
    is_playing: bool,
    album_menu: Option<AlbumMenu>,
    partial_albums: HashSet<i64>,
    show_full_albums: bool,
    measured_width: Pixels,
    grid: Grid,
    /// MusicBrainz release type by normalized album title (artist page).
    release_kinds: HashMap<String, String>,
    kinds_loading: bool,
    missing_in_cache: bool,
    fills_seen: u64,
    _fill_subscription: Subscription,
    _engine_subscription: Subscription,
    _status_subscription: Subscription,
    _library_subscription: Subscription,
    card: Option<Rc<Card>>,
    /// Lower-cased names on the card's member line that are artists in the library.
    member_links: HashMap<String, i64>,
    _card_observer: Option<Subscription>,
    _lang_subscription: Subscription,
    _settings_observer: Subscription,
}

impl GroupedTracksView {
    pub fn artist(
        artist: &music_library::ArtistSummary,
        grouping: ArtistGrouping,
        cx: &mut Context<Self>,
    ) -> Self {
        let scope = Scope::Artist {
            id: artist.id,
            grouping,
        };
        Self::new(scope, artist.name.clone().into(), cx)
    }

    pub fn label(label: &music_library::LabelSummary, cx: &mut Context<Self>) -> Self {
        let scope = Scope::Label {
            name: label.name.clone(),
        };
        Self::new(scope, label.name.clone().into(), cx)
    }

    pub fn genre(
        genre: &music_library::GenreSummary,
        (sort, desc): (GenreSort, bool),
        cx: &mut Context<Self>,
    ) -> Self {
        let scope = Scope::Genre {
            key: genre.key.clone(),
            sort,
            desc,
            sound: crate::similar_tracks::genres::filter(cx),
        };
        Self::new(scope, genre.name.clone().into(), cx)
    }

    fn new(scope: Scope, title: SharedString, cx: &mut Context<Self>) -> Self {
        let services = cx.global::<Services>();
        let engine_event_bus = services.engine_event_bus.clone();
        let library_event_bus = services.library_event_bus.clone();
        let lang_event_bus = services.lang_event_bus.clone();
        let tracks_all = scope.fetch(&services.library);
        let albums = album_meta(&services.library);
        let credits = scope.credits(&title, &tracks_all, &services.library);
        let haystacks = build_haystacks(&scope, &tracks_all, &albums, &credits);

        let groups = {
            let mut cache = services.cover_art_cache.borrow_mut();
            group_runs(
                &tracks_all,
                0..tracks_all.len(),
                &albums,
                &credits,
                scope.shows_artist(),
                &title,
                &services.library,
                &mut cache,
            )
        };
        let partial_albums = if scope.shows_artist() {
            HashSet::new()
        } else {
            Self::compute_partial_albums(&tracks_all, &services.library)
        };
        let current_track_id = services
            .playback_queue
            .borrow()
            .current_track()
            .map(|t| t.id);
        let is_playing = services
            .is_playing
            .load(std::sync::atomic::Ordering::Relaxed);
        let cards = services.artist_cards.clone();

        let wants_card = scope.wants_card();
        let card_observer = wants_card.then(|| {
            cards.update(cx, |cards, cx| cards.load(&title, cx));
            cx.observe(&cards, |this, cards, cx| this.follow_card(cards, cx))
        });
        let card = wants_card.then(|| cards.read(cx).card(&title)).flatten();
        let grid = Grid::new(
            0.,
            f32::from(cx.global::<SettingsStore>().font_scale().px()),
        );
        let (items, sizes) = Self::build_items(
            &groups,
            tr(),
            header_height(card.as_deref()),
            (!scope.is_genre()).then_some(ReleaseLayout {
                partial: &partial_albums,
                show_full: false,
                grid,
                release_kinds: &HashMap::new(),
                by_year: music_library::album_artists::is_various(&title),
                flat: scope.is_label(),
            }),
        );

        let engine_subscription = cx.subscribe(
            &engine_event_bus,
            |this, _, event: &EngineEvent, cx| match event {
                EngineEvent::Playing if !this.is_playing => {
                    this.is_playing = true;
                    cx.notify();
                }
                EngineEvent::Paused if this.is_playing => {
                    this.is_playing = false;
                    cx.notify();
                }
                EngineEvent::TrackEnded if this.is_playing => {
                    this.is_playing = false;
                    cx.notify();
                }
                _ => {}
            },
        );

        let playback_status = cx.global::<Services>().playback_status.clone();
        let status_subscription = cx.subscribe(
            &playback_status,
            |this, status, _: &crate::playback_status::StatusChanged, cx| {
                let id = status.read(cx).track_id();
                if this.current_track_id != id {
                    this.current_track_id = id;
                    cx.notify();
                }
            },
        );

        let library_subscription =
            cx.subscribe(&library_event_bus, |this, _, event: &LibraryEvent, cx| {
                if let Some((ids, liked)) = event.liked_update() {
                    let mut changed = false;
                    for t in this.tracks_all.iter_mut() {
                        if ids.contains(&t.id) && t.liked != liked {
                            Rc::make_mut(t).liked = liked;
                            changed = true;
                        }
                    }
                    for g in this.groups.iter_mut() {
                        for t in g.tracks.iter_mut() {
                            if ids.contains(&t.base.id) && t.base.liked != liked {
                                t.base.liked = liked;
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        cx.notify();
                    }
                }
            });

        let lang_subscription = cx.subscribe(&lang_event_bus, |this, _, _: &LangChanged, cx| {
            this.rebuild_items();
            cx.notify();
        });

        let settings_observer = cx.observe_global::<SettingsStore>(|this, cx| {
            this.follow_genre_sort(cx);
        });

        let fill = cx.global::<Services>().cache_fill.clone();
        let fills_seen = fill.read(cx).revision();
        let fill_subscription = cx.observe(&fill, |this, fill, cx| {
            let finished = fill.read(cx).revision();
            if finished != this.fills_seen {
                this.fills_seen = finished;
                this.refresh_missing_in_cache(cx);
            }
            cx.notify();
        });
        let missing_in_cache = !scope.is_genre()
            && crate::cache_fill::has_missing(
                tracks_all.iter().map(|t| &**t),
                &cx.global::<Services>().remote_media,
            );

        let scroll_handle = VirtualListScrollHandle::new();
        if let Some(track_id) = current_track_id
            && let Some(item_ix) = items.iter().position(|item| {
                matches!(item, ItemKind::Track(g_ix, t_ix)
                    if groups[*g_ix].tracks[*t_ix].base.id == track_id)
            })
        {
            scroll_handle.scroll_to_item(item_ix, gpui::ScrollStrategy::Center);
        }

        let mut this = Self {
            scope,
            title,
            tracks_all,
            albums,
            credits,
            haystacks,
            groups,
            items,
            item_sizes: Rc::new(sizes),
            scroll_handle,
            filter: String::new(),
            matcher: Matcher::new(Config::DEFAULT),
            current_track_id,
            is_playing,
            album_menu: None,
            partial_albums,
            show_full_albums: false,
            measured_width: px(0.),
            grid,
            release_kinds: HashMap::new(),
            kinds_loading: false,
            missing_in_cache,
            fills_seen,
            _fill_subscription: fill_subscription,
            _engine_subscription: engine_subscription,
            _status_subscription: status_subscription,
            _library_subscription: library_subscription,
            member_links: member_links(card.as_deref(), cx),
            card,
            _card_observer: card_observer,
            _lang_subscription: lang_subscription,
            _settings_observer: settings_observer,
        };
        this.load_release_kinds(cx);
        this
    }

    /// Ask MusicBrainz what kind of release each album is, once a week at most.
    fn load_release_kinds(&mut self, cx: &mut Context<Self>) {
        if self.scope.shows_artist() || self.kinds_loading || !self.release_kinds.is_empty() {
            return;
        }
        let library = cx.global::<Services>().library.clone();
        let artist = self.title.to_string();
        let stored = library.album_info(&artist, STORE_KEY);
        if let Some(kinds) = stored
            .as_ref()
            .and_then(|row| row.bio.as_deref())
            .and_then(|json| serde_json::from_str(json).ok())
        {
            self.release_kinds = kinds;
            self.rebuild_items();
            cx.notify();
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        if stored.is_some_and(|row| now - row.fetched_at < 7 * 24 * 3600)
            || !cx.global::<SettingsStore>().artist_info_from_internet()
        {
            return;
        }
        let Some(mbid) = library
            .artist_info(&artist)
            .and_then(|row| row.facts)
            .and_then(|json| serde_json::from_str::<artist_info::ArtistFacts>(&json).ok())
            .map(|facts| facts.mbid)
            .filter(|mbid| !mbid.is_empty())
        else {
            return;
        };
        self.kinds_loading = true;
        cx.spawn(async move |this, cx| {
            let found =
                net_runtime::unblock(move || artist_info::Lookup::new().release_types(&mbid)).await;
            let kinds = match found {
                Ok(kinds) => kinds,
                Err(e) => {
                    log::debug!("release types: {artist}: {e}");
                    let _ = this.update(cx, |this, _| this.kinds_loading = false);
                    return;
                }
            };
            library.save_album_info(
                &artist,
                STORE_KEY,
                &music_library::AlbumInfoRow {
                    bio: serde_json::to_string(&kinds)
                        .ok()
                        .filter(|_| !kinds.is_empty()),
                    fetched_at: now,
                },
            );
            let _ = this.update(cx, |this, cx| {
                this.kinds_loading = false;
                this.release_kinds = kinds;
                this.rebuild_items();
                cx.notify();
            });
        })
        .detach();
    }

    fn rebuild_items(&mut self) {
        let header = header_height(self.card.as_deref());
        let release = (!self.scope.is_genre()).then_some(ReleaseLayout {
            partial: &self.partial_albums,
            show_full: self.show_full_albums,
            grid: self.grid,
            release_kinds: &self.release_kinds,
            by_year: music_library::album_artists::is_various(&self.title),
            flat: self.scope.is_label(),
        });
        let (items, sizes) = Self::build_items(&self.groups, tr(), header, release);
        self.items = items;
        self.item_sizes = Rc::new(sizes);
    }

    fn follow_card(&mut self, cards: Entity<ArtistCards>, cx: &mut Context<Self>) {
        cards.update(cx, |cards, cx| cards.load(&self.title, cx));
        let card = cards.read(cx).card(&self.title);
        let same = match (&card, &self.card) {
            (Some(new), Some(old)) => Rc::ptr_eq(new, old),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        let before = header_height(self.card.as_deref());
        self.member_links = member_links(card.as_deref(), cx);
        self.card = card;
        self.load_release_kinds(cx);
        let delta = header_height(self.card.as_deref()) - before;
        self.rebuild_items();
        let offset = self.scroll_handle.offset();
        if offset.y < px(0.) {
            self.scroll_handle
                .set_offset(point(offset.x, (offset.y - px(delta)).min(px(0.))));
        }
        cx.notify();
    }

    fn compute_partial_albums(
        tracks: &[Rc<music_library::Track>],
        library: &crate::library_service::LibraryService,
    ) -> HashSet<i64> {
        let album_totals = library.album_track_counts();
        let mut artist_counts: std::collections::HashMap<i64, i64> =
            std::collections::HashMap::new();
        for track in tracks {
            if let Some(album_id) = track.album_id {
                *artist_counts.entry(album_id).or_default() += 1;
            }
        }
        artist_counts
            .into_iter()
            .filter(|(album_id, mine)| album_totals.get(album_id).copied().unwrap_or(0) > *mine)
            .map(|(album_id, _)| album_id)
            .collect()
    }

    fn build_items(
        groups: &[AlbumGroup],
        strings: &ui_resources::i18n::Strings,
        header: f32,
        release: Option<ReleaseLayout>,
    ) -> (Vec<ItemKind>, Vec<Size<Pixels>>) {
        let mut items = vec![ItemKind::PageHeader];
        let mut sizes = vec![size(px(300.), px(header))];
        if let Some(ReleaseLayout {
            partial,
            show_full,
            grid,
            release_kinds,
            by_year,
            flat,
        }) = release
        {
            if flat {
                let strip = cover_grid::row_height(grid.tile_width, grid.rem, true);
                let all: Vec<usize> = (0..groups.len()).collect();
                for row in all.chunks(grid.columns) {
                    items.push(ItemKind::Strip(row.to_vec()));
                    sizes.push(size(px(300.), px(strip)));
                }
                return (items, sizes);
            }
            if by_year {
                let strip = cover_grid::row_height(grid.tile_width, grid.rem, true);
                let mut years: Vec<(Option<&SharedString>, Vec<usize>)> = Vec::new();
                for (i, g) in groups.iter().enumerate() {
                    let year = g.year_label.as_ref();
                    match years.iter_mut().find(|(y, _)| *y == year) {
                        Some((_, members)) => members.push(i),
                        None => years.push((year, vec![i])),
                    }
                }
                // newest first, undated last
                years.sort_by(|a, b| {
                    let key = |y: Option<&SharedString>| y.map(|y| y.to_string());
                    (b.0.is_some().cmp(&a.0.is_some())).then(key(b.0).cmp(&key(a.0)))
                });
                for (year, members) in years {
                    let label = year.cloned().unwrap_or_else(|| strings.unknown.clone());
                    items.push(ItemKind::TypeHeader(label));
                    sizes.push(size(px(300.), px(RELEASE_HEADER_HEIGHT)));
                    for row in members.chunks(grid.columns) {
                        items.push(ItemKind::Strip(row.to_vec()));
                        sizes.push(size(px(300.), px(strip)));
                    }
                }
                return (items, sizes);
            }
            let kinds: Vec<Release> = groups
                .iter()
                .map(|g| {
                    let appears_on =
                        !show_full && g.album_id.is_some_and(|id| partial.contains(&id));
                    if appears_on {
                        return Release::AppearsOn;
                    }
                    let key = cover_search::matching::normalize(&g.album_title);
                    Release::from_kind(release_kinds.get(&key).map(String::as_str))
                })
                .collect();
            let strip = cover_grid::row_height(grid.tile_width, grid.rem, true);
            for (kind, label) in [
                (Release::Album, &strings.release_albums),
                (Release::Ep, &strings.release_eps),
                (Release::Single, &strings.release_singles),
                (Release::Live, &strings.release_live),
                (Release::Compilation, &strings.release_compilations),
                (Release::Other, &strings.release_other),
                (Release::AppearsOn, &strings.release_appears_on),
            ] {
                let members: Vec<usize> = (0..groups.len()).filter(|&i| kinds[i] == kind).collect();
                if members.is_empty() {
                    continue;
                }
                items.push(ItemKind::TypeHeader(label.clone()));
                sizes.push(size(px(300.), px(RELEASE_HEADER_HEIGHT)));
                for row in members.chunks(grid.columns) {
                    items.push(ItemKind::Strip(row.to_vec()));
                    sizes.push(size(px(300.), px(strip)));
                }
            }
            return (items, sizes);
        }
        for (g_ix, g) in groups.iter().enumerate() {
            items.push(ItemKind::AlbumHeader(g_ix));
            sizes.push(size(px(300.), px(ALBUM_HEADER_HEIGHT + 1.)));
            let max_disc = g.tracks.iter().map(|t| t.disc_number).max().unwrap_or(1);
            let multi_disc = max_disc > 1;
            let mut current_disc = 0i32;
            for (t_ix, track) in g.tracks.iter().enumerate() {
                if multi_disc && track.disc_number != current_disc {
                    let gap = current_disc != 0;
                    current_disc = track.disc_number;
                    items.push(ItemKind::DiscHeader(
                        strings.disc(current_disc as u32).into(),
                        gap,
                    ));
                    let extra = if gap { DISC_HEADER_GAP } else { 0. };
                    sizes.push(size(px(300.), px(DISC_HEADER_HEIGHT + extra + 1.)));
                }
                items.push(ItemKind::Track(g_ix, t_ix));
                sizes.push(size(px(300.), px(TRACK_ROW_HEIGHT + 1.)));
            }
        }
        (items, sizes)
    }

    pub fn set_filter(&mut self, query: &str, cx: &mut Context<Self>) {
        let trimmed = query.trim().to_string();
        if trimmed == self.filter {
            return;
        }
        self.filter = trimmed;
        self.album_menu = None;
        self.recompute_groups(cx);
        self.scroll_handle
            .scroll_to_item(0, gpui::ScrollStrategy::Top);
        cx.notify();
    }

    fn recompute_groups(&mut self, cx: &mut Context<Self>) {
        let services = cx.global::<Services>();
        let library = services.library.clone();
        let mut cover_cache = services.cover_art_cache.borrow_mut();
        let with_artist = self.scope.shows_artist();
        self.groups = if self.filter.is_empty() {
            group_runs(
                &self.tracks_all,
                0..self.tracks_all.len(),
                &self.albums,
                &self.credits,
                with_artist,
                &self.title,
                &library,
                &mut cover_cache,
            )
        } else {
            let matches = fuzzy_scored(
                &mut self.matcher,
                &self.filter,
                self.tracks_all.iter().enumerate().map(|(ix, t)| {
                    let hay = self.haystacks.get(ix).unwrap_or(&t.title);
                    (ix, hay.as_str())
                }),
            );
            group_runs(
                &self.tracks_all,
                matches.into_iter().map(|(ix, _)| ix),
                &self.albums,
                &self.credits,
                with_artist,
                &self.title,
                &library,
                &mut cover_cache,
            )
        };
        drop(cover_cache);
        self.rebuild_items();
    }

    fn rebuild_source(&mut self, cx: &mut Context<Self>) {
        let library = cx.global::<Services>().library.clone();
        let artist_tracks = self.scope.fetch(&library);
        if self.show_full_albums && !self.partial_albums.is_empty() {
            let mut combined: Vec<Rc<music_library::Track>> = Vec::new();
            let mut i = 0;
            while i < artist_tracks.len() {
                let album_id = artist_tracks[i].album_id;
                let mut j = i;
                while j < artist_tracks.len() && artist_tracks[j].album_id == album_id {
                    j += 1;
                }
                match album_id {
                    Some(aid) if self.partial_albums.contains(&aid) => {
                        combined.extend(library.tracks_for_album(aid).into_iter().map(Rc::new))
                    }
                    _ => combined.extend_from_slice(&artist_tracks[i..j]),
                }
                i = j;
            }
            self.tracks_all = combined;
        } else {
            self.tracks_all = artist_tracks;
        }
        self.albums = album_meta(&library);
        self.credits = self.scope.credits(&self.title, &self.tracks_all, &library);
        self.haystacks =
            build_haystacks(&self.scope, &self.tracks_all, &self.albums, &self.credits);
        self.album_menu = None;
        self.refresh_missing_in_cache(cx);
        self.recompute_groups(cx);
    }

    fn refresh_missing_in_cache(&mut self, cx: &App) {
        self.missing_in_cache = !self.scope.is_genre()
            && crate::cache_fill::has_missing(
                self.tracks_all.iter().map(|t| &**t),
                &cx.global::<Services>().remote_media,
            );
    }

    fn follow_genre_sort(&mut self, cx: &mut Context<Self>) {
        let (sort, desc) = cx.global::<SettingsStore>().genres_sort();
        let sound = crate::similar_tracks::genres::filter(cx);
        let Scope::Genre {
            sort: current,
            desc: current_desc,
            sound: current_sound,
            ..
        } = &mut self.scope
        else {
            return;
        };
        if (*current, *current_desc, *current_sound) == (sort, desc, sound) {
            return;
        }
        *current = sort;
        *current_desc = desc;
        *current_sound = sound;
        self.rebuild_source(cx);
        self.scroll_handle
            .scroll_to_item(0, gpui::ScrollStrategy::Top);
        cx.notify();
    }

    fn header_name(&self) -> SharedString {
        match self.scope {
            Scope::Artist { id, .. } if id == music_library::NO_METADATA_ARTIST_ID => {
                tr().no_metadata.clone()
            }
            _ => self.title.clone(),
        }
    }

    fn empty_message(&self) -> SharedString {
        match self.scope {
            Scope::Artist { .. } => tr().no_tracks_for_artist.clone(),
            Scope::Genre { .. } | Scope::Label { .. } => tr().no_tracks_for_genre.clone(),
        }
    }
}

fn member_links(card: Option<&Card>, cx: &App) -> HashMap<String, i64> {
    let Some(members) = card.and_then(|card| card.members.as_ref()) else {
        return HashMap::new();
    };
    let wanted: HashSet<String> = members.names.iter().map(|n| n.to_lowercase()).collect();
    let grouping = cx.global::<SettingsStore>().artists_grouping();
    cx.global::<Services>()
        .library
        .artists(grouping)
        .into_iter()
        .filter(|artist| wanted.contains(&artist.name.to_lowercase()))
        .map(|artist| (artist.name.to_lowercase(), artist.id))
        .collect()
}

/// The member line with the names that are in the library as links to their pages.
fn member_line_element(
    view: &GroupedTracksView,
    muted_fg: Hsla,
    cx: &mut Context<GroupedTracksView>,
) -> Option<gpui::AnyElement> {
    let line = view.card.as_ref()?.members.as_ref()?;
    let parts = crate::artist_card::segments(&line.text, &line.names)
        .into_iter()
        .enumerate()
        .map(|(ix, (text, is_name))| {
            let piece = div().flex_shrink_0().whitespace_nowrap();
            match is_name
                .then(|| view.member_links.get(&text.to_lowercase()))
                .flatten()
            {
                Some(&artist_id) => piece
                    .id(("member_link", ix))
                    .cursor_pointer()
                    .border_b(px(1.))
                    .border_color(gpui::transparent_black())
                    .hover(|s| s.border_color(muted_fg))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(NavigateToArtistRequested {
                            artist_id,
                            track_id: None,
                        });
                    }))
                    .child(text)
                    .into_any_element(),
                None => piece.child(text).into_any_element(),
            }
        });
    Some(
        h_flex()
            .h(px(20.))
            .overflow_hidden()
            .text_sm()
            .text_color(muted_fg)
            .children(parts)
            .into_any_element(),
    )
}

fn header_height(card: Option<&Card>) -> f32 {
    match card {
        Some(_) => HEADER_HEIGHT,
        None => PAGE_HEADER_HEIGHT,
    }
}

fn album_meta(library: &LibraryService) -> HashMap<i64, AlbumMeta> {
    library
        .albums()
        .into_iter()
        .map(|album| {
            let artist = album
                .artist_id
                .map(|id| (id, SharedString::from(album.credit())));
            let credited = album
                .credited()
                .into_iter()
                .map(|(id, name)| (id, name.into()))
                .collect();
            let meta = AlbumMeta {
                title: album.title.into(),
                artist,
                credited,
                artists: album.artists,
            };
            (album.id, meta)
        })
        .collect()
}

fn build_haystacks(
    scope: &Scope,
    tracks: &[Rc<music_library::Track>],
    albums: &HashMap<i64, AlbumMeta>,
    credits: &HashMap<i64, SharedString>,
) -> Vec<String> {
    if !scope.shows_artist() && credits.is_empty() {
        return Vec::new();
    }
    tracks
        .iter()
        .map(|track| {
            let mut hay = track.title.clone();
            if let Some(credit) = credits.get(&track.id) {
                hay.push(' ');
                hay.push_str(credit);
            }
            if !scope.shows_artist() {
                return hay;
            }
            if let Some(meta) = track.album_id.and_then(|id| albums.get(&id)) {
                hay.push(' ');
                hay.push_str(&meta.title);
                if let Some((_, artist)) = &meta.artist {
                    hay.push(' ');
                    hay.push_str(artist);
                }
            }
            hay
        })
        .collect()
}

/// "with Y": the album's artists other than the one whose page this is.
fn with_line(artists: &[String], page: &str) -> Option<SharedString> {
    let others: Vec<&str> = artists
        .iter()
        .map(String::as_str)
        .filter(|name| !name.eq_ignore_ascii_case(page))
        .collect();
    (artists.len() > 1 && !others.is_empty()).then(|| tr().with_artists(&others.join(", ")).into())
}

fn group_runs(
    tracks: &[Rc<music_library::Track>],
    indices: impl IntoIterator<Item = usize>,
    albums: &HashMap<i64, AlbumMeta>,
    credits: &HashMap<i64, SharedString>,
    with_artist: bool,
    page: &str,
    library: &LibraryService,
    cover_cache: &mut CoverArtCache,
) -> Vec<AlbumGroup> {
    let mut groups: Vec<AlbumGroup> = Vec::new();
    for ix in indices {
        let track = &tracks[ix];
        let album_id = track.album_id;
        if let Some(last) = groups.last_mut()
            && last.album_id == album_id
        {
            let row = TrackRow::from_track(track, credits);
            last.has_credits |= !row.credit.is_empty();
            last.tracks.push(row);
            last.global_indices.push(ix);
            continue;
        }
        let meta = album_id.and_then(|id| albums.get(&id));
        let album_title = meta
            .map(|m| m.title.clone())
            .unwrap_or_else(|| SharedString::new_static("Unknown"));
        let artist = meta.filter(|_| with_artist).and_then(|m| m.artist.clone());
        let with = meta
            .filter(|_| !with_artist)
            .and_then(|m| with_line(&m.artists, page));
        let cover = cover_cache.get_small(track.cover_art_id, library);
        let row = TrackRow::from_track(track, credits);
        groups.push(AlbumGroup {
            album_id,
            album_title,
            artist,
            with,
            credited: meta
                .filter(|_| with_artist)
                .map(|m| m.credited.clone())
                .unwrap_or_default(),
            year_label: track.year.map(|y| y.to_string().into()),
            cover,
            has_credits: !row.credit.is_empty(),
            tracks: vec![row],
            global_indices: vec![ix],
        });
    }
    groups
}

impl EventEmitter<NavigateToAlbumRequested> for GroupedTracksView {}
impl EventEmitter<NavigateToArtistRequested> for GroupedTracksView {}

impl Render for GroupedTracksView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = Colors::border(cx);
        let list_hover = Colors::list_hover(cx);
        let muted_fg = Colors::muted_foreground(cx);
        let foreground = Colors::foreground(cx);
        let fallback_bg = Colors::secondary(cx);
        let fallback_fg = Colors::muted_foreground(cx);
        let popover_bg = Colors::popover(cx);
        let viewport = window.viewport_size();
        let liked_enabled = cx.global::<SettingsStore>().liked_enabled();
        let playlists_enabled = cx.global::<SettingsStore>().playlists_enabled();
        let tag_editor_enabled = cx.global::<SettingsStore>().tag_editor_enabled();

        if self.tracks_all.is_empty() {
            return v_flex()
                .size_full()
                .child(page_header_static(self.header_name()))
                .child(div().px_4().child(self.empty_message()));
        }

        if self.groups.is_empty() {
            return v_flex()
                .size_full()
                .child(page_header(self, muted_fg, cx))
                .child(no_matches(tr().no_tracks_match.clone()));
        }

        let p = ArtistTrackRowParams {
            border,
            list_hover,
            muted_fg,
            foreground,
            liked_enabled,
            playlists_enabled,
            tag_editor_enabled,
            buttons: RowButtonColors::from_cx(cx),
        };
        if !self.scope.is_genre() {
            let grid = Grid::new(f32::from(self.measured_width), f32::from(window.rem_size()));
            if grid != self.grid {
                self.grid = grid;
                self.rebuild_items();
            }
        }
        let tiles = TileStyle {
            width: self.grid.tile_width,
            rem: self.grid.rem,
            hover: list_hover,
            muted_fg,
            fallback_bg,
        };
        let item_sizes = self.item_sizes.clone();
        v_flex()
            .size_full()
            .relative()
            .when(!self.scope.is_genre(), |el| {
                el.child(cover_grid::width_probe(cx))
            })
            .child(
                v_virtual_list(
                    cx.entity().clone(),
                    "grouped_tracks_list",
                    item_sizes,
                    move |view, visible_range, _window, cx| {
                        visible_range
                            .map(|ix| match &view.items[ix] {
                                ItemKind::PageHeader => page_header(view, muted_fg, cx),
                                ItemKind::DiscHeader(disc, gap) => {
                                    artist_disc_header(disc.clone(), *gap, border, muted_fg)
                                }
                                ItemKind::AlbumHeader(g_ix) => artist_album_header(
                                    view,
                                    *g_ix,
                                    border,
                                    fallback_bg,
                                    fallback_fg,
                                    muted_fg,
                                    cx,
                                ),
                                ItemKind::Track(g_ix, t_ix) => {
                                    artist_track_row(view, *g_ix, *t_ix, &p, cx)
                                }
                                ItemKind::TypeHeader(label) => cover_grid::section_header(
                                    label.clone(),
                                    cover_grid::GRID_PAD_X + cover_grid::TILE_PAD,
                                    RELEASE_HEADER_HEIGHT,
                                    border,
                                )
                                .into_any_element(),
                                ItemKind::Strip(g_ixs) => {
                                    let g_ixs = g_ixs.clone();
                                    release_strip(view, &g_ixs, &tiles, cx)
                                }
                            })
                            .collect::<Vec<_>>()
                    },
                )
                .track_scroll(&self.scroll_handle)
                .flex_1(),
            )
            .scrollbar(&self.scroll_handle, ScrollbarAxis::Vertical)
            .when_some(self.album_menu.clone(), |el, menu| {
                el.child(album_menu_overlay(
                    &menu,
                    viewport,
                    popover_bg,
                    border,
                    foreground,
                    fallback_bg,
                    cx,
                ))
            })
    }
}

fn artist_disc_header(
    disc: SharedString,
    gap: bool,
    border: gpui::Hsla,
    muted_fg: gpui::Hsla,
) -> gpui::AnyElement {
    let extra = if gap { DISC_HEADER_GAP } else { 0. };
    h_flex()
        .w_full()
        .h(px(DISC_HEADER_HEIGHT + extra))
        .px_4()
        .pb_2()
        .items_end()
        .border_b(px(1.))
        .border_color(border)
        .child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(muted_fg)
                .child(disc),
        )
        .into_any_element()
}

fn artist_album_header(
    view: &mut GroupedTracksView,
    g_ix: usize,
    border: gpui::Hsla,
    fallback_bg: gpui::Hsla,
    fallback_fg: gpui::Hsla,
    muted_fg: gpui::Hsla,
    cx: &mut Context<GroupedTracksView>,
) -> gpui::AnyElement {
    let group = &view.groups[g_ix];
    let cover_el = cover_thumb(
        group.cover.as_ref(),
        ALBUM_COVER_SIZE,
        4.,
        fallback_bg,
        fallback_fg,
    );
    let album_id = group.album_id;
    let label = match album_id {
        None => tr().no_metadata.clone(),
        Some(_) => group.album_title.clone(),
    };
    let year = group.year_label.clone();
    let title_el = match album_id {
        Some(aid) => div()
            .id(("artist_album_link", aid as u64))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .border_b(px(1.))
            .hover(|s| s.border_color(muted_fg))
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(NavigateToAlbumRequested { album_id: aid });
            }))
            .child(label)
            .into_any_element(),
        None => div()
            .font_weight(FontWeight::SEMIBOLD)
            .child(label)
            .into_any_element(),
    };
    let artist_el = group.artist.clone().map(|(artist_id, name)| {
        if group.credited.len() > 1 {
            return super::credit_links::credit_links(
                "grouped_album_artist",
                g_ix,
                &group.credited,
                muted_fg,
                cx,
            );
        }
        div()
            .id(("grouped_album_artist", g_ix))
            .cursor_pointer()
            .border_b(px(1.))
            .hover(|s| s.border_color(muted_fg))
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(NavigateToArtistRequested {
                    artist_id,
                    track_id: None,
                });
            }))
            .child(name)
            .into_any_element()
    });
    let has_artist = artist_el.is_some();
    let has_year = year.is_some();
    let trigger_hover = Colors::muted(cx);
    let menu_album = if view.show_full_albums {
        None
    } else {
        album_id.filter(|aid| view.partial_albums.contains(aid))
    };
    h_flex()
        .w_full()
        .h(px(ALBUM_HEADER_HEIGHT))
        .px_4()
        .gap_3()
        .items_center()
        .border_b(px(1.))
        .border_color(border)
        .child(cover_el)
        .child(
            v_flex()
                .flex_1()
                .overflow_hidden()
                .gap_1()
                .child(h_flex().text_lg().child(title_el))
                .when(has_artist || has_year, |el| {
                    el.child(
                        h_flex()
                            .gap_1()
                            .text_sm()
                            .text_color(muted_fg)
                            .when_some(artist_el, |el, artist| el.child(artist))
                            .when(has_artist && has_year, |el| el.child("·"))
                            .when_some(year, |el, year| el.child(year)),
                    )
                }),
        )
        .child(album_queue_trigger(
            g_ix,
            menu_album,
            muted_fg,
            trigger_hover,
            cx,
        ))
        .into_any_element()
}

fn album_queue_trigger(
    g_ix: usize,
    menu_album: Option<i64>,
    icon_color: Hsla,
    hover_bg: Hsla,
    cx: &mut Context<GroupedTracksView>,
) -> Stateful<Div> {
    let base = div()
        .id(("artist-album-queue", g_ix))
        .size(px(QUEUE_BTN_SIZE))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(
            svg()
                .path("icons/add-queue.svg")
                .size(px(QUEUE_ICON_SIZE))
                .text_color(icon_color),
        )
        .tooltip(|window, cx| Tooltip::new(tr().add_to_queue.clone()).build(window, cx));
    match menu_album {
        Some(aid) => base.on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
            this.album_menu = Some(AlbumMenu {
                album_id: aid,
                anchor: ev.position(),
            });
            cx.notify();
        })),
        None => base.on_click(cx.listener(move |this, _, _, cx| {
            let tracks = group_tracks(this, g_ix);
            append_tracks_to_queue(tracks, cx);
        })),
    }
}

fn album_menu_overlay(
    menu: &AlbumMenu,
    viewport: Size<Pixels>,
    popover_bg: Hsla,
    border: Hsla,
    foreground: Hsla,
    hover_bg: Hsla,
    cx: &mut Context<GroupedTracksView>,
) -> gpui::AnyElement {
    let album_id = menu.album_id;
    let backdrop = div()
        .absolute()
        .left(px(0.))
        .top(px(0.))
        .w(viewport.width)
        .h(viewport.height)
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.album_menu = None;
                cx.notify();
            }),
        );
    let content = v_flex()
        .min_w(px(ALBUM_MENU_WIDTH))
        .bg(popover_bg)
        .border_1()
        .border_color(border)
        .rounded(px(8.))
        .shadow_md()
        .p_1()
        .occlude()
        .child(
            queue_menu_row(
                "artist-album-queue-artist".into(),
                "icons/s1-artists.svg",
                tr().add_artist_tracks_to_queue.clone(),
                foreground,
                hover_bg,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.album_menu = None;
                let tracks = artist_tracks_for_album(this, album_id);
                append_tracks_to_queue(tracks, cx);
                cx.notify();
            })),
        )
        .child(
            queue_menu_row(
                "artist-album-queue-album".into(),
                "icons/s1-albums.svg",
                tr().add_album_to_queue.clone(),
                foreground,
                hover_bg,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.album_menu = None;
                append_album_to_queue(album_id, cx);
                cx.notify();
            })),
        );
    let anchor = point(menu.anchor.x, menu.anchor.y + px(8.));
    let menu_layer = deferred(
        anchored()
            .anchor(Anchor::TopRight)
            .snap_to_window_with_margin(px(8.))
            .position(anchor)
            .child(div().occlude().child(content)),
    )
    .with_priority(2);
    let backdrop_layer =
        deferred(anchored().position(point(px(0.), px(0.))).child(backdrop)).with_priority(1);
    div()
        .absolute()
        .left(px(0.))
        .top(px(0.))
        .size_full()
        .child(backdrop_layer)
        .child(menu_layer)
        .into_any_element()
}

fn group_tracks(view: &GroupedTracksView, g_ix: usize) -> Vec<Rc<music_library::Track>> {
    let Some(group) = view.groups.get(g_ix) else {
        return Vec::new();
    };
    group
        .global_indices
        .iter()
        .map(|&ix| view.tracks_all[ix].clone())
        .collect()
}

fn artist_tracks_for_album(
    view: &GroupedTracksView,
    album_id: i64,
) -> Vec<Rc<music_library::Track>> {
    view.tracks_all
        .iter()
        .filter(|t| t.album_id == Some(album_id))
        .cloned()
        .collect()
}

fn queue_menu_row(
    id: ElementId,
    icon: &'static str,
    label: SharedString,
    foreground: Hsla,
    hover_bg: Hsla,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .w_full()
        .gap_2()
        .px_2()
        .py_1p5()
        .rounded(px(4.))
        .cursor_pointer()
        .text_sm()
        .text_color(foreground)
        .hover(move |s| s.bg(hover_bg))
        .child(
            svg()
                .path(icon)
                .size(px(14.))
                .flex_shrink_0()
                .text_color(foreground),
        )
        .child(div().whitespace_nowrap().child(label))
}

struct ArtistTrackRowParams {
    border: gpui::Hsla,
    list_hover: gpui::Hsla,
    muted_fg: gpui::Hsla,
    foreground: gpui::Hsla,
    liked_enabled: bool,
    playlists_enabled: bool,
    tag_editor_enabled: bool,
    buttons: RowButtonColors,
}

fn artist_track_row(
    view: &mut GroupedTracksView,
    g_ix: usize,
    t_ix: usize,
    p: &ArtistTrackRowParams,
    cx: &mut Context<GroupedTracksView>,
) -> gpui::AnyElement {
    let group = &view.groups[g_ix];
    let track = &group.tracks[t_ix];
    let global_ix = group.global_indices[t_ix];
    let track_id = track.base.id;
    let is_current = Some(track_id) == view.current_track_id;
    let is_playing = view.is_playing;
    let has_credits = group.has_credits;
    let track_for_queue = view.tracks_all[global_ix].clone();

    let leading = if is_current {
        let icon = if is_playing {
            "icons/play.svg"
        } else {
            "icons/pause.svg"
        };
        div()
            .w_8()
            .flex()
            .items_center()
            .child(svg().path(icon).size(px(12.)).text_color(p.foreground))
    } else {
        div()
            .w_8()
            .text_color(p.muted_fg)
            .child(track.track_num_str.clone())
    };

    h_flex()
        .group(LIKE_ROW_GROUP)
        .w_full()
        .h(px(TRACK_ROW_HEIGHT))
        .pl_4()
        .pr_2()
        .gap_2()
        .items_center()
        .border_b(px(1.))
        .border_color(p.border)
        .when(is_current, |s| crate::track_list::current_row(s, cx))
        .hover(|s| s.bg(p.list_hover))
        .child(leading)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .when(has_credits, |d| d.min_w(rems(TITLE_MIN_WIDTH)))
                .overflow_hidden()
                .text_ellipsis()
                .when(is_current, |d| d.font_weight(FontWeight::SEMIBOLD))
                .child(track.base.title.clone()),
        )
        .when(has_credits, |el| {
            el.child(artist_column(track_id, &track.credit, p.muted_fg))
        })
        .when(p.tag_editor_enabled && track.base.local, |el| {
            el.child(crate::track_list::edit_tags_button(
                track_for_queue.clone(),
                &p.buttons,
            ))
        })
        .when(p.playlists_enabled, |el| {
            el.child(add_to_playlist_button(track_id, &p.buttons))
        })
        .when(p.liked_enabled, |el| {
            el.child(like_button(track_id, track.base.liked, &p.buttons))
        })
        .child(track_plays(cx, track.base.id))
        .child(track_duration(cx, track.base.duration.clone()))
        .child(add_to_queue_button(track_for_queue, 26., 16., &p.buttons))
        .id(ElementId::Integer(track_id as u64))
        .on_click(cx.listener(move |this, _, window, cx| {
            crate::track_list::play_replacing_queue(
                this.tracks_all.clone(),
                global_ix,
                crate::playback_queue::QueueSource::Unknown,
                window,
                cx,
            );
        }))
        .into_any_element()
}

fn page_header(
    view: &GroupedTracksView,
    muted_fg: Hsla,
    cx: &mut Context<GroupedTracksView>,
) -> gpui::AnyElement {
    if let (Some(card), Scope::Artist { id, .. }) = (&view.card, &view.scope) {
        let controls =
            artist_header_controls(h_flex().gap_1().items_center(), view, *id, muted_fg, cx);
        let members = member_line_element(view, muted_fg, cx);
        return card_header(
            card,
            view.header_name(),
            members,
            controls,
            muted_fg,
            Colors::secondary(cx),
        )
        .into_any_element();
    }
    let title = div()
        .flex_1()
        .min_w(px(0.))
        .overflow_hidden()
        .text_ellipsis()
        .text_xl()
        .font_weight(FontWeight::SEMIBOLD)
        .child(view.header_name());
    let row = h_flex()
        .w_full()
        .h(px(PAGE_HEADER_HEIGHT))
        .pl_4()
        .pr_6()
        .gap_3()
        .items_center()
        .child(title);
    match &view.scope {
        Scope::Artist { id, .. } => artist_header_controls(row, view, *id, muted_fg, cx),
        Scope::Genre { .. } | Scope::Label { .. } => row,
    }
    .into_any_element()
}

fn artist_header_controls(
    row: Div,
    view: &GroupedTracksView,
    artist_id: i64,
    muted_fg: Hsla,
    cx: &mut Context<GroupedTracksView>,
) -> Div {
    let target = crate::cache_fill::FillTarget::Artist(artist_id);
    let progress = cx.global::<Services>().cache_fill.read(cx).progress(target);
    let save_button = (view.missing_in_cache || progress.is_some()).then(|| {
        let view_handle = cx.entity().downgrade();
        crate::track_list::save_to_cache_button(
            gpui::ElementId::NamedInteger("save-artist-to-cache".into(), artist_id as u64),
            progress,
            32.,
            20.,
            cx,
            move |window, cx| {
                let Ok(tracks) = view_handle.read_with(cx, |view, _| {
                    view.tracks_all
                        .iter()
                        .map(|t| (**t).clone())
                        .collect::<Vec<_>>()
                }) else {
                    return;
                };
                crate::cache_fill::request(target, tracks, window, cx);
            },
        )
    });
    let musicbrainz = view.card.as_ref().and_then(|card| card.mbid.clone());
    row.when_some(save_button, |el, button| el.child(button))
        .when_some(musicbrainz, |el, mbid| {
            el.child(crate::track_list::musicbrainz_button(
                gpui::ElementId::NamedInteger("artist-musicbrainz".into(), artist_id as u64),
                format!("https://musicbrainz.org/artist/{mbid}"),
                32.,
                20.,
                cx,
            ))
        })
        .when(!view.partial_albums.is_empty(), |el| {
            let on = view.show_full_albums;
            let primary = Colors::primary(cx);
            let primary_fg = Colors::primary_foreground(cx);
            let accent = Colors::accent(cx);
            el.child(full_albums_icon(
                on, primary, primary_fg, muted_fg, accent, cx,
            ))
        })
}

fn toggle_full_albums(this: &mut GroupedTracksView, cx: &mut Context<GroupedTracksView>) {
    this.show_full_albums = !this.show_full_albums;
    this.rebuild_source(cx);
    cx.notify();
}

fn full_albums_tooltip(window: &mut Window, cx: &mut App) -> gpui::AnyView {
    Tooltip::element(|_, _| div().w(px(260.)).child(tr().full_albums_tooltip.clone()))
        .build(window, cx)
}

fn full_albums_icon(
    on: bool,
    primary: Hsla,
    primary_fg: Hsla,
    muted_fg: Hsla,
    accent: Hsla,
    cx: &mut Context<GroupedTracksView>,
) -> Stateful<Div> {
    let icon_color = if on { primary_fg } else { muted_fg };
    div()
        .id("artist-full-albums-icon")
        .size(px(QUEUE_BTN_SIZE))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .map(|el| {
            if on {
                el.bg(primary)
            } else {
                el.hover(move |s| s.bg(accent))
            }
        })
        .child(
            svg()
                .path("icons/s1-albums.svg")
                .size(px(QUEUE_ICON_SIZE))
                .text_color(icon_color),
        )
        .on_click(cx.listener(|this, _, _, cx| toggle_full_albums(this, cx)))
        .tooltip(full_albums_tooltip)
}

fn page_header_static(name: SharedString) -> gpui::Div {
    div().px_4().pt_3().pb_2().child(
        div()
            .text_xl()
            .font_weight(FontWeight::SEMIBOLD)
            .child(name),
    )
}

impl MeasuredGrid for GroupedTracksView {
    fn measured_width(&self) -> Pixels {
        self.measured_width
    }

    fn set_grid_width(&mut self, width: Pixels) {
        self.measured_width = width;
    }
}

struct TileStyle {
    width: f32,
    rem: f32,
    hover: gpui::Hsla,
    muted_fg: gpui::Hsla,
    fallback_bg: gpui::Hsla,
}

fn release_strip(
    view: &GroupedTracksView,
    g_ixs: &[usize],
    t: &TileStyle,
    cx: &mut Context<GroupedTracksView>,
) -> gpui::AnyElement {
    let cover_size = (t.width - 2. * cover_grid::TILE_PAD).max(1.);
    let (title_h, sub_h) = cover_grid::caption_heights(t.rem);
    let mut row = h_flex()
        .w_full()
        .px(px(cover_grid::GRID_PAD_X))
        .gap(px(cover_grid::TILE_GAP))
        .items_start();
    for &g_ix in g_ixs {
        let group = &view.groups[g_ix];
        let Some(album_id) = group.album_id else {
            continue;
        };
        let target = MenuTarget::Album(album_id);
        let year: SharedString = match (&group.artist, &group.year_label, &group.with) {
            // A label's page has no headings, so the caption names artist and year.
            (Some((_, artist)), Some(year), _) => format!("{artist} \u{00b7} {year}").into(),
            (Some((_, artist)), None, _) => artist.clone(),
            (None, Some(year), Some(with)) => format!("{year} \u{00b7} {with}").into(),
            (None, Some(only), None) | (None, None, Some(only)) => only.clone(),
            (None, None, None) => SharedString::default(),
        };
        row = row.child(
            v_flex()
                .id(("release_tile", album_id as u64))
                .w(px(t.width))
                .flex_shrink_0()
                .p(px(cover_grid::TILE_PAD))
                .gap(px(cover_grid::TILE_TEXT_GAP))
                .rounded(px(cover_grid::TILE_RADIUS + cover_grid::TILE_PAD))
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .child(cover_thumb(
                    group.cover.as_ref(),
                    cover_size,
                    cover_grid::TILE_RADIUS,
                    t.fallback_bg,
                    t.muted_fg,
                ))
                .child(
                    div()
                        .w_full()
                        .h(px(title_h))
                        .line_height(px(title_h))
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_sm()
                        .child(group.album_title.clone()),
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
                        .text_color(t.muted_fg)
                        .child(year),
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(NavigateToAlbumRequested { album_id });
                }))
                .context_menu(move |menu, _, cx| item_menu(menu, target, cx)),
        );
    }
    row.into_any_element()
}
