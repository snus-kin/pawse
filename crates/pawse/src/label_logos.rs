//! Record label logos: fetched once from the internet (see `artist_info::label`), kept as
//! files in the cache directory, and a miss is remembered for a month.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use artist_info::Lookup;
use gpui::RenderImage;

use crate::cover_art_cache::render_tile;

const MISS_RETRY: Duration = Duration::from_secs(30 * 24 * 60 * 60);

fn dir() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("pawse").join("label-logos"))
}

fn stem(name: &str) -> String {
    let key = music_library::labels::label_key(name);
    key.chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .take(80)
        .collect()
}

/// The logo's bytes: from the cache, else from the internet when `online`.
pub fn logo_bytes(lookup: &Lookup, name: &str, online: bool) -> Option<Vec<u8>> {
    let dir = dir();
    let stem = stem(name);
    let logo = dir.as_ref().map(|d| d.join(format!("{stem}.img")));
    let miss = dir.as_ref().map(|d| d.join(format!("{stem}.none")));
    if let Some(bytes) = logo.as_ref().and_then(|path| std::fs::read(path).ok()) {
        return Some(bytes);
    }
    let missed_lately = miss
        .as_ref()
        .and_then(|path| std::fs::metadata(path).ok()?.modified().ok())
        .and_then(|at| SystemTime::now().duration_since(at).ok())
        .is_some_and(|age| age < MISS_RETRY);
    if missed_lately || !online {
        return None;
    }
    let found = match lookup.label_logo(name) {
        Ok(found) => found,
        Err(e) => {
            log::info!("label logo: {name}: {e}");
            return None;
        }
    };
    if let Some(dir) = &dir {
        let _ = std::fs::create_dir_all(dir);
        match (&found, &logo, &miss) {
            (Some(bytes), Some(path), _) => {
                let _ = std::fs::write(path, bytes);
            }
            (None, _, Some(path)) => {
                let _ = std::fs::write(path, b"");
            }
            _ => {}
        }
    }
    found
}

/// A logo scaled to fit in a square of `side`, keeping its shape.
pub fn decode(bytes: &[u8], side: u32) -> Option<Arc<RenderImage>> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let raster = decoded
        .resize(side, side, image::imageops::FilterType::Triangle)
        .to_rgba8();
    Some(render_tile(raster))
}
