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

use crate::{List, ListKind};

/// The gap between two searches, picked anew each time so they never fall in step.
const SEARCH_GAP_MS: (u64, u64) = (1_200, 2_000);
/// A longer break after this many searches.
const BREAK_EVERY: usize = 40;
const BREAK_MS: (u64, u64) = (15_000, 25_000);
/// The most searches in any hour.
const SEARCHES_PER_HOUR: usize = 600;
const HOUR: Duration = Duration::from_secs(3_600);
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

async fn pause(range: (u64, u64)) {
    tokio::time::sleep(Duration::from_millis(fastrand::u64(range.0..=range.1))).await;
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
    let mut wanted: Vec<(String, &crate::Song)> = Vec::new();
    let mut seen = HashSet::new();
    for song in lists.iter().flat_map(|list| &list.songs) {
        let key = key(song);
        if seen.insert(key.clone()) {
            wanted.push((key, song));
        }
    }
    progress.total.store(wanted.len(), Ordering::Relaxed);
    progress.matching.store(true, Ordering::Relaxed);

    let here = Here {
        api: client.as_ref(),
        isrc: isrc.as_deref(),
    };
    let mut found: HashMap<String, String> = HashMap::new();
    let mut missing = 0;
    let mut cut_short = None;
    let mut failures = 0;
    let mut hour = (Instant::now(), 0usize);
    for (at, (key, song)) in wanted.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Ok(Done::cancelled());
        }
        if at > 0 {
            match at % BREAK_EVERY {
                0 => pause(BREAK_MS).await,
                _ => pause(SEARCH_GAP_MS).await,
            }
        }
        if hour.0.elapsed() >= HOUR {
            hour = (Instant::now(), 0);
        }
        if hour.1 >= SEARCHES_PER_HOUR {
            progress.waiting.store(true, Ordering::Relaxed);
            let left = HOUR.saturating_sub(hour.0.elapsed());
            let until = Instant::now() + left;
            while Instant::now() < until && !stop.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            progress.waiting.store(false, Ordering::Relaxed);
            hour = (Instant::now(), 0);
            if stop.load(Ordering::Relaxed) {
                return Ok(Done::cancelled());
            }
        }
        hour.1 += 1;
        match matching::find(&song.song, here).await {
            Ok(Some(hit)) => {
                failures = 0;
                match hit.track.id {
                    Some(id) => {
                        found.insert(key.clone(), id.to_string());
                    }
                    None => missing += 1,
                }
            }
            Ok(None) => {
                failures = 0;
                missing += 1;
            }
            Err(error) => {
                let reason = format!("{error:#}");
                log::warn!("transfer: cannot look a song up: {reason}");
                missing += 1;
                failures += 1;
                if trouble::busy(&reason) || trouble::blocked(&reason) {
                    cut_short = Some(reason);
                    break;
                }
                if failures >= FAILURES_IN_A_ROW {
                    cut_short = Some(reason);
                    break;
                }
            }
        }
        progress.looked.store(at + 1, Ordering::Relaxed);
    }

    if stop.load(Ordering::Relaxed) {
        return Ok(Done::cancelled());
    }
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
                pause(WRITE_GAP_MS).await;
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
