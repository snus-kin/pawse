use gpui::{
    AnyElement, Context, EventEmitter, Hsla, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::h_flex;

use crate::now_playing::NavigateToArtistRequested;

/// "X, Y & Z" with each name a link to that artist's page.
pub(super) fn credit_links<V: EventEmitter<NavigateToArtistRequested> + 'static>(
    id_prefix: &'static str,
    base: usize,
    artists: &[(i64, SharedString)],
    muted_fg: Hsla,
    cx: &mut Context<V>,
) -> AnyElement {
    let last = artists.len().saturating_sub(1);
    h_flex()
        .children(
            artists
                .iter()
                .enumerate()
                .flat_map(|(i, (artist_id, name))| {
                    let artist_id = *artist_id;
                    let link = div()
                        .id((id_prefix, base * 100 + i))
                        .cursor_pointer()
                        .border_b(px(1.))
                        .hover(|s| s.border_color(muted_fg))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(NavigateToArtistRequested {
                                artist_id,
                                track_id: None,
                            });
                        }))
                        .child(name.clone())
                        .into_any_element();
                    let sep = (i < last).then(|| {
                        div()
                            .whitespace_nowrap()
                            .child(if i + 1 == last { " & " } else { ", " })
                            .into_any_element()
                    });
                    [Some(link), sep].into_iter().flatten()
                }),
        )
        .into_any_element()
}

/// A small "MusicBrainz" link that opens the entry's page in the browser.
pub(super) fn musicbrainz_link(
    id: (&'static str, usize),
    url: String,
    muted_fg: Hsla,
) -> impl IntoElement {
    div()
        .id(id)
        .text_sm()
        .text_color(muted_fg)
        .cursor_pointer()
        .border_b(px(1.))
        .hover(|s| s.border_color(muted_fg))
        .on_click(move |_, _, cx| cx.open_url(&url))
        .child("MusicBrainz")
}
