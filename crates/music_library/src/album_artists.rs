use std::collections::HashSet;

pub struct AlbumTrackArtists {
    pub explicit: Vec<i64>,
    pub artists: Vec<(i64, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedAlbumArtists {
    pub artist_ids: Vec<i64>,
    pub known: bool,
}

const JOIN_CHARS: [char; 7] = ['/', '&', ',', ';', '+', '(', '['];
const JOIN_WORDS: [&str; 8] = [
    "feat",
    "ft",
    "featuring",
    "with",
    "vs",
    "versus",
    "and",
    "x",
];

fn is_join_marker(rest: &str) -> bool {
    let trimmed = rest.trim_start();
    let spaced = trimmed.len() < rest.len();
    let Some(first) = trimmed.chars().next() else {
        return false;
    };
    if JOIN_CHARS.contains(&first) {
        return true;
    }
    if first == '-' {
        return spaced;
    }
    let word_end = trimmed
        .find(|c: char| !c.is_alphanumeric())
        .unwrap_or(trimmed.len());
    let word = trimmed[..word_end].to_lowercase();
    word_end < trimmed.len() && JOIN_WORDS.contains(&word.as_str())
}

pub const VARIOUS_ARTISTS: &str = "Various Artists";

const VARIOUS_ALIASES: [&str; 17] = [
    "various artists",
    "various artist",
    "various",
    "va",
    "v.a.",
    "v.a",
    "v/a",
    "v. a.",
    "verschiedene",
    "verschiedene interpreten",
    "varios artistas",
    "varios",
    "artistes divers",
    "artistes variés",
    "divers",
    "artisti vari",
    "diversos",
];

pub fn is_various(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    VARIOUS_ALIASES.contains(&name.as_str())
}

/// The one spelling every "Various"/"VA"/"Verschiedene" credit is stored under.
pub fn canonical_artist_name(name: &str) -> &str {
    if is_various(name) {
        VARIOUS_ARTISTS
    } else {
        name
    }
}

const SPLITTERS: [&str; 14] = [
    " & ",
    " and ",
    " + ",
    " x ",
    " vs. ",
    " vs ",
    " versus ",
    " with ",
    " feat. ",
    " feat ",
    " ft. ",
    " ft ",
    " featuring ",
    " / ",
];

fn opens_guest_credit(rest: &str) -> bool {
    ["feat", "ft", "featuring", "with"].iter().any(|word| {
        rest.strip_prefix(word)
            .is_some_and(|after| !after.starts_with(|c: char| c.is_alphanumeric()))
    })
}

/// The individual artists named by a combined credit such as "X & Y",
/// "X feat. Y", "X (with Y)" or "X, Y; Z". A plain name comes back whole.
pub fn split_credit(name: &str) -> Vec<String> {
    if is_band_name(name) {
        return vec![name.trim().to_string()];
    }
    let mut text = String::with_capacity(name.len());
    let mut bracketed = false;
    for (i, c) in name.char_indices() {
        let guest =
            matches!(c, '(' | '[') && opens_guest_credit(&name[i + 1..].to_ascii_lowercase());
        bracketed |= guest;
        text.push(if guest { ' ' } else { c });
    }
    let lower = text.to_ascii_lowercase();
    // "AC/DC" stays whole: a bare slash splits only between names of some length.
    let tight_slash = lower.split('/').all(|p| p.trim().chars().count() >= 3);
    let mut parts = Vec::new();
    let (mut start, mut i) = (0, 0);
    let bytes = lower.as_bytes();
    while i < bytes.len() {
        // byte-wise: separators start with ASCII, so a hit is always a char boundary
        let rest = &bytes[i..];
        let hit = SPLITTERS
            .iter()
            .find(|sep| rest.starts_with(sep.as_bytes()))
            .map(|sep| sep.len())
            .or_else(|| {
                let comma = rest.starts_with(b", ") || rest.starts_with(b"; ");
                // "Tyler, The Creator" is one name
                if comma {
                    return (!rest[2..].starts_with(b"the ")).then_some(2);
                }
                // "Yan Jun/Taku Unami", "Ariel Pink;Dam-Funk": tight separators.
                // Safe because a name only splits when a part is already a solo artist.
                (rest[0] == b';' || (rest[0] == b'/' && tight_slash)).then_some(1)
            });
        match hit {
            Some(len) => {
                parts.push(&text[start..i]);
                start = i + len;
                i = start;
            }
            None => i += 1,
        }
    }
    parts.push(&text[start..]);
    parts
        .into_iter()
        .map(|p| match bracketed {
            true => p.trim().trim_end_matches([')', ']']).trim().to_string(),
            false => p.trim().to_string(),
        })
        .filter(|p| !p.is_empty())
        .collect()
}

/// The artists of one release as a single credit: "X", "X & Y", "X, Y & Z".
pub fn join_credit(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [init @ .., last] => format!("{} & {last}", init.join(", ")),
    }
}

/// "Sly & The Family Stone", "Echo & the Bunnymen": a joined name with a "the" after the
/// join is a band, not two people, even when the first word is an artist of its own.
fn is_band_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    [" & the ", " and the ", " + the "]
        .iter()
        .any(|join| lower.contains(join))
}

pub(crate) fn is_credit_of(primary: &str, other: &str) -> bool {
    if is_various(primary) || is_various(other) {
        return is_various(primary) && is_various(other);
    }
    let (primary, other) = (primary.to_lowercase(), other.to_lowercase());
    if other == primary
        || (other.starts_with(&primary)
            && is_join_marker(&other[primary.len()..])
            && !is_band_name(&other))
    {
        return true;
    }
    let parts = split_credit(&other);
    parts.len() > 1 && parts.contains(&primary)
}

fn ids(artists: &[(i64, String)]) -> Vec<i64> {
    artists.iter().map(|(id, _)| *id).collect()
}

fn same_credits(artists: &[(i64, String)], ids: &[i64]) -> bool {
    artists.len() == ids.len() && artists.iter().zip(ids).all(|((id, _), want)| id == want)
}

pub fn derive_album_artists(tracks: &[AlbumTrackArtists]) -> DerivedAlbumArtists {
    if let Some(tagged) = tracks.iter().find(|t| !t.explicit.is_empty()) {
        return DerivedAlbumArtists {
            artist_ids: tagged.explicit.clone(),
            known: true,
        };
    }
    let voting: Vec<&AlbumTrackArtists> = tracks.iter().filter(|t| !t.artists.is_empty()).collect();
    let Some(first) = voting.first() else {
        return DerivedAlbumArtists {
            artist_ids: Vec::new(),
            known: false,
        };
    };
    let first_ids = ids(&first.artists);
    if voting.iter().all(|t| same_credits(&t.artists, &first_ids)) {
        return DerivedAlbumArtists {
            artist_ids: first_ids,
            known: true,
        };
    }
    let primaries: Vec<&(i64, String)> = voting.iter().map(|t| &t.artists[0]).collect();
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();
    for (id, name) in &primaries {
        if !seen.insert(*id) {
            continue;
        }
        if primaries.iter().all(|(_, other)| is_credit_of(name, other)) {
            candidates.push(*id);
        }
    }
    if let [only] = candidates[..] {
        return DerivedAlbumArtists {
            artist_ids: vec![only],
            known: true,
        };
    }
    DerivedAlbumArtists {
        artist_ids: first_ids,
        known: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(artists: &[(i64, &str)]) -> AlbumTrackArtists {
        AlbumTrackArtists {
            explicit: Vec::new(),
            artists: artists.iter().map(|(id, n)| (*id, n.to_string())).collect(),
        }
    }

    fn tagged(explicit: &[i64], artists: &[(i64, &str)]) -> AlbumTrackArtists {
        AlbumTrackArtists {
            explicit: explicit.to_vec(),
            ..track(artists)
        }
    }

    fn derived(ids: &[i64], known: bool) -> DerivedAlbumArtists {
        DerivedAlbumArtists {
            artist_ids: ids.to_vec(),
            known,
        }
    }

    #[test]
    fn the_first_track_carrying_a_tag_names_the_album() {
        let tracks = [
            track(&[(1, "Opener")]),
            tagged(&[9], &[(2, "Guest")]),
            tagged(&[8], &[(2, "Guest")]),
        ];
        assert_eq!(derive_album_artists(&tracks), derived(&[9], true));
    }

    #[test]
    fn a_shared_primary_with_guest_suffixes_is_the_album_artist() {
        let tracks = [
            track(&[(1, "Limp Bizkit")]),
            track(&[(2, "Limp Bizkit Feat. Method Man")]),
            track(&[]),
            track(&[(3, "Limp Bizkit Feat. Xzibit")]),
            track(&[(1, "Limp Bizkit")]),
        ];
        assert_eq!(derive_album_artists(&tracks), derived(&[1], true));
    }

    #[test]
    fn a_slash_in_the_name_does_not_split_it() {
        let tracks = [track(&[(1, "AC/DC")]), track(&[(2, "AC/DC & Friends")])];
        assert_eq!(derive_album_artists(&tracks), derived(&[1], true));
        let no_standalone = [
            track(&[(2, "AC/DC & Friends")]),
            track(&[(3, "AC/DC feat. Someone")]),
        ];
        assert_eq!(derive_album_artists(&no_standalone), derived(&[2], false));
    }

    #[test]
    fn a_word_prefix_is_not_a_shared_artist() {
        let tracks = [track(&[(1, "Sonic Youth")]), track(&[(2, "Sonic Boom")])];
        assert_eq!(derive_album_artists(&tracks), derived(&[1], false));
        let tracks = [track(&[(1, "Limp")]), track(&[(2, "Limp Bizkit")])];
        assert_eq!(derive_album_artists(&tracks), derived(&[1], false));
    }

    #[test]
    fn two_artists_sharing_a_first_word_stay_apart() {
        for pair in [
            [(1, "Queen"), (2, "Queen Latifah")],
            [(1, "Pink"), (2, "Pink Floyd")],
            [(1, "The Who"), (2, "The Whitest Boy Alive")],
        ] {
            let tracks = [track(&pair[..1]), track(&pair[1..])];
            assert_eq!(
                derive_album_artists(&tracks),
                derived(&[1], false),
                "{pair:?}"
            );
        }
    }

    #[test]
    fn a_hyphen_inside_a_name_is_not_a_guest_marker() {
        for pair in [
            [(1, "Jay"), (2, "Jay-Z")],
            [(1, "Wu"), (2, "Wu-Tang Clan")],
            [(1, "T"), (2, "T-Pain")],
        ] {
            let tracks = [track(&pair[..1]), track(&pair[1..])];
            assert_eq!(
                derive_album_artists(&tracks),
                derived(&[1], false),
                "{pair:?}"
            );
        }
        let spaced = [track(&[(1, "Band")]), track(&[(2, "Band - Guest")])];
        assert_eq!(derive_album_artists(&spaced), derived(&[1], true));
    }

    #[test]
    fn a_guest_marker_is_matched_whatever_the_casing() {
        let tracks = [
            track(&[(1, "band")]),
            track(&[(2, "Band FEAT. Guest")]),
            track(&[(3, "BAND with Another")]),
        ];
        assert_eq!(derive_album_artists(&tracks), derived(&[1], true));
    }

    #[test]
    fn two_standalone_artists_make_a_compilation() {
        let tracks = [
            track(&[(1, "Two Feathers")]),
            track(&[(2, "Mikael Stanne")]),
            track(&[(3, "Two Feathers/Mikael Stanne")]),
        ];
        assert_eq!(derive_album_artists(&tracks), derived(&[1], false));
    }

    #[test]
    fn identical_multi_value_credits_are_kept_whole() {
        let tracks = [
            track(&[(1, "Simon"), (2, "Garfunkel")]),
            track(&[(1, "Simon"), (2, "Garfunkel")]),
        ];
        assert_eq!(derive_album_artists(&tracks), derived(&[1, 2], true));
        let with_guest = [track(&[(1, "Band")]), track(&[(1, "Band"), (3, "Guest")])];
        assert_eq!(derive_album_artists(&with_guest), derived(&[1], true));
    }

    #[test]
    fn no_artists_at_all_yields_nothing() {
        assert_eq!(
            derive_album_artists(&[track(&[]), track(&[])]),
            derived(&[], false)
        );
        assert_eq!(derive_album_artists(&[]), derived(&[], false));
    }

    #[test]
    fn credits_split_on_every_common_separator() {
        for (credit, want) in [
            ("X & Y", vec!["X", "Y"]),
            ("Y and X", vec!["Y", "X"]),
            ("X feat. Y", vec!["X", "Y"]),
            ("X (ft. Y)", vec!["X", "Y"]),
            ("X [featuring Y]", vec!["X", "Y"]),
            ("X, Y; Z", vec!["X", "Y", "Z"]),
            ("X / Y", vec!["X", "Y"]),
            ("X x Y", vec!["X", "Y"]),
            ("Sly & The Family Stone", vec!["Sly & The Family Stone"]),
            ("Echo and the Bunnymen", vec!["Echo and the Bunnymen"]),
            ("X feat. The Weeknd", vec!["X", "The Weeknd"]),
            ("X vs. Y", vec!["X", "Y"]),
            ("AC/DC", vec!["AC/DC"]),
            ("Yan Jun/Taku Unami", vec!["Yan Jun", "Taku Unami"]),
            ("Ariel Pink;Dam-Funk", vec!["Ariel Pink", "Dam-Funk"]),
            ("Tyler, The Creator", vec!["Tyler, The Creator"]),
            ("Artist (UK)", vec!["Artist (UK)"]),
            ("Andy", vec!["Andy"]),
            ("Björk & Sigur Rós", vec!["Björk", "Sigur Rós"]),
            ("東京事変, 椎名林檎", vec!["東京事変", "椎名林檎"]),
        ] {
            assert_eq!(split_credit(credit), want, "{credit}");
        }
    }

    #[test]
    fn the_artist_may_come_anywhere_in_the_credit() {
        assert!(is_credit_of("x", "Y & X"));
        assert!(is_credit_of("X", "Y (feat. X)"));
        assert!(!is_credit_of("X", "Y & Xavier"));
    }

    #[test]
    fn various_artists_spellings_are_one_artist_and_never_a_credit_part() {
        for alias in [
            "Various",
            "VA",
            "V.A.",
            "v/a",
            "Verschiedene",
            " Various Artists ",
        ] {
            assert_eq!(canonical_artist_name(alias), VARIOUS_ARTISTS, "{alias}");
        }
        assert_eq!(canonical_artist_name("Vampire Weekend"), "Vampire Weekend");
        assert!(is_credit_of("VA", "Various Artists"));
        assert!(!is_credit_of("Various Artists", "Various Artists & X"));
    }
}
