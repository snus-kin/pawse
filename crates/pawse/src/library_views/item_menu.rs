//! The right-click menu of an album or an artist.

use std::rc::Rc;

use gpui::{
    App, ElementId, EventEmitter, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div, px, svg,
};
use gpui_component::h_flex;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use music_library::Track;

use crate::cover_actions::{CoverSource, cover_items};
use crate::localization::tr;
use crate::now_playing::NavigateToArtistRequested;
use crate::services::Services;
use crate::settings_store::SettingsStore;
use crate::theme_colors::Colors;
use crate::track_list::{append_tracks_to_queue, play_all, play_all_from, play_tracks_next};

#[derive(Clone, Copy)]
pub enum MenuTarget {
    Album(i64),
    /// An album whose Play picks up at the track last played, for "continue listening".
    ResumeAlbum(i64),
    Artist(i64),
}

impl MenuTarget {
    /// Read when an item is picked, not when the row is drawn.
    fn tracks(self, cx: &App) -> Vec<Rc<Track>> {
        let library = &cx.global::<Services>().library;
        let tracks = match self {
            MenuTarget::Album(id) | MenuTarget::ResumeAlbum(id) => library.tracks_for_album(id),
            MenuTarget::Artist(id) => {
                library.tracks_by_artist(id, cx.global::<SettingsStore>().artists_grouping())
            }
        };
        tracks.into_iter().map(Rc::new).collect()
    }
}

/// Where in the album `tracks` the latest play was, or the start when nothing was played.
fn resume_index(tracks: &[Rc<Track>], album_id: i64, cx: &App) -> usize {
    let repo = cx.global::<Services>().library.repo();
    let played = repo.track_activity().unwrap_or_default();
    let latest = played
        .iter()
        .filter(|a| a.album_id == Some(album_id) && a.last_played > 0)
        .max_by_key(|a| a.last_played);
    latest
        .and_then(|a| tracks.iter().position(|t| t.id == a.track_id))
        .unwrap_or(0)
}

impl MenuTarget {
    fn key(self) -> (&'static str, u64) {
        match self {
            MenuTarget::Album(id) => ("album", id as u64),
            MenuTarget::ResumeAlbum(id) => ("resume", id as u64),
            MenuTarget::Artist(id) => ("artist", id as u64),
        }
    }
}

/// The parent of [`item_actions`] names this group, so the buttons show while it is hovered.
pub const ACTIONS_GROUP: &str = "item-actions";

const ACTION_SIZE: f32 = 26.;

fn action_button(
    id: ElementId,
    icon: &'static str,
    tip: SharedString,
    cx: &App,
    run: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (bg, fg, hover) = (
        Colors::background(cx).opacity(0.85),
        Colors::foreground(cx),
        Colors::accent(cx),
    );
    div()
        .id(id)
        .size(px(ACTION_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(bg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            run(window, cx);
        })
        .child(svg().path(icon).size(px(14.)).text_color(fg))
}

/// Play, play next and queue buttons, hidden until the row or tile around them is hovered.
pub fn item_actions(target: MenuTarget, cx: &App) -> impl IntoElement {
    let (kind, key) = target.key();
    let id = |name: &'static str| ElementId::NamedInteger(format!("{kind}-{name}").into(), key);
    h_flex()
        .gap_1()
        .flex_shrink_0()
        // hidden, not transparent: a transparent button still takes the click that was
        // meant for the album or artist under it
        .invisible()
        .group_hover(ACTIONS_GROUP, |s| s.visible())
        .child(action_button(
            id("play"),
            "icons/play.svg",
            tr().play.clone(),
            cx,
            move |window, cx| play_all(target.tracks(cx), window, cx),
        ))
        .child(action_button(
            id("play-next"),
            "icons/next.svg",
            tr().play_next.clone(),
            cx,
            move |_, cx| play_tracks_next(target.tracks(cx), cx),
        ))
        .child(action_button(
            id("queue"),
            "icons/add-queue.svg",
            tr().add_to_queue.clone(),
            cx,
            move |_, cx| append_tracks_to_queue(target.tracks(cx), cx),
        ))
}

pub fn item_menu(menu: PopupMenu, target: MenuTarget, cx: &App) -> PopupMenu {
    let menu = menu
        .item(
            PopupMenuItem::new(tr().play.clone()).on_click(move |_, window, cx| {
                let tracks = target.tracks(cx);
                match target {
                    MenuTarget::ResumeAlbum(id) => {
                        let from = resume_index(&tracks, id, cx);
                        play_all_from(tracks, from, window, cx)
                    }
                    _ => play_all(tracks, window, cx),
                }
            }),
        )
        .item(
            PopupMenuItem::new(tr().play_next.clone())
                .on_click(move |_, _, cx| play_tracks_next(target.tracks(cx), cx)),
        )
        .item(
            PopupMenuItem::new(tr().add_to_queue.clone())
                .on_click(move |_, _, cx| append_tracks_to_queue(target.tracks(cx), cx)),
        );
    match target {
        MenuTarget::Album(id) | MenuTarget::ResumeAlbum(id) => server_rescan_item(
            cover_items(menu.separator(), CoverSource::Album(id), true),
            cx,
        ),
        MenuTarget::Artist(id) => server_rescan_item(artist_name_items(menu, id, cx), cx),
    }
}

/// The right-click menu of one track: play it, queue it, or jump to any of its artists.
pub fn track_menu<V: EventEmitter<NavigateToArtistRequested> + 'static>(
    menu: PopupMenu,
    track: Rc<Track>,
    play: impl Fn(&mut Window, &mut App) + Clone + 'static,
    view: WeakEntity<V>,
    cx: &App,
) -> PopupMenu {
    let track_id = track.id;
    let mut menu = menu
        .item(PopupMenuItem::new(tr().play.clone()).on_click(move |_, window, cx| play(window, cx)))
        .item({
            let track = track.clone();
            PopupMenuItem::new(tr().play_next.clone())
                .on_click(move |_, _, cx| play_tracks_next(vec![track.clone()], cx))
        })
        .item(
            PopupMenuItem::new(tr().add_to_queue.clone())
                .on_click(move |_, _, cx| append_tracks_to_queue(vec![track.clone()], cx)),
        );
    let artists = cx
        .global::<Services>()
        .library
        .track_artists_with_ids(track_id);
    if !artists.is_empty() {
        menu = menu.separator();
    }
    for (artist_id, name) in artists {
        let view = view.clone();
        menu = menu.item(
            PopupMenuItem::new(tr().go_to_artist(&name)).on_click(move |_, _, cx| {
                view.update(cx, |_, cx| {
                    cx.emit(NavigateToArtistRequested {
                        artist_id,
                        track_id: Some(track_id),
                    });
                })
                .ok();
            }),
        );
    }
    menu
}

/// The artist picked first in a "merge", waiting for the artist to merge it into.
struct PendingMerge(Option<(i64, String)>);

impl gpui::Global for PendingMerge {}

/// Fix how artist names are read: split a combined credit, keep one together, or merge
/// two spellings. Kept across rescans.
fn artist_name_items(menu: PopupMenu, id: i64, cx: &App) -> PopupMenu {
    use music_library::ArtistOverride;
    let library = cx.global::<Services>().library.clone();
    let Some(name) = library.artist_display_name(id) else {
        return menu;
    };
    let mut menu = menu.separator();
    if music_library::album_artists::split_credit(&name).len() > 1 {
        let (library, name) = (library.clone(), name.clone());
        menu = menu.item(
            PopupMenuItem::new(tr().artist_split.clone()).on_click(move |_, _, _| {
                library.set_artist_override(&name, ArtistOverride::Split);
            }),
        );
    }
    match library.artist_override(&name) {
        Some(ArtistOverride::Whole) => {
            let (library, name) = (library.clone(), name.clone());
            menu = menu.item(
                PopupMenuItem::new(tr().artist_allow_split.clone())
                    .on_click(move |_, _, _| library.clear_artist_override(&name)),
            );
        }
        Some(ArtistOverride::Split) => {
            let (library, name) = (library.clone(), name.clone());
            menu = menu.item(
                PopupMenuItem::new(tr().artist_undo_split.clone())
                    .on_click(move |_, _, _| library.clear_artist_override(&name)),
            );
        }
        _ => {}
    }
    for source in library.merged_into(&name) {
        let library = library.clone();
        menu = menu.item(
            PopupMenuItem::new(tr().artist_undo_merge(&source))
                .on_click(move |_, _, _| library.clear_artist_override(&source)),
        );
    }
    for credit in library.artist_split_credits(id) {
        let library = library.clone();
        let item = match library.artist_override(&credit) {
            Some(ArtistOverride::Split) => PopupMenuItem::new(tr().artist_undo_split_of(&credit))
                .on_click(move |_, _, _| library.clear_artist_override(&credit)),
            _ => PopupMenuItem::new(tr().artist_keep_whole(&credit)).on_click(move |_, _, _| {
                library.set_artist_override(&credit, ArtistOverride::Whole)
            }),
        };
        menu = menu.item(item);
    }
    let pending = cx.try_global::<PendingMerge>().and_then(|p| p.0.clone());
    match pending {
        Some((from, from_name)) if from != id => {
            let library = library.clone();
            let into = name.clone();
            let label = tr().artist_merge_into(&from_name, &name);
            menu = menu
                .item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                    library.set_artist_override(&from_name, ArtistOverride::Merge(into.clone()));
                    cx.set_global(PendingMerge(None));
                }))
                .item(
                    PopupMenuItem::new(tr().artist_merge_cancel.clone())
                        .on_click(|_, _, cx| cx.set_global(PendingMerge(None))),
                );
        }
        Some(_) => {
            menu = menu.item(
                PopupMenuItem::new(tr().artist_merge_cancel.clone())
                    .on_click(|_, _, cx| cx.set_global(PendingMerge(None))),
            );
        }
        None => {
            menu = menu.item(
                PopupMenuItem::new(tr().artist_merge_start.clone()).on_click(move |_, _, cx| {
                    cx.set_global(PendingMerge(Some((id, name.clone()))))
                }),
            );
        }
    }
    menu
}

/// "Ask server to rescan", for each Subsonic server. The API has no way to scan one
/// folder, so it is the whole library; Navidrome only reads what changed since its last scan.
fn server_rescan_item(menu: PopupMenu, cx: &App) -> PopupMenu {
    let servers: Vec<_> = cx
        .global::<SettingsStore>()
        .subsonic_servers()
        .iter()
        .map(crate::remote_settings::subsonic_remote)
        .collect();
    if servers.is_empty() {
        return menu;
    }
    menu.separator()
        .item(
            PopupMenuItem::new(tr().server_rescan.clone()).on_click(move |_, _, cx| {
                for server in servers.clone() {
                    crate::remote_settings::run_server_scan(server, false, cx);
                }
            }),
        )
}
