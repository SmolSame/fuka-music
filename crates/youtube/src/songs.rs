//! The song behind a music video.
//!
//! A playlist can list the video of a song rather than the song itself, and the song is the better
//! listen: no talk before it, and an album to open. Finding it costs one search per video. Google
//! turns a network away that searches for a hundred at once, and then nothing else opens either, so
//! each list asks for a few and shows the rest as the videos they are. Every answer is kept, so a
//! list opened again gets further.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use futures::{StreamExt as _, stream};
use ytmusic::{Track, TrackKind, YtMusic};

/// How many videos one list asks about.
const ASKED: usize = 12;
/// How many searches run at once.
const AT_ONCE: usize = 3;
/// How long nothing is asked after a search was refused.
const REST: Duration = Duration::from_secs(10 * 60);

/// The song of each video by the video's id, or `None` for a video that has none.
type Known = HashMap<String, Option<Track>>;

/// The songs found so far.
#[derive(Default)]
pub(crate) struct Songs {
    /// Where they are kept between runs.
    file: Option<PathBuf>,
    /// What earlier versions kept. They also wrote down a refused search as a video without a
    /// song, so only the songs in it are taken over.
    earlier: Option<PathBuf>,
    known: Mutex<Option<Known>>,
    refused: Mutex<Option<Instant>>,
}

impl Songs {
    pub fn new(file: PathBuf, earlier: PathBuf) -> Self {
        Self {
            file: Some(file),
            earlier: Some(earlier),
            ..Self::default()
        }
    }

    /// `tracks` with the song in place of each video it is known for, after asking about a few
    /// that are not known yet. Each keeps its own title and its place in the list.
    pub async fn swapped(&self, api: &YtMusic, mut tracks: Vec<Track>) -> Vec<Track> {
        self.learn(api, &tracks).await;
        self.read(|known| {
            for track in &mut tracks {
                if let Some(song) = song_of(known, track) {
                    play_as(track, song);
                }
            }
        });
        tracks
    }

    /// `tracks` with each video replaced by the whole song, as the favourites list them.
    pub async fn resolved(&self, api: &YtMusic, mut tracks: Vec<Track>) -> Vec<Track> {
        self.learn(api, &tracks).await;
        self.read(|known| {
            for track in &mut tracks {
                if let Some(song) = song_of(known, track) {
                    *track = song.clone();
                }
            }
        });
        tracks
    }

    /// Asks for the songs of the first few videos of `tracks` that are not known yet.
    async fn learn(&self, api: &YtMusic, tracks: &[Track]) {
        if self.resting() {
            return;
        }
        let unknown = self.read(|known| unknown(known, tracks));
        if unknown.is_empty() {
            return;
        }
        let mut answers = stream::iter(unknown)
            .map(|(id, track)| async move { (id, api.resolve_song(&track).await) })
            .buffer_unordered(AT_ONCE);
        let mut learnt = false;
        while let Some((id, answer)) = answers.next().await {
            match answer {
                Ok(song) => {
                    self.read(|known| known.insert(id, song));
                    learnt = true;
                }
                Err(error) => {
                    // the rest would be refused too, and asking on only makes the block longer
                    log::warn!("youtube: stopped looking up the songs of videos: {error:#}");
                    *lock(&self.refused) = Some(Instant::now());
                    break;
                }
            }
        }
        if learnt {
            self.keep();
        }
    }

    fn resting(&self) -> bool {
        lock(&self.refused).is_some_and(|at| at.elapsed() < REST)
    }

    /// Hands `read` what is known, out of the files the first time.
    fn read<T>(&self, read: impl FnOnce(&mut Known) -> T) -> T {
        let mut known = lock(&self.known);
        read(known.get_or_insert_with(|| self.load()))
    }

    fn load(&self) -> Known {
        let parse = |file: &Option<PathBuf>| -> Option<Known> {
            let body = std::fs::read(file.as_ref()?).ok()?;
            serde_json::from_slice(&body).ok()
        };
        parse(&self.file).unwrap_or_else(|| {
            let mut earlier = parse(&self.earlier).unwrap_or_default();
            earlier.retain(|_, song| song.is_some());
            earlier
        })
    }

    fn keep(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let kept = self
            .read(|known| serde_json::to_vec(known))
            .map_err(anyhow::Error::from)
            .and_then(|body| {
                if let Some(parent) = file.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                Ok(std::fs::write(file, body)?)
            });
        if let Err(error) = kept {
            log::warn!("youtube: cannot keep the songs of videos: {error:#}");
        }
    }
}

/// The first few videos of `tracks` nothing is known about, each once.
fn unknown(known: &Known, tracks: &[Track]) -> Vec<(String, Track)> {
    let mut seen = HashSet::new();
    tracks
        .iter()
        .filter(|track| track.is_video())
        .filter_map(|track| Some((track.video_id.clone()?, track)))
        .filter(|(id, _)| !known.contains_key(id) && seen.insert(id.clone()))
        .take(ASKED)
        .map(|(id, track)| (id, track.clone()))
        .collect()
}

fn song_of<'a>(known: &'a Known, track: &Track) -> Option<&'a Track> {
    let id = track.video_id.as_ref().filter(|_| track.is_video())?;
    known.get(id)?.as_ref()
}

/// Has `track` play `song` while it goes on reading as the list wrote it.
fn play_as(track: &mut Track, song: &Track) {
    track.video_id.clone_from(&song.video_id);
    track.duration = song.duration.or(track.duration);
    track.kind = TrackKind::Song;
    if track.album.is_none() {
        track.album.clone_from(&song.album);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, kind: TrackKind) -> Track {
        Track {
            video_id: Some(id.to_owned()),
            title: format!("title of {id}"),
            kind,
            ..Track::default()
        }
    }

    #[test]
    fn a_long_list_asks_about_a_few_videos_only() {
        let mut tracks: Vec<Track> = (0..100)
            .map(|index| track(&format!("v{index}"), TrackKind::Video))
            .collect();
        tracks.insert(0, track("song", TrackKind::Song));
        tracks.insert(1, track("v0", TrackKind::Video));
        let asked = unknown(&Known::new(), &tracks);
        assert_eq!(asked.len(), ASKED);
        assert_eq!(asked[0].0, "v0");
        assert_eq!(asked[1].0, "v1");

        // the next time it goes on from there, past the videos that turned out to have no song
        let known = asked.into_iter().map(|(id, _)| (id, None)).collect();
        assert_eq!(unknown(&known, &tracks)[0].0, format!("v{ASKED}"));
    }

    #[test]
    fn a_known_song_plays_under_the_title_the_list_gave_it() {
        let known = Known::from([("v".to_owned(), Some(track("s", TrackKind::Song)))]);
        let mut video = track("v", TrackKind::Video);
        let song = song_of(&known, &video).expect("the song is known").clone();
        play_as(&mut video, &song);
        assert_eq!(video.video_id.as_deref(), Some("s"));
        assert_eq!(video.title, "title of v");
        assert!(!video.is_video());
    }

    #[test]
    fn a_refused_search_an_earlier_version_wrote_down_is_asked_again() {
        let dir = std::env::temp_dir().join(format!("fuka-songs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder to test in");
        let earlier = dir.join("resolved.json");
        let written = Known::from([
            ("refused".to_owned(), None),
            ("v".to_owned(), Some(track("s", TrackKind::Song))),
        ]);
        let body = serde_json::to_vec(&written).expect("songs to write");
        std::fs::write(&earlier, body).expect("the earlier file");

        let songs = Songs::new(dir.join("songs.json"), earlier);
        let kept: Vec<String> = songs.read(|known| known.keys().cloned().collect());
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(kept, ["v"]);
    }
}
