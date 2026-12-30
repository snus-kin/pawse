//! How often each track has been played, shown in the track lists.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{App, Div, Global, ParentElement, Styled, div, px};

use crate::services::Services;
use crate::theme_colors::Colors;

/// Rows are redrawn constantly, so the counts are only read this often.
const STALE_AFTER: Duration = Duration::from_secs(20);

#[derive(Default)]
struct PlayCounts {
    plays: HashMap<i64, i64>,
    read_at: Option<Instant>,
}

impl Global for PlayCounts {}

/// The cell beside a row's duration; empty for a track never played.
pub fn track_plays(cx: &mut App, track_id: i64) -> Div {
    let stale = cx
        .default_global::<PlayCounts>()
        .read_at
        .is_none_or(|at| at.elapsed() > STALE_AFTER);
    if stale {
        let plays = cx
            .global::<Services>()
            .library
            .repo()
            .play_counts()
            .unwrap_or_else(|e| {
                log::error!("library: couldn't read play counts: {e}");
                Vec::new()
            });
        let counts = cx.global_mut::<PlayCounts>();
        counts.plays = plays.into_iter().collect();
        counts.read_at = Some(Instant::now());
    }
    let text = match cx.global::<PlayCounts>().plays.get(&track_id) {
        Some(1) => "1 play".to_string(),
        Some(n) => format!("{n} plays"),
        None => String::new(),
    };
    div()
        .w(px(64.))
        .flex_shrink_0()
        .text_right()
        .text_xs()
        .whitespace_nowrap()
        .text_color(Colors::muted_foreground(cx))
        .child(text)
}
