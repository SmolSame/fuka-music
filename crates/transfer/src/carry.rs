//! Writes the lists read from Spotify on the provider the listener is signed in to, such as
//! YouTube Music: finds each song there with the matcher a cross-service Session uses, then makes
//! one playlist per list.
//!
//! Every request leaves from the listener's own connection and, for the writes, their own
//! account, and a provider such as YouTube flags both for volume: a flagged connection is a bot
//! check on every song played afterwards, not only on the import. So the import goes slower than
//! it could, on purpose:
//!
//! - one search at a time, every 1.2 to 2 seconds, and a break of 15 to 25 seconds after 40;
//! - at most 600 searches in an hour, after which it waits for the hour to pass;
//! - one write per list after the searches, with a pause between lists;
//! - the first sign that the provider minds, or a run of failed searches, stops it, and every
//!   song already found is still written. Only the listener's own Cancel writes nothing.
//!
//! The pacing follows what Limusic settled on after its own users were flagged.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::Result;
use logic::matching::{self, Here};
use music::features::IsrcLookup;
use music::{MusicApi, trouble};
use tokio::sync::Mutex;

use crate::{List, ListKind};

/// The gap between two searches, picked anew each time so they never fall in step.
const SEARCH_GAP_MS: (u64, u64) = (1_200, 2_000);
/// A longer break after this many searches.
const BREAK_EVERY: usize = 40;
const BREAK_MS: (u64, u64) = (15_000, 25_000);
/// The most searches in any hour.
const SEARCHES_PER_HOUR: usize = 600;
const HOUR: Duration = Duration::from_secs(3_600);
/// How soon a wait notices that it was stopped.
const STOP_POLL: Duration = Duration::from_millis(500);
/// The gap between the writes of two lists.
const WRITE_GAP_MS: (u64, u64) = (3_000, 5_000);
/// How many searches may fail in a row before the import gives up on the provider.
const FAILURES_IN_A_ROW: usize = 3;
/// The most songs one playlist takes on YouTube Music. A longer list is split.
const PLAYLIST_MOST: usize = 5_000;

/// How far the import has got, shared between its task and whoever shows it.
#[derive(Default)]
pub struct Progress {
    /// Whether the lists are read and the songs are being looked for.
    pub matching: AtomicBool,
    /// Whether it waits for the hour's searches to run out.
    pub waiting: AtomicBool,
    pub looked: AtomicUsize,
    pub total: AtomicUsize,
}

/// What an import did.
pub struct Done {
    /// Each playlist written, by its id here and its name.
    pub made: Vec<(String, String)>,
    /// Songs found and left out, counted once however many lists hold them.
    pub found: usize,
    pub missing: usize,
    /// Whether only the first 100 songs of a playlist could be read.
    pub truncated: bool,
    /// Why it ended early, when the provider made it.
    pub cut_short: Option<String>,
    /// The key of every song looked for and answered, found or not.
    pub answered: Vec<String>,
    /// Whether the listener stopped it, which writes nothing.
    pub cancelled: bool,
}

/// A song's key, so a song in several lists is looked for once: the source's id when it names
/// one, otherwise its title and artists.
fn key(song: &crate::Song) -> String {
    match &song.id {
        Some(id) => id.clone(),
        None => format!(
            "{}\u{1f}{}",
            song.song.title.to_lowercase(),
            song.song.artists.join("\u{1f}").to_lowercase()
        ),
    }
}

fn between(range: (u64, u64)) -> Duration {
    Duration::from_millis(fastrand::u64(range.0..=range.1))
}

/// When the last searches went out. There is one for the whole app, so an import and the playlists
/// that are followed keep to one pace between them.
struct Pace {
    last: Option<Instant>,
    /// Searches since the last break.
    run: usize,
    hour: Option<Instant>,
    /// Searches since `hour` began.
    spent: usize,
}

static PACE: Mutex<Pace> = Mutex::const_new(Pace {
    last: None,
    run: 0,
    hour: None,
    spent: 0,
});

impl Pace {
    /// Waits until another search may go out. Returns `false` once `stop` is set.
    async fn turn(&mut self, stop: &AtomicBool, progress: &Progress) -> bool {
        if self.hour.is_none_or(|began| began.elapsed() >= HOUR) {
            self.hour = Some(Instant::now());
            self.spent = 0;
        }
        if let Some(began) = self.hour
            && self.spent >= SEARCHES_PER_HOUR
        {
            progress.waiting.store(true, Ordering::Relaxed);
            let went_on = rest(began + HOUR, stop).await;
            progress.waiting.store(false, Ordering::Relaxed);
            if !went_on {
                return false;
            }
            self.hour = Some(Instant::now());
            self.spent = 0;
        }
        if let Some(last) = self.last {
            let gap = match self.run >= BREAK_EVERY {
                true => between(BREAK_MS),
                false => between(SEARCH_GAP_MS),
            };
            if self.run >= BREAK_EVERY || last.elapsed() >= Duration::from_millis(BREAK_MS.1) {
                self.run = 0;
            }
            if !rest(last + gap, stop).await {
                return false;
            }
        }
        self.last = Some(Instant::now());
        self.run += 1;
        self.spent += 1;
        !stop.load(Ordering::Relaxed)
    }
}

/// Waits until `until`, or `false` as soon as `stop` is set.
async fn rest(until: Instant, stop: &AtomicBool) -> bool {
    loop {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        tokio::time::sleep(left.min(STOP_POLL)).await;
    }
}

/// What looking for songs came to.
#[derive(Default)]
struct Looked {
    /// The id here of each song found, by its key.
    found: HashMap<String, String>,
    /// The key of every song looked for and answered, found or not.
    answered: Vec<String>,
    missing: usize,
    cut_short: Option<String>,
    cancelled: bool,
}

/// The songs of `songs` with their keys, each once and without those `known` already holds.
fn wanted<'a>(
    songs: impl IntoIterator<Item = &'a crate::Song>,
    known: &HashSet<String>,
) -> Vec<(String, &'a crate::Song)> {
    let mut seen = HashSet::new();
    songs
        .into_iter()
        .map(|song| (key(song), song))
        .filter(|(key, _)| !known.contains(key) && seen.insert(key.clone()))
        .collect()
}

/// Looks for each of `wanted` here, at the pace the module describes.
async fn look(
    wanted: &[(String, &crate::Song)],
    client: &dyn MusicApi,
    isrc: Option<&dyn IsrcLookup>,
    stop: &AtomicBool,
    progress: &Progress,
) -> Looked {
    progress.total.store(wanted.len(), Ordering::Relaxed);
    progress.matching.store(true, Ordering::Relaxed);

    let here = Here { api: client, isrc };
    let mut looked = Looked::default();
    let mut failures = 0;
    for (at, (key, song)) in wanted.iter().enumerate() {
        if !PACE.lock().await.turn(stop, progress).await {
            looked.cancelled = true;
            return looked;
        }
        match matching::find(&song.song, here).await {
            Ok(hit) => {
                failures = 0;
                looked.answered.push(key.clone());
                match hit.and_then(|hit| hit.track.id) {
                    Some(id) => {
                        looked.found.insert(key.clone(), id.to_string());
                    }
                    None => looked.missing += 1,
                }
            }
            Err(error) => {
                let reason = format!("{error:#}");
                log::warn!("transfer: cannot look a song up: {reason}");
                looked.missing += 1;
                failures += 1;
                if trouble::busy(&reason)
                    || trouble::blocked(&reason)
                    || failures >= FAILURES_IN_A_ROW
                {
                    looked.cut_short = Some(reason);
                    break;
                }
            }
        }
        progress.looked.store(at + 1, Ordering::Relaxed);
    }
    looked.cancelled = stop.load(Ordering::Relaxed);
    looked
}

/// Finds the songs of `lists` here and writes one playlist per list.
pub async fn run(
    lists: Vec<List>,
    client: Arc<dyn MusicApi>,
    isrc: Option<Arc<dyn IsrcLookup>>,
    liked: &str,
    stop: &AtomicBool,
    progress: &Progress,
) -> Result<Done> {
    let truncated = lists.iter().any(|list| list.truncated);
    let wanted = wanted(lists.iter().flat_map(|list| &list.songs), &HashSet::new());
    let looked = look(&wanted, &*client, isrc.as_deref(), stop, progress).await;
    if looked.cancelled {
        return Ok(Done::cancelled());
    }
    let Looked {
        found,
        answered,
        missing,
        cut_short,
        ..
    } = looked;
    let mut made = Vec::new();
    for list in &lists {
        let mut ids: Vec<String> = Vec::new();
        for song in &list.songs {
            if let Some(id) = found.get(&key(song))
                && !ids.contains(id)
            {
                ids.push(id.clone());
            }
        }
        if ids.is_empty() {
            continue;
        }
        let name = match list.kind {
            ListKind::Liked => liked.to_owned(),
            ListKind::Playlist | ListKind::Album => list.name.clone(),
        };
        let parts = ids.chunks(PLAYLIST_MOST).count();
        for (part, chunk) in ids.chunks(PLAYLIST_MOST).enumerate() {
            if !made.is_empty() {
                tokio::time::sleep(between(WRITE_GAP_MS)).await;
            }
            let title = match (parts, part) {
                (1, _) | (_, 0) => name.clone(),
                (_, part) => format!("{name} ({})", part + 1),
            };
            let id = client.create_playlist(&title).await?;
            client.add_tracks_to_playlist(&id, chunk).await?;
            made.push((id, title));
        }
    }
    Ok(Done {
        made,
        found: found.len(),
        missing,
        truncated,
        cut_short,
        answered,
        cancelled: false,
    })
}

/// What bringing a playlist up to date did.
#[derive(Default)]
pub struct Update {
    /// How many songs were added.
    pub added: usize,
    /// The key of every new song looked for and answered, found or not, which the next update
    /// need not look for again.
    pub answered: Vec<String>,
    /// Why it ended early, when the provider made it.
    pub cut_short: Option<String>,
    /// Whether it was stopped, which writes nothing.
    pub cancelled: bool,
}

/// Adds to `playlist` the songs of `list` whose keys `known` does not hold. Songs that left the
/// list stay in the playlist, and one the listener already put there is not added twice.
pub async fn update(
    list: &List,
    known: &HashSet<String>,
    playlist: &str,
    client: &dyn MusicApi,
    isrc: Option<&dyn IsrcLookup>,
    stop: &AtomicBool,
) -> Result<Update> {
    let wanted = wanted(&list.songs, known);
    if wanted.is_empty() {
        return Ok(Update::default());
    }
    // read first, so a playlist that is gone fails before anything is searched for
    let held: HashSet<String> = client
        .playlist_tracks(playlist)
        .await?
        .into_iter()
        .filter_map(|track| Some(track.id?.to_string()))
        .collect();
    let looked = look(&wanted, client, isrc, stop, &Progress::default()).await;
    if looked.cancelled {
        return Ok(Update {
            cancelled: true,
            ..Update::default()
        });
    }
    let mut ids: Vec<String> = Vec::new();
    for (key, _) in &wanted {
        if let Some(id) = looked.found.get(key)
            && !held.contains(id)
            && !ids.contains(id)
        {
            ids.push(id.clone());
        }
    }
    if !ids.is_empty() {
        client.add_tracks_to_playlist(playlist, &ids).await?;
    }
    Ok(Update {
        added: ids.len(),
        answered: looked.answered,
        cut_short: looked.cut_short,
        cancelled: false,
    })
}

impl Done {
    fn cancelled() -> Self {
        Self {
            made: Vec::new(),
            found: 0,
            missing: 0,
            truncated: false,
            cut_short: None,
            answered: Vec::new(),
            cancelled: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: Option<&str>, title: &str, artist: &str) -> crate::Song {
        crate::Song {
            id: id.map(str::to_owned),
            song: music::SongRef {
                title: title.to_owned(),
                artists: vec![artist.to_owned()],
                album: String::new(),
                duration: Duration::ZERO,
                isrc: None,
                explicit: false,
            },
        }
    }

    #[test]
    fn an_update_looks_only_for_songs_that_are_new() {
        let songs = [
            song(Some("a"), "Old", "Van Halen"),
            song(Some("b"), "New", "Van Halen"),
            song(Some("b"), "New", "Van Halen"),
        ];
        let known = HashSet::from(["a".to_owned()]);
        let keys: Vec<_> = wanted(&songs, &known)
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        assert_eq!(keys, ["b"]);
    }

    #[test]
    fn a_song_is_keyed_by_its_id_or_its_name() {
        assert_eq!(key(&song(Some("abc"), "Jump", "Van Halen")), "abc");
        assert_eq!(
            key(&song(None, "Jump", "Van Halen")),
            key(&song(None, "JUMP", "van halen"))
        );
        assert_ne!(
            key(&song(None, "Jump", "Van Halen")),
            key(&song(None, "Jump", "Pointer Sisters"))
        );
    }
}
