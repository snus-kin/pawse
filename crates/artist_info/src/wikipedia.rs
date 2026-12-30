//! A short text about an artist or an album from Wikipedia, found through the Wikidata
//! item MusicBrainz links to. Two requests, neither of which guesses at a page by name.

use cover_search::{Error, get_text};
use serde::{Deserialize, Serialize};
use ureq::Agent;

const WIKIDATA: &str = "https://www.wikidata.org/wiki/Special:EntityData";
const MAX_CHARS: usize = 4000;

/// A text and where it came from.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Bio {
    pub text: String,
    /// Shown as "Source: …".
    pub source: String,
    pub url: Option<String>,
}

/// The Wikipedia summary of a Wikidata item, in `lang` or else in English.
pub fn summary(agent: &Agent, qid: &str, lang: &str) -> Result<Option<Bio>, Error> {
    let entity = get_text(agent.get(format!("{WIKIDATA}/{qid}.json")))?;
    let Some((wiki, title)) = pick_sitelink(&entity, qid, lang)? else {
        return Ok(None);
    };
    let page = get_text(agent.get(format!(
        "https://{wiki}.wikipedia.org/api/rest_v1/page/summary/{}",
        encode(&title)
    )))?;
    parse_summary(&page)
}

#[derive(Deserialize)]
struct Entities {
    #[serde(default)]
    entities: std::collections::HashMap<String, Entity>,
}

#[derive(Deserialize)]
struct Entity {
    #[serde(default)]
    sitelinks: std::collections::HashMap<String, Sitelink>,
}

#[derive(Deserialize)]
struct Sitelink {
    #[serde(default)]
    title: String,
}

/// The wiki (`en`, `de`, …) and page title to read.
fn pick_sitelink(body: &str, qid: &str, lang: &str) -> Result<Option<(String, String)>, Error> {
    let entities: Entities = serde_json::from_str(body).map_err(|e| Error::Parse(e.to_string()))?;
    let Some(entity) = entities.entities.get(qid) else {
        return Ok(None);
    };
    for wiki in [lang, "en"] {
        if let Some(link) = entity.sitelinks.get(&format!("{wiki}wiki"))
            && !link.title.is_empty()
        {
            return Ok(Some((wiki.to_string(), link.title.clone())));
        }
    }
    Ok(None)
}

#[derive(Deserialize)]
struct Summary {
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    extract: String,
    #[serde(default)]
    content_urls: Option<ContentUrls>,
}

#[derive(Deserialize)]
struct ContentUrls {
    desktop: Option<Page>,
}

#[derive(Deserialize)]
struct Page {
    page: Option<String>,
}

fn parse_summary(body: &str) -> Result<Option<Bio>, Error> {
    let summary: Summary = serde_json::from_str(body).map_err(|e| Error::Parse(e.to_string()))?;
    // A disambiguation page is a list of other pages, not a text about this one.
    if summary.kind == "disambiguation" || summary.extract.trim().is_empty() {
        return Ok(None);
    }
    let mut text: String = summary.extract.trim().chars().take(MAX_CHARS).collect();
    if summary.extract.trim().chars().count() > MAX_CHARS {
        text.push('…');
    }
    Ok(Some(Bio {
        text,
        source: "Wikipedia".into(),
        url: summary
            .content_urls
            .and_then(|urls| urls.desktop)
            .and_then(|page| page.page),
    }))
}

fn encode(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for byte in title.replace(' ', "_").bytes() {
        if byte.is_ascii_alphanumeric() || b"_-.~()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wanted_language_wins_and_english_is_the_fallback() {
        let body = r#"{"entities":{"Q1":{"sitelinks":{"enwiki":{"title":"Rammstein"},"dewiki":{"title":"Rammstein (Band)"}}}}}"#;
        assert_eq!(
            pick_sitelink(body, "Q1", "de").unwrap(),
            Some(("de".into(), "Rammstein (Band)".into()))
        );
        assert_eq!(
            pick_sitelink(body, "Q1", "fr").unwrap(),
            Some(("en".into(), "Rammstein".into()))
        );
        assert_eq!(pick_sitelink(body, "Q2", "en").unwrap(), None);
    }

    #[test]
    fn a_summary_becomes_a_bio_and_a_disambiguation_page_does_not() {
        let page = r#"{"type":"standard","extract":"Korn is a band.","content_urls":{"desktop":{"page":"https://en.wikipedia.org/wiki/Korn"}}}"#;
        let bio = parse_summary(page).unwrap().unwrap();
        assert_eq!(bio.text, "Korn is a band.");
        assert_eq!(
            bio.url.as_deref(),
            Some("https://en.wikipedia.org/wiki/Korn")
        );
        assert_eq!(
            parse_summary(r#"{"type":"disambiguation","extract":"Korn may refer to:"}"#).unwrap(),
            None
        );
    }

    #[test]
    fn titles_are_path_encoded() {
        assert_eq!(encode("AC/DC (band)"), "AC%2FDC_(band)");
        assert_eq!(encode("Mötley Crüe"), "M%C3%B6tley_Cr%C3%BCe");
    }
}
