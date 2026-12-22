//! The songs and artists a listener never wants picked for them.

use music::{Track, TrackId};
use serde::{Deserialize, Serialize};

use crate::queue::QueueKind;

/// A song kept out, with enough of it to name it in a list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedSong {
    pub id: TrackId,
    pub name: String,
    #[serde(default)]
    pub artists: String,
}

/// What stays out of everything the app picks by itself: a station, the songs that follow the
/// queue, a shuffle and the rest of a playlist. A song the listener picks still plays.
///
/// An artist goes by name, so blocking one on a service blocks them on all. A song goes by its id,
/// since two services share no more than its title.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Blocklist {
    artists: Vec<String>,
    songs: Vec<BlockedSong>,
}

impl Blocklist {
    pub fn is_empty(&self) -> bool {
        self.artists.is_empty() && self.songs.is_empty()
    }

    /// The names of the blocked artists, the latest first.
    pub fn artists(&self) -> &[String] {
        &self.artists
    }

    /// The blocked songs, the latest first.
    pub fn songs(&self) -> &[BlockedSong] {
        &self.songs
    }

    pub fn has_artist(&self, name: &str) -> bool {
        self.artists.iter().any(|blocked| same(blocked, name))
    }

    pub fn has_song(&self, id: &TrackId) -> bool {
        self.songs.iter().any(|song| song.id == *id)
    }

    /// Blocks or allows the artist called `name`. Returns whether that changed anything, which a
    /// name with nothing in it never does.
    pub fn set_artist(&mut self, name: &str, blocked: bool) -> bool {
        let name = name.trim();
        if name.is_empty() || self.has_artist(name) == blocked {
            return false;
        }
        match blocked {
            true => self.artists.insert(0, name.to_owned()),
            false => self.artists.retain(|held| !same(held, name)),
        }
        true
    }

    /// Blocks `track`. Returns whether that changed anything, which a track without an id never
    /// does.
    pub fn block_song(&mut self, track: &Track) -> bool {
        let Some(id) = track.id.clone().filter(|id| !self.has_song(id)) else {
            return false;
        };
        self.songs.insert(
            0,
            BlockedSong {
                id,
                name: track.name.clone(),
                artists: track.artists.to_string(),
            },
        );
        true
    }

    pub fn allow_song(&mut self, id: &TrackId) -> bool {
        let held = self.songs.len();
        self.songs.retain(|song| song.id != *id);
        held != self.songs.len()
    }

    /// Whether `track` is blocked, by itself or by anyone credited on it.
    pub fn blocks(&self, track: &Track) -> bool {
        self.blocks_song(track) || self.blocks_artist_of(track)
    }

    /// Whether a queued song has to leave. One the listener queued by hand stays, and so does a
    /// blocked artist's in a collection of their own, `theirs`, since that was opened on purpose.
    pub fn drops(&self, track: &Track, kind: QueueKind, theirs: bool) -> bool {
        match kind {
            QueueKind::Queued => false,
            QueueKind::Context if theirs => self.blocks_song(track),
            QueueKind::Context | QueueKind::Suggested => self.blocks(track),
        }
    }

    fn blocks_song(&self, track: &Track) -> bool {
        track.id.as_ref().is_some_and(|id| self.has_song(id))
    }

    fn blocks_artist_of(&self, track: &Track) -> bool {
        if self.artists.is_empty() {
            return false;
        }
        match &*track.artist_refs {
            [] => credits(&track.artists).any(|name| self.has_artist(name)),
            // a lone name can be the whole line of credits
            [artist] => credits(&artist.name).any(|name| self.has_artist(name)),
            artists => artists.iter().any(|artist| self.has_artist(&artist.name)),
        }
    }
}

/// The names in a line of credits a service gave as plain text. The whole line counts as one too,
/// for a name with a comma or an ampersand of its own.
fn credits(line: &str) -> impl Iterator<Item = &str> {
    std::iter::once(line).chain(line.split([',', '&', ';']).map(str::trim))
}

fn same(left: &str, right: &str) -> bool {
    let fold =
        |name: &str| -> String { name.trim().chars().flat_map(char::to_lowercase).collect() };
    fold(left) == fold(right)
}

#[cfg(test)]
mod tests {
    use music::ArtistRef;

    use super::*;

    fn song(id: &str, artists: &[&str]) -> Track {
        Track {
            id: Some(TrackId::from(id)),
            name: id.to_owned(),
            artists: artists.join(", ").into(),
            artist_refs: artists
                .iter()
                .map(|name| ArtistRef {
                    name: (*name).to_owned(),
                    ..ArtistRef::default()
                })
                .collect(),
            ..Track::default()
        }
    }

    #[test]
    fn an_artist_is_blocked_by_name_whatever_the_case_and_as_a_guest() {
        let mut list = Blocklist::default();
        assert!(list.set_artist(" Vịnh Lặng ", true));
        assert!(!list.set_artist("VỊNH LẶNG", true));
        assert!(list.blocks(&song("a", &["Lam Thảo", "vịnh lặng"])));
        // another name that only starts the same
        assert!(!list.blocks(&song("b", &["Vịnh Lặng Band"])));
        assert!(list.set_artist("vịnh lặng", false));
        assert!(list.is_empty());
    }

    #[test]
    fn credits_without_links_are_read_apart_and_as_one_name() {
        let mut list = Blocklist::default();
        list.set_artist("Earth, Wind & Fire", true);
        list.set_artist("Lam Thảo", true);
        let plain = |artists: &str| Track {
            artists: artists.into(),
            ..Track::default()
        };
        assert!(list.blocks(&plain("Earth, Wind & Fire")));
        assert!(list.blocks(&plain("Quán Góc Phố, Lam Thảo")));
        assert!(!list.blocks(&plain("Quán Góc Phố")));
    }

    #[test]
    fn what_the_listener_chose_stays_in_the_queue() {
        let mut list = Blocklist::default();
        let track = song("a", &["Vịnh Lặng"]);
        list.set_artist("Vịnh Lặng", true);
        assert!(!list.drops(&track, QueueKind::Queued, false));
        assert!(!list.drops(&track, QueueKind::Context, true));
        assert!(list.drops(&track, QueueKind::Context, false));
        assert!(list.drops(&track, QueueKind::Suggested, true));
        // a song blocked by itself leaves its own album too
        list.block_song(&track);
        assert!(list.drops(&track, QueueKind::Context, true));
    }
}
