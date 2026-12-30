//! When albums and artists were added, changed and played, for the sorts that
//! go by it. Gathered off the UI thread, since "modified" reads the disk.

use std::collections::HashMap;
use std::time::UNIX_EPOCH;

use music_library::{ArtistGrouping, LibraryRepository, TrackActivity};

/// Which of the dates or counts a sort goes by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActivityKind {
    Added,
    Modified,
    Played,
    Plays,
}

/// The newest of each over some tracks, and their plays together. 0 is never.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Activity {
    pub added: i64,
    pub modified: i64,
    pub played: i64,
    pub plays: i64,
}

impl Activity {
    pub fn get(self, kind: ActivityKind) -> i64 {
        match kind {
            ActivityKind::Added => self.added,
            ActivityKind::Modified => self.modified,
            ActivityKind::Played => self.played,
            ActivityKind::Plays => self.plays,
        }
    }

    fn add(&mut self, other: Activity) {
        self.added = self.added.max(other.added);
        self.modified = self.modified.max(other.modified);
        self.played = self.played.max(other.played);
        self.plays += other.plays;
    }
}

fn tracks(repo: &dyn LibraryRepository, kind: ActivityKind) -> Vec<(TrackActivity, Activity)> {
    let rows = repo.track_activity().unwrap_or_else(|e| {
        log::error!("library: couldn't read track activity: {e}");
        Vec::new()
    });
    // A cue sheet's tracks share one file.
    let mut seen: HashMap<String, i64> = HashMap::new();
    rows.into_iter()
        .map(|row| {
            let modified = if kind == ActivityKind::Modified {
                *seen
                    .entry(row.path.clone())
                    .or_insert_with(|| modified(&row.path))
            } else {
                0
            };
            let activity = Activity {
                added: row.added,
                modified,
                played: row.last_played,
                plays: row.plays,
            };
            (row, activity)
        })
        .collect()
}

/// Tracks on a server have no file to ask.
fn modified(path: &str) -> i64 {
    music_library::remote::local_file(path)
        .and_then(|file| std::fs::metadata(file).ok())
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs() as i64)
}

pub(super) fn albums(repo: &dyn LibraryRepository, kind: ActivityKind) -> HashMap<i64, Activity> {
    let mut albums: HashMap<i64, Activity> = HashMap::new();
    for (row, activity) in tracks(repo, kind) {
        if let Some(album) = row.album_id {
            albums.entry(album).or_default().add(activity);
        }
    }
    albums
}

pub(super) fn artists(
    repo: &dyn LibraryRepository,
    grouping: ArtistGrouping,
    kind: ActivityKind,
) -> HashMap<i64, Activity> {
    let by_track: HashMap<i64, Activity> = tracks(repo, kind)
        .into_iter()
        .map(|(row, activity)| (row.track_id, activity))
        .collect();
    let credits = repo.artist_track_ids(grouping).unwrap_or_else(|e| {
        log::error!("library: couldn't read artists' tracks: {e}");
        Vec::new()
    });
    let mut artists: HashMap<i64, Activity> = HashMap::new();
    for (artist, track) in credits {
        if let Some(&activity) = by_track.get(&track) {
            artists.entry(artist).or_default().add(activity);
        }
    }
    artists
}
