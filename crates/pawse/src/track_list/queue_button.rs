use std::rc::Rc;

use gpui::{
    App, ElementId, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::{
    WindowExt,
    button::{Button, ButtonVariants},
    dialog::{Cancel, Confirm, DialogFooter},
    tooltip::Tooltip,
};
use music_library::Track;

use crate::theme_colors::Colors;

use super::{RowButtonColors, row_icon_button};
use crate::localization::tr;
use crate::playback_queue::QueueSource;
use crate::services::Services;
use crate::settings_store::SettingsStore;

pub fn append_tracks_to_queue(tracks: Vec<Rc<Track>>, cx: &mut App) {
    if tracks.is_empty() {
        return;
    }
    let dedup = cx.global::<SettingsStore>().queue_deduplication();
    cx.global::<Services>()
        .playback_queue
        .borrow_mut()
        .append_tracks(tracks, dedup);
    crate::services::queue_mutated(cx);
}

/// Puts `tracks` straight after the current one.
pub fn play_tracks_next(tracks: Vec<Rc<Track>>, cx: &mut App) {
    if tracks.is_empty() {
        return;
    }
    let dedup = cx.global::<SettingsStore>().queue_deduplication();
    cx.global::<Services>()
        .playback_queue
        .borrow_mut()
        .insert_next(tracks, dedup);
    crate::services::queue_mutated(cx);
}

pub fn replace_queue_and_play(
    tracks: Vec<Rc<Track>>,
    index: usize,
    source: QueueSource,
    cx: &mut App,
) {
    let services = cx.global::<Services>();
    let track = services
        .playback_queue
        .borrow_mut()
        .set_tracks_and_play_at(tracks, index, source)
        .cloned();
    if let Some(track) = track {
        services.play_track(&track);
        crate::services::save_playback(cx);
    }
}

pub fn play_replacing_queue(
    tracks: Vec<Rc<Track>>,
    index: usize,
    source: QueueSource,
    window: &mut Window,
    cx: &mut App,
) {
    let add = tracks.get(index).cloned().into_iter().collect();
    replace_or_add(tracks, index, source, add, window, cx);
}

/// Plays a whole album or artist. A queue built by hand is only replaced after
/// asking, and "Add to queue" then adds all of the tracks.
pub fn play_all(tracks: Vec<Rc<Track>>, window: &mut Window, cx: &mut App) {
    let Some(first) = tracks.iter().position(|track| track.available) else {
        return;
    };
    let add = tracks.clone();
    replace_or_add(tracks, first, QueueSource::Unknown, add, window, cx);
}

/// Plays an album from `from` on, as for resuming it: what is before stays in the queue.
pub fn play_all_from(tracks: Vec<Rc<Track>>, from: usize, window: &mut Window, cx: &mut App) {
    let Some(start) = tracks
        .iter()
        .enumerate()
        .skip(from)
        .find_map(|(ix, track)| track.available.then_some(ix))
    else {
        return play_all(tracks, window, cx);
    };
    let add = tracks[start..].to_vec();
    replace_or_add(tracks, start, QueueSource::Unknown, add, window, cx);
}

fn replace_or_add(
    tracks: Vec<Rc<Track>>,
    index: usize,
    source: QueueSource,
    add: Vec<Rc<Track>>,
    window: &mut Window,
    cx: &mut App,
) {
    if tracks.get(index).is_some_and(|track| !track.available) {
        return;
    }
    if !cx.global::<Services>().playback_queue.borrow().is_custom() {
        replace_queue_and_play(tracks, index, source, cx);
        return;
    }
    let tracks = Rc::new(tracks);
    window.open_dialog(cx, move |dialog, _, _| {
        let tracks = tracks.clone();
        let add = add.clone();
        dialog
            .overlay_closable(false)
            .close_button(false)
            .w(px(640.))
            .title(tr().replace_queue_confirm_title.clone())
            .child(div().child(tr().replace_queue_confirm_message.clone()))
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("dialog-add-to-queue")
                            .label(tr().add_to_queue.clone())
                            .on_click(move |_, window, cx| {
                                append_tracks_to_queue(add.clone(), cx);
                                window.close_dialog(cx);
                            }),
                    )
                    .child(
                        Button::new("cancel")
                            .label(tr().cancel.clone())
                            .on_click(|_, window, cx| window.dispatch_action(Box::new(Cancel), cx)),
                    )
                    .child(
                        Button::new("ok")
                            .label(tr().replace_queue.clone())
                            .primary()
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(Confirm { secondary: false }), cx)
                            }),
                    ),
            )
            .on_ok(move |_, _, cx| {
                replace_queue_and_play((*tracks).clone(), index, source, cx);
                true
            })
    });
}

pub fn add_to_queue_button(
    track: Rc<Track>,
    button_size: f32,
    icon_size: f32,
    colors: &RowButtonColors,
) -> impl IntoElement {
    row_icon_button(
        ElementId::NamedInteger("add-to-queue".into(), track.id as u64),
        button_size,
        "icons/add-queue.svg",
        icon_size,
        colors.icon,
        colors.icon_hover,
        true,
    )
    .tooltip(|window, cx| Tooltip::new(tr().add_to_queue.clone()).build(window, cx))
    .on_click(move |_, _, cx| {
        cx.stop_propagation();
        append_tracks_to_queue(vec![track.clone()], cx);
    })
}

pub fn add_album_to_queue_button(
    album_id: i64,
    button_size: f32,
    icon_size: f32,
    cx: &App,
) -> impl IntoElement {
    row_icon_button(
        ElementId::NamedInteger("add-album-to-queue".into(), album_id as u64),
        button_size,
        "icons/add-queue.svg",
        icon_size,
        Colors::muted_foreground(cx),
        Colors::muted(cx),
        false,
    )
    .tooltip(|window, cx| Tooltip::new(tr().add_album_to_queue.clone()).build(window, cx))
    .on_click(move |_, _, cx| {
        cx.stop_propagation();
        append_album_to_queue(album_id, cx);
    })
}

pub fn play_album_button(
    album_id: i64,
    button_size: f32,
    icon_size: f32,
    cx: &App,
) -> impl IntoElement {
    row_icon_button(
        ElementId::NamedInteger("play-album".into(), album_id as u64),
        button_size,
        "icons/play.svg",
        icon_size,
        Colors::muted_foreground(cx),
        Colors::muted(cx),
        false,
    )
    .tooltip(|window, cx| Tooltip::new(tr().play.clone()).build(window, cx))
    .on_click(move |_, window, cx| {
        cx.stop_propagation();
        let tracks = cx.global::<Services>().library.tracks_for_album(album_id);
        play_all(tracks.into_iter().map(Rc::new).collect(), window, cx);
    })
}

pub fn play_album_next_button(
    album_id: i64,
    button_size: f32,
    icon_size: f32,
    cx: &App,
) -> impl IntoElement {
    row_icon_button(
        ElementId::NamedInteger("play-album-next".into(), album_id as u64),
        button_size,
        "icons/next.svg",
        icon_size,
        Colors::muted_foreground(cx),
        Colors::muted(cx),
        false,
    )
    .tooltip(|window, cx| Tooltip::new(tr().play_next.clone()).build(window, cx))
    .on_click(move |_, _, cx| {
        cx.stop_propagation();
        let tracks = cx.global::<Services>().library.tracks_for_album(album_id);
        play_tracks_next(tracks.into_iter().map(Rc::new).collect(), cx);
    })
}

pub fn append_album_to_queue(album_id: i64, cx: &mut App) {
    let tracks = cx.global::<Services>().library.tracks_for_album(album_id);
    append_tracks_to_queue(tracks.into_iter().map(Rc::new).collect(), cx);
}

/// Play / add-to-queue buttons for one disc of an album.
pub fn disc_queue_buttons(disc: i32, tracks: Vec<Rc<Track>>, cx: &App) -> impl IntoElement {
    let (size, icon, fg, hover) = (26., 16., Colors::muted_foreground(cx), Colors::muted(cx));
    let play_tracks = tracks.clone();
    gpui_component::h_flex()
        .gap_1()
        .child(
            row_icon_button(
                ElementId::NamedInteger("play-disc".into(), disc as u64),
                size,
                "icons/play.svg",
                icon,
                fg,
                hover,
                false,
            )
            .tooltip(|window, cx| Tooltip::new(tr().play.clone()).build(window, cx))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                play_all(play_tracks.clone(), window, cx);
            }),
        )
        .child(
            row_icon_button(
                ElementId::NamedInteger("add-disc-to-queue".into(), disc as u64),
                size,
                "icons/add-queue.svg",
                icon,
                fg,
                hover,
                false,
            )
            .tooltip(|window, cx| Tooltip::new(tr().add_to_queue.clone()).build(window, cx))
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                append_tracks_to_queue(tracks.clone(), cx);
            }),
        )
}
