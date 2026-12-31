use gpui::{App, ElementId, IntoElement, StatefulInteractiveElement};
use gpui_component::tooltip::Tooltip;

use super::row_icon_button;
use crate::theme_colors::Colors;

/// An icon next to the action buttons of an album or artist page that opens its
/// MusicBrainz page in the browser.
pub fn musicbrainz_button(
    id: ElementId,
    url: String,
    button_size: f32,
    icon_size: f32,
    cx: &App,
) -> impl IntoElement {
    row_icon_button(
        id,
        button_size,
        "icons/external-link.svg",
        icon_size,
        Colors::muted_foreground(cx),
        Colors::muted(cx),
        false,
    )
    .tooltip(|window, cx| Tooltip::new("MusicBrainz").build(window, cx))
    .on_click(move |_, _, cx| {
        cx.stop_propagation();
        cx.open_url(&url);
    })
}
