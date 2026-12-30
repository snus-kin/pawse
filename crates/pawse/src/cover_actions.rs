//! What a cover can be asked to do from any view: expand it, copy it, save it to disk.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    App, AppContext, ClipboardItem, Context, Image, ImageFormat, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, Render, RenderImage, SharedString, StatefulInteractiveElement,
    Styled, StyledImage, Task, Window, div, img, prelude::FluentBuilder, px,
};
use gpui_component::WindowExt;
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};

use crate::cover_mode_view::{FullCoverSource, sniff_image_format};
use crate::localization::tr;
use crate::services::Services;

/// A cover and where its full-size original can be read from.
#[derive(Clone)]
pub struct CoverTarget {
    /// A library cover; none for a picture that comes with its own bytes (`image`).
    pub cover_art_id: Option<i64>,
    pub image: Option<Arc<Vec<u8>>>,
    /// The track whose file may embed the cover.
    pub track_path: Option<String>,
    /// Names the dialog and the saved file.
    pub name: SharedString,
}

/// What a menu is asked about; an album is looked up when an item is picked.
#[derive(Clone)]
pub enum CoverSource {
    Album(i64),
    /// The photo kept for an artist of this name.
    ArtistPhoto(SharedString),
    Exact(CoverTarget),
}

impl CoverSource {
    fn resolve(&self, cx: &App) -> Option<CoverTarget> {
        match self {
            CoverSource::Exact(target) => Some(target.clone()),
            CoverSource::ArtistPhoto(name) => {
                let photo = cx
                    .global::<Services>()
                    .library
                    .artist_info(name)
                    .and_then(|row| row.photo)?;
                Some(CoverTarget {
                    cover_art_id: None,
                    image: Some(Arc::new(photo)),
                    track_path: None,
                    name: name.clone(),
                })
            }
            CoverSource::Album(id) => {
                let library = &cx.global::<Services>().library;
                let tracks = library.tracks_for_album(*id);
                let first = tracks.iter().find(|t| t.cover_art_id.is_some())?;
                let name = library
                    .album_title(*id)
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| first.title.clone());
                Some(CoverTarget {
                    cover_art_id: Some(first.cover_art_id?),
                    image: None,
                    track_path: Some(first.path.clone()),
                    name: name.into(),
                })
            }
        }
    }
}

/// "Expand", "Copy cover", "Save cover…". `expand` is left out where the cover is already large.
pub fn cover_items(menu: PopupMenu, source: CoverSource, expand: bool) -> PopupMenu {
    let (copy_from, save_from, expand_from) = (source.clone(), source.clone(), source);
    let menu = if expand {
        menu.item(
            PopupMenuItem::new(tr().cover_expand.clone()).on_click(move |_, window, cx| {
                if let Some(target) = expand_from.resolve(cx) {
                    expand_cover(target, window, cx);
                }
            }),
        )
    } else {
        menu
    };
    menu.item(
        PopupMenuItem::new(tr().cover_copy.clone()).on_click(move |_, _, cx| {
            if let Some(target) = copy_from.resolve(cx) {
                copy_cover(target, cx);
            }
        }),
    )
    .item(
        PopupMenuItem::new(tr().cover_save.clone()).on_click(move |_, _, cx| {
            if let Some(target) = save_from.resolve(cx) {
                save_cover(target, cx);
            }
        }),
    )
}

/// The original, or the library's own copy when the original is gone.
fn original(target: &CoverTarget, cx: &App) -> Task<Option<Vec<u8>>> {
    if let Some(image) = &target.image {
        return Task::ready(Some(image.to_vec()));
    }
    let Some(id) = target.cover_art_id else {
        return Task::ready(None);
    };
    let stored = FullCoverSource::of(id, cx).bytes(target.track_path.clone(), cx);
    let library = cx.global::<Services>().library.clone();
    cx.background_executor().spawn(async move {
        match stored.await {
            Some(bytes) if sniff_image_format(&bytes).is_some() => Some(bytes),
            _ => library.get_cover_art_large(id),
        }
    })
}

pub fn expand_album_cover(album_id: i64, window: &mut Window, cx: &mut App) {
    if let Some(target) = CoverSource::Album(album_id).resolve(cx) {
        expand_cover(target, window, cx);
    }
}

pub fn copy_cover(target: CoverTarget, cx: &mut App) {
    let bytes = original(&target, cx);
    cx.spawn(async move |cx| {
        let Some(bytes) = bytes.await else { return };
        let Some(format) = sniff_image_format(&bytes) else {
            return;
        };
        let image = Image::from_bytes(format, bytes);
        cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_image(&image)));
    })
    .detach();
}

pub fn save_cover(target: CoverTarget, cx: &mut App) {
    let bytes = original(&target, cx);
    let directory = dirs::picture_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(std::env::temp_dir);
    let suggested = format!("{}.jpg", file_stem(&target.name));
    let chosen = cx.prompt_for_new_path(&directory, Some(&suggested));
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(path))) = chosen.await else {
            return;
        };
        let Some(bytes) = bytes.await else { return };
        let path = with_extension(path, &bytes);
        let written = cx
            .background_executor()
            .spawn(async move { std::fs::write(&path, bytes).map(|()| path) })
            .await;
        if let Err(e) = written {
            log::warn!("saving a cover: {e}");
        }
    })
    .detach();
}

fn file_stem(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if "/\\:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_matches('.');
    if clean.is_empty() {
        "cover".into()
    } else {
        clean.into()
    }
}

/// The file gets the extension of what it holds, whatever name was typed.
fn with_extension(path: PathBuf, bytes: &[u8]) -> PathBuf {
    let extension = match sniff_image_format(bytes) {
        Some(ImageFormat::Png) => "png",
        Some(ImageFormat::Webp) => "webp",
        Some(ImageFormat::Gif) => "gif",
        Some(ImageFormat::Bmp) => "bmp",
        _ => "jpg",
    };
    match path.extension().and_then(|e| e.to_str()) {
        Some(e) if e.eq_ignore_ascii_case(extension) => path,
        _ => path.with_extension(extension),
    }
}

struct CoverZoom {
    target: CoverTarget,
    thumb: Option<Arc<RenderImage>>,
    full: Option<Arc<RenderImage>>,
    side: f32,
    _task: Task<()>,
}

impl Render for CoverZoom {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let target = self.target.clone();
        let shown = self.full.clone().or_else(|| self.thumb.clone());
        div()
            .id("cover-zoom")
            .w_full()
            .flex()
            .justify_center()
            .child(
                div()
                    .id("cover-zoom-image")
                    .w(px(self.side))
                    .h(px(self.side))
                    .when_some(shown, |d, image| {
                        d.child(img(image).size_full().object_fit(ObjectFit::Contain))
                    })
                    .context_menu(move |menu, _, _| {
                        cover_items(menu, CoverSource::Exact(target.clone()), false)
                    }),
            )
            .on_click(|_, window, cx| window.close_dialog(cx))
    }
}

pub fn expand_cover(target: CoverTarget, window: &mut Window, cx: &mut App) {
    let viewport = window.viewport_size();
    let side = (f32::from(viewport.width.min(viewport.height)) * 0.7).clamp(240., 900.);
    let title = target.name.clone();
    let (thumb, full, load) = match (&target.image, target.cover_art_id) {
        (Some(bytes), _) => {
            let image = sniff_image_format(bytes).and_then(|format| {
                Image::from_bytes(format, bytes.to_vec())
                    .to_image_data(cx.svg_renderer())
                    .ok()
            });
            (None, image, None)
        }
        (None, Some(id)) => {
            let services = cx.global::<Services>();
            let cache = services.cover_art_cache.clone();
            let library = services.library.clone();
            let thumb = cache.borrow_mut().get_large(Some(id), &library, cx);
            let load = FullCoverSource::of(id, cx).load(target.track_path.clone(), cx);
            (thumb, None, Some(load))
        }
        (None, None) => return,
    };
    let view = cx.new(|cx| CoverZoom {
        target,
        thumb,
        full,
        side,
        _task: match load {
            Some(load) => cx.spawn(async move |this: gpui::WeakEntity<CoverZoom>, cx| {
                let loaded = load.await;
                let _ = this.update(cx, |this, cx| {
                    this.full = loaded.map(|(image, _)| image);
                    cx.notify();
                });
            }),
            None => Task::ready(()),
        },
    });
    open_zoom(title, view, side, window, cx);
}

fn open_zoom(
    title: SharedString,
    view: gpui::Entity<CoverZoom>,
    side: f32,
    window: &mut Window,
    cx: &mut App,
) {
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .w(px(side + 48.))
            .title(title.clone())
            .child(view.clone())
    });
}

pub fn expand_artist_photo(name: SharedString, window: &mut Window, cx: &mut App) {
    if let Some(target) = CoverSource::ArtistPhoto(name).resolve(cx) {
        expand_cover(target, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_cover_has_a_safe_name_and_the_extension_of_its_bytes() {
        assert_eq!(file_stem("AC/DC: Back in Black?"), "AC_DC_ Back in Black_");
        assert_eq!(file_stem(" .. "), "cover");
        let png = b"\x89PNG\r\n\x1a\n";
        assert_eq!(
            with_extension(PathBuf::from("/x/cover.jpg"), png),
            PathBuf::from("/x/cover.png")
        );
        assert_eq!(
            with_extension(PathBuf::from("/x/cover.PNG"), png),
            PathBuf::from("/x/cover.PNG")
        );
    }
}
