//! A record label's logo. MusicBrainz finds the label; the logo is a Wikimedia Commons file,
//! named by the label's image link there or by the "logo image" claim of its Wikidata item.

use cover_search::{Error, get_text};
use serde_json::Value;
use ureq::Agent;

use crate::Candidate;

const ROOT: &str = "https://musicbrainz.org/ws/2";
const WIKIDATA: &str = "https://www.wikidata.org/wiki/Special:EntityData";
const LOGO_WIDTH: u32 = 400;

/// What MusicBrainz links a label to that can lead to a logo.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Links {
    pub wikidata: Option<String>,
    /// A Commons file name, from an image or logo link.
    pub image: Option<String>,
}

pub fn search(agent: &Agent, name: &str, limit: usize) -> Result<Vec<Candidate>, Error> {
    let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
    let phrase = format!("\"{escaped}\"");
    let body = get_text(
        agent
            .get(format!("{ROOT}/label/"))
            .query("query", format!("label:{phrase} OR alias:{phrase}"))
            .query("fmt", "json")
            .query("limit", limit.to_string()),
    )?;
    parse_search(&body)
}

pub fn links(agent: &Agent, id: &str) -> Result<Links, Error> {
    let body = get_text(
        agent
            .get(format!("{ROOT}/label/{id}"))
            .query("inc", "url-rels")
            .query("fmt", "json"),
    )?;
    parse_links(&body)
}

/// The Commons file named by a Wikidata item's logo image claim.
pub fn wikidata_logo(agent: &Agent, qid: &str) -> Result<Option<String>, Error> {
    let body = get_text(agent.get(format!("{WIKIDATA}/{qid}.json")))?;
    parse_logo(&body, qid)
}

/// Where Commons serves a file, scaled to a width (an SVG becomes a PNG).
pub fn logo_url(file: &str) -> String {
    let mut out = String::new();
    for byte in file.replace(' ', "_").bytes() {
        if byte.is_ascii_alphanumeric() || b"_-.~()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("https://commons.wikimedia.org/wiki/Special:FilePath/{out}?width={LOGO_WIDTH}")
}

pub fn parse_search(body: &str) -> Result<Vec<Candidate>, Error> {
    let json: Value = serde_json::from_str(body).map_err(|e| Error::Parse(e.to_string()))?;
    Ok(json["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|label| {
            Some(Candidate {
                id: label["id"].as_str()?.to_string(),
                name: label["name"].as_str().unwrap_or_default().to_string(),
                aliases: label["aliases"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|alias| alias["name"].as_str().map(str::to_string))
                    .collect(),
            })
        })
        .collect())
}

pub fn parse_links(body: &str) -> Result<Links, Error> {
    let json: Value = serde_json::from_str(body).map_err(|e| Error::Parse(e.to_string()))?;
    let mut links = Links::default();
    for relation in json["relations"].as_array().into_iter().flatten() {
        let Some(resource) = relation["url"]["resource"].as_str() else {
            continue;
        };
        match relation["type"].as_str() {
            Some("wikidata") => {
                let id = resource.rsplit('/').next().unwrap_or_default();
                if id.starts_with('Q') && id[1..].chars().all(|c| c.is_ascii_digit()) {
                    links.wikidata.get_or_insert_with(|| id.to_string());
                }
            }
            Some("logo" | "image") => {
                if let Some(file) = commons_file(resource) {
                    links.image.get_or_insert(file);
                }
            }
            _ => {}
        }
    }
    Ok(links)
}

pub fn parse_logo(body: &str, qid: &str) -> Result<Option<String>, Error> {
    let json: Value = serde_json::from_str(body).map_err(|e| Error::Parse(e.to_string()))?;
    Ok(json["entities"][qid]["claims"]["P154"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|claim| claim["mainsnak"]["datavalue"]["value"].as_str())
        .map(str::to_string))
}

fn commons_file(url: &str) -> Option<String> {
    let (host, rest) = url.split_once("/wiki/File:")?;
    if !host.contains("commons.wikimedia.org") {
        return None;
    }
    let name = rest.split(['?', '#']).next()?;
    Some(percent_decode(name).replace('_', " "))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_keeps_names_and_aliases() {
        let body = r#"{"labels":[{"id":"a1","name":"Warp","aliases":[{"name":"Warp Records"}]},{"name":"no id"}]}"#;
        let found = parse_search(body).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "a1");
        assert_eq!(found[0].aliases, ["Warp Records"]);
    }

    #[test]
    fn links_pick_the_wikidata_item_and_a_commons_logo() {
        let body = r#"{"relations":[
            {"type":"wikidata","url":{"resource":"https://www.wikidata.org/wiki/Q42"}},
            {"type":"logo","url":{"resource":"https://example.com/logo.png"}},
            {"type":"logo","url":{"resource":"https://commons.wikimedia.org/wiki/File:Warp_Records_logo%2B.svg"}}]}"#;
        let links = parse_links(body).unwrap();
        assert_eq!(links.wikidata.as_deref(), Some("Q42"));
        assert_eq!(links.image.as_deref(), Some("Warp Records logo+.svg"));
    }

    #[test]
    fn the_logo_claim_names_a_file() {
        let body = r#"{"entities":{"Q42":{"claims":{"P154":[{"mainsnak":{"datavalue":{"value":"Warp logo.svg"}}}]}}}}"#;
        assert_eq!(
            parse_logo(body, "Q42").unwrap().as_deref(),
            Some("Warp logo.svg")
        );
        assert_eq!(
            parse_logo(r#"{"entities":{"Q42":{}}}"#, "Q42").unwrap(),
            None
        );
    }

    #[test]
    fn a_file_name_becomes_a_commons_url() {
        assert_eq!(
            logo_url("Warp logo.svg"),
            "https://commons.wikimedia.org/wiki/Special:FilePath/Warp_logo.svg?width=400"
        );
    }
}
