pub mod deezer;
pub mod label;
mod lookup;
pub mod musicbrainz;
pub mod wikipedia;

pub use cover_search::Error;
pub use lookup::{Found, Lookup, Query, names_match};
pub use musicbrainz::{ArtistFacts, Kind, Membership};
pub use wikipedia::Bio;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitlePage {
    pub titles: Vec<String>,
    pub total: usize,
}
