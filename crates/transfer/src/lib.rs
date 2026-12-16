//! Playlists brought over from another service: what the source holds, read without signing in
//! to it. Finding each song on the listener's own provider and writing the playlist there is the
//! app's job, in `state`, since it goes through the provider the listener is signed in to.
//!
//! Only Spotify is read so far, from a shared link, from the data export Spotify sends on request,
//! or from a CSV that a tool such as Exportify wrote. The reading follows the way Limusic does it
//! (<https://github.com/SimoHypers/limusic>, GPL-3.0-or-later), whose test pages are reused here.

use std::fmt;

use music::SongRef;

mod files;
pub mod spotify;

pub use files::read_file;

/// What a list was on the service it came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Playlist,
    Album,
    /// The listener's saved songs, which comes over as a playlist of its own.
    Liked,
}

/// One song of a list, as the source describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    /// The source's own id for the song, when it names one, so a song in several lists is looked
    /// for once.
    pub id: Option<String>,
    pub song: SongRef,
}

/// One list read from the source.
#[derive(Clone, Debug)]
pub struct List {
    pub kind: ListKind,
    pub name: String,
    pub songs: Vec<Song>,
    /// Rows that are no song, such as a podcast episode, or that carry no title.
    pub skipped: usize,
    /// Only the first page could be read, so the list may hold more than `songs`.
    pub truncated: bool,
}

/// Why a source could not be read, for the app to put in the listener's words. Any other failure
/// is the network's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The link is no Spotify playlist or album.
    NotAList,
    /// The playlist is private or was deleted, so only its owner's data export holds it.
    Private,
    /// The page no longer looks the way this reads it.
    Changed,
    /// The source holds no song at all.
    Empty,
    /// The file is no export, JSON or CSV this knows.
    Unreadable,
    /// The CSV has no column for the songs' titles.
    Columns,
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAList => "the link is no playlist or album",
            Self::Private => "the playlist is private or gone",
            Self::Changed => "the page is not laid out as expected",
            Self::Empty => "there are no songs in it",
            Self::Unreadable => "the file cannot be read",
            Self::Columns => "the file has no column for the song titles",
        })
    }
}

impl std::error::Error for Trouble {}

impl Trouble {
    /// The trouble `error` carries, if it is one of these rather than the network's.
    pub fn of(error: &anyhow::Error) -> Option<Self> {
        error.downcast_ref::<Self>().copied()
    }
}

/// A song from its parts, with the empty ones left out.
pub(crate) fn song(
    id: Option<String>,
    title: &str,
    artists: Vec<String>,
    album: Option<String>,
    duration_ms: Option<u64>,
    explicit: Option<bool>,
) -> Option<Song> {
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    Some(Song {
        id,
        song: SongRef {
            title: title.to_owned(),
            artists: artists
                .into_iter()
                .map(|artist| artist.trim().to_owned())
                .filter(|artist| !artist.is_empty())
                .collect(),
            album: album.unwrap_or_default().trim().to_owned(),
            duration: std::time::Duration::from_millis(duration_ms.unwrap_or(0)),
            isrc: None,
            explicit: explicit.unwrap_or(false),
        },
    })
}
