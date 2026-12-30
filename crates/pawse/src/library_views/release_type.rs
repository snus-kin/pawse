//! Guess what kind of release an album is. Nothing in the library stores it.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Release {
    Album,
    Ep,
    Single,
    Live,
    Compilation,
    AppearsOn,
}

fn has_word(title: &str, word: &str) -> bool {
    title
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w == word)
}

/// `title` is matched case-insensitively; `minutes` is the total running time.
pub(super) fn classify(title: &str, tracks: usize, minutes: f32, appears_on: bool) -> Release {
    if appears_on {
        return Release::AppearsOn;
    }
    let t = title.to_lowercase();
    if has_word(&t, "live") || has_word(&t, "unplugged") || t.contains("in concert") {
        return Release::Live;
    }
    if [
        "greatest hits",
        "best of",
        "anthology",
        "collection",
        "compilation",
        "essential",
    ]
    .iter()
    .any(|m| t.contains(m))
    {
        return Release::Compilation;
    }
    if t.ends_with(" ep") || t.contains("(ep)") || t.contains("[ep]") {
        return Release::Ep;
    }
    if t.ends_with(" single") || t.contains("(single)") || t.contains("[single]") {
        return Release::Single;
    }
    match (tracks, minutes) {
        (..=3, ..20.) => Release::Single,
        (..=6, ..30.) => Release::Ep,
        _ => Release::Album,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_sizes_decide() {
        assert_eq!(classify("Abbey Road", 17, 47., false), Release::Album);
        assert_eq!(classify("Blue - EP", 12, 50., false), Release::Ep);
        assert_eq!(classify("Hit", 2, 7., false), Release::Single);
        assert_eq!(classify("Five Songs", 5, 22., false), Release::Ep);
        assert_eq!(classify("Alive", 10, 40., false), Release::Album);
        assert_eq!(classify("Live at Leeds", 6, 40., false), Release::Live);
        assert_eq!(
            classify("Greatest Hits", 18, 70., false),
            Release::Compilation
        );
        assert_eq!(classify("Anything", 1, 3., true), Release::AppearsOn);
    }
}
