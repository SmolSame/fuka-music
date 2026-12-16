//! Spotify playlists brought over to the provider the listener is signed in to, such as YouTube
//! Music, with no Spotify account. `transfer` reads the lists; this finds each song here with the
//! same matcher a cross-service Session uses, then writes one playlist per list.
//!
//! An import runs in the background for minutes, so it holds its own task rather than the one
//! slot every other playlist change waits on, and a toast follows it with a ring that fills and a
//! button that stops it.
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
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::Result;
use gpui::{Context, SharedString, Task};
use logic::matching::{self, Here};
use music::features::IsrcLookup;
use music::{MusicApi, trouble};
use transfer::{List, ListKind, Trouble};

use super::{Library, Shelf};
use crate::{Outcome, Target, Toast, Toasts};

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
/// How often the toast catches up with the import.
const TICK: Duration = Duration::from_millis(500);

/// Where the lists come from.
#[derive(Clone, Debug)]
pub enum SpotifySource {
    /// A shared link to a public playlist or album.
    Link(String),
    /// Spotify's data export, one of its JSON files, or a CSV.
    File(PathBuf),
}

impl SpotifySource {
    /// The source a pasted `text` names, when it is a link to a Spotify playlist or album.
    pub fn link(text: &str) -> Option<Self> {
        use transfer::spotify::{LinkKind, read_link};
        let (kind, _) = read_link(text)?;
        matches!(kind, LinkKind::Playlist | LinkKind::Album)
            .then(|| Self::Link(text.trim().to_owned()))
    }
}

/// An import under way.
pub(super) struct Running {
    _task: Task<()>,
    stop: Arc<AtomicBool>,
}

/// How far the import has got, shared between its task and the toast.
#[derive(Default)]
struct Progress {
    /// Whether the lists are read and the songs are being looked for.
    matching: AtomicBool,
    /// Whether it waits for the hour's searches to run out.
    waiting: AtomicBool,
    looked: AtomicUsize,
    total: AtomicUsize,
}

/// What an import did.
struct Done {
    /// Each playlist written, by its id here and its name.
    made: Vec<(String, String)>,
    /// Songs found and left out, counted once however many lists hold them.
    found: usize,
    missing: usize,
    /// Whether only the first 100 songs of a playlist could be read.
    truncated: bool,
    /// Why it ended early, when the provider made it.
    cut_short: Option<String>,
    /// Whether the listener stopped it, which writes nothing.
    cancelled: bool,
}

impl Library {
    /// Whether a Spotify import is under way.
    pub fn importing_spotify(&self) -> bool {
        self.spotify.is_some()
    }

    /// Reads the lists `source` holds, finds their songs on the streaming provider and writes
    /// each list there as a new playlist. One import runs at a time, and a guest or a signed-out
    /// session cannot write playlists, so those are turned down with a toast.
    pub fn import_spotify(&mut self, source: SpotifySource, cx: &mut Context<Self>) {
        if self.spotify.is_some() {
            Toasts::show(Outcome::Failed, "spotify-import-busy", cx);
            return;
        }
        if self.refuse_guest(Shelf::Streaming, cx) {
            return;
        }
        let Some(client) = self.session.read(cx).client_of(Shelf::Streaming) else {
            Toasts::show(Outcome::Failed, "toast-playlist-signed-out", cx);
            return;
        };
        let isrc = self.feature::<dyn IsrcLookup>(Shelf::Streaming, cx);
        let liked = i18n::t!("spotify-import-liked").to_string();
        let stop = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Progress::default());

        let library = cx.entity();
        let cancel = move |cx: &mut gpui::App| {
            library.update(cx, |library, cx| library.stop_spotify_import(cx));
        };
        let toast = Toasts::post(
            Toast::new(Outcome::Loading, "spotify-import-reading")
                .cancel("common-cancel", cancel.clone())
                .on_dismiss(cancel),
            cx,
        );

        let work = {
            let (stop, progress) = (stop.clone(), progress.clone());
            self.io.spawn(async move {
                let lists = read(source).await?;
                run(lists, client, isrc, &liked, &stop, &progress).await
            })
        };
        let io_progress = progress;
        let task = cx.spawn(async move |this, cx| {
            let mut shown = (false, false);
            while !work.is_finished() {
                cx.background_executor().timer(TICK).await;
                let phase = (
                    io_progress.matching.load(Ordering::Relaxed),
                    io_progress.waiting.load(Ordering::Relaxed),
                );
                let looked = io_progress.looked.load(Ordering::Relaxed);
                let total = io_progress.total.load(Ordering::Relaxed).max(1);
                let done = looked as f32 / total as f32;
                cx.update(|cx| {
                    if phase != shown && phase.0 {
                        let key = match phase.1 {
                            true => "spotify-import-waiting",
                            false => "spotify-import-matching",
                        };
                        let cancel = {
                            let this = this.clone();
                            move |cx: &mut gpui::App| {
                                this.update(cx, |library, cx| library.stop_spotify_import(cx))
                                    .ok();
                            }
                        };
                        Toasts::settle(
                            toast,
                            Toast::new(Outcome::Loading, key)
                                .count(total)
                                .progress(done)
                                .cancel("common-cancel", cancel.clone())
                                .on_dismiss(cancel),
                            cx,
                        );
                    } else if phase.0 {
                        Toasts::progress(toast, done, cx);
                    }
                });
                shown = phase;
            }
            let result = crate::join(work).await;
            this.update(cx, |this, cx| {
                this.spotify = None;
                this.finish_spotify_import(toast, result, cx);
                cx.notify();
            })
            .ok();
        });
        self.spotify = Some(Running { _task: task, stop });
        cx.notify();
    }

    /// Stops the import under way after the song it is looking for, and writes nothing.
    pub fn stop_spotify_import(&mut self, cx: &mut Context<Self>) {
        if let Some(running) = &self.spotify {
            running.stop.store(true, Ordering::Relaxed);
            cx.notify();
        }
    }

    fn finish_spotify_import(
        &mut self,
        toast: usize,
        result: Result<Done>,
        cx: &mut Context<Self>,
    ) {
        let done = match result {
            Ok(done) => done,
            Err(error) => {
                log::warn!("library: cannot import from spotify: {error:#}");
                let key = match Trouble::of(&error) {
                    Some(Trouble::NotAList) => "spotify-import-not-a-list",
                    Some(Trouble::Private) => "spotify-import-private",
                    Some(Trouble::Changed) => "spotify-import-changed",
                    Some(Trouble::Empty) => "spotify-import-empty",
                    Some(Trouble::Unreadable) => "spotify-import-unreadable",
                    Some(Trouble::Columns) => "spotify-import-columns",
                    None => "spotify-import-failed",
                };
                let failed = Toast::new(Outcome::Failed, key);
                let failed = match Trouble::of(&error) {
                    Some(_) => failed,
                    None => failed.detail(format!("{error:#}")),
                };
                report(toast, failed, cx);
                return;
            }
        };
        if done.cancelled {
            Toasts::close(toast, cx);
            return;
        }
        if !done.made.is_empty() {
            self.read_playlists(Shelf::Streaming, cx);
        }
        let Some((first_id, first_name)) = done.made.first().cloned() else {
            let key = match done.cut_short {
                Some(_) => "spotify-import-stopped-early",
                None => "spotify-import-nothing-found",
            };
            report(toast, Toast::new(Outcome::Failed, key), cx);
            return;
        };
        let key = match (done.made.len(), done.missing) {
            (1, 0) => "spotify-import-done",
            (1, _) => "spotify-import-done-partly",
            (_, 0) => "spotify-import-done-many",
            (_, _) => "spotify-import-done-many-partly",
        };
        let target = Target::Playlist(SharedString::from(
            Shelf::Streaming.id(&first_id).text().to_string(),
        ));
        let mut finished = Toast::new(Outcome::Done, key)
            .name(match done.made.len() {
                1 => first_name,
                made => made.to_string(),
            })
            .count(done.missing)
            .target((done.made.len() == 1).then_some(target))
            .lasting();
        if done.truncated {
            finished = finished.note("spotify-import-truncated");
        } else if done.cut_short.is_some() {
            finished = finished.note("spotify-import-cut-short");
        }
        log::info!(
            "library: imported {} playlists from spotify, {} songs found and {} left out",
            done.made.len(),
            done.found,
            done.missing
        );
        report(toast, finished, cx);
    }
}

/// Reads every list `source` holds. A file is read on a blocking thread.
async fn read(source: SpotifySource) -> Result<Vec<List>> {
    match source {
        SpotifySource::Link(link) => Ok(vec![transfer::spotify::fetch(&link).await?]),
        SpotifySource::File(path) => {
            tokio::task::spawn_blocking(move || transfer::read_file(&path)).await?
        }
    }
}

/// A song's key, so a song in several lists is looked for once: the source's id when it names
/// one, otherwise its title and artists.
fn key(song: &transfer::Song) -> String {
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
async fn run(
    lists: Vec<List>,
    client: Arc<dyn MusicApi>,
    isrc: Option<Arc<dyn IsrcLookup>>,
    liked: &str,
    stop: &AtomicBool,
    progress: &Progress,
) -> Result<Done> {
    let truncated = lists.iter().any(|list| list.truncated);
    let mut wanted: Vec<(String, &transfer::Song)> = Vec::new();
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
                log::warn!("library: spotify import cannot look a song up: {reason}");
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

/// Replaces the toast that followed the import with what it came to. The listener may have
/// dismissed that one, so a new toast is shown rather than the old one settled.
fn report(toast: usize, outcome: Toast, cx: &mut Context<Library>) {
    Toasts::close(toast, cx);
    Toasts::post(outcome, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: Option<&str>, title: &str, artist: &str) -> transfer::Song {
        transfer::Song {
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
