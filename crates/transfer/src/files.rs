//! Lists read from a file: Spotify's data export, one of the JSON files inside it, or a CSV from
//! a tool such as Exportify, TuneMyMusic or Soundiiz. Nothing here touches the network.
//!
//! The export ("Account data" on spotify.com/account/privacy) is the one source that holds every
//! playlist, private ones included, and the saved songs.

use std::io::Read as _;
use std::path::Path;

use anyhow::{Context as _, Result};
use music::Isrc;
use serde::Deserialize;
use serde_json::Value;

use crate::spotify::{id_of, local_song};
use crate::{List, ListKind, Song, Trouble, song};

/// The largest file read, far past any real export, so a wrong pick cannot fill the memory.
const MOST_BYTES: u64 = 512 * 1024 * 1024;
/// The name of the saved songs when the file does not give one. The app shows its own words.
pub(crate) const LIKED_NAME: &str = "Liked Songs";

/// Reads every list in the file at `path`, leaving out the empty ones.
pub fn read_file(path: &Path) -> Result<Vec<List>> {
    let size = std::fs::metadata(path)
        .with_context(|| format!("cannot open {}", path.display()))?
        .len();
    if size > MOST_BYTES {
        return Err(Trouble::Unreadable.into());
    }
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("Spotify");
    let is_csv = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("csv"));
    read_bytes(&bytes, stem, is_csv)
}

fn read_bytes(bytes: &[u8], stem: &str, is_csv: bool) -> Result<Vec<List>> {
    let mut lists = Vec::new();
    if bytes.starts_with(b"PK\x03\x04") {
        read_zip(bytes, &mut lists)?;
    } else if is_csv {
        read_csv(bytes, stem, &mut lists)?;
    } else {
        read_json(bytes, &mut lists)?;
    }
    lists.retain(|list| !list.songs.is_empty());
    if lists.is_empty() {
        return Err(Trouble::Empty.into());
    }
    Ok(lists)
}

// --- the data export ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct ExportPlaylists {
    #[serde(default)]
    playlists: Vec<ExportPlaylist>,
}

#[derive(Deserialize)]
struct ExportPlaylist {
    #[serde(default)]
    name: String,
    #[serde(default)]
    items: Vec<ExportItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportItem {
    #[serde(default)]
    track: Option<ExportTrack>,
    #[serde(default)]
    local_track: Option<ExportLocal>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportTrack {
    #[serde(default)]
    track_name: String,
    #[serde(default)]
    artist_name: String,
    #[serde(default)]
    album_name: String,
    #[serde(default)]
    track_uri: String,
}

#[derive(Deserialize)]
struct ExportLocal {
    #[serde(default)]
    uri: String,
}

/// `YourLibrary.json`. Its saved albums and followed artists stay behind: saving or following
/// hundreds at once is the bulk engagement a service's spam filters look for.
#[derive(Deserialize)]
struct ExportLibrary {
    #[serde(default)]
    tracks: Vec<LibraryTrack>,
}

#[derive(Deserialize)]
struct LibraryTrack {
    #[serde(default)]
    artist: String,
    #[serde(default)]
    album: String,
    #[serde(default)]
    track: String,
    #[serde(default)]
    uri: String,
}

fn non_empty(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn list(kind: ListKind, name: String, rows: Vec<Option<Song>>) -> List {
    let skipped = rows.iter().filter(|row| row.is_none()).count();
    List {
        kind,
        name,
        songs: rows.into_iter().flatten().collect(),
        skipped,
        truncated: false,
    }
}

fn read_playlists(parsed: ExportPlaylists, lists: &mut Vec<List>) {
    for playlist in parsed.playlists {
        let rows = playlist
            .items
            .into_iter()
            .map(|item| match (item.track, item.local_track) {
                (Some(track), _) => song(
                    id_of(&track.track_uri),
                    &track.track_name,
                    non_empty(&track.artist_name).into_iter().collect(),
                    non_empty(&track.album_name),
                    None,
                    None,
                ),
                (None, Some(local)) => local_song(&local.uri),
                // An episode, a chapter of an audiobook, or a row exported blank.
                _ => None,
            })
            .collect();
        lists.push(list(ListKind::Playlist, playlist.name, rows));
    }
}

fn read_library(parsed: ExportLibrary, lists: &mut Vec<List>) {
    if parsed.tracks.is_empty() {
        return;
    }
    let rows = parsed
        .tracks
        .into_iter()
        .map(|track| {
            song(
                id_of(&track.uri),
                &track.track,
                non_empty(&track.artist).into_iter().collect(),
                non_empty(&track.album),
                None,
                None,
            )
        })
        .collect();
    // First, ahead of the playlists: it is the list someone switching cares about most.
    lists.insert(0, list(ListKind::Liked, LIKED_NAME.to_owned(), rows));
}

/// One JSON file of the export, told apart by its keys rather than its name, so a renamed file
/// still reads.
fn read_json(bytes: &[u8], lists: &mut Vec<List>) -> Result<()> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| Trouble::Unreadable)?;
    if value.get("playlists").is_some() {
        read_playlists(serde_json::from_value(value)?, lists);
    } else if value.get("tracks").is_some() {
        read_library(serde_json::from_value(value)?, lists);
    } else {
        return Err(Trouble::Unreadable.into());
    }
    Ok(())
}

/// The export as Spotify sends it: `Playlist1.json`, `Playlist2.json`, … and `YourLibrary.json`
/// under a folder whose name has changed over the years.
fn read_zip(bytes: &[u8], lists: &mut Vec<List>) -> Result<()> {
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| Trouble::Unreadable)?;
    let base = |name: &str| name.rsplit('/').next().unwrap_or(name).to_owned();
    let mut names: Vec<String> = archive
        .file_names()
        .filter(|name| {
            let base = base(name);
            (base.starts_with("Playlist") && base.ends_with(".json")) || base == "YourLibrary.json"
        })
        .map(str::to_owned)
        .collect();
    // By number, so Playlist10 comes after Playlist9 and the playlists keep Spotify's order. The
    // saved songs go last, since reading them puts them first.
    let number = |name: &str| -> u32 {
        base(name)
            .trim_start_matches("Playlist")
            .trim_end_matches(".json")
            .parse()
            .unwrap_or(0)
    };
    names.sort_by_key(|name| {
        (
            name.ends_with("YourLibrary.json"),
            number(name),
            name.clone(),
        )
    });
    for name in names {
        let mut file = archive.by_name(&name)?;
        if file.size() > MOST_BYTES {
            return Err(Trouble::Unreadable.into());
        }
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;
        read_json(&buffer, lists)?;
    }
    Ok(())
}

// --- CSV ---------------------------------------------------------------------------------------

/// A header with everything but its letters dropped, lowercased: "Artist Name(s)" reads as
/// "artistnames".
fn header_key(header: &str) -> String {
    header
        .chars()
        .filter(char::is_ascii_alphabetic)
        .map(|letter| letter.to_ascii_lowercase())
        .collect()
}

fn column(headers: &[String], names: &[&str]) -> Option<usize> {
    names
        .iter()
        .find_map(|name| headers.iter().position(|header| header == name))
}

/// "3:45", "225000" in milliseconds or "225" in seconds.
fn parse_duration(text: &str) -> Option<u64> {
    let text = text.trim();
    if let Some((minutes, seconds)) = text.split_once(':') {
        let minutes: u64 = minutes.trim().parse().ok()?;
        let seconds: u64 = seconds.trim().parse().ok()?;
        return Some((minutes * 60 + seconds) * 1000);
    }
    let number = text.parse::<f64>().ok()?;
    if !number.is_finite() || number <= 0.0 {
        return None;
    }
    let number = number as u64;
    Some(match number > 10_000 {
        true => number,
        false => number * 1000,
    })
}

fn read_csv(bytes: &[u8], stem: &str, lists: &mut Vec<List>) -> Result<()> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(bytes);
    let headers: Vec<String> = reader
        .headers()
        .map_err(|_| Trouble::Unreadable)?
        .iter()
        .map(header_key)
        .collect();
    let title = column(
        &headers,
        &["trackname", "title", "songname", "name", "song", "track"],
    )
    .ok_or(Trouble::Columns)?;
    let artist = column(
        &headers,
        &["artistnames", "artistname", "artists", "artist"],
    );
    let album = column(&headers, &["albumname", "album"]);
    let duration = column(
        &headers,
        &[
            "durationms",
            "trackdurationms",
            "duration",
            "length",
            "time",
        ],
    );
    let explicit = column(&headers, &["explicit"]);
    let uri = column(&headers, &["trackuri", "spotifyid", "spotifyuri", "uri"]);
    let isrc = column(&headers, &["isrc"]);
    let playlist = column(&headers, &["playlistname", "playlist"]);

    // One CSV can hold several playlists, told apart by a column, kept in the order first seen.
    let mut found: Vec<(String, Vec<Option<Song>>)> = Vec::new();
    for record in reader.records().flatten() {
        let get = |at: Option<usize>| {
            at.and_then(|at| record.get(at))
                .map(str::trim)
                .unwrap_or_default()
        };
        let name = non_empty(get(playlist)).unwrap_or_else(|| stem.to_owned());
        let artists = get(artist);
        let separator = match artists.contains(';') {
            true => ';',
            false => ',',
        };
        let id = get(uri);
        let id = id_of(id).or_else(|| {
            (id.len() == 22 && id.chars().all(|c| c.is_ascii_alphanumeric())).then(|| id.to_owned())
        });
        let explicit = match get(explicit).to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" => Some(true),
            "false" | "no" | "0" => Some(false),
            _ => None,
        };
        let row = song(
            id,
            get(Some(title)),
            artists.split(separator).filter_map(non_empty).collect(),
            non_empty(get(album)),
            parse_duration(get(duration)),
            explicit,
        )
        .map(|mut row| {
            row.song.isrc = Isrc::read(get(isrc));
            row
        });
        match found.iter_mut().find(|(seen, _)| *seen == name) {
            Some((_, rows)) => rows.push(row),
            None => found.push((name, vec![row])),
        }
    }
    lists.extend(
        found
            .into_iter()
            .map(|(name, rows)| list(ListKind::Playlist, name, rows)),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::time::Duration;

    use super::*;

    fn export_zip() -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut archive = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            archive
                .start_file("Spotify Account Data/YourLibrary.json", options)
                .unwrap();
            archive
                .write_all(
                    br#"{"tracks":[{"artist":"Madonna","album":"True Blue","track":"La Isla Bonita","uri":"spotify:track:6r8k1vznHrzlEKYxL4dZEe"}],
                    "albums":[{"artist":"Van Halen","album":"1984","uri":"spotify:album:x"}],"artists":[]}"#,
                )
                .unwrap();
            archive
                .start_file("Spotify Account Data/Playlist1.json", options)
                .unwrap();
            archive
                .write_all(
                    br#"{"playlists":[{"name":"Road trip","items":[
                    {"track":{"trackName":"Panama","artistName":"Van Halen","albumName":"1984","trackUri":"spotify:track:05RgAMGypEvqhNs5hPCbMS"},"episode":null,"localTrack":null},
                    {"track":null,"episode":{"episodeName":"Pod"},"localTrack":null},
                    {"track":null,"episode":null,"localTrack":{"uri":"spotify:local:Daft+Punk:Discovery:One+More+Time:320"}}
                ]},{"name":"Empty","items":[]}]}"#,
                )
                .unwrap();
            for (file, name) in [("Playlist10", "Tenth"), ("Playlist2", "Second")] {
                archive
                    .start_file(format!("Spotify Account Data/{file}.json"), options)
                    .unwrap();
                let json = format!(
                    r#"{{"playlists":[{{"name":"{name}","items":[{{"track":{{"trackName":"Jump","artistName":"Van Halen","albumName":"1984","trackUri":"spotify:track:7N3PAbqfTjSEU1edb2tY8j"}}}}]}}]}}"#
                );
                archive.write_all(json.as_bytes()).unwrap();
            }
            archive
                .start_file("Spotify Account Data/Userdata.json", options)
                .unwrap();
            archive.write_all(b"{}").unwrap();
            archive.finish().unwrap();
        }
        buffer.into_inner()
    }

    #[test]
    fn reads_the_data_export() {
        let lists = read_bytes(&export_zip(), "my_spotify_data", false).unwrap();
        let names: Vec<&str> = lists.iter().map(|list| list.name.as_str()).collect();
        assert_eq!(names, [LIKED_NAME, "Road trip", "Second", "Tenth"]);
        assert_eq!(lists[0].kind, ListKind::Liked);
        assert_eq!(
            lists[0].songs[0].id.as_deref(),
            Some("6r8k1vznHrzlEKYxL4dZEe")
        );
        let road = &lists[1];
        assert_eq!(road.songs.len(), 2);
        assert_eq!(road.skipped, 1);
        assert_eq!(road.songs[1].song.title, "One More Time");
    }

    #[test]
    fn reads_one_json_file_of_the_export() {
        let json = br#"{"playlists":[{"name":"Mix","items":[{"track":{"trackName":"Jump","artistName":"Van Halen","albumName":"1984","trackUri":"spotify:track:7N3PAbqfTjSEU1edb2tY8j"}}]}]}"#;
        let lists = read_bytes(json, "Playlist1", false).unwrap();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].songs[0].song.artists, ["Van Halen"]);
        let wrong = read_bytes(b"{}", "x", false).unwrap_err();
        assert_eq!(Trouble::of(&wrong), Some(Trouble::Unreadable));
    }

    #[test]
    fn reads_csv_exports() {
        let exportify = "\u{feff}Track URI,Track Name,Artist Name(s),Album Name,Duration (ms),Explicit,ISRC\n\
            spotify:track:05RgAMGypEvqhNs5hPCbMS,Panama,\"Van Halen\",1984,210226,false,USWB10400044\n\
            spotify:track:abc,Collab,\"Future, Metro Boomin\",We Don't Trust You,183000,true,\n";
        let lists = read_bytes(exportify.as_bytes(), "Road Trip", true).unwrap();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].name, "Road Trip");
        let songs = &lists[0].songs;
        assert_eq!(songs[0].id.as_deref(), Some("05RgAMGypEvqhNs5hPCbMS"));
        assert_eq!(songs[0].song.duration, Duration::from_millis(210_226));
        assert_eq!(
            songs[0].song.isrc.as_ref().map(Isrc::as_str),
            Some("USWB10400044")
        );
        assert_eq!(songs[1].song.artists, ["Future", "Metro Boomin"]);
        assert!(songs[1].song.explicit);
        assert!(songs[1].song.isrc.is_none());

        let several = "Track name,Artist name,Album,Playlist name\n\
            Panama,Van Halen,1984,Rock\n\
            Jump,Van Halen,1984,Rock\n\
            Vogue,Madonna,I'm Breathless,Pop\n";
        let lists = read_bytes(several.as_bytes(), "export", true).unwrap();
        let names: Vec<&str> = lists.iter().map(|list| list.name.as_str()).collect();
        assert_eq!(names, ["Rock", "Pop"]);

        let wrong = read_bytes(b"foo,bar\n1,2\n", "x", true).unwrap_err();
        assert_eq!(Trouble::of(&wrong), Some(Trouble::Columns));
        assert_eq!(parse_duration("3:45"), Some(225_000));
        assert_eq!(parse_duration("225"), Some(225_000));
        assert_eq!(parse_duration("-1"), None);
    }
}
