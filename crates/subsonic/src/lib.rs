use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};

use md5::{Digest, Md5};
use serde::Deserialize;
use server_http::{Status, Transport, lenient};

pub use server_http::RangeBody;

const API_VERSION: &str = "1.16.1";
const CLIENT_NAME: &str = "pawse";
const PAGE_SIZE: usize = 500;
const MAX_PAGES: usize = 10_000;
const MAX_COVER_BYTES: u64 = 32 * 1024 * 1024;
const ERROR_WRONG_CREDENTIALS: i64 = 40;
const ERROR_TOKEN_AUTH_UNSUPPORTED: i64 = 41;
const ERROR_NOT_AUTHORIZED: i64 = 50;
const ERROR_NOT_FOUND: i64 = 70;
const NAVIDROME_PLACEHOLDERS: [(usize, &str); 3] = [
    (300_162, "7aa122cd523ed1f6a77aa512df21644d"),
    (17_464, "4b0f367782816e4fc2f30c1fb2ecbf06"),
    (69_228, "83d193cefca2810f217cffd533241508"),
];

/// SHA-256 of the same files, the hash the library stores a cover under.
const NAVIDROME_PLACEHOLDER_SHA256: [&str; 3] = [
    "6ee8f3c379050e52f8c5cdf7eb215f6d14c38cc7c4d8c59000d619d7a6a07888",
    "b502979c464ab7a61f79bfd820e23b8dc3eeb36034b0722f7588972fd9fa7392",
    "273a4dbd61dfbb0a12d5d8ffe780eb7a3d4d000bc9771c5411cc70ae4dfa8a1f",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub url: String,
    /// The same server at another address, tried when `url` cannot be reached.
    pub backup_url: Option<String>,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("server unreachable: {0}")]
    Transient(String),
    #[error("wrong username or password")]
    Auth,
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Server(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    #[serde(deserialize_with = "lenient::id")]
    pub id: String,
    #[serde(default, deserialize_with = "lenient::text")]
    pub title: String,
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub album: Option<String>,
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub artist: Option<String>,
    #[serde(
        default,
        alias = "displayAlbumArtist",
        deserialize_with = "lenient::opt_text"
    )]
    pub album_artist: Option<String>,
    #[serde(default, deserialize_with = "lenient::number")]
    pub track: Option<u32>,
    #[serde(default, deserialize_with = "lenient::number")]
    pub disc_number: Option<u32>,
    #[serde(default, deserialize_with = "lenient::number")]
    pub year: Option<i32>,
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub genre: Option<String>,
    #[serde(default, deserialize_with = "lenient::number")]
    pub duration: Option<u64>,
    #[serde(default, deserialize_with = "lenient::number")]
    pub size: Option<u64>,
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub suffix: Option<String>,
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub content_type: Option<String>,
    #[serde(default, deserialize_with = "lenient::opt_id")]
    pub cover_art: Option<String>,
    #[serde(default, deserialize_with = "lenient::opt_id")]
    pub album_id: Option<String>,
    /// The album's record label and MusicBrainz release, filled in from the album list.
    #[serde(skip)]
    pub label: Option<String>,
    #[serde(skip)]
    pub release_id: Option<String>,
    #[serde(default, deserialize_with = "lenient::number")]
    pub bit_rate: Option<u32>,
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub path: Option<String>,
    #[serde(default, deserialize_with = "lenient::list")]
    pub artists: Vec<Named>,
    #[serde(default, deserialize_with = "lenient::list")]
    pub album_artists: Vec<Named>,
    #[serde(default, deserialize_with = "lenient::list")]
    pub genres: Vec<Named>,
    /// When the server added the song, ISO 8601.
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub created: Option<String>,
    /// This user's plays.
    #[serde(default, deserialize_with = "lenient::number")]
    pub play_count: Option<u32>,
    /// When this user last played it (OpenSubsonic).
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub played: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Named {
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructuredLyrics {
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub kind: Option<String>,
    #[serde(default, deserialize_with = "lenient::boolean")]
    pub synced: bool,
    #[serde(default, deserialize_with = "lenient::number")]
    pub offset: Option<i64>,
    #[serde(default, deserialize_with = "lenient::list")]
    pub line: Vec<LyricsLine>,
    #[serde(default, deserialize_with = "lenient::list")]
    pub cue_line: Vec<CueLine>,
    #[serde(default, deserialize_with = "lenient::list")]
    pub agents: Vec<Agent>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct LyricsLine {
    #[serde(default, deserialize_with = "lenient::number")]
    pub start: Option<i64>,
    #[serde(default, deserialize_with = "lenient::text")]
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CueLine {
    #[serde(default, deserialize_with = "lenient::number")]
    pub index: Option<usize>,
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub agent_id: Option<String>,
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub value: Option<String>,
    #[serde(default, deserialize_with = "lenient::list")]
    pub cue: Vec<Cue>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Cue {
    #[serde(default, deserialize_with = "lenient::number")]
    pub start: Option<i64>,
    #[serde(default, deserialize_with = "lenient::number")]
    pub end: Option<i64>,
    #[serde(default, deserialize_with = "lenient::text")]
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Agent {
    #[serde(default, deserialize_with = "lenient::text")]
    pub id: String,
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub role: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Playlist {
    #[serde(deserialize_with = "lenient::id")]
    pub id: String,
    #[serde(default, deserialize_with = "lenient::text")]
    pub name: String,
    #[serde(default, deserialize_with = "lenient::opt_text")]
    pub owner: Option<String>,
    #[serde(default, deserialize_with = "lenient::boolean")]
    pub readonly: bool,
}

/// What an album entry carries beyond its id, in servers that follow OpenSubsonic.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AlbumExtra {
    #[serde(deserialize_with = "lenient::id")]
    id: String,
    #[serde(default, deserialize_with = "lenient::list")]
    record_labels: Vec<Named>,
    #[serde(default, deserialize_with = "lenient::opt_text")]
    music_brainz_id: Option<String>,
}

#[derive(Deserialize)]
struct AlbumRef {
    #[serde(deserialize_with = "lenient::id")]
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EntryRef {
    #[serde(deserialize_with = "lenient::id")]
    id: String,
    #[serde(default, deserialize_with = "lenient::boolean")]
    is_video: bool,
}

/// What a server says about an artist.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArtistInfo {
    pub biography: Option<String>,
    pub image: Option<Vec<u8>>,
}

#[derive(Deserialize)]
struct NamedRef {
    #[serde(deserialize_with = "lenient::id")]
    id: String,
    #[serde(default, deserialize_with = "lenient::text")]
    name: String,
    #[serde(default, deserialize_with = "lenient::text")]
    artist: String,
}

const LASTFM_STAR_PLACEHOLDER: &str = "2a96cbd8b46e442fc41c2b86b821562f";

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

pub struct Client {
    bases: server_http::Bases,
    username: String,
    password: String,
    transport: Transport,
    legacy_auth: AtomicBool,
    page_size: usize,
}

enum Payload {
    Json(serde_json::Value),
    Binary(ureq::http::Response<ureq::Body>),
}

impl Client {
    pub fn new(config: &Config) -> Self {
        Self {
            bases: server_http::Bases::new(&config.url, config.backup_url.as_deref()),
            username: config.username.clone(),
            password: config.password.clone(),
            transport: Transport::new(),
            legacy_auth: AtomicBool::new(false),
            page_size: PAGE_SIZE,
        }
    }

    pub fn ping(&self) -> Result<(), Error> {
        self.json("ping", &[]).map(|_| ())
    }

    /// The songs, each with the label and MusicBrainz release of its album when the server
    /// lists them. The album list is only an extra: a server without it gives plain songs.
    pub fn songs(&self) -> Result<Vec<Song>, Error> {
        let mut songs = self.songs_without_album_info()?;
        match self.album_extras() {
            Ok(extras) => {
                for song in &mut songs {
                    if let Some((label, release)) =
                        song.album_id.as_ref().and_then(|id| extras.get(id))
                    {
                        song.label = label.clone();
                        song.release_id = release.clone();
                    }
                }
            }
            Err(e) => log::info!("subsonic: no album labels ({e})"),
        }
        Ok(songs)
    }

    /// Album id to (record label, MusicBrainz release id), for the albums that have either.
    fn album_extras(&self) -> Result<HashMap<String, (Option<String>, Option<String>)>, Error> {
        let mut found = HashMap::new();
        let size = self.page_size.to_string();
        let mut offset = 0usize;
        for _ in 0..MAX_PAGES {
            let offset_text = offset.to_string();
            let response = self.json(
                "getAlbumList2",
                &[
                    ("type", "alphabeticalByName"),
                    ("size", &size),
                    ("offset", &offset_text),
                ],
            )?;
            let batch: Vec<AlbumExtra> = list_at(&response, &["albumList2", "album"])?;
            if batch.is_empty() {
                break;
            }
            offset += batch.len();
            for album in batch {
                let names: Vec<String> = album
                    .record_labels
                    .into_iter()
                    .map(|named| named.name.trim().to_string())
                    .filter(|name| !name.is_empty())
                    .collect();
                let label = (!names.is_empty()).then(|| names.join("; "));
                let release = album.music_brainz_id.filter(|id| !id.trim().is_empty());
                if label.is_some() || release.is_some() {
                    found.insert(album.id, (label, release));
                }
            }
        }
        Ok(found)
    }

    fn songs_without_album_info(&self) -> Result<Vec<Song>, Error> {
        let search_error = match self.search_all() {
            Ok(songs) if !songs.is_empty() => return Ok(songs),
            Ok(_) => None,
            Err(Error::Server(message) | Error::NotFound(message)) => {
                log::info!("subsonic: search3 listing unavailable ({message}), walking albums");
                Some(Error::Server(message))
            }
            Err(e) => return Err(e),
        };
        let walked = self.walk_albums()?;
        match search_error {
            Some(error) if walked.is_empty() => Err(error),
            _ => Ok(walked),
        }
    }

    pub fn starred_songs(&self) -> Result<Vec<Song>, Error> {
        let response = self.json("getStarred2", &[])?;
        songs_at(&response, &["starred2", "song"])
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>, Error> {
        let response = self.json("getPlaylists", &[])?;
        list_at(&response, &["playlists", "playlist"])
    }

    pub fn is_mine(&self, playlist: &Playlist) -> bool {
        !playlist.readonly
            && playlist
                .owner
                .as_deref()
                .is_none_or(|owner| owner.eq_ignore_ascii_case(&self.username))
    }

    pub fn playlist_song_ids(&self, playlist_id: &str) -> Result<Vec<String>, Error> {
        let response = self.json("getPlaylist", &[("id", playlist_id)])?;
        let entries: Vec<EntryRef> = list_at(&response, &["playlist", "entry"])?;
        Ok(entries
            .into_iter()
            .filter(|entry| !entry.is_video)
            .map(|entry| entry.id)
            .collect())
    }

    pub fn scrobble(&self, song_id: &str, played_at_ms: u64) -> Result<(), Error> {
        let time = played_at_ms.to_string();
        self.json(
            "scrobble",
            &[("id", song_id), ("time", &time), ("submission", "true")],
        )
        .map(|_| ())
    }

    pub fn now_playing(&self, song_id: &str) -> Result<(), Error> {
        self.json("scrobble", &[("id", song_id), ("submission", "false")])
            .map(|_| ())
    }

    /// Ask the server to rescan its library. The server decides how much: Navidrome's
    /// is incremental, so only folders that changed since the last scan are read.
    pub fn start_scan(&self, full: bool) -> Result<(), Error> {
        let params: &[(&str, &str)] = if full { &[("fullScan", "true")] } else { &[] };
        self.json("startScan", params).map(|_| ())
    }

    pub fn set_starred(&self, song_id: &str, starred: bool) -> Result<(), Error> {
        let method = if starred { "star" } else { "unstar" };
        self.json(method, &[("id", song_id)]).map(|_| ())
    }

    pub fn lyrics(&self, song_id: &str) -> Result<Vec<StructuredLyrics>, Error> {
        let response = self.json(
            "getLyricsBySongId",
            &[("id", song_id), ("enhanced", "true")],
        )?;
        list_at(&response, &["lyricsList", "structuredLyrics"])
    }

    pub fn cover_art(&self, cover_id: &str, max_size: u32) -> Result<Vec<u8>, Error> {
        let size = max_size.to_string();
        let body = self.binary("getCoverArt", &[("id", cover_id), ("size", &size)])?;
        server_http::read_capped(body, MAX_COVER_BYTES).map_err(|e| Error::Transient(e.to_string()))
    }

    /// The biography and picture the server has for the artist of this name, if it knows one.
    pub fn artist_info(&self, name: &str) -> Result<Option<ArtistInfo>, Error> {
        let found = self.json(
            "search3",
            &[
                ("query", name),
                ("artistCount", "10"),
                ("albumCount", "0"),
                ("songCount", "0"),
            ],
        )?;
        let artists: Vec<NamedRef> = list_at(&found, &["searchResult3", "artist"])?;
        let Some(artist) = artists.into_iter().find(|a| same(&a.name, name)) else {
            return Ok(None);
        };
        let reply = match self.json("getArtistInfo2", &[("id", &artist.id)]) {
            Ok(reply) => reply,
            Err(Error::NotFound(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        let node = reply.get("artistInfo2");
        let text = |key: &str| {
            node.and_then(|n| n.get(key))
                .and_then(|v| v.as_str())
                .map(str::to_string)
        };
        let biography = text("biography")
            .map(|html| server_http::plain_text(&html))
            .filter(|bio| !bio.is_empty());
        let image_url = ["largeImageUrl", "mediumImageUrl"]
            .iter()
            .filter_map(|key| text(key))
            .find(|url| url.starts_with("http") && !url.contains(LASTFM_STAR_PLACEHOLDER));
        let image = image_url.and_then(|url| self.fetch_image(&url).ok());
        Ok((biography.is_some() || image.is_some()).then_some(ArtistInfo { biography, image }))
    }

    /// The notes the server has for an album of this title by this artist.
    pub fn album_notes(&self, artist: &str, title: &str) -> Result<Option<String>, Error> {
        let found = self.json(
            "search3",
            &[
                ("query", title),
                ("artistCount", "0"),
                ("albumCount", "20"),
                ("songCount", "0"),
            ],
        )?;
        let albums: Vec<NamedRef> = list_at(&found, &["searchResult3", "album"])?;
        let Some(album) = albums
            .into_iter()
            .find(|a| same(&a.name, title) && (a.artist.is_empty() || same(&a.artist, artist)))
        else {
            return Ok(None);
        };
        let reply = match self.json("getAlbumInfo2", &[("id", &album.id)]) {
            Ok(reply) => reply,
            Err(Error::NotFound(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(reply
            .get("albumInfo")
            .and_then(|n| n.get("notes"))
            .and_then(|v| v.as_str())
            .map(server_http::plain_text)
            .filter(|notes| !notes.is_empty()))
    }

    /// A picture the server points at, which may live on another host.
    fn fetch_image(&self, url: &str) -> Result<Vec<u8>, Error> {
        let response = self
            .transport
            .call(|agent| agent.get(url).call())
            .map_err(|e| Error::Transient(server_http::redact(&e.to_string())))?;
        if server_http::classify(response.status().as_u16()) != Status::Success {
            return Err(Error::NotFound(format!(
                "image: HTTP {}",
                response.status()
            )));
        }
        server_http::read_capped(response.into_body(), MAX_COVER_BYTES)
            .map_err(|e| Error::Transient(e.to_string()))
    }

    pub fn fetch_range(
        &self,
        song_id: &str,
        start: u64,
        end: Option<u64>,
    ) -> Result<RangeBody, Error> {
        let range = server_http::range_header(start, end);
        match self.request("download", &[("id", song_id)], Some(&range))? {
            Payload::Binary(response) => server_http::range_body(response)
                .map_err(|message| Error::Server(format!("download: {message}"))),
            Payload::Json(_) => Err(Error::Server("download: unexpected reply".into())),
        }
    }

    fn search_all(&self) -> Result<Vec<Song>, Error> {
        let mut songs = Vec::new();
        let mut seen = HashSet::new();
        let count = self.page_size.to_string();
        let mut offset = 0usize;
        for _ in 0..MAX_PAGES {
            let offset_text = offset.to_string();
            let response = self.json(
                "search3",
                &[
                    ("query", ""),
                    ("artistCount", "0"),
                    ("albumCount", "0"),
                    ("songCount", &count),
                    ("songOffset", &offset_text),
                ],
            )?;
            let batch = songs_at(&response, &["searchResult3", "song"])?;
            if batch.is_empty() {
                return Ok(songs);
            }
            offset += batch.len();
            let before = seen.len();
            for song in batch {
                if seen.insert(song.id.clone()) {
                    songs.push(song);
                }
            }
            if seen.len() == before {
                return Err(Error::Server("search3 ignores songOffset".into()));
            }
        }
        Err(Error::Server("search3 did not finish paging".into()))
    }

    fn walk_albums(&self) -> Result<Vec<Song>, Error> {
        let mut album_ids = Vec::new();
        let mut seen_albums = HashSet::new();
        let size = self.page_size.to_string();
        let mut offset = 0usize;
        for _ in 0..MAX_PAGES {
            let offset_text = offset.to_string();
            let response = self.json(
                "getAlbumList2",
                &[
                    ("type", "alphabeticalByName"),
                    ("size", &size),
                    ("offset", &offset_text),
                ],
            )?;
            let batch: Vec<AlbumRef> = list_at(&response, &["albumList2", "album"])?;
            if batch.is_empty() {
                break;
            }
            offset += batch.len();
            let before = seen_albums.len();
            for album in batch {
                if seen_albums.insert(album.id.clone()) {
                    album_ids.push(album.id);
                }
            }
            if seen_albums.len() == before {
                return Err(Error::Server("getAlbumList2 ignores offset".into()));
            }
        }
        let mut songs = Vec::new();
        let mut seen = HashSet::new();
        for album_id in album_ids {
            let response = self.json("getAlbum", &[("id", &album_id)])?;
            for song in songs_at(&response, &["album", "song"])? {
                if seen.insert(song.id.clone()) {
                    songs.push(song);
                }
            }
        }
        Ok(songs)
    }

    fn json(&self, method: &str, params: &[(&str, &str)]) -> Result<serde_json::Value, Error> {
        match self.request(method, params, None)? {
            Payload::Json(value) => Ok(value),
            Payload::Binary(..) => Err(Error::Server(format!("{method}: unexpected binary reply"))),
        }
    }

    fn binary(&self, method: &str, params: &[(&str, &str)]) -> Result<ureq::Body, Error> {
        match self.request(method, params, None)? {
            Payload::Binary(response) => Ok(response.into_body()),
            Payload::Json(_) => Err(Error::Server(format!("{method}: unexpected reply"))),
        }
    }

    fn request(
        &self,
        method: &str,
        params: &[(&str, &str)],
        range: Option<&str>,
    ) -> Result<Payload, Error> {
        match self.request_once(method, params, range) {
            Err(ServerFailure::TokenAuthUnsupported)
                if !self.legacy_auth.load(Ordering::Relaxed) =>
            {
                self.legacy_auth.store(true, Ordering::Relaxed);
                self.request_once(method, params, range)
                    .map_err(ServerFailure::into_error)
            }
            other => other.map_err(ServerFailure::into_error),
        }
    }

    fn request_once(
        &self,
        method: &str,
        params: &[(&str, &str)],
        range: Option<&str>,
    ) -> Result<Payload, ServerFailure> {
        let credentials = if self.legacy_auth.load(Ordering::Relaxed) {
            vec![("p", format!("enc:{}", hex(self.password.as_bytes())))]
        } else {
            let salt = salt();
            let token = hex(&Md5::digest(format!("{}{salt}", self.password).as_bytes()));
            vec![("t", token), ("s", salt)]
        };
        let response = self
            .bases
            .call(|base| {
                let url = format!("{base}/rest/{method}");
                self.transport.call(|agent| {
                    let mut request = agent
                        .get(url.as_str())
                        .query("u", &self.username)
                        .query("v", API_VERSION)
                        .query("c", CLIENT_NAME)
                        .query("f", "json");
                    for (key, value) in &credentials {
                        request = request.query(*key, value);
                    }
                    for (key, value) in params {
                        request = request.query(*key, *value);
                    }
                    if let Some(range) = range {
                        request = server_http::with_range(request, range);
                    }
                    request.call()
                })
            })
            .map_err(|e| {
                ServerFailure::Error(Error::Transient(server_http::redact(&e.to_string())))
            })?;
        let status = response.status().as_u16();
        match server_http::classify(status) {
            Status::Success => {}
            Status::Auth => return Err(ServerFailure::Error(Error::Auth)),
            Status::Transient => {
                return Err(ServerFailure::Error(Error::Transient(format!(
                    "HTTP {status}"
                ))));
            }
            Status::Failed => {
                return Err(ServerFailure::Error(Error::Server(format!(
                    "HTTP {status}"
                ))));
            }
        }
        let is_json = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("json") || value.contains("xml"));
        if !is_json {
            return Ok(Payload::Binary(response));
        }
        let value: serde_json::Value = serde_json::from_reader(response.into_body().into_reader())
            .map_err(|e| ServerFailure::Error(Error::Server(format!("{method}: {e}"))))?;
        let inner = value.get("subsonic-response").cloned().ok_or_else(|| {
            ServerFailure::Error(Error::Server(format!("{method}: not a Subsonic server")))
        })?;
        if inner.get("status").and_then(|s| s.as_str()) == Some("ok") {
            return Ok(Payload::Json(inner));
        }
        let code = inner
            .pointer("/error/code")
            .and_then(|c| c.as_i64())
            .unwrap_or(0);
        let message = inner
            .pointer("/error/message")
            .and_then(|m| m.as_str())
            .unwrap_or("request failed")
            .to_string();
        Err(match code {
            ERROR_TOKEN_AUTH_UNSUPPORTED => ServerFailure::TokenAuthUnsupported,
            ERROR_WRONG_CREDENTIALS | ERROR_NOT_AUTHORIZED => ServerFailure::Error(Error::Auth),
            ERROR_NOT_FOUND => {
                ServerFailure::Error(Error::NotFound(format!("{method}: {message}")))
            }
            _ => ServerFailure::Error(Error::Server(format!("{method}: {message}"))),
        })
    }
}

enum ServerFailure {
    TokenAuthUnsupported,
    Error(Error),
}

impl ServerFailure {
    fn into_error(self) -> Error {
        match self {
            ServerFailure::TokenAuthUnsupported => Error::Auth,
            ServerFailure::Error(error) => error,
        }
    }
}

pub fn is_placeholder_cover(bytes: &[u8]) -> bool {
    NAVIDROME_PLACEHOLDERS
        .iter()
        .any(|(len, md5)| bytes.len() == *len && hex(&Md5::digest(bytes)) == *md5)
}

pub fn is_placeholder_hash(sha256: &str) -> bool {
    NAVIDROME_PLACEHOLDER_SHA256.contains(&sha256)
}

fn list_at<T: for<'de> Deserialize<'de>>(
    response: &serde_json::Value,
    path: &[&str],
) -> Result<Vec<T>, Error> {
    let mut node = response;
    for key in path {
        match node.get(key) {
            Some(next) => node = next,
            None => return Ok(Vec::new()),
        }
    }
    let serde_json::Value::Array(items) = node else {
        return serde_json::from_value(node.clone()).map_err(|e| Error::Server(e.to_string()));
    };
    Ok(items
        .iter()
        .filter_map(|item| match serde_json::from_value(item.clone()) {
            Ok(item) => Some(item),
            Err(e) => {
                log::warn!("subsonic: skipping an entry: {e}");
                None
            }
        })
        .collect())
}

fn songs_at(response: &serde_json::Value, path: &[&str]) -> Result<Vec<Song>, Error> {
    list_at(response, path)
}

fn salt() -> String {
    let a = RandomState::new().build_hasher().finish();
    format!("{a:016x}")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests;
