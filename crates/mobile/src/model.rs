//! What the Android side is handed: flat copies of the core's models, with ids as plain text.

use std::time::Duration;

use logic::blocklist::Blocklist;
use logic::queue::QueueKind;
use music::{
    Album, ArtistRef, GenreItem, GenreSection, ItemId, Lyrics, Playlist, SavedArtist, Track,
    TrackId, UNKNOWN_ARTIST,
};
use serde::{Deserialize, Serialize};

/// A song as a row shows it. One without an `id` cannot be played.
#[derive(Clone, Debug, Serialize, Deserialize, uniffi::Record)]
pub struct Song {
    pub id: Option<String>,
    pub title: String,
    pub artists: String,
    pub artist_id: Option<String>,
    pub album: String,
    pub album_id: Option<String>,
    pub cover: Option<String>,
    pub duration_ms: u64,
    pub playable: bool,
    pub explicit: bool,
    /// Each artist by itself, for what goes by one name rather than the line of all of them.
    #[serde(default)]
    pub credits: Vec<String>,
    /// Whether it is a file on the phone, which has no page on YouTube and nothing to download.
    #[serde(default)]
    pub local: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum CardKind {
    Song,
    Album,
    Artist,
    Playlist,
}

/// A playlist of music files, which is kept on the phone alone.
#[derive(Clone, Debug, uniffi::Record)]
pub struct LocalPlaylist {
    pub id: String,
    pub name: String,
    pub cover: Option<String>,
    pub songs: u32,
}

impl From<&Playlist> for LocalPlaylist {
    fn from(playlist: &Playlist) -> Self {
        Self {
            id: playlist.id.text().to_string(),
            name: playlist.name.clone(),
            cover: playlist.cover.clone(),
            songs: playlist.track_count,
        }
    }
}

/// What adding files to a local playlist came to. `id` is the playlist's.
#[derive(Clone, Debug, uniffi::Record)]
pub struct Added {
    pub id: String,
    pub added: u32,
    /// How many of the files are gone or are no music the app plays.
    pub skipped: u32,
}

/// One card of a shelf or a library list. `song` is set on a song's card alone.
#[derive(Clone, Debug, uniffi::Record)]
pub struct Card {
    pub kind: CardKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub cover: Option<String>,
    pub song: Option<Song>,
}

/// What a shelf is, for the ones the app names itself. `title` is empty on those.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ShelfKind {
    QuickPicks,
    ListenAgain,
    /// One that YouTube Music names.
    Titled,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct Shelf {
    pub kind: ShelfKind,
    pub title: String,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug, Default, uniffi::Record)]
pub struct SearchPage {
    pub songs: Vec<Song>,
    pub albums: Vec<Card>,
    pub artists: Vec<Card>,
    pub playlists: Vec<Card>,
}

/// An album or a playlist with its songs. `editable` says whether songs can be added and removed.
#[derive(Clone, Debug, uniffi::Record)]
pub struct CollectionPage {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub cover: Option<String>,
    pub songs: Vec<Song>,
    pub editable: bool,
    /// Whether it is a playlist of files on the phone.
    pub local: bool,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct ArtistPage {
    pub id: String,
    pub name: String,
    pub cover: Option<String>,
    pub songs: Vec<Song>,
    pub albums: Vec<Card>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct Profile {
    pub name: String,
    pub avatar: Option<String>,
    pub guest: bool,
}

/// One account or channel of the browser session, to be picked during a sign-in.
#[derive(Clone, Debug, uniffi::Record)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub detail: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Phase {
    Idle,
    Loading,
    Playing,
    Paused,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// What plays now. `position_ms` is where it was as this was made, and moves on with the clock
/// while `phase` is `Playing`.
#[derive(Clone, Debug, uniffi::Record)]
pub struct Now {
    pub song: Option<Song>,
    pub phase: Phase,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub liked: bool,
    pub has_next: bool,
    pub has_previous: bool,
    /// Whether playback stops once this song ends.
    pub last: bool,
    /// How fast it plays, in percent of its own speed.
    pub speed: u32,
    /// What the song was played from, such as the name of its playlist.
    pub from: Option<String>,
}

/// The songs and artists the app never picks by itself.
#[derive(Clone, Debug, uniffi::Record)]
pub struct Blocked {
    pub artists: Vec<String>,
    pub songs: Vec<BlockedSong>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct BlockedSong {
    pub id: String,
    pub title: String,
    pub artists: String,
}

impl From<&Blocklist> for Blocked {
    fn from(list: &Blocklist) -> Self {
        Self {
            artists: list.artists().to_vec(),
            songs: list
                .songs()
                .iter()
                .map(|song| BlockedSong {
                    id: song.id.to_string(),
                    title: song.name.clone(),
                    artists: song.artists.clone(),
                })
                .collect(),
        }
    }
}

/// One upcoming song. `uid` names this place in the queue, so a song queued twice has two.
#[derive(Clone, Debug, uniffi::Record)]
pub struct QueueRow {
    pub uid: String,
    pub song: Song,
    /// Whether it follows as a suggestion rather than from what the listener chose.
    pub suggested: bool,
}

/// How good a stream to fetch, in the levels YouTube serves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
pub enum Quality {
    #[default]
    High,
    Normal,
    Low,
}

impl From<Quality> for music::Quality {
    fn from(quality: Quality) -> Self {
        match quality {
            Quality::High => Self::High,
            Quality::Normal => Self::Normal,
            Quality::Low => Self::Low,
        }
    }
}

/// What the listener can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(default)]
pub struct Settings {
    /// Whether similar songs follow once the queue runs low.
    pub autoplay: bool,
    /// How many seconds one song fades into the next, zero for none.
    pub crossfade_seconds: u32,
    pub normalisation: bool,
    /// What to fetch on Wi-Fi, and on a network that counts the data.
    pub wifi_quality: Quality,
    pub metered_quality: Quality,
    /// Whether downloads wait for a network that does not count the data.
    pub download_on_wifi_only: bool,
    /// Whether the app looks for a newer version of itself once a day.
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autoplay: true,
            crossfade_seconds: 5,
            normalisation: true,
            wifi_quality: Quality::High,
            metered_quality: Quality::Normal,
            download_on_wifi_only: true,
            check_updates: true,
        }
    }
}

/// Where a song stands on its way to the phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum DownloadState {
    Waiting,
    Running,
    Done,
    /// YouTube would not serve it. Downloading it again tries once more.
    Failed,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct DownloadRow {
    pub song: Song,
    pub state: DownloadState,
}

/// An album or a playlist that was downloaded whole.
#[derive(Clone, Debug, uniffi::Record)]
pub struct DownloadedSet {
    pub card: Card,
    pub songs: u32,
    pub done: u32,
}

/// Everything downloaded or on its way, newest first.
#[derive(Clone, Debug, Default, uniffi::Record)]
pub struct DownloadsPage {
    pub sets: Vec<DownloadedSet>,
    pub songs: Vec<DownloadRow>,
}

/// Why downloads that are left do not go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Hold {
    /// They do go on.
    Nothing,
    /// There is no network, or nobody is signed in.
    Offline,
    /// The network counts the data, which the settings keep downloads off.
    Metered,
    /// YouTube asked to slow down.
    Resting,
}

/// How far the downloads under way have got.
#[derive(Clone, Debug, uniffi::Record)]
pub struct DownloadProgress {
    /// The songs of this run, and how many of them are in.
    pub total: u32,
    pub done: u32,
    /// How much of all of it is in, from 0 to 1.
    pub fraction: f32,
    pub hold: Hold,
}

/// How far a Spotify import has got. `total` is zero while the lists are being read.
#[derive(Clone, Copy, Debug, uniffi::Record)]
pub struct ImportProgress {
    pub looked: u32,
    pub total: u32,
    /// Whether it waits for the hour to pass, having searched as much as is safe in one.
    pub waiting: bool,
}

/// What a Spotify import came to.
#[derive(Clone, Debug, uniffi::Enum)]
pub enum ImportOutcome {
    /// It made the playlists named `names`, the first of which has the id `first`. `cut_short`
    /// says YouTube stopped it early, and `truncated` that Spotify showed only a first part.
    Made {
        first: String,
        names: Vec<String>,
        found: u32,
        missing: u32,
        truncated: bool,
        cut_short: bool,
    },
    /// None of the songs turned up, or YouTube stopped it before any did.
    Nothing { cut_short: bool },
    /// The listener stopped it, which writes nothing.
    Cancelled,
    /// The link or the file cannot be read.
    Unreadable { why: ImportTrouble },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ImportTrouble {
    NotAList,
    Private,
    Changed,
    Empty,
    File,
}

impl From<transfer::Trouble> for ImportTrouble {
    fn from(trouble: transfer::Trouble) -> Self {
        match trouble {
            transfer::Trouble::NotAList => Self::NotAList,
            transfer::Trouble::Private => Self::Private,
            transfer::Trouble::Changed => Self::Changed,
            transfer::Trouble::Empty => Self::Empty,
            transfer::Trouble::Unreadable | transfer::Trouble::Columns => Self::File,
        }
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct LyricsRow {
    /// When the line is sung, or `None` in lyrics without timing.
    pub at_ms: Option<u64>,
    pub text: String,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct LyricsPage {
    pub source: String,
    pub rows: Vec<LyricsRow>,
}

impl From<&Track> for Song {
    fn from(track: &Track) -> Self {
        // a file's artist and album have no page to open
        let page = |id: &ItemId| (!id.is_local()).then(|| id.text().to_string());
        Self {
            id: track.id.as_ref().map(ToString::to_string),
            title: track.name.clone(),
            artists: match track.artists.as_ref() {
                UNKNOWN_ARTIST => String::new(),
                artists => artists.to_owned(),
            },
            artist_id: track
                .artist_refs
                .iter()
                .find_map(|artist| artist.id.as_ref())
                .and_then(page),
            album: track.album.to_string(),
            album_id: track.album_id.as_ref().and_then(page),
            cover: track.cover.as_deref().map(str::to_owned),
            duration_ms: track.duration.as_millis() as u64,
            playable: track.playable && track.id.is_some(),
            explicit: track.explicit,
            credits: track
                .artist_refs
                .iter()
                .map(|artist| artist.name.clone())
                .filter(|name| name != UNKNOWN_ARTIST)
                .collect(),
            local: track.id.as_ref().is_some_and(|id| id.local().is_some()),
        }
    }
}

/// A song handed back from the screen, as the queue keeps it.
impl From<Song> for Track {
    fn from(song: Song) -> Self {
        let names = match song.credits.is_empty() {
            true => vec![song.artists.clone()],
            false => song.credits,
        };
        let mut page = song.artist_id.map(ItemId::provider);
        let refs = names
            .into_iter()
            .map(|name| ArtistRef {
                name,
                id: page.take(),
                ..ArtistRef::default()
            })
            .collect();
        Self {
            id: song.id.map(TrackId::from),
            name: song.title,
            playable: song.playable,
            artist_refs: refs,
            artists: song.artists.into(),
            album: song.album.into(),
            album_id: song.album_id.map(ItemId::provider),
            cover: song.cover.map(Into::into),
            duration: Duration::from_millis(song.duration_ms),
            explicit: song.explicit,
            ..Self::default()
        }
    }
}

impl From<&Album> for Card {
    fn from(album: &Album) -> Self {
        let year = (album.year > 0).then(|| album.year.to_string());
        Self {
            kind: CardKind::Album,
            id: album.id.text().to_string(),
            title: album.name.clone(),
            subtitle: joined([Some(album.artists.clone()), year]),
            cover: album.cover.clone().or_else(|| album.cover_large.clone()),
            song: None,
        }
    }
}

impl From<&Playlist> for Card {
    fn from(playlist: &Playlist) -> Self {
        Self {
            kind: CardKind::Playlist,
            id: playlist.id.text().to_string(),
            title: playlist.name.clone(),
            subtitle: playlist.owner.clone(),
            cover: playlist.cover.clone(),
            song: None,
        }
    }
}

impl From<&SavedArtist> for Card {
    fn from(artist: &SavedArtist) -> Self {
        Self {
            kind: CardKind::Artist,
            id: artist.id.text().to_string(),
            title: artist.name.clone(),
            subtitle: String::new(),
            cover: artist.cover.clone(),
            song: None,
        }
    }
}

impl Card {
    /// The card of a song, or `None` for one that cannot be played.
    pub fn of_track(track: &Track) -> Option<Self> {
        let song = Song::from(track);
        Some(Self {
            kind: CardKind::Song,
            id: song.id.clone()?,
            title: song.title.clone(),
            subtitle: song.artists.clone(),
            cover: song.cover.clone(),
            song: Some(song),
        })
    }

    /// The card of a shelf's item. A genre has no page here, so it gets none.
    fn of(item: &GenreItem) -> Option<Self> {
        match item {
            GenreItem::Playlist(playlist) => Some(playlist.into()),
            GenreItem::Album(album) => Some(album.into()),
            GenreItem::Artist(artist) => Some(artist.into()),
            GenreItem::Track(track) => Self::of_track(track),
            GenreItem::Genre(_) => None,
        }
    }
}

impl Shelf {
    /// The shelf of the songs YouTube Music picked to start with, or `None` when there are none.
    pub fn quick_picks(tracks: &[Track]) -> Option<Self> {
        let cards = tracks.iter().filter_map(Card::of_track).collect();
        Self::filled(ShelfKind::QuickPicks, "", cards)
    }

    /// The shelf of what was played lately, or `None` when nothing was.
    pub fn listen_again(items: &[GenreItem]) -> Option<Self> {
        let cards = items.iter().filter_map(Card::of).collect();
        Self::filled(ShelfKind::ListenAgain, "", cards)
    }

    pub fn of_section(section: &GenreSection) -> Option<Self> {
        let cards = section.items.iter().filter_map(Card::of).collect();
        Self::filled(ShelfKind::Titled, &section.title, cards)
    }

    fn filled(kind: ShelfKind, title: &str, cards: Vec<Card>) -> Option<Self> {
        (!cards.is_empty()).then(|| Self {
            kind,
            title: title.to_owned(),
            cards,
        })
    }
}

impl QueueRow {
    pub fn new(uid: &str, track: &Track, kind: Option<QueueKind>) -> Self {
        Self {
            uid: uid.to_owned(),
            song: track.into(),
            suggested: kind == Some(QueueKind::Suggested),
        }
    }
}

impl LyricsPage {
    pub fn of(source: &str, lyrics: &Lyrics) -> Self {
        let rows = match lyrics {
            Lyrics::Synced { lines } => lines
                .iter()
                .map(|line| LyricsRow {
                    at_ms: Some(line.start.as_millis() as u64),
                    text: line.text.clone(),
                })
                .collect(),
            Lyrics::Plain { text, .. } => text
                .lines()
                .map(|line| LyricsRow {
                    at_ms: None,
                    text: line.to_owned(),
                })
                .collect(),
        };
        Self {
            source: source.to_owned(),
            rows,
        }
    }
}

pub fn songs(tracks: &[Track]) -> Vec<Song> {
    tracks.iter().map(Song::from).collect()
}

pub fn cards<'a, T>(items: &'a [T]) -> Vec<Card>
where
    Card: From<&'a T>,
{
    items.iter().map(Card::from).collect()
}

/// The parts that say something, with a dot between them.
fn joined(parts: [Option<String>; 2]) -> String {
    let parts: Vec<String> = parts
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn a_song_keeps_each_artist_across_the_screen() {
        let mut list = Blocklist::default();
        list.set_artist("Second", true);
        let artist = |name: &str, id: Option<&str>| ArtistRef {
            name: name.to_owned(),
            id: id.map(ItemId::provider),
            ..ArtistRef::default()
        };
        let track = Track {
            artists: "First, Second".into(),
            artist_refs: Arc::from([artist("First", Some("one")), artist("Second", None)]),
            ..Track::default()
        };

        let back = Track::from(Song::from(&track));

        assert_eq!(back.artist_refs, track.artist_refs);
        assert!(list.blocks(&back));
    }
}
