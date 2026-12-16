//! A Spotify playlist or album read off its shared link, with no Spotify account.
//!
//! The embed page (`open.spotify.com/embed/<kind>/<id>`) carries the first 100 songs and an
//! anonymous token. `pathfinder`, the GraphQL API Spotify's own web player pages playlists out
//! of, takes that token and lists the rest, with each song's album and artists, which the embed
//! leaves out. This is not the Spotify Web API, which an app like this cannot use.
//!
//! `pathfinder` is private, so the one value that changes, the hash of its stored query, is read
//! again from the web player's script when the built-in one stops working. A failure past that
//! keeps the embed's first 100 songs and marks the list truncated instead of failing it.

use std::sync::Mutex;
use std::time::Duration;

use anyhow::Result;
use reqwest::header::USER_AGENT;
use serde_json::Value;

use crate::{List, ListKind, Song, Trouble, song};

const EMBED: &str = "https://open.spotify.com/embed";
const PATHFINDER: &str = "https://api-partner.spotify.com/pathfinder/v2/query";
/// The web player's page, whose script names the current query hash.
const WEB_PLAYER: &str = "https://open.spotify.com/";
const BUNDLE_START: &str = "https://open.spotifycdn.com/cdn/build/web-player/web-player.";
const HASH_MARK: &str = r#""fetchPlaylistContents","query",""#;
/// `fetchPlaylistContents` as the web player named it in October 2026. An old hash keeps working
/// for a while after a new one ships, which is why one built in is worth having.
const PLAYLIST_HASH: &str = "8964e8eafb21aa992a7d951d256d83285c04be2105d209262901de70cb97584a";
/// How many songs the embed lists, and how many one `pathfinder` page asks for.
const PAGE: usize = 100;
/// How long one request may take.
const TIMEOUT: Duration = Duration::from_secs(20);
/// Spotify answers a client that names no browser with a page that holds no data.
const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                       (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

/// A hash read again from the web player this run, after the built-in one stopped working.
static HEALED_HASH: Mutex<Option<String>> = Mutex::new(None);

/// What a Spotify link points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    Playlist,
    Album,
    Track,
    Artist,
}

impl LinkKind {
    fn path(self) -> &'static str {
        match self {
            Self::Playlist => "playlist",
            Self::Album => "album",
            Self::Track => "track",
            Self::Artist => "artist",
        }
    }
}

/// The kind and id of a Spotify link, or `None` for anything else. It takes what people paste:
/// `open.spotify.com/playlist/<id>?si=…`, the `/intl-de/` and `/embed/` forms, the old
/// `/user/<name>/playlist/<id>`, a host with no scheme, and `spotify:playlist:<id>`.
pub fn read_link(text: &str) -> Option<(LinkKind, String)> {
    let text = text.trim();
    let segments: Vec<String> = match text.strip_prefix("spotify:") {
        Some(rest) => rest.split(':').map(str::to_owned).collect(),
        None => {
            let address = match text.contains("://") {
                true => text.to_owned(),
                false => format!("https://{text}"),
            };
            let url = reqwest::Url::parse(&address).ok()?;
            if !matches!(url.host_str()?, "open.spotify.com" | "play.spotify.com") {
                return None;
            }
            url.path_segments()?
                .filter(|part| !part.is_empty())
                .map(str::to_owned)
                .collect()
        }
    };
    // The kind is the first known word and the id the part after it, which skips `intl-xx`,
    // `embed` and `user/<name>` without listing them.
    segments.windows(2).find_map(|pair| {
        let kind = match pair[0].as_str() {
            "playlist" => LinkKind::Playlist,
            "album" => LinkKind::Album,
            "track" => LinkKind::Track,
            "artist" => LinkKind::Artist,
            _ => return None,
        };
        let id = pair[1].as_str();
        let plain =
            !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric());
        plain.then(|| (kind, id.to_owned()))
    })
}

/// Reads the playlist or album `link` points at: every song of a playlist, or its first 100
/// with `truncated` set when `pathfinder` will not answer, and every song of an album.
pub async fn fetch(link: &str) -> Result<List> {
    let Some((kind, id)) = read_link(link) else {
        return Err(Trouble::NotAList.into());
    };
    if !matches!(kind, LinkKind::Playlist | LinkKind::Album) {
        return Err(Trouble::NotAList.into());
    }
    let page = get(&format!("{EMBED}/{}/{id}", kind.path())).await?;
    let embed = parse_embed(&page)?;
    let mut list = embed_list(kind, &embed.entity);
    if kind == LinkKind::Playlist {
        // From the first page on rather than only past the embed's 100, since only pathfinder
        // knows each song's album and all of its artists.
        let full = match embed.token.as_deref() {
            Some(token) => pathfinder_playlist(token, &id).await,
            None => None,
        };
        match full {
            Some((songs, skipped)) => {
                list.songs = songs;
                list.skipped = skipped;
            }
            // The embed stops at exactly 100, so a full one may well have had more.
            None => list.truncated = list.songs.len() + list.skipped >= PAGE,
        }
    }
    if list.songs.is_empty() {
        return Err(Trouble::Empty.into());
    }
    Ok(list)
}

async fn get(url: &str) -> Result<String> {
    let response = music::tls::client()
        .get(url)
        .header(USER_AGENT, BROWSER)
        .timeout(TIMEOUT)
        .send()
        .await?;
    // A private or deleted playlist is a 404, the same as a mistyped id.
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(Trouble::Private.into());
    }
    Ok(response.error_for_status()?.text().await?)
}

/// The JSON a Next.js page starts from, which holds everything the embed shows.
fn next_data(html: &str) -> Option<Value> {
    const OPEN: &str = r#"<script id="__NEXT_DATA__" type="application/json">"#;
    let start = html.find(OPEN)? + OPEN.len();
    let end = start + html[start..].find("</script>")?;
    serde_json::from_str(&html[start..end]).ok()
}

struct Embed {
    entity: Value,
    token: Option<String>,
}

fn parse_embed(html: &str) -> Result<Embed, Trouble> {
    let data = next_data(html).ok_or(Trouble::Changed)?;
    // A private or deleted playlist is usually no real 404 but a page whose props say so.
    if data
        .pointer("/props/pageProps/status")
        .and_then(Value::as_u64)
        == Some(404)
    {
        return Err(Trouble::Private);
    }
    let state = data
        .pointer("/props/pageProps/state")
        .ok_or(Trouble::Changed)?;
    let entity = state
        .pointer("/data/entity")
        .cloned()
        .ok_or(Trouble::Private)?;
    let token = state
        .pointer("/settings/session/accessToken")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(Embed { entity, token })
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

/// The embed's artist line is the names joined with ", ". Splitting it back breaks a name with a
/// comma in it, but the matcher only needs the main artist to agree, and pathfinder replaces the
/// line with the real names for a playlist.
fn split_artists(line: &str) -> Vec<String> {
    line.split(", ").map(str::to_owned).collect()
}

fn track_id(uri: &str) -> Option<String> {
    uri.strip_prefix("spotify:track:").map(str::to_owned)
}

fn embed_list(kind: LinkKind, entity: &Value) -> List {
    let name = text(entity, "name")
        .or_else(|| text(entity, "title"))
        .unwrap_or_default();
    let album = (kind == LinkKind::Album).then(|| name.to_owned());
    let mut skipped = 0;
    let rows = entity
        .get("trackList")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let songs = rows
        .iter()
        .filter_map(|row| {
            let is_track = row
                .get("entityType")
                .and_then(Value::as_str)
                .unwrap_or("track")
                == "track";
            let found = is_track
                .then(|| {
                    song(
                        text(row, "uri").and_then(track_id),
                        text(row, "title")?,
                        text(row, "subtitle").map(split_artists).unwrap_or_default(),
                        album.clone(),
                        row.get("duration").and_then(Value::as_u64),
                        row.get("isExplicit").and_then(Value::as_bool),
                    )
                })
                .flatten();
            if found.is_none() {
                skipped += 1;
            }
            found
        })
        .collect();
    List {
        kind: match kind {
            LinkKind::Album => ListKind::Album,
            _ => ListKind::Playlist,
        },
        name: name.to_owned(),
        songs,
        skipped,
        truncated: false,
    }
}

fn playlist_hash() -> String {
    HEALED_HASH
        .lock()
        .ok()
        .and_then(|healed| healed.clone())
        .unwrap_or_else(|| PLAYLIST_HASH.to_owned())
}

/// Reads the current `fetchPlaylistContents` hash out of the web player's main script.
async fn heal_hash() -> Option<String> {
    let shell = get(WEB_PLAYER).await.ok()?;
    let bundle = script_address(&shell)?;
    let script = get(bundle).await.ok()?;
    let hash = query_hash(&script)?.to_owned();
    log::info!("spotify import: read the playlist query hash again");
    if let Ok(mut healed) = HEALED_HASH.lock() {
        *healed = Some(hash.clone());
    }
    Some(hash)
}

/// The address of the web player's main script in its page.
fn script_address(page: &str) -> Option<&str> {
    let start = page.find(BUNDLE_START)?;
    let rest = &page[start + BUNDLE_START.len()..];
    let hex = rest.chars().take_while(char::is_ascii_hexdigit).count();
    (hex > 0 && rest[hex..].starts_with(".js"))
        .then(|| &page[start..start + BUNDLE_START.len() + hex + 3])
}

/// The query hash the web player's script names for `fetchPlaylistContents`.
fn query_hash(script: &str) -> Option<&str> {
    let start = script.find(HASH_MARK)? + HASH_MARK.len();
    let hash = script.get(start..start + 64)?;
    hash.chars().all(|c| c.is_ascii_hexdigit()).then_some(hash)
}

async fn pathfinder_page(token: &str, uri: &str, offset: usize, hash: &str) -> Option<Value> {
    let body = serde_json::json!({
        "variables": { "uri": uri, "offset": offset, "limit": PAGE },
        "operationName": "fetchPlaylistContents",
        "extensions": { "persistedQuery": { "version": 1, "sha256Hash": hash } },
    });
    let response = music::tls::client()
        .post(PATHFINDER)
        .bearer_auth(token)
        .header(USER_AGENT, BROWSER)
        .header("app-platform", "WebPlayer")
        .json(&body)
        .timeout(TIMEOUT)
        .send()
        .await
        .inspect_err(|error| log::debug!("spotify import: pathfinder failed: {error}"))
        .ok()?;
    let value: Value = response.json().await.ok()?;
    value
        .pointer("/data/playlistV2/content")
        .is_some()
        .then_some(value)
}

/// One page: how many rows the playlist has in all, and its rows, `None` for an episode or
/// anything else that is no song.
fn parse_page(value: &Value) -> Option<(usize, Vec<Option<Song>>)> {
    let content = value.pointer("/data/playlistV2/content")?;
    let total = usize::try_from(content.get("totalCount").and_then(Value::as_u64)?).ok()?;
    let rows = content
        .get("items")?
        .as_array()?
        .iter()
        .map(|item| {
            let data = item.pointer("/itemV2/data")?;
            let uri = text(data, "uri").unwrap_or_default();
            if uri.starts_with("spotify:local:") {
                return local_song(uri);
            }
            if data.get("__typename").and_then(Value::as_str) != Some("Track") {
                return None;
            }
            let artists = data
                .pointer("/artists/items")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|artist| artist.pointer("/profile/name")?.as_str())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            song(
                track_id(uri),
                text(data, "name")?,
                artists,
                data.pointer("/albumOfTrack/name")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                data.pointer("/trackDuration/totalMilliseconds")
                    .and_then(Value::as_u64),
                data.pointer("/contentRating/label")
                    .and_then(Value::as_str)
                    .map(|label| label == "EXPLICIT"),
            )
        })
        .collect();
    Some((total, rows))
}

/// Every song of a playlist, page by page, and how many rows were no song. `None` when pathfinder
/// will not answer even with a hash read again, and the caller keeps what the embed had.
async fn pathfinder_playlist(token: &str, id: &str) -> Option<(Vec<Song>, usize)> {
    let uri = format!("spotify:playlist:{id}");
    let mut hash = playlist_hash();
    let mut songs = Vec::new();
    let mut skipped = 0;
    let mut offset = 0;
    loop {
        // Paced like the web player paging as one scrolls, not as fast as the network allows.
        if offset > 0 {
            tokio::time::sleep(Duration::from_millis(fastrand::u64(400..800))).await;
        }
        let page = match pathfinder_page(token, &uri, offset, &hash).await {
            Some(page) => page,
            // Once, and only before anything came back: a failure halfway through a long
            // playlist is the network, not the hash.
            None if offset == 0 => {
                hash = heal_hash().await.filter(|fresh| *fresh != hash)?;
                pathfinder_page(token, &uri, offset, &hash).await?
            }
            // One more try after a pause, so one dropped page does not cut a long playlist down
            // to the embed's 100.
            None => {
                tokio::time::sleep(Duration::from_secs(3)).await;
                pathfinder_page(token, &uri, offset, &hash).await?
            }
        };
        let (total, rows) = parse_page(&page)?;
        let got = rows.len();
        for row in rows {
            match row {
                Some(song) => songs.push(song),
                None => skipped += 1,
            }
        }
        offset += got;
        if got == 0 || offset >= total {
            return Some((songs, skipped));
        }
    }
}

/// `spotify:local:<artist>:<album>:<title>:<seconds>`, form-encoded: a file the owner added to a
/// playlist from their own disk. It is still a song, and often one the provider has.
pub(crate) fn local_song(uri: &str) -> Option<Song> {
    let fields: Vec<String> = uri
        .strip_prefix("spotify:local:")?
        .split(':')
        .map(|field| {
            percent_encoding::percent_decode_str(&field.replace('+', " "))
                .decode_utf8_lossy()
                .into_owned()
        })
        .collect();
    let [artist, album, title, seconds] = fields.as_slice() else {
        return None;
    };
    song(
        None,
        title,
        vec![artist.clone()],
        Some(album.clone()),
        seconds
            .parse::<u64>()
            .ok()
            .filter(|seconds| *seconds > 0)
            .map(|seconds| seconds * 1000),
        None,
    )
}

/// The Spotify id in `uri`, the id the export and a CSV name a song by.
pub(crate) fn id_of(uri: &str) -> Option<String> {
    track_id(uri)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMBED_PLAYLIST: &str = include_str!("../fixtures/spotify/embed_playlist.html");
    const EMBED_ALBUM: &str = include_str!("../fixtures/spotify/embed_album.html");
    const PATHFINDER_PAGE: &str = include_str!("../fixtures/spotify/pathfinder_playlist_page.json");

    #[test]
    fn reads_links() {
        let id = "37i9dQZF1DX4UtSsGT1Sbe";
        let want = Some((LinkKind::Playlist, id.to_owned()));
        for link in [
            "https://open.spotify.com/playlist/37i9dQZF1DX4UtSsGT1Sbe?si=abc123",
            "open.spotify.com/playlist/37i9dQZF1DX4UtSsGT1Sbe",
            "https://open.spotify.com/intl-de/playlist/37i9dQZF1DX4UtSsGT1Sbe",
            "https://open.spotify.com/embed/playlist/37i9dQZF1DX4UtSsGT1Sbe",
            "https://open.spotify.com/user/spotify/playlist/37i9dQZF1DX4UtSsGT1Sbe",
            "  spotify:playlist:37i9dQZF1DX4UtSsGT1Sbe ",
        ] {
            assert_eq!(read_link(link), want, "{link}");
        }
        assert_eq!(
            read_link("https://open.spotify.com/album/3REUXdj5OPKhuDTrTtCBU0"),
            Some((LinkKind::Album, "3REUXdj5OPKhuDTrTtCBU0".to_owned()))
        );
        assert_eq!(
            read_link("https://music.youtube.com/playlist?list=PL1"),
            None
        );
        assert_eq!(read_link("https://open.spotify.com/show/abc"), None);
        assert_eq!(read_link("https://open.spotify.com/playlist/"), None);
        assert_eq!(read_link("not a link"), None);
    }

    #[test]
    fn reads_the_embed_of_a_playlist() {
        let embed = parse_embed(EMBED_PLAYLIST).unwrap();
        assert_eq!(embed.token.as_deref(), Some("ANON-TOKEN"));
        let list = embed_list(LinkKind::Playlist, &embed.entity);
        assert_eq!(list.name, "All Out 80s");
        assert_eq!(list.kind, ListKind::Playlist);
        assert_eq!(list.songs.len(), 3);
        let first = &list.songs[0];
        assert_eq!(first.id.as_deref(), Some("6r8k1vznHrzlEKYxL4dZEe"));
        assert_eq!(first.song.title, "La Isla Bonita");
        assert_eq!(first.song.artists, ["Madonna"]);
        assert_eq!(first.song.duration, Duration::from_millis(242_733));
        assert!(first.song.album.is_empty());
    }

    #[test]
    fn reads_the_embed_of_an_album() {
        let embed = parse_embed(EMBED_ALBUM).unwrap();
        let list = embed_list(LinkKind::Album, &embed.entity);
        assert_eq!(list.kind, ListKind::Album);
        assert!(!list.songs.is_empty());
        assert!(
            list.songs
                .iter()
                .all(|song| song.song.album == "1984 (Remastered)")
        );
    }

    #[test]
    fn a_private_playlist_says_so() {
        let html = r#"<script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"status":404}}}</script>"#;
        assert_eq!(parse_embed(html).err(), Some(Trouble::Private));
        assert_eq!(parse_embed("<html></html>").err(), Some(Trouble::Changed));
    }

    #[test]
    fn reads_a_pathfinder_page() {
        let value: Value = serde_json::from_str(PATHFINDER_PAGE).unwrap();
        let (total, rows) = parse_page(&value).unwrap();
        assert_eq!(total, 150);
        assert_eq!(rows.len(), 3);
        let first = rows[0].as_ref().unwrap();
        assert_eq!(first.song.title, "Panama - 2015 Remaster");
        assert_eq!(first.song.album, "1984 (Remastered)");
        assert_eq!(first.song.artists, ["Van Halen"]);
        assert!(!first.song.explicit);
        assert!(rows[1].as_ref().unwrap().song.explicit);
        assert!(rows[2].is_none(), "an episode is no song");
    }

    #[test]
    fn finds_the_query_hash() {
        let page = r#"<script src="https://open.spotifycdn.com/cdn/build/web-player/web-player.1a2b3c.js"></script>"#;
        assert_eq!(
            script_address(page),
            Some("https://open.spotifycdn.com/cdn/build/web-player/web-player.1a2b3c.js")
        );
        let hash = "a".repeat(64);
        let script = format!(r#"x("fetchPlaylistContents","query","{hash}",y)"#);
        assert_eq!(query_hash(&script), Some(hash.as_str()));
        assert_eq!(query_hash(r#""fetchPlaylistContents","query","zz""#), None);
    }

    #[test]
    fn reads_local_files() {
        let local = local_song("spotify:local:Daft+Punk:Discovery:One+More+Time:320").unwrap();
        assert_eq!(local.song.title, "One More Time");
        assert_eq!(local.song.artists, ["Daft Punk"]);
        assert_eq!(local.song.album, "Discovery");
        assert_eq!(local.song.duration, Duration::from_secs(320));
        let accented = local_song("spotify:local:::%C3%89t%C3%A9:0").unwrap();
        assert_eq!(accented.song.title, "Été");
        assert!(accented.song.artists.is_empty());
        assert!(local_song("spotify:local:a:b").is_none());
    }
}
