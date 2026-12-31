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

/// Placeholders people put where a label should be.
fn is_junk(name: &str) -> bool {
    let plain: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    const EXACT: [&str; 14] = [
        "",
        "none",
        "n a",
        "na",
        "unknown",
        "unknown label",
        "unsigned",
        "independent",
        "indie",
        "diy",
        "label",
        "various",
        "self",
        "nolabel",
    ];
    const PREFIX: [&str; 5] = [
        "no label",
        "not on label",
        "self released",
        "self release",
        "self published",
    ];
    EXACT.contains(&plain.as_str()) || PREFIX.iter().any(|p| plain.starts_with(p))
}

/// The labels in a tag value: one name, several split on ";", or a list written out as
/// `["A", "B"]` / `['A', 'B']` / `[A, B]`. Placeholders such as "[no label]" and
/// "[self-released]" are dropped, and so are repeats.
pub fn parse_labels(raw: &str) -> Vec<String> {
    let raw = raw.trim();
    let parts: Vec<String> = match raw.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        Some(inner) => split_list(inner),
        None => raw.split(';').map(|p| p.trim().to_string()).collect(),
    };
    let mut seen = std::collections::HashSet::new();
    parts
        .into_iter()
        .filter(|p| !is_junk(p) && seen.insert(label_key(p)))
        .collect()
}

/// Comma-separated items, each optionally quoted; a comma inside quotes stays.
fn split_list(inner: &str) -> Vec<String> {
    let chars: Vec<char> = inner.chars().collect();
    let mut items = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let mut item = String::new();
        if i < chars.len() && (chars[i] == '"' || chars[i] == '\'') {
            let quote = chars[i];
            i += 1;
            // Closes at a quote followed by a comma or the end.
            while i < chars.len() {
                if chars[i] == quote {
                    let mut j = i + 1;
                    while j < chars.len() && chars[j].is_whitespace() {
                        j += 1;
                    }
                    if j >= chars.len() || chars[j] == ',' {
                        i = j;
                        break;
                    }
                }
                item.push(chars[i]);
                i += 1;
            }
        }
        while i < chars.len() && chars[i] != ',' {
            item.push(chars[i]);
            i += 1;
        }
        i += 1;
        items.push(item.trim().to_string());
    }
    items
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

    #[test]
    fn list_shaped_labels_split_and_placeholders_drop() {
        assert_eq!(parse_labels("Warp"), ["Warp"]);
        assert_eq!(parse_labels("Warp; Domino"), ["Warp", "Domino"]);
        assert_eq!(
            parse_labels(r#"["this", "is", "each"]"#),
            ["this", "is", "each"]
        );
        assert_eq!(
            parse_labels("['Sub Pop', 'K Records']"),
            ["Sub Pop", "K Records"]
        );
        assert_eq!(parse_labels("[Warp, Domino]"), ["Warp", "Domino"]);
        assert_eq!(parse_labels(r#"["Hello, Inc", "X"]"#), ["Hello, Inc", "X"]);
        assert_eq!(parse_labels("[PIAS]"), ["PIAS"]);
        assert!(parse_labels("[no label]").is_empty());
        assert!(parse_labels("[Self-Released]").is_empty());
        assert!(parse_labels("Not On Label (Foo Self-released)").is_empty());
        assert_eq!(
            parse_labels(r#"["Warp", "[no label]", "warp records"]"#),
            ["Warp"]
        );
    }
}
