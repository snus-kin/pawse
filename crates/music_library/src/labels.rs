//! Record label names as people write them: "K", "K Records" and "K records" are one label.

use std::collections::HashMap;

/// Words that only say it is a label or a company.
const GENERIC: [&str; 18] = [
    "records",
    "record",
    "recordings",
    "recording",
    "recs",
    "music",
    "label",
    "labels",
    "ltd",
    "limited",
    "inc",
    "llc",
    "co",
    "company",
    "productions",
    "entertainment",
    "group",
    "publishing",
];

/// What two spellings of one label share: case, punctuation, a leading "the" and the
/// generic trailing words are ignored. A name made only of generic words keeps itself.
pub fn label_key(name: &str) -> String {
    let lowered: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let mut words: Vec<&str> = lowered.split_whitespace().collect();
    if words.first() == Some(&"the") && words.len() > 1 {
        words.remove(0);
    }
    let mut end = words.len();
    while end > 1 && GENERIC.contains(&words[end - 1]) {
        end -= 1;
    }
    words.truncate(end);
    words.join(" ")
}

/// For each spelling that has a more usual twin, the spelling to use instead. The most
/// used spelling wins; on a tie the longer, fuller name does.
pub fn rationalise(counts: &[(String, i64)]) -> HashMap<String, String> {
    let mut groups: HashMap<String, Vec<&(String, i64)>> = HashMap::new();
    for entry in counts {
        groups.entry(label_key(&entry.0)).or_default().push(entry);
    }
    let mut replace = HashMap::new();
    for variants in groups.values().filter(|v| v.len() > 1) {
        let best = variants
            .iter()
            .max_by(|a, b| {
                a.1.cmp(&b.1)
                    .then_with(|| a.0.chars().count().cmp(&b.0.chars().count()))
                    .then_with(|| b.0.cmp(&a.0))
            })
            .expect("a group is never empty");
        for variant in variants {
            if variant.0 != best.0 {
                replace.insert(variant.0.clone(), best.0.clone());
            }
        }
    }
    replace
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings_of_one_label_share_a_key() {
        assert_eq!(label_key("K"), label_key("K Records"));
        assert_eq!(label_key("Erstwhile"), label_key("erstwhile records"));
        assert_eq!(label_key("Domino"), label_key("Domino Recordings"));
        assert_eq!(label_key("Mute"), label_key("Mute Ltd."));
        assert_eq!(label_key("The Orchard"), label_key("Orchard Music"));
        assert_ne!(label_key("Warp"), label_key("Warp Factory"));
        assert_eq!(label_key("Records"), "records");
    }

    #[test]
    fn the_most_used_spelling_wins_and_a_tie_goes_to_the_fuller_name() {
        let counts = vec![
            ("K".to_string(), 1),
            ("K Records".to_string(), 3),
            ("Erstwhile".to_string(), 2),
            ("Erstwhile Records".to_string(), 2),
            ("Warp".to_string(), 5),
        ];
        let replace = rationalise(&counts);
        assert_eq!(replace.get("K").map(String::as_str), Some("K Records"));
        assert_eq!(
            replace.get("Erstwhile").map(String::as_str),
            Some("Erstwhile Records")
        );
        assert!(!replace.contains_key("Warp"));
        assert!(!replace.contains_key("K Records"));
    }
}
