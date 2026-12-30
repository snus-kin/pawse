//! The right-click menu of an album or an artist.

use std::rc::Rc;

use gpui::App;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use music_library::Track;

use crate::localization::tr;
use crate::services::Services;
use crate::settings_store::SettingsStore;
use crate::track_list::{append_tracks_to_queue, play_all, play_tracks_next};

#[derive(Clone, Copy)]
pub enum MenuTarget {
    Album(i64),
    Artist(i64),
}

impl MenuTarget {
    /// Read when an item is picked, not when the row is drawn.
    fn tracks(self, cx: &App) -> Vec<Rc<Track>> {
        let library = &cx.global::<Services>().library;
        let tracks = match self {
            MenuTarget::Album(id) => library.tracks_for_album(id),
            MenuTarget::Artist(id) => {
                library.tracks_by_artist(id, cx.global::<SettingsStore>().artists_grouping())
            }
        };
        tracks.into_iter().map(Rc::new).collect()
    }
}

pub fn item_menu(menu: PopupMenu, target: MenuTarget) -> PopupMenu {
    menu.item(
        PopupMenuItem::new(tr().play.clone())
            .on_click(move |_, window, cx| play_all(target.tracks(cx), window, cx)),
    )
    .item(
        PopupMenuItem::new(tr().play_next.clone())
            .on_click(move |_, _, cx| play_tracks_next(target.tracks(cx), cx)),
    )
    .item(
        PopupMenuItem::new(tr().add_to_queue.clone())
            .on_click(move |_, _, cx| append_tracks_to_queue(target.tracks(cx), cx)),
    )
}
