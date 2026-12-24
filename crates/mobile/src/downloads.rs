//! Songs kept on the phone to play with no network.
//!
//! The audio lives in the same sealed vault the desktop app uses, in the app's private storage.
//! This keeps the list of what the listener asked for, with the titles and covers a page needs
//! while YouTube is out of reach, and fetches what is missing through the running engine.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, ensure};
use music::vault::{MASTER, Shelf, Vault};
use music::{Fraction, TrackId, trouble};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use youtube::YouTubeProvider;

use crate::core::Inner;
use crate::model::{
    Card, CardKind, CollectionPage, DownloadProgress, DownloadRow, DownloadState, DownloadedSet,
    DownloadsPage, Hold, Song,
};

/// How many songs download at once.
pub const AT_ONCE: usize = 2;
/// How much of the phone the songs that only played may take, so a replay costs no data.
const CACHE: u64 = 512 << 20;
/// How long the downloads rest after YouTube refuses one for asking too much. Each refusal in a
/// row doubles it, up to `LONGEST_REST`.
const FIRST_REST: Duration = Duration::from_secs(15);
const LONGEST_REST: Duration = Duration::from_secs(10 * 60);
/// How long a download that lost the network waits before it tries again by itself.
const RECONNECT: Duration = Duration::from_secs(20);
/// What a download says when the engine it ran in was replaced.
const ENGINE_GONE: &str = "the playback engine";
/// The size covers are kept at, enough for the player page.
const COVER_EDGE: u32 = 720;
/// How long a fetcher with nothing to do waits at most. It is woken when there is something.
const IDLE: Duration = Duration::from_secs(60 * 60);
/// How long one cover may take.
const COVER_PATIENCE: Duration = Duration::from_secs(20);

/// One song the listener asked for.
#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    song: Song,
    /// Whether it was picked by itself, so it stays when an album holding it goes.
    single: bool,
    /// Counts up with every song, which is the order they are fetched in.
    added: u64,
    /// What `added` was as the songs it came with were picked. The page puts the newest of these
    /// first and keeps the songs of one in their order.
    #[serde(default)]
    batch: u64,
}

/// An album or a playlist downloaded whole.
#[derive(Clone, Serialize, Deserialize)]
struct Set {
    kind: CardKind,
    id: String,
    title: String,
    subtitle: String,
    cover: Option<String>,
    songs: Vec<String>,
    added: u64,
}

/// What is kept on disk of all this.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    songs: HashMap<String, Entry>,
    sets: Vec<Set>,
    count: u64,
}

#[derive(Default)]
struct Work {
    book: Book,
    /// The songs whose audio is whole on the phone.
    done: HashSet<String>,
    running: HashMap<String, Fraction>,
    failed: HashSet<String>,
    /// The songs of the run under way, so its progress does not start over with each of them.
    run: HashSet<String>,
    refusals: u32,
    resting: Option<Instant>,
    /// Until when a download that found no network keeps the next ones from trying.
    lost: Option<Instant>,
}

pub struct Downloads {
    list: PathBuf,
    covers: PathBuf,
    vault: Arc<Vault>,
    shelf: Shelf,
    work: Mutex<Work>,
    /// Counts up whenever there may be something new to do.
    nudge: watch::Sender<u64>,
}

impl Downloads {
    /// The downloads under `folder`, with the cache of played songs under `cache`.
    pub fn open(folder: &Path, cache: &Path) -> Self {
        let vault = Arc::new(Vault::new(
            cache.join("vault"),
            folder.join("downloads"),
            CACHE,
        ));
        match key(&folder.join("vault.key"), &vault) {
            Ok(master) => vault.unlock(&master),
            Err(error) => {
                vault.stay_locked();
                log::warn!("mobile: nothing can be downloaded: {error:#}");
            }
        }
        let shelf = vault.shelf("youtube");
        let list = folder.join("downloads.json");
        let book = read(&list);
        let done = book
            .songs
            .keys()
            .filter(|id| shelf.holds(id))
            .cloned()
            .collect();
        Self {
            list,
            covers: folder.join("covers"),
            vault,
            shelf,
            work: Mutex::new(Work {
                book,
                done,
                ..Work::default()
            }),
            nudge: watch::Sender::new(0),
        }
    }

    pub fn vault(&self) -> Arc<Vault> {
        self.vault.clone()
    }

    /// Whether song `id` plays with no network.
    pub fn holds(&self, id: &str) -> bool {
        self.work().done.contains(id)
    }

    /// Tries again at once, as after the network changed.
    pub fn retry(&self) {
        self.work().lost = None;
        self.nudge();
    }

    /// Wakes the fetchers to look for something to do.
    fn nudge(&self) {
        self.nudge.send_modify(|count| *count += 1);
    }

    /// Adds songs the listener picked.
    pub fn add(&self, songs: Vec<Song>) {
        let mut work = self.work();
        let batch = work.book.count;
        for song in songs {
            work.enlist(song, true, batch);
        }
        self.save(&work);
        drop(work);
        self.nudge();
    }

    /// Adds a whole album or playlist, or brings a downloaded one up to date.
    pub fn add_set(&self, page: CollectionPage, kind: CardKind) {
        let mut work = self.work();
        let batch = work.book.count;
        let songs = page
            .songs
            .into_iter()
            .filter_map(|song| work.enlist(song, false, batch))
            .collect();
        work.book.count += 1;
        let added = work.book.count;
        work.book
            .sets
            .retain(|set| !(set.kind == kind && set.id == page.id));
        work.book.sets.push(Set {
            kind,
            id: page.id,
            title: page.title,
            subtitle: page.subtitle,
            cover: page.cover,
            songs,
            added,
        });
        self.prune(&mut work);
        self.save(&work);
        drop(work);
        self.nudge();
    }

    /// Removes one song, out of the albums and playlists it was downloaded with too.
    pub fn remove(&self, id: &str) {
        let mut work = self.work();
        if let Some(entry) = work.book.songs.get_mut(id) {
            entry.single = false;
        }
        for set in &mut work.book.sets {
            set.songs.retain(|song| song != id);
        }
        work.book.sets.retain(|set| !set.songs.is_empty());
        self.prune(&mut work);
        self.save(&work);
        drop(work);
        self.nudge();
    }

    /// Removes an album or playlist, with the songs nothing else asked for.
    pub fn remove_set(&self, kind: CardKind, id: &str) {
        let mut work = self.work();
        work.book
            .sets
            .retain(|set| !(set.kind == kind && set.id == id));
        self.prune(&mut work);
        self.save(&work);
        drop(work);
        self.nudge();
    }

    /// Gives up on everything that is not in yet. An album keeps the songs it already has.
    pub fn stop(&self) {
        let mut work = self.work();
        let Work { book, done, .. } = &mut *work;
        for (id, entry) in &mut book.songs {
            entry.single &= done.contains(id);
        }
        for set in &mut book.sets {
            set.songs.retain(|song| done.contains(song));
        }
        book.sets.retain(|set| !set.songs.is_empty());
        self.prune(&mut work);
        self.save(&work);
        drop(work);
        self.nudge();
    }

    /// Drops the songs neither the listener nor a set asks for any more.
    fn prune(&self, work: &mut Work) {
        let gone: Vec<String> = {
            let kept: HashSet<&String> = work.book.sets.iter().flat_map(|set| &set.songs).collect();
            work.book
                .songs
                .iter()
                .filter(|(id, entry)| !entry.single && !kept.contains(id))
                .map(|(id, _)| id.clone())
                .collect()
        };
        for id in gone {
            work.book.songs.remove(&id);
            work.done.remove(&id);
            work.failed.remove(&id);
            work.run.remove(&id);
            self.shelf.discard(&id);
            if let Some(cover) = self.cover_file(&id) {
                std::fs::remove_file(cover).ok();
            }
        }
    }

    pub fn page(&self) -> DownloadsPage {
        let work = self.work();
        let mut sets: Vec<&Set> = work.book.sets.iter().collect();
        sets.sort_by_key(|set| std::cmp::Reverse(set.added));
        let mut songs: Vec<(&String, &Entry)> = work.book.songs.iter().collect();
        songs.sort_by_key(|(_, entry)| (std::cmp::Reverse(entry.batch), entry.added));
        DownloadsPage {
            sets: sets
                .into_iter()
                .map(|set| DownloadedSet {
                    card: Card {
                        kind: set.kind,
                        id: set.id.clone(),
                        title: set.title.clone(),
                        subtitle: set.subtitle.clone(),
                        cover: self.set_cover(set),
                        song: None,
                    },
                    songs: set.songs.len() as u32,
                    done: set
                        .songs
                        .iter()
                        .filter(|song| work.done.contains(*song))
                        .count() as u32,
                })
                .collect(),
            songs: songs
                .into_iter()
                .map(|(id, entry)| DownloadRow {
                    song: self.at_home(&entry.song),
                    state: work.state(id),
                })
                .collect(),
        }
    }

    /// The downloaded copy of an album or playlist page, with the songs that are in.
    pub fn collection(&self, kind: CardKind, id: &str) -> Option<CollectionPage> {
        let work = self.work();
        let set = work
            .book
            .sets
            .iter()
            .find(|set| set.kind == kind && set.id == id)?;
        Some(CollectionPage {
            id: set.id.clone(),
            title: set.title.clone(),
            subtitle: set.subtitle.clone(),
            cover: self.set_cover(set),
            songs: set
                .songs
                .iter()
                .filter(|song| work.done.contains(*song))
                .filter_map(|song| work.book.songs.get(song))
                .map(|entry| self.at_home(&entry.song))
                .collect(),
            editable: false,
            local: false,
        })
    }

    /// How far the downloads have got, or `None` with nothing left to fetch. `hold` is what the
    /// network says, which a rest comes on top of.
    pub fn progress(&self, hold: Hold) -> Option<DownloadProgress> {
        let work = self.work();
        if work.idle() {
            return None;
        }
        let total = work.run.len().max(1);
        let done = work.run.iter().filter(|id| work.done.contains(*id)).count();
        let under_way: f32 = work.running.values().filter_map(Fraction::get).sum();
        let hold = match hold {
            _ if !work.running.is_empty() => Hold::Nothing,
            Hold::Nothing if left(work.lost).is_some() => Hold::Offline,
            Hold::Nothing if left(work.resting).is_some() => Hold::Resting,
            hold => hold,
        };
        Some(DownloadProgress {
            total: total as u32,
            done: done as u32,
            fraction: ((done as f32 + under_way) / total as f32).min(1.),
            hold,
        })
    }

    /// What the cache of played songs and the downloads take, in bytes.
    pub fn usage(&self) -> (u64, u64) {
        self.vault.usage()
    }

    /// The song with its cover on the phone, when that is kept.
    fn at_home(&self, song: &Song) -> Song {
        let cover = song
            .id
            .as_deref()
            .and_then(|id| self.kept_cover(id))
            .or_else(|| song.cover.clone());
        Song {
            cover,
            ..song.clone()
        }
    }

    fn set_cover(&self, set: &Set) -> Option<String> {
        self.kept_cover(&format!("set-{}", set.id))
            .or_else(|| set.cover.clone())
            .or_else(|| set.songs.first().and_then(|song| self.kept_cover(song)))
    }

    fn kept_cover(&self, id: &str) -> Option<String> {
        let file = self.cover_file(id)?;
        file.is_file().then(|| format!("file://{}", file.display()))
    }

    /// Where the cover of `id` is kept. `None` for an id that makes no safe file name.
    fn cover_file(&self, id: &str) -> Option<PathBuf> {
        let safe = !id.is_empty()
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
        safe.then(|| self.covers.join(id))
    }

    /// Keeps the cover at `url` under `id`, unless it is there already.
    async fn keep_cover(&self, id: &str, url: &str) -> Result<()> {
        let Some(file) = self.cover_file(id).filter(|file| !file.is_file()) else {
            return Ok(());
        };
        if !url.starts_with("http") {
            return Ok(());
        }
        let mut urls = YouTubeProvider::covers(url, COVER_EDGE)
            .into_iter()
            .peekable();
        let body = loop {
            let Some(url) = urls.next() else {
                return Ok(());
            };
            let answer = music::tls::client()
                .get(url)
                .timeout(COVER_PATIENCE)
                .send()
                .await?;
            if answer.status() == reqwest::StatusCode::NOT_FOUND && urls.peek().is_some() {
                continue;
            }
            break answer.error_for_status()?.bytes().await?;
        };
        tokio::fs::create_dir_all(&self.covers).await?;
        let partial = file.with_extension("partial");
        tokio::fs::write(&partial, body).await?;
        tokio::fs::rename(&partial, &file).await?;
        Ok(())
    }

    /// Takes the next song to fetch, unless the downloads are resting.
    fn take(&self) -> Option<(String, Fraction)> {
        let mut work = self.work();
        if work.wait().is_some() {
            return None;
        }
        let id = work.next()?;
        let fraction = Fraction::default();
        work.run.insert(id.clone());
        work.running.insert(id.clone(), fraction.clone());
        Some((id, fraction))
    }

    /// Files what became of the download of `id`.
    fn finish(&self, id: &str, result: Result<()>) {
        let mut work = self.work();
        work.running.remove(id);
        match result {
            // it was removed while it was on its way
            Ok(()) if !work.book.songs.contains_key(id) => self.shelf.discard(id),
            Ok(()) => {
                work.refusals = 0;
                work.done.insert(id.to_owned());
            }
            Err(error) => {
                let reason = format!("{error:#}");
                log::warn!("mobile: cannot download {id}: {reason}");
                if error.is::<music::Throttled>()
                    || trouble::busy(&reason)
                    || trouble::blocked(&reason)
                {
                    let rest = FIRST_REST * 2u32.saturating_pow(work.refusals.min(8));
                    work.refusals += 1;
                    work.resting = Some(Instant::now() + rest.min(LONGEST_REST));
                } else if trouble::offline(&reason) {
                    work.lost = Some(Instant::now() + RECONNECT);
                } else if reason.contains(ENGINE_GONE) {
                    // a fresh engine took over, as when headphones were plugged in, and takes it on
                } else {
                    work.failed.insert(id.to_owned());
                }
            }
        }
        if work.idle() {
            work.run.clear();
        }
    }

    fn work(&self) -> MutexGuard<'_, Work> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes the list while it is still locked, so two changes cannot land in the wrong order.
    fn save(&self, work: &Work) {
        let partial = self.list.with_extension("partial");
        let saved = serde_json::to_vec(&work.book)
            .map_err(anyhow::Error::from)
            .and_then(|body| Ok(std::fs::write(&partial, body)?))
            .and_then(|()| Ok(std::fs::rename(&partial, &self.list)?));
        if let Err(error) = saved {
            log::warn!("mobile: cannot save the downloads: {error:#}");
        }
    }
}

impl Work {
    /// Puts `song` on the list and answers its id, or `None` for one that cannot be played.
    fn enlist(&mut self, song: Song, single: bool, batch: u64) -> Option<String> {
        let id = song.id.clone().filter(|_| song.playable)?;
        self.failed.remove(&id);
        match self.book.songs.get_mut(&id) {
            Some(entry) => entry.single |= single,
            None => {
                self.book.count += 1;
                let added = self.book.count;
                self.book.songs.insert(
                    id.clone(),
                    Entry {
                        song,
                        single,
                        added,
                        batch,
                    },
                );
            }
        }
        if !self.done.contains(&id) {
            self.run.insert(id.clone());
        }
        Some(id)
    }

    /// The song asked for the longest that nothing is fetching yet.
    fn next(&self) -> Option<String> {
        self.book
            .songs
            .iter()
            .filter(|(id, _)| self.state(id) == DownloadState::Waiting)
            .min_by_key(|(_, entry)| entry.added)
            .map(|(id, _)| id.clone())
    }

    fn state(&self, id: &str) -> DownloadState {
        if self.done.contains(id) {
            DownloadState::Done
        } else if self.running.contains_key(id) {
            DownloadState::Running
        } else if self.failed.contains(id) {
            DownloadState::Failed
        } else {
            DownloadState::Waiting
        }
    }

    /// Whether nothing is being fetched or waiting to be.
    fn idle(&self) -> bool {
        self.running.is_empty() && self.next().is_none()
    }

    /// How long until the next song may be asked for, when that is not now.
    fn wait(&self) -> Option<Duration> {
        left(self.resting).max(left(self.lost))
    }
}

/// How long it is until `until`, or `None` once that has passed.
fn left(until: Option<Instant>) -> Option<Duration> {
    until
        .map(|until| until.saturating_duration_since(Instant::now()))
        .filter(|left| !left.is_zero())
}

/// Fetches one song after another for as long as the core lives. `AT_ONCE` of these run.
pub async fn fetch(inner: Weak<Inner>) {
    let Some(mut nudged) = inner
        .upgrade()
        .map(|inner| inner.downloads.nudge.subscribe())
    else {
        return;
    };
    loop {
        nudged.borrow_and_update();
        let Some(core) = inner.upgrade() else {
            return;
        };
        let job = core
            .download_player()
            .and_then(|player| Some((player, core.downloads.take()?)));
        let Some((player, (id, fraction))) = job else {
            let wait = core.downloads.work().wait().unwrap_or(IDLE);
            drop(core);
            tokio::select! {
                change = nudged.changed() => if change.is_err() { return },
                () = tokio::time::sleep(wait) => {}
            }
            continue;
        };
        core.listener.on_downloads();
        let result = player.download(&TrackId::from(id.clone()), fraction).await;
        let whole = result.is_ok();
        core.downloads.finish(&id, result);
        if whole {
            core.downloads.keep_covers(&id).await;
        }
        core.listener.on_downloads();
    }
}

impl Downloads {
    /// Keeps the covers of song `id` and of the sets it is in.
    async fn keep_covers(&self, id: &str) {
        let mut wanted: Vec<(String, String)> = Vec::new();
        {
            let work = self.work();
            if let Some(url) = work
                .book
                .songs
                .get(id)
                .and_then(|entry| entry.song.cover.clone())
            {
                wanted.push((id.to_owned(), url));
            }
            for set in &work.book.sets {
                if let Some(url) = set
                    .cover
                    .clone()
                    .filter(|_| set.songs.iter().any(|s| s == id))
                {
                    wanted.push((format!("set-{}", set.id), url));
                }
            }
        }
        for (name, url) in wanted {
            if let Err(error) = self.keep_cover(&name, &url).await {
                log::warn!("mobile: cannot keep a cover: {error:#}");
            }
        }
    }
}

/// The list kept at `path`. One that does not read is set aside rather than written over.
fn read(path: &Path) -> Book {
    let Ok(body) = std::fs::read(path) else {
        return Book::default();
    };
    serde_json::from_slice(&body).unwrap_or_else(|error| {
        log::warn!("mobile: the downloads do not read: {error}");
        std::fs::rename(path, path.with_extension("unread")).ok();
        Book::default()
    })
}

/// The key the vault is sealed under, made on the first run. Android keeps the file to the app
/// alone, and the backup rules leave it out.
fn key(path: &Path, vault: &Vault) -> Result<Vec<u8>> {
    match std::fs::read(path) {
        Ok(master) => {
            ensure!(master.len() == MASTER, "the vault key has the wrong length");
            return Ok(master);
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).context("cannot read the vault key"),
    }
    // nothing sealed under a lost key opens again, so those files only take up room
    if vault.holds_downloads() {
        vault.forget_downloads();
    }
    let master = Vault::new_master()?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path).context("cannot make the vault key")?;
    std::io::Write::write_all(&mut file, &master).context("cannot write the vault key")?;
    Ok(master.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> Song {
        Song {
            id: Some(id.to_owned()),
            title: id.to_owned(),
            artists: String::new(),
            artist_id: None,
            album: String::new(),
            album_id: None,
            cover: None,
            duration_ms: 1000,
            playable: true,
            explicit: false,
            credits: Vec::new(),
            local: false,
        }
    }

    fn page(id: &str, songs: &[&str]) -> CollectionPage {
        CollectionPage {
            id: id.to_owned(),
            title: id.to_owned(),
            subtitle: String::new(),
            cover: None,
            songs: songs.iter().map(|id| song(id)).collect(),
            editable: false,
            local: false,
        }
    }

    /// A folder of its own for one test, gone when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("fuka-{name}-{}", std::process::id()));
            std::fs::remove_dir_all(&path).ok();
            std::fs::create_dir_all(&path).expect("a folder for the test");
            Self(path)
        }

        fn open(&self) -> Downloads {
            Downloads::open(&self.0, &self.0.join("cache"))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    fn waiting(downloads: &Downloads) -> Vec<String> {
        let mut ids: Vec<String> = downloads
            .page()
            .songs
            .into_iter()
            .filter_map(|row| row.song.id)
            .collect();
        ids.sort();
        ids
    }

    #[test]
    fn a_song_stays_while_anything_asks_for_it() {
        let folder = Folder::new("stays");
        let downloads = folder.open();
        downloads.add_set(page("one", &["a", "b"]), CardKind::Album);
        downloads.add_set(page("two", &["b", "c"]), CardKind::Playlist);
        downloads.add(vec![song("a")]);
        downloads.remove_set(CardKind::Album, "one");
        assert_eq!(waiting(&downloads), ["a", "b", "c"]);
        downloads.remove_set(CardKind::Playlist, "two");
        assert_eq!(waiting(&downloads), ["a"]);
        downloads.remove("a");
        assert!(waiting(&downloads).is_empty());
    }

    #[test]
    fn the_list_comes_back_after_a_restart() {
        let folder = Folder::new("restart");
        folder
            .open()
            .add_set(page("one", &["a", "b"]), CardKind::Album);
        let downloads = folder.open();
        assert_eq!(waiting(&downloads), ["a", "b"]);
        assert_eq!(downloads.page().sets.len(), 1);
        // nothing was fetched, so the page it would show offline is empty
        let kept = downloads
            .collection(CardKind::Album, "one")
            .expect("the album is kept");
        assert!(kept.songs.is_empty());
    }

    #[test]
    fn a_list_from_an_older_version_still_reads() {
        let folder = Folder::new("older");
        let old = r#"{"songs":{"a":{"song":{"id":"a","title":"a","artists":"","artist_id":null,
            "album":"","album_id":null,"cover":null,"duration_ms":1000,"playable":true,
            "explicit":false},"single":true,"added":1}},"sets":[],"count":1}"#;
        std::fs::write(folder.0.join("downloads.json"), old).expect("a list");
        assert_eq!(waiting(&folder.open()), ["a"]);

        std::fs::write(folder.0.join("downloads.json"), "{").expect("a broken list");
        assert!(waiting(&folder.open()).is_empty());
        assert!(folder.0.join("downloads.unread").is_file());
    }

    #[test]
    fn songs_are_fetched_in_the_order_they_were_asked_for() {
        let folder = Folder::new("order");
        let downloads = folder.open();
        downloads.add(vec![song("b"), song("a")]);
        let (first, _) = downloads.take().expect("a song to fetch");
        let (second, _) = downloads.take().expect("another one");
        assert_eq!((first.as_str(), second.as_str()), ("b", "a"));
        assert!(downloads.take().is_none());

        downloads.finish("b", Ok(()));
        let progress = downloads.progress(Hold::Nothing).expect("one is left");
        assert_eq!((progress.done, progress.total), (1, 2));
        downloads.finish("a", Err(anyhow::anyhow!("not available")));
        assert!(downloads.progress(Hold::Nothing).is_none());
    }

    #[test]
    fn a_refusal_rests_and_a_lost_network_does_not_give_up() {
        let folder = Folder::new("refusal");
        let downloads = folder.open();
        downloads.add(vec![song("a")]);
        downloads.take().expect("a song to fetch");
        downloads.finish("a", Err(anyhow::anyhow!("network is unreachable")));
        assert!(downloads.take().is_none());
        downloads.retry();
        assert!(downloads.take().is_some());
        downloads.finish("a", Err(anyhow::anyhow!("too many requests")));
        assert!(downloads.take().is_none());
        let progress = downloads.progress(Hold::Nothing).expect("it is still left");
        assert_eq!(progress.hold, Hold::Resting);
    }

    #[test]
    fn stopping_keeps_what_is_in() {
        let folder = Folder::new("stop");
        let downloads = folder.open();
        downloads.add_set(page("one", &["a", "b"]), CardKind::Album);
        let (id, _) = downloads.take().expect("a song to fetch");
        downloads.finish(&id, Ok(()));
        downloads.stop();
        assert_eq!(waiting(&downloads), [id]);
        assert!(downloads.progress(Hold::Nothing).is_none());
    }
}
