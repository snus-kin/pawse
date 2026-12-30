//! Texts and pictures about an artist or an album: what the user's own servers say first,
//! Wikipedia (through MusicBrainz) after. The artist indexer and the album header both
//! ask here; what they get is saved by them, not by this module.

use std::sync::Arc;

use artist_info::Bio;
use gpui::{
    App, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    px,
};
use gpui_component::{WindowExt, v_flex};

use crate::localization::tr;
use crate::remote_settings::{jellyfin_remote, subsonic_remote};
use crate::servers::{RemoteServer, ServerClient};
use crate::services::Services;
use crate::settings_store::SettingsStore;
use crate::theme_colors::Colors;

/// The servers that can be asked, and the language Wikipedia is asked in.
#[derive(Clone)]
pub struct Sources {
    servers: Vec<(String, Arc<dyn ServerClient>)>,
    pub lang: String,
}

impl Sources {
    pub fn gather(cx: &App) -> Self {
        let settings = cx.global::<SettingsStore>();
        let sources = cx.global::<Services>().library.sources();
        let listed = settings
            .subsonic_servers()
            .iter()
            .map(subsonic_remote)
            .chain(settings.jellyfin_servers().iter().map(jellyfin_remote));
        let servers = listed
            .filter(|server| {
                sources
                    .iter()
                    .any(|s| s.enabled && s.available && s.uri == server.uri)
            })
            .map(|server| (host(&server), server.config.client()))
            .collect();
        Self {
            servers,
            lang: ui_resources::i18n::active().code().to_string(),
        }
    }

    /// The text and the picture the first server that has them gives. Blocking.
    pub fn artist(&self, name: &str) -> (Option<Bio>, Option<Vec<u8>>) {
        let (mut bio, mut image) = (None, None);
        for (host, client) in &self.servers {
            match client.artist_about(name) {
                Ok(Some(about)) => {
                    if bio.is_none() {
                        bio = about.text.map(|text| Bio {
                            text,
                            source: host.clone(),
                            url: None,
                        });
                    }
                    image = image.or(about.image);
                }
                Ok(None) => {}
                Err(e) => log::debug!("artist about: {host}: {e:?}"),
            }
        }
        (bio, image)
    }

    pub fn album(&self, artist: &str, title: &str) -> Option<Bio> {
        self.servers
            .iter()
            .find_map(|(host, client)| match client.album_about(artist, title) {
                Ok(text) => text.map(|text| Bio {
                    text,
                    source: host.clone(),
                    url: None,
                }),
                Err(e) => {
                    log::debug!("album about: {host}: {e:?}");
                    None
                }
            })
    }
}

fn host(server: &RemoteServer) -> String {
    let name = server.name.as_str();
    let rest = name.split_once("://").map_or(name, |(_, rest)| rest);
    rest.split('/').next().unwrap_or(rest).to_string()
}

/// The whole text, with where it came from.
pub fn open_bio(title: SharedString, bio: Bio, window: &mut gpui::Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, _, cx| {
        let muted = Colors::muted_foreground(cx);
        let source: SharedString = format!("{}: {}", tr().bio_source, bio.source).into();
        let link = bio.url.clone();
        dialog.w(px(560.)).title(title.clone()).child(
            v_flex()
                .gap_3()
                .child(
                    div()
                        .id("bio-text")
                        .max_h(px(340.))
                        .overflow_y_scroll()
                        .child(bio.text.clone()),
                )
                .child(
                    div()
                        .id("bio-source")
                        .text_sm()
                        .text_color(muted)
                        .when_some(link, |d, url| {
                            d.cursor_pointer()
                                .underline()
                                .on_click(move |_, _, cx| cx.open_url(&url))
                        })
                        .child(source),
                ),
        )
    });
}

use gpui::prelude::FluentBuilder;
