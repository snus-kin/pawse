//! Splits one artist tag that names several people into each of them, for the
//! library's index. Files are never changed.

use std::collections::HashSet;
use std::sync::OnceLock;

/// Always a boundary.
const HARD: [&str; 6] = [";", " feat. ", " feat ", " ft. ", " ft ", " featuring "];
/// A boundary unless what follows belongs to the name before it.
const SOFT: [&str; 3] = [", ", " & ", " / "];

/// Names that contain a separator. A line each in `artist-exceptions.txt`, in
/// Pawse's data folder, adds to them.
const KEEP: [&str; 14] = [
    "above & beyond",
    "belle & sebastian",
    "blood, sweat & tears",
    "chase & status",
    "crosby, stills & nash",
    "crosby, stills, nash & young",
    "daryl hall & john oates",
    "earth, wind & fire",
    "emerson, lake & palmer",
    "hall & oates",
    "iron & wine",
    "mumford & sons",
    "simon & garfunkel",
    "sly & robbie",
];

fn keep() -> &'static HashSet<String> {
    static KEPT: OnceLock<HashSet<String>> = OnceLock::new();
    KEPT.get_or_init(|| {
        let own = dirs::data_dir()
            .map(|dir| dir.join("pawse").join("artist-exceptions.txt"))
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        KEEP.iter()
            .copied()
            .chain(own.lines())
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty())
            .collect()
    })
}

/// Takes `(feat. X)` or `[ft. X]` out of `text`, returning the rest and `X`.
fn bracketed_feature(text: &str) -> Option<(String, &str)> {
    let lower = text.to_ascii_lowercase();
    ["feat. ", "feat ", "ft. ", "ft ", "featuring "]
        .iter()
        .flat_map(|word| [('(', ')', word), ('[', ']', word)])
        .find_map(|(open, close, word)| {
            let from = lower.find(&format!("{open}{word}"))?;
            let inner = from + 1 + word.len();
            let to = inner + lower[inner..].find(close)?;
            let rest = format!("{} {}", text[..from].trim(), text[to + 1..].trim());
            Some((rest.trim().to_string(), &text[inner..to]))
        })
}

fn belongs_to_previous(piece: &str) -> bool {
    let piece = piece.trim().to_ascii_lowercase();
    piece.starts_with("the ") || piece == "jr." || piece == "sr."
}

fn split_with(name: &str, keep: &HashSet<String>) -> Vec<String> {
    if let Some((rest, featured)) = bracketed_feature(name) {
        let mut names = split_with(&rest, keep);
        names.extend(split_with(featured, keep));
        return names;
    }

    // Each piece as (start, end, whether a soft separator precedes it).
    let lower = name.to_ascii_lowercase();
    let mut pieces = Vec::new();
    let (mut start, mut soft, mut at) = (0, false, 0);
    while at < lower.len() {
        let rest = &lower.as_bytes()[at..];
        let found = HARD
            .iter()
            .map(|s| (s, false))
            .chain(SOFT.iter().map(|s| (s, true)))
            .find(|(s, _)| rest.starts_with(s.as_bytes()));
        match found {
            Some((separator, is_soft)) => {
                pieces.push((start, at, soft));
                at += separator.len();
                (start, soft) = (at, is_soft);
            }
            None => at += 1,
        }
    }
    pieces.push((start, name.len(), soft));

    let mut names = Vec::new();
    let mut i = 0;
    while i < pieces.len() {
        let from = pieces[i].0;
        // The longest run from here that is a name to keep whole.
        let mut last = (i..pieces.len())
            .rev()
            .find(|&j| keep.contains(&name[from..pieces[j].1].trim().to_lowercase()))
            .unwrap_or(i);
        while let Some(&(start, end, true)) = pieces.get(last + 1)
            && belongs_to_previous(&name[start..end])
        {
            last += 1;
        }
        let found = name[from..pieces[last].1].trim();
        if !found.is_empty() {
            names.push(found.to_string());
        }
        i = last + 1;
    }
    names
}

/// Every artist in `tags`, plus any the title says is featured, once each.
pub fn split_artists(tags: Vec<String>, title: Option<&str>) -> Vec<String> {
    let mut names: Vec<String> = tags.iter().flat_map(|t| split_with(t, keep())).collect();
    if !names.is_empty()
        && let Some((_, featured)) = title.and_then(bracketed_feature)
    {
        names.extend(split_with(featured, keep()));
    }
    let mut seen = HashSet::new();
    names.retain(|name| seen.insert(name.to_lowercase()));
    names
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("A, B & C; D", &["A", "B", "C", "D"])]
    #[case("A , B ; C", &["A", "B", "C"])]
    #[case("A feat. B", &["A", "B"])]
    #[case("A Ft. B & C", &["A", "B", "C"])]
    #[case("A (featuring B)", &["A", "B"])]
    #[case("Earth, Wind & Fire", &["Earth, Wind & Fire"])]
    #[case("Simon & Garfunkel feat. B", &["Simon & Garfunkel", "B"])]
    #[case("Tyler, The Creator & Frank Ocean", &["Tyler, The Creator", "Frank Ocean"])]
    #[case("Echo & the Bunnymen", &["Echo & the Bunnymen"])]
    #[case("AC/DC", &["AC/DC"])]
    #[case("10,000 Maniacs", &["10,000 Maniacs"])]
    #[case("Björk, Sigur Rós", &["Björk", "Sigur Rós"])]
    fn tags_split_into_their_artists(#[case] tag: &str, #[case] expected: &[&str]) {
        assert_eq!(split_artists(vec![tag.into()], None), expected);
    }

    #[test]
    fn a_featured_artist_in_the_title_is_credited_once() {
        let names = split_artists(vec!["A & B".into()], Some("Song (feat. b & C) [live]"));
        assert_eq!(names, ["A", "B", "C"]);
    }
}
