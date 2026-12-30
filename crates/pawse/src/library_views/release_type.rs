//! Release types come from MusicBrainz; see `artist_info::Lookup::release_types`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Release {
    Album,
    Ep,
    Single,
    Live,
    Compilation,
    Other,
    AppearsOn,
}

impl Release {
    /// `kind` is MusicBrainz's answer for the album, if it had one. Albums it
    /// doesn't know sit with the albums.
    pub(super) fn from_kind(kind: Option<&str>) -> Self {
        match kind {
            Some("ep") => Release::Ep,
            Some("single") => Release::Single,
            Some("live") => Release::Live,
            Some("compilation") => Release::Compilation,
            Some("other") => Release::Other,
            _ => Release::Album,
        }
    }
}

/// Key of the stored artist-wide answer, kept in the `album_info` table.
pub(super) const STORE_KEY: &str = "\u{1}release-types";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_albums_are_albums() {
        assert_eq!(Release::from_kind(None), Release::Album);
        assert_eq!(Release::from_kind(Some("ep")), Release::Ep);
        assert_eq!(Release::from_kind(Some("other")), Release::Other);
    }
}
