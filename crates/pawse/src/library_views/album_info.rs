use std::collections::HashMap;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, EventEmitter, InteractiveElement, IntoElement, ParentElement, Pixels, Render,
    RenderImage, SharedString, Size, StatefulInteractiveElement, Styled, StyledText, Window,
    canvas, div, px,
};
use gpui_component::{h_flex, menu::ContextMenuExt, tooltip::Tooltip, v_flex};

use crate::theme_colors::Colors;
use ui_components::cover_thumb::cover_tile;

use crate::cache_fill::FillTarget;
use crate::now_playing::{NavigateToArtistRequested, NavigateToLabelRequested};
use crate::services::Services;
use crate::settings_store::SettingsStore;
use crate::similar_tracks::genres;
use crate::track_list::{
    add_album_to_queue_button, move_to_local_button, play_album_button, play_album_next_button,
    save_to_cache_button,
};

const COVER_SIZE: f32 = 150.;
const TEXT_MIN_WIDTH: f32 = 180.;
const TITLE_LINES: usize = 3;
const ABOUT_LINES: usize = 4;

pub struct HeightChanged;

pub struct AlbumInfo {
    album_id: i64,
    title: SharedString,
    artist_name: SharedString,
    /// Every album artist when there are several; `artist_name` stays the first, the lookup key.
    artists: Vec<(i64, SharedString)>,
    artist_id: Option<i64>,
    year: Option<i32>,
    /// The record label, when the tracks carry one.
    label: SharedString,
    /// The MusicBrainz release the tracks are tagged with.
    release_id: Option<String>,
    cover: Option<Arc<RenderImage>>,
    genres_inline: SharedString,
    genres_tooltip: Option<SharedString>,
    tag_genres: Vec<String>,
    heard_inline: SharedString,
    sound_shown: bool,
    missing_in_cache: bool,
    has_local_files: bool,
    has_remote: bool,
    tracks: std::rc::Rc<Vec<music_library::Track>>,
    export_meta: std::rc::Rc<crate::album_export::AlbumMeta>,
    fills_seen: u64,
    about: Option<artist_info::Bio>,
    size: Size<Pixels>,
    title_truncated: bool,
    _fill_subscription: gpui::Subscription,
    _export_subscription: gpui::Subscription,
    _catalog_subscription: gpui::Subscription,
    _settings_observer: gpui::Subscription,
}

/// A text looked for and not found is looked for again after this long.
const ABOUT_RETRY_SECS: i64 = 7 * 24 * 3600;

impl AlbumInfo {
    /// What the library kept about the album; if nothing, ask the servers and Wikipedia once.
    fn load_about(&mut self, cx: &mut Context<Self>) {
        if self.album_id == music_library::NO_METADATA_ALBUM_ID {
            return;
        }
        let library = cx.global::<Services>().library.clone();
        let (artist, title) = (self.artist_name.to_string(), self.title.to_string());
        let stored = library.album_info(&artist, &title);
        self.about = stored
            .as_ref()
            .and_then(|row| row.bio.as_deref())
            .and_then(|json| serde_json::from_str(json).ok());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let due =
            stored.is_none_or(|row| row.bio.is_none() && now - row.fetched_at > ABOUT_RETRY_SECS);
        if !due || !cx.global::<SettingsStore>().artist_info_from_internet() {
            return;
        }
        let sources = crate::about::Sources::gather(cx);
        let mbid = library
            .artist_info(&artist)
            .and_then(|row| row.facts)
            .and_then(|json| serde_json::from_str::<artist_info::ArtistFacts>(&json).ok())
            .map(|facts| facts.mbid)
            .filter(|mbid| !mbid.is_empty());
        cx.spawn(async move |this, cx| {
            let (key_artist, key_title) = (artist.clone(), title.clone());
            let found = net_runtime::unblock(move || {
                if let Some(bio) = sources.album(&artist, &title) {
                    return Ok(Some(bio));
                }
                match mbid {
                    Some(mbid) => {
                        artist_info::Lookup::new().album_bio(&mbid, &title, &sources.lang)
                    }
                    None => Ok(None),
                }
            })
            .await;
            let bio = match found {
                Ok(bio) => bio,
                Err(e) => {
                    log::debug!("album info: {key_title}: {e}");
                    return;
                }
            };
            library.save_album_info(
                &key_artist,
                &key_title,
                &music_library::AlbumInfoRow {
                    bio: bio.as_ref().and_then(|bio| serde_json::to_string(bio).ok()),
                    fetched_at: now,
                },
            );
            let _ = this.update(cx, |this, cx| {
                this.about = bio;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn new(album: &music_library::AlbumSummary, cx: &mut Context<Self>) -> Self {
        let (cache, library, fill) = {
            let services = cx.global::<Services>();
            (
                services.cover_art_cache.clone(),
                services.library.clone(),
                services.cache_fill.clone(),
            )
        };
        let export = cx.global::<Services>().album_export.clone();
        let export_subscription = cx.observe(&export, |_, _, cx| cx.notify());
        let library_event_bus = cx.global::<Services>().library_event_bus.clone();
        let catalog_subscription = cx.subscribe(
            &library_event_bus,
            |this, _, event: &crate::library_service::LibraryEvent, cx| match event {
                crate::library_service::LibraryEvent::CatalogChanged => {
                    this.reload_tracks(cx);
                    this.reload_genres(cx);
                }
                crate::library_service::LibraryEvent::SoundGenresChanged if this.sound_shown => {
                    this.reload_heard(cx);
                    this.load_about(cx);
                }
                _ => {}
            },
        );
        let settings_observer = cx.observe_global::<SettingsStore>(|this, cx| {
            if genres::shown(cx) != this.sound_shown {
                this.reload_heard(cx);
            }
        });
        let fills_seen = fill.read(cx).revision();
        let fill_subscription = cx.observe(&fill, |this, fill, cx| {
            let finished = fill.read(cx).revision();
            if finished != this.fills_seen {
                this.fills_seen = finished;
                this.missing_in_cache = crate::cache_fill::has_missing(
                    this.tracks.iter(),
                    &cx.global::<Services>().remote_media,
                );
            }
            cx.notify();
        });
        let cover = cache
            .borrow_mut()
            .get_large(album.cover_art_id, &library, cx);
        let all_genres = library.album_genres(album.id);
        let (genres_inline, genres_tooltip) = tag_display(&all_genres);
        let tracks = library.tracks_for_album(album.id);
        let has_local_files = tracks.iter().any(|t| t.local_file().is_some());
        let missing_in_cache =
            crate::cache_fill::has_missing(&tracks, &cx.global::<Services>().remote_media);
        let has_remote = crate::album_export::has_remote(&tracks);
        let export_meta = crate::album_export::AlbumMeta {
            id: album.id,
            title: album.title.clone(),
            artist: album.artist_name.clone(),
            year: album.year,
            genre: all_genres.first().cloned(),
            cover_art_id: album.cover_art_id,
        };
        let mut this = Self {
            album_id: album.id,
            title: album.title.clone().into(),
            artist_name: album.artist_name.clone().into(),
            artists: album
                .credited()
                .into_iter()
                .map(|(id, name)| (id, name.into()))
                .collect(),
            artist_id: album.artist_id,
            year: album.year,
            label: album.label.clone().into(),
            release_id: library.album_release_id(album.id),
            cover,
            genres_inline,
            genres_tooltip,
            tag_genres: all_genres,
            heard_inline: SharedString::default(),
            sound_shown: false,
            missing_in_cache,
            has_local_files,
            has_remote,
            tracks: std::rc::Rc::new(tracks),
            export_meta: std::rc::Rc::new(export_meta),
            fills_seen,
            about: None,
            size: Size::default(),
            title_truncated: false,
            _fill_subscription: fill_subscription,
            _export_subscription: export_subscription,
            _catalog_subscription: catalog_subscription,
            _settings_observer: settings_observer,
        };
        this.reload_heard(cx);
        this
    }
}

impl AlbumInfo {
    pub fn height(&self) -> Pixels {
        self.size.height.max(px(COVER_SIZE))
    }

    fn reload_genres(&mut self, cx: &mut Context<Self>) {
        self.tag_genres = cx.global::<Services>().library.album_genres(self.album_id);
        (self.genres_inline, self.genres_tooltip) = tag_display(&self.tag_genres);
        self.reload_heard(cx);
    }

    fn reload_heard(&mut self, cx: &mut Context<Self>) {
        self.sound_shown = genres::shown(cx);
        self.heard_inline = if self.sound_shown {
            let repo = cx.global::<Services>().library.repo();
            let tags = HashMap::from([(self.album_id, self.tag_genres.clone())]);
            genres::albums(repo.as_ref(), &tags, Some(self.album_id))
                .remove(&self.album_id)
                .unwrap_or_default()
                .join(", ")
                .into()
        } else {
            SharedString::default()
        };
        cx.notify();
    }

    fn reload_tracks(&mut self, cx: &mut Context<Self>) {
        let services = cx.global::<Services>();
        let tracks = services.library.tracks_for_album(self.album_id);
        self.has_local_files = tracks.iter().any(|t| t.local_file().is_some());
        self.has_remote = crate::album_export::has_remote(&tracks);
        self.missing_in_cache = crate::cache_fill::has_missing(&tracks, &services.remote_media);
        self.tracks = std::rc::Rc::new(tracks);
        cx.notify();
    }
}

fn tag_display(genres: &[String]) -> (SharedString, Option<SharedString>) {
    let shown = genres
        .iter()
        .take(3)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if genres.len() > 3 {
        (format!("{shown} …").into(), Some(genres.join(" · ").into()))
    } else {
        (shown.into(), None)
    }
}

impl EventEmitter<NavigateToArtistRequested> for AlbumInfo {}
impl EventEmitter<NavigateToLabelRequested> for AlbumInfo {}
impl EventEmitter<HeightChanged> for AlbumInfo {}

impl Render for AlbumInfo {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted_fg = Colors::muted_foreground(cx);
        let album_id = self.album_id;
        let target = FillTarget::Album(album_id);
        let progress = cx.global::<Services>().cache_fill.read(cx).progress(target);
        let (exporting, exported) = {
            let export = cx.global::<Services>().album_export.read(cx);
            (export.progress(album_id), export.is_done(album_id))
        };
        let has_folders = !cx
            .global::<crate::settings_store::SettingsStore>()
            .music_folders()
            .is_empty();
        let credit_links = (self.artists.len() > 1).then(|| {
            super::credit_links::credit_links("al_artist", 0, &self.artists, muted_fg, cx)
        });
        let export_button = ((self.has_remote && has_folders && !exported) || exporting.is_some())
            .then(|| {
                let meta = self.export_meta.clone();
                let tracks = self.tracks.clone();
                move_to_local_button(
                    gpui::ElementId::NamedInteger("move-album-to-local".into(), album_id as u64),
                    exporting,
                    42.,
                    22.,
                    cx,
                    move |window, cx| {
                        crate::album_export::request(
                            (*meta).clone(),
                            (*tracks).clone(),
                            window,
                            cx,
                        );
                    },
                )
            });
        let save_button = ((self.missing_in_cache && !exported) || progress.is_some()).then(|| {
            save_to_cache_button(
                gpui::ElementId::NamedInteger("save-album-to-cache".into(), album_id as u64),
                progress,
                42.,
                22.,
                cx,
                move |window, cx| {
                    let tracks = cx.global::<Services>().library.tracks_for_album(album_id);
                    crate::cache_fill::request(target, tracks, window, cx);
                },
            )
        });
        let artist_id = self.artist_id;
        let title: SharedString = if self.album_id == music_library::NO_METADATA_ALBUM_ID {
            crate::localization::tr().no_metadata.clone()
        } else {
            self.title.clone()
        };
        let about_title = title.clone();
        let title_text = StyledText::new(title.clone());
        let probe = {
            let entity = cx.entity();
            let title_layout = title_text.layout().clone();
            let title = title.clone();
            canvas(
                move |bounds, window, cx| {
                    if entity.read(cx).size == bounds.size {
                        return;
                    }
                    let truncated = title_layout.text() != title.as_ref();
                    entity.update(cx, |this, _| {
                        this.size = bounds.size;
                        this.title_truncated = truncated;
                    });
                    window.on_next_frame(move |_, cx| {
                        entity.update(cx, |_, cx| {
                            cx.emit(HeightChanged);
                            cx.notify();
                        });
                    });
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
        };

        let text = v_flex()
            .flex_grow(1.)
            .flex_basis(px(TEXT_MIN_WIDTH))
            .overflow_hidden()
            .gap_1()
            .pt_1()
            .child(
                div()
                    .id("album_title")
                    .text_lg()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .line_clamp(TITLE_LINES)
                    .text_ellipsis()
                    .when(self.title_truncated, |el| {
                        el.tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
                    })
                    .child(title_text),
            )
            .child(if let Some(links) = credit_links {
                links
            } else if let Some(aid) = artist_id {
                h_flex()
                    .child(
                        div()
                            .id(("al_artist", aid as u64))
                            .text_sm()
                            .text_color(muted_fg)
                            .cursor_pointer()
                            .border_b(px(1.))
                            .hover(|s| s.border_color(muted_fg))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(NavigateToArtistRequested {
                                    artist_id: aid,
                                    track_id: None,
                                });
                            }))
                            .child(self.artist_name.clone()),
                    )
                    .into_any_element()
            } else {
                div()
                    .text_sm()
                    .text_color(muted_fg)
                    .child(self.artist_name.clone())
                    .into_any_element()
            })
            .child(if let Some(year) = self.year {
                div().text_sm().text_color(muted_fg).child(year.to_string())
            } else {
                div()
            })
            .when(!self.label.is_empty(), |column| {
                let name = self.label.to_string();
                column.child(
                    h_flex().child(
                        div()
                            .id(("album_label", album_id as u64))
                            .text_sm()
                            .text_color(muted_fg)
                            .cursor_pointer()
                            .border_b(px(1.))
                            .hover(|s| s.border_color(muted_fg))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(NavigateToLabelRequested { name: name.clone() });
                            }))
                            .child(self.label.clone()),
                    ),
                )
            })
            .child(if self.genres_inline.is_empty() {
                div().into_any_element()
            } else if let Some(tooltip) = self.genres_tooltip.clone() {
                div()
                    .id(("album_genres", album_id as u64))
                    .text_sm()
                    .text_color(muted_fg)
                    .child(self.genres_inline.clone())
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .into_any_element()
            } else {
                div()
                    .text_sm()
                    .text_color(muted_fg)
                    .child(self.genres_inline.clone())
                    .into_any_element()
            })
            .when_some(self.about.clone(), |column, bio| {
                let text = bio.text.clone();
                column.child(
                    div()
                        .id(("album_about", album_id as u64))
                        .text_sm()
                        .text_color(muted_fg)
                        .cursor_pointer()
                        .line_clamp(ABOUT_LINES)
                        .on_click(move |_, window, cx| {
                            crate::about::open_bio(about_title.clone(), bio.clone(), window, cx)
                        })
                        .child(text),
                )
            })
            .when(!self.heard_inline.is_empty(), |row| {
                row.child(
                    div()
                        .text_sm()
                        .text_color(genres::dimmed(cx))
                        .child(self.heard_inline.clone()),
                )
            });

        h_flex()
            .w_full()
            .px_4()
            .gap_4()
            .items_start()
            .child(
                h_flex()
                    .flex_1()
                    .flex_wrap()
                    .gap_4()
                    .items_start()
                    .child(probe)
                    .child(
                        div()
                            .id(("album_cover", album_id as u64))
                            .when(self.cover.is_some(), |d| d.cursor_pointer())
                            .on_click(move |_, window, cx| {
                                crate::cover_actions::expand_album_cover(album_id, window, cx);
                            })
                            .context_menu(move |menu, _, _| {
                                crate::cover_actions::cover_items(
                                    menu,
                                    crate::cover_actions::CoverSource::Album(album_id),
                                    true,
                                )
                            })
                            .child(cover_tile(
                                self.cover.as_ref(),
                                COVER_SIZE,
                                6.,
                                Colors::secondary(cx),
                                muted_fg,
                            )),
                    )
                    .child(text),
            )
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .when(
                        self.has_local_files
                            && cx
                                .global::<crate::settings_store::SettingsStore>()
                                .tag_editor_enabled(),
                        |el| {
                            el.child(crate::track_list::edit_album_tags_button(
                                album_id, 42., 22., cx,
                            ))
                        },
                    )
                    .when_some(save_button, |el, button| el.child(button))
                    .when_some(export_button, |el, button| el.child(button))
                    .when_some(self.release_id.clone(), |el, release| {
                        el.child(crate::track_list::musicbrainz_button(
                            gpui::ElementId::NamedInteger(
                                "album-musicbrainz".into(),
                                album_id as u64,
                            ),
                            format!("https://musicbrainz.org/release/{release}"),
                            42.,
                            22.,
                            cx,
                        ))
                    })
                    .child(play_album_button(album_id, 42., 26., cx))
                    .child(play_album_next_button(album_id, 42., 26., cx))
                    .child(add_album_to_queue_button(album_id, 42., 26., cx)),
            )
    }
}
