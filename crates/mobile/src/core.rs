//! The session, the queue and the player, as one object the Android app holds.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime};

use local::LocalProvider;
use logic::blocklist::Blocklist;
use logic::queue::{Order, QueuePlacement, QueuePosition, Resume};
use logic::station;
use music::features::{PlaylistOrder, Radio};
use music::{
    Ask, ItemId, LyricsProvider, LyricsQuery, MusicApi, MusicProvider as _, PlaybackConfig,
    PlaybackEvent, PlaybackEvents, PlaybackFactory, Player, ProviderSession, SignIn, SignInPrompt,
    Speed, Track, TrackId, TrackKey, Tuning,
};
use serde::{Deserialize, Serialize};
use sound::equalizer::{Curve, EqualizerWriter};
use tokio::sync::mpsc::UnboundedSender;
use youtube::YouTubeProvider;

use crate::downloads::{self, Downloads};
use crate::imports::Imports;
use crate::model::{
    Account, Added, ArtistPage, Blocked, Card, CardKind, CollectionPage, DownloadProgress,
    DownloadsPage, Hold, ImportOutcome, ImportProgress, LocalPlaylist, LyricsPage, Now, Phase,
    Profile, QueueRow, Repeat, SearchPage, Settings, Shelf, Song, cards, songs,
};

/// How often the engine says where it is.
const POSITION_INTERVAL: Duration = Duration::from_millis(500);
/// How long before a song ends the next one is lined up behind it.
const PRELOAD_BEFORE_END: Duration = Duration::from_secs(10);
/// How far the clock may be from what the engine says is heard.
const STRAY: Duration = Duration::from_millis(400);
/// How many songs may fail in a row before playback stops.
const FAILURE_LIMIT: u32 = 3;
/// How far into a song Previous starts it over instead of going back.
const RESTART_AFTER: Duration = Duration::from_secs(5);
/// How often the place in the song is saved while it plays, in case the app is killed.
const KEEP_EVERY: Duration = Duration::from_secs(15);
/// How long the lyrics sources together may take.
const LYRICS_PATIENCE: Duration = Duration::from_secs(8);
/// The provider the saved queue and the lyrics lookups name.
const PROVIDER: &str = "youtube";
/// How old the list of liked songs may get before a sign-in asks for it again.
const LIKED_FOR: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum Failure {
    #[error("the network is unreachable")]
    Offline,
    #[error("nobody is signed in")]
    SignedOut,
    #[error("{reason}")]
    Other { reason: String },
}

impl From<anyhow::Error> for Failure {
    fn from(error: anyhow::Error) -> Self {
        let reason = format!("{error:#}");
        log::warn!("mobile: {reason}");
        match music::trouble::offline(&reason) {
            true => Self::Offline,
            false => Self::Other { reason },
        }
    }
}

/// What the Android app hears from the core. Calls come from the core's own threads and must
/// return at once.
#[uniffi::export(with_foreign)]
pub trait Listener: Send + Sync {
    /// What plays, or how it plays, changed.
    fn on_now(&self, now: Now);
    /// The upcoming songs changed.
    fn on_queue(&self);
    /// A song could not be played. `stopped` says playback gave up.
    fn on_trouble(&self, title: String, stopped: bool);
    /// YouTube wants a proof-of-origin token, to be minted in a web view and filed with
    /// [`Core::give_token`].
    fn on_token_wanted(&self, binding: String);
    /// More of the home page arrived.
    fn on_home(&self, shelves: Vec<Shelf>);
    /// The sign-in reaches several accounts. It goes on once [`Core::pick_account`] names one.
    fn on_accounts(&self, accounts: Vec<Account>);
    /// A download was added, started, came in, failed or was removed.
    fn on_downloads(&self);
}

/// Everything playback is made of, behind one lock that is never held across a wait.
struct State {
    session: Option<Arc<ProviderSession>>,
    /// What starts the engine: the session's own, or one that plays downloads without a session.
    playback: Option<Arc<dyn PlaybackFactory>>,
    /// Whether the running engine is an older session's, which a pause replaces.
    outdated: bool,
    player: Option<Arc<dyn Player>>,
    /// Counts the engines started, so the events of one that was replaced are dropped.
    engine: u64,
    order: Order<String>,
    phase: Phase,
    /// Whether the listener wants it to play, whatever the engine is doing about it.
    wanted: bool,
    position: Duration,
    /// When `position` was true, which the clock runs on from while playing.
    heard_at: Instant,
    repeat: Repeat,
    settings: Settings,
    failures: u32,
    /// The song last lined up behind the current one.
    lined_up: Option<TrackId>,
    /// Whether the player holds the current song. A restored queue waits for the first play.
    loaded: bool,
    /// The song and the continuation the suggestions come from, while there is more.
    radio: Option<(TrackId, Option<String>)>,
    asking_radio: bool,
    liked: HashSet<TrackId>,
    kept_at: Instant,
    /// Whether playback stops once this song ends.
    last: bool,
    /// How fast songs play, for as long as the app runs.
    speed: Speed,
    blocked: Blocklist,
    online: bool,
    /// Whether the network counts the data that goes through it.
    metered: bool,
}

/// What is kept between runs.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    settings: Settings,
    shuffle: bool,
    repeat: Repeat,
    queue: Option<Resume<String>>,
    blocked: Blocklist,
}

pub struct Inner {
    runtime: tokio::runtime::Runtime,
    provider: YouTubeProvider,
    /// Reads the files on the phone, and the playlists made of them.
    files: LocalProvider,
    shelf: ProviderSession,
    lyrics: Vec<Arc<dyn LyricsProvider>>,
    pub listener: Arc<dyn Listener>,
    pub downloads: Downloads,
    imports: Imports,
    equalizer: EqualizerWriter,
    /// What the sign-in under way reads its answers from.
    answers: Mutex<Option<UnboundedSender<String>>>,
    kept: PathBuf,
    /// Where the ids of the liked songs are kept, so the hearts are right without asking for them.
    likes: PathBuf,
    state: Mutex<State>,
}

/// The whole of Fuka's core. One is made when the app starts and lives as long as the process.
#[derive(uniffi::Object)]
pub struct Core {
    inner: Arc<Inner>,
}

#[uniffi::export]
impl Core {
    /// Starts the core with its files under `data` and what it can fetch again under `cache`.
    /// Nothing is signed in yet.
    #[uniffi::constructor]
    pub fn new(data: String, cache: String, listener: Arc<dyn Listener>) -> Result<Self, Failure> {
        // SAFETY: this runs once, before any thread of the core exists to read the environment.
        unsafe {
            std::env::set_var("HOME", &data);
            std::env::set_var("XDG_DATA_HOME", &data);
            std::env::set_var("XDG_CONFIG_HOME", &data);
            std::env::set_var("XDG_CACHE_HOME", &cache);
            std::env::set_var("TMPDIR", &cache);
        }
        rustls::crypto::ring::default_provider()
            .install_default()
            .ok();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("fuka-io")
            .enable_all()
            .build()
            .map_err(anyhow::Error::from)?;

        let folder = PathBuf::from(&data).join("fuka");
        std::fs::create_dir_all(&folder).map_err(anyhow::Error::from)?;
        let kept = folder.join("mobile.json");
        let likes = folder.join("liked.json");
        let home = folder.join("local");
        std::fs::create_dir_all(&home).map_err(anyhow::Error::from)?;
        let files = LocalProvider::at(&home);
        let liked = std::fs::read(&likes)
            .ok()
            .and_then(|body| serde_json::from_slice(&body).ok())
            .unwrap_or_default();
        let Kept {
            settings,
            shuffle,
            repeat,
            queue,
            blocked,
        } = std::fs::read(&kept)
            .ok()
            .and_then(|body| serde_json::from_slice(&body).ok())
            .unwrap_or_default();
        let mut order = Order::new(shuffle);
        let mut position = Duration::ZERO;
        if let Some(queue) = queue {
            position = Duration::from_secs_f32(queue.position.max(0.));
            order.revive(queue);
        }
        let phase = match order.current() {
            Some(_) => Phase::Paused,
            None => Phase::Idle,
        };

        let http = music::tls::client();
        let inner = Arc::new(Inner {
            runtime,
            provider: YouTubeProvider::new().beside(local::files()),
            shelf: files.unscanned(),
            files,
            lyrics: vec![
                Arc::new(local::LocalLyrics),
                Arc::new(lyric_sources::lrcred::LrcRed::new(http.clone())),
                Arc::new(lyric_sources::lrclib::LrcLib::new(http)),
                Arc::new(youtube::YouTubeLyrics::new()),
            ],
            listener,
            downloads: Downloads::open(&folder, &PathBuf::from(&cache).join("fuka")),
            imports: Imports::default(),
            equalizer: EqualizerWriter::new(false, Curve::bands(&[])),
            answers: Mutex::new(None),
            kept,
            likes,
            state: Mutex::new(State {
                session: None,
                playback: None,
                outdated: false,
                player: None,
                engine: 0,
                order,
                phase,
                wanted: false,
                position,
                heard_at: Instant::now(),
                repeat,
                settings,
                failures: 0,
                lined_up: None,
                loaded: false,
                radio: None,
                asking_radio: false,
                liked,
                kept_at: Instant::now(),
                last: false,
                speed: Speed::NORMAL,
                blocked,
                online: true,
                metered: false,
            }),
        });
        inner.runtime.spawn(watch_tokens(Arc::downgrade(&inner)));
        for _ in 0..downloads::AT_ONCE {
            inner
                .runtime
                .spawn(downloads::fetch(Arc::downgrade(&inner)));
        }
        Ok(Self { inner })
    }

    /// The page that signs in to YouTube Music, for the app's web view.
    pub fn sign_in_url(&self) -> String {
        self.inner
            .provider
            .web_sign_in()
            .map(|web| web.url.to_owned())
            .unwrap_or_default()
    }

    /// Whether the cookies of `header`, as the web view holds them, belong to a finished sign-in.
    pub fn signed_in_with(&self, header: String) -> bool {
        let Some(web) = self.inner.provider.web_sign_in() else {
            return false;
        };
        header
            .split(';')
            .filter_map(|pair| pair.trim().split_once('='))
            .any(|(name, value)| web.proof.contains(&name) && !value.is_empty())
    }

    /// Picks one of the accounts [`Listener::on_accounts`] offered, or gives the sign-in up with
    /// `None`.
    pub fn pick_account(&self, id: Option<String>) {
        let mut answers = lock(&self.inner.answers);
        match id {
            Some(id) => {
                if let Some(sender) = answers.as_ref() {
                    sender.send(id).ok();
                }
            }
            None => *answers = None,
        }
    }

    pub fn sign_out(&self) {
        self.inner.provider.sign_out();
        let mut state = self.inner.state();
        if let Some(player) = state.player.take() {
            player.stop();
        }
        let shuffle = state.order.shuffle();
        state.engine += 1;
        state.session = None;
        state.playback = None;
        state.outdated = false;
        state.last = false;
        state.order = Order::new(shuffle);
        state.phase = Phase::Idle;
        state.wanted = false;
        state.loaded = false;
        state.position = Duration::ZERO;
        state.radio = None;
        state.liked.clear();
        drop(state);
        std::fs::remove_file(&self.inner.likes).ok();
        self.inner.announce();
        self.inner.listener.on_queue();
    }

    /// Plays `songs` from the one at `index`. `from` names where they come from.
    pub fn play(&self, songs: Vec<Song>, index: u32, from: Option<String>) {
        let tracks: Vec<Track> = songs.into_iter().map(Track::from).collect();
        self.inner
            .begin(self.inner.state(), tracks, index as usize, from);
    }

    /// Plays `songs` from the top, or shuffled from any of them, starting on one that is not
    /// blocked unless they all are.
    pub fn open(&self, songs: Vec<Song>, shuffle: bool, from: Option<String>) {
        let tracks: Vec<Track> = songs.into_iter().map(Track::from).collect();
        let mut state = self.inner.state();
        let playable = |at: &usize| tracks[*at].playable;
        let mut starts: Vec<usize> = (0..tracks.len())
            .filter(playable)
            .filter(|&at| !state.blocked.blocks(&tracks[at]))
            .collect();
        if starts.is_empty() {
            starts = (0..tracks.len()).filter(playable).collect();
        }
        let start = match shuffle {
            true => fastrand::choice(&starts),
            false => starts.first(),
        };
        let Some(&start) = start else {
            return;
        };
        state.order.set_shuffle(shuffle);
        self.inner.begin(state, tracks, start, from);
    }

    /// Queues `songs`, right after the current one with `next` and after the others queued by hand
    /// without it. An empty queue starts playing them.
    pub fn enqueue(&self, songs: Vec<Song>, next: bool) {
        if self.inner.state().order.current().is_none() {
            return self.play(songs, 0, None);
        }
        let placement = match next {
            true => QueuePlacement::Next,
            false => QueuePlacement::End,
        };
        self.inner
            .state()
            .order
            .insert(songs.into_iter().map(Track::from), None, placement);
        self.inner.edited();
    }

    /// The songs still to come, in play order.
    pub fn queue(&self) -> Vec<QueueRow> {
        let state = self.inner.state();
        state
            .order
            .upcoming_uids()
            .zip(state.order.upcoming())
            .enumerate()
            .map(|(index, (uid, track))| {
                QueueRow::new(uid, track, state.order.kind(QueuePosition::Upcoming(index)))
            })
            .collect()
    }

    /// Plays the queued song `uid` now.
    pub fn jump_to(&self, uid: String) {
        let mut state = self.inner.state();
        let Some(position) = state.order.position(&uid) else {
            return;
        };
        state.failures = 0;
        if let Some(track) = state.order.select(position) {
            self.inner.load(&mut state, &track, Duration::ZERO, false);
        }
        drop(state);
        self.inner.changed();
    }

    pub fn remove_from_queue(&self, uid: String) {
        let mut state = self.inner.state();
        if let Some(position) = state.order.position(&uid) {
            state.order.remove(position);
        }
        drop(state);
        self.inner.edited();
    }

    /// Moves the upcoming song at `from` to where the one at `to` is.
    pub fn move_in_queue(&self, from: u32, to: u32) {
        let (from, to) = (from as usize, to as usize);
        // a gap counts the places between songs, so moving down lands behind the song at `to`
        let gap = match to > from {
            true => to + 1,
            false => to,
        };
        self.inner.state().order.move_upcoming_to_gap(from, gap);
        self.inner.edited();
    }

    pub fn now(&self) -> Now {
        self.inner.state().now()
    }

    pub fn resume(&self) {
        let mut state = self.inner.state();
        if state.order.current().is_none() {
            return;
        }
        state.wanted = true;
        state.failures = 0;
        match (state.loaded, state.player.clone()) {
            (true, Some(player)) => player.play(),
            _ => {
                let at = state.position;
                if let Some(track) = state.order.current().cloned() {
                    self.inner.load(&mut state, &track, at, false);
                }
            }
        }
        drop(state);
        self.inner.announce();
    }

    pub fn pause(&self) {
        let mut state = self.inner.state();
        state.wanted = false;
        if let Some(player) = &state.player {
            player.pause();
        }
        if state.outdated {
            let at = state.live_position();
            self.inner.start_engine(&mut state);
            state.settle(at);
            if state.order.current().is_some() {
                state.phase = Phase::Paused;
            }
            drop(state);
            self.inner.announce();
        } else {
            drop(state);
        }
        self.inner.keep();
    }

    /// Plays songs at `percent` of their own speed, with their pitch kept, until it is changed
    /// again or the app closes.
    pub fn set_speed(&self, percent: u32) {
        let mut state = self.inner.state();
        let position = state.live_position();
        state.speed = Speed::of(u16::try_from(percent).unwrap_or(u16::MAX));
        let tuning = state.tuning();
        if let Some(player) = &state.player {
            player.retune(tuning);
        }
        drop(state);
        // what is queued plays at the old speed, so the song goes on afresh from where it is heard
        self.seek(position.as_millis() as u64);
    }

    /// The songs and artists the app never picks by itself.
    pub fn blocked(&self) -> Blocked {
        Blocked::from(&self.inner.state().blocked)
    }

    /// Keeps `song` out of what the app picks by itself, and moves on when it is playing.
    pub fn block_song(&self, song: Song) {
        let track = Track::from(song);
        self.inner.block(|blocked| blocked.block_song(&track));
    }

    pub fn allow_song(&self, id: String) {
        let id = TrackId::Provider(id);
        self.inner.state().blocked.allow_song(&id);
        self.inner.keep();
    }

    /// Keeps everything by the artist called `name` out, as [`Self::block_song`] does one song.
    pub fn block_artist(&self, name: String) {
        self.inner.block(|blocked| blocked.set_artist(&name, true));
    }

    pub fn allow_artist(&self, name: String) {
        self.inner.state().blocked.set_artist(&name, false);
        self.inner.keep();
    }

    /// Stops once the current song ends, or takes that back.
    pub fn stop_after_this(&self, on: bool) {
        self.inner.state().last = on;
        self.inner.edited();
    }

    pub fn next(&self) {
        let mut state = self.inner.state();
        state.failures = 0;
        self.inner.advance(&mut state, false);
        drop(state);
        self.inner.changed();
    }

    /// Goes back a song, or starts this one over when it is well under way.
    pub fn previous(&self) {
        let mut state = self.inner.state();
        if state.live_position() > RESTART_AFTER || !state.order.has_previous() {
            drop(state);
            return self.seek(0);
        }
        if let Some(track) = state.order.previous() {
            self.inner.load(&mut state, &track, Duration::ZERO, false);
        }
        drop(state);
        self.inner.changed();
    }

    pub fn seek(&self, position_ms: u64) {
        let position = Duration::from_millis(position_ms);
        let mut state = self.inner.state();
        state.settle(position);
        if state.loaded
            && let Some(player) = &state.player
        {
            player.seek(position);
        }
        drop(state);
        self.inner.announce();
    }

    pub fn set_shuffle(&self, on: bool) {
        self.inner.state().order.set_shuffle(on);
        self.inner.edited();
    }

    pub fn set_repeat(&self, repeat: Repeat) {
        self.inner.state().repeat = repeat;
        self.inner.edited();
    }

    /// Turns the sound down without pausing, as while a notification plays over it.
    pub fn set_gain(&self, gain: f32) {
        if let Some(player) = &self.inner.state().player {
            player.set_gain(gain.clamp(0., 1.));
        }
    }

    pub fn settings(&self) -> Settings {
        self.inner.state().settings
    }

    pub fn set_settings(&self, settings: Settings) {
        let mut state = self.inner.state();
        let autoplay = settings.autoplay;
        state.settings = settings;
        state.retune();
        if !autoplay {
            state.radio = None;
            state.order.clear_similar();
        }
        drop(state);
        self.inner.downloads.retry();
        self.inner.edited();
    }

    /// Says what network the phone is on, which decides the quality and whether downloads go on.
    pub fn set_network(&self, online: bool, metered: bool) {
        let mut state = self.inner.state();
        if (state.online, state.metered) == (online, metered) {
            return;
        }
        let before = state.tuning();
        state.online = online;
        state.metered = metered;
        if state.tuning() != before {
            state.retune();
        }
        drop(state);
        self.inner.downloads.retry();
    }

    /// Gets ready to play the downloads while YouTube is out of reach. Answers whether there is a
    /// stored sign-in to do it with.
    pub fn open_offline(&self) -> bool {
        let Some(playback) = self.inner.provider.offline_playback() else {
            return false;
        };
        let mut state = self.inner.state();
        state.playback = Some(playback);
        self.inner.start_engine(&mut state);
        self.inner.take_up(&mut state);
        true
    }

    /// Gets ready to play the files on the phone for someone who has not signed in.
    pub fn open_files(&self) {
        let mut state = self.inner.state();
        self.inner.start_engine(&mut state);
        self.inner.take_up(&mut state);
    }

    pub fn downloads(&self) -> DownloadsPage {
        self.inner.downloads.page()
    }

    /// How far the downloads have got, or `None` with nothing left to fetch.
    pub fn download_progress(&self) -> Option<DownloadProgress> {
        let hold = self.inner.state().hold();
        self.inner.downloads.progress(hold)
    }

    /// Downloads `songs`, leaving out the ones that are files on the phone already.
    pub fn download(&self, mut songs: Vec<Song>) {
        songs.retain(|song| !song.local);
        self.inner.downloads.add(songs);
        self.inner.listener.on_downloads();
    }

    /// Downloads an album or a playlist whole. One that is downloaded already gets its new songs.
    pub fn download_set(&self, page: CollectionPage, kind: CardKind) {
        self.inner.downloads.add_set(page, kind);
        self.inner.listener.on_downloads();
    }

    pub fn remove_download(&self, song: String) {
        self.inner.downloads.remove(&song);
        self.inner.listener.on_downloads();
    }

    pub fn remove_downloaded_set(&self, kind: CardKind, id: String) {
        self.inner.downloads.remove_set(kind, &id);
        self.inner.listener.on_downloads();
    }

    /// Gives up on the downloads that are not in yet.
    pub fn stop_downloads(&self) {
        self.inner.downloads.stop();
        self.inner.listener.on_downloads();
    }

    /// What the downloads take on the phone, in bytes. It walks their folder, so it does not
    /// belong on the main thread.
    pub fn downloaded_bytes(&self) -> u64 {
        self.inner.downloads.usage().1
    }

    /// How far the Spotify import has got, or `None` with none under way.
    pub fn import_progress(&self) -> Option<ImportProgress> {
        self.inner.imports.progress()
    }

    /// Stops the Spotify import, which then writes nothing.
    pub fn stop_import(&self) {
        self.inner.imports.stop();
    }

    /// Files the token the web view minted for `binding`, or `None` when it could not.
    pub fn give_token(&self, binding: String, token: Option<String>) {
        match token {
            Some(token) => {
                music::potoken::give(&binding, token);
                music::potoken::set_warm(true);
            }
            None => {
                music::potoken::set_warm(false);
                music::potoken::failed();
            }
        }
    }

    /// Says the web view that mints tokens is gone, so a song does not wait on it.
    pub fn token_page_closed(&self) {
        music::potoken::set_warm(false);
    }

    /// Where to ask for the cover `url` to fill `edge` pixels, whatever size it was listed at. Best
    /// first, and the last one is always there.
    pub fn covers_at(&self, url: String, edge: u32) -> Vec<String> {
        YouTubeProvider::covers(&url, edge)
    }
}

#[uniffi::export]
impl Core {
    /// Signs back in with what is stored. `None` means there is nothing stored, or YouTube no
    /// longer takes it.
    pub async fn restore(&self) -> Result<Option<Profile>, Failure> {
        self.inner
            .run(|inner| async move {
                Ok(inner
                    .provider
                    .restore()
                    .await?
                    .map(|session| inner.open(session)))
            })
            .await
    }

    /// Signs in with the cookies of the web view.
    pub async fn sign_in(&self, cookies: String) -> Result<Profile, Failure> {
        self.inner
            .run(|inner| async move {
                let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
                sender.send(cookies).ok();
                *lock(&inner.answers) = Some(sender);
                let listener = inner.listener.clone();
                let prompt = Arc::new(move |prompt| {
                    if let SignInPrompt::Accounts(choices) = prompt {
                        listener.on_accounts(
                            choices
                                .accounts
                                .into_iter()
                                .map(|account| Account {
                                    id: account.id,
                                    name: account.name,
                                    detail: account.detail,
                                })
                                .collect(),
                        );
                    }
                });
                let session = inner
                    .provider
                    .sign_in(SignIn::Secret, prompt, receiver)
                    .await;
                *lock(&inner.answers) = None;
                Ok(inner.open(session?))
            })
            .await
    }

    /// Carries on without an account.
    pub async fn sign_in_as_guest(&self) -> Result<Profile, Failure> {
        self.inner
            .run(|inner| async move {
                let (_, receiver) = tokio::sync::mpsc::unbounded_channel();
                let session = inner
                    .provider
                    .sign_in(SignIn::Anonymous, Arc::new(|_| {}), receiver)
                    .await?;
                Ok(inner.open(session))
            })
            .await
    }

    /// The home page. Its first shelves reach [`Listener::on_home`] while the rest still load.
    pub async fn home(&self) -> Result<Vec<Shelf>, Failure> {
        self.inner
            .ask(|inner, api| async move {
                let mut feed = api.home_paged().await?;
                let mut shelves = Vec::new();
                while let Some(page) = feed.recv().await {
                    let page = match page {
                        Ok(page) => page,
                        // what already arrived is worth showing
                        Err(_) if !shelves.is_empty() => break,
                        Err(error) => return Err(error),
                    };
                    shelves = Shelf::quick_picks(&page.quick_picks.unwrap_or_default())
                        .into_iter()
                        .chain(Shelf::listen_again(&page.listen_again))
                        .chain(page.sections.iter().filter_map(Shelf::of_section))
                        .collect();
                    inner.listener.on_home(shelves.clone());
                }
                Ok(shelves)
            })
            .await
    }

    pub async fn search(&self, query: String) -> Result<SearchPage, Failure> {
        self.inner
            .ask(|_, api| async move {
                let found = api.search_all(&query).await;
                // one kind that failed leaves the others, but nothing at all is a failure
                let tracks = match (&found.albums, &found.playlists, &found.artists) {
                    (Err(_), Err(_), Err(_)) => found.tracks?,
                    _ => found.tracks.unwrap_or_default(),
                };
                Ok(SearchPage {
                    songs: songs(&tracks),
                    albums: cards(&found.albums.unwrap_or_default()),
                    artists: cards(&found.artists.unwrap_or_default()),
                    playlists: cards(&found.playlists.unwrap_or_default()),
                })
            })
            .await
    }

    /// Brings the playlists `source` holds over from Spotify, where `source` is a shared link or
    /// the path of a file. The saved songs become a playlist named `liked`.
    pub async fn import_spotify(
        &self,
        source: String,
        liked: String,
    ) -> Result<ImportOutcome, Failure> {
        self.inner
            .ask(|inner, api| async move { inner.imports.run(source, &liked, api).await })
            .await
    }

    pub async fn album(&self, id: String) -> Result<CollectionPage, Failure> {
        let kept = id.clone();
        self.inner
            .ask(|_, api| async move {
                let mut detail = api.album(&id).await?;
                let card = Card::from(&detail.album);
                // an album's rows leave out what the page already says
                for track in &mut detail.tracks {
                    if track.cover.is_none() {
                        track.cover = card.cover.as_deref().map(Into::into);
                    }
                    if track.album.is_empty() {
                        track.album = detail.album.name.as_str().into();
                    }
                }
                Ok(CollectionPage {
                    id,
                    cover: detail.album.cover_large.clone().or(card.cover),
                    title: card.title,
                    subtitle: card.subtitle,
                    songs: songs(&detail.tracks),
                    editable: false,
                    local: false,
                })
            })
            .await
            .or_else(|failure| self.inner.downloaded_page(CardKind::Album, &kept, failure))
    }

    pub async fn playlist(&self, id: String) -> Result<CollectionPage, Failure> {
        let kept = id.clone();
        let local = is_local(&id);
        self.inner
            .ask_about(&kept, |_, api| async move {
                let mut detail = api.playlist(&id).await?;
                while let Some(from) = detail.continuation.take() {
                    let more = api.playlist_continuation(&from).await;
                    match more {
                        Ok((tracks, next)) if !tracks.is_empty() => {
                            detail.tracks.extend(tracks);
                            detail.continuation = next;
                        }
                        Ok(_) => {}
                        Err(error) => log::warn!("mobile: a playlist is cut short: {error:#}"),
                    }
                }
                let playlist = &detail.playlist;
                Ok(CollectionPage {
                    title: playlist.name.clone(),
                    subtitle: playlist.owner.clone(),
                    cover: playlist.cover.clone(),
                    songs: songs(&detail.tracks),
                    editable: playlist.takes_tracks(),
                    local,
                    id,
                })
            })
            .await
            .or_else(|failure| {
                self.inner
                    .downloaded_page(CardKind::Playlist, &kept, failure)
            })
    }

    pub async fn artist(&self, id: String) -> Result<ArtistPage, Failure> {
        self.inner
            .ask(|_, api| async move {
                let artist = api.artist(&id).await?;
                Ok(ArtistPage {
                    name: artist.name.clone(),
                    cover: artist.banner.clone().or_else(|| artist.cover_large.clone()),
                    songs: songs(&artist.top_tracks),
                    albums: cards(&artist.albums),
                    id,
                })
            })
            .await
    }

    pub async fn playlists(&self) -> Result<Vec<Card>, Failure> {
        self.inner
            .ask(|_, api| async move { Ok(cards(&api.playlists().await?)) })
            .await
    }

    /// The listener's own playlists, the ones a song can be added to.
    pub async fn own_playlists(&self) -> Result<Vec<Card>, Failure> {
        self.inner
            .ask(|_, api| async move {
                let playlists = api.playlists().await?;
                Ok(playlists
                    .iter()
                    .filter(|playlist| playlist.takes_tracks())
                    .map(Card::from)
                    .collect())
            })
            .await
    }

    pub async fn saved_albums(&self) -> Result<Vec<Card>, Failure> {
        self.inner
            .ask(|_, api| async move { Ok(cards(&api.saved_albums().await?)) })
            .await
    }

    pub async fn saved_artists(&self) -> Result<Vec<Card>, Failure> {
        self.inner
            .ask(|_, api| async move { Ok(cards(&api.saved_artists().await?)) })
            .await
    }

    /// The liked songs, newest first.
    pub async fn liked_songs(&self) -> Result<Vec<Song>, Failure> {
        self.inner
            .ask(|inner, api| async move { Ok(songs(&inner.read_liked(&api).await?)) })
            .await
    }

    pub async fn set_liked(&self, song: String, liked: bool) -> Result<(), Failure> {
        self.inner
            .ask(|inner, api| async move {
                api.set_track_saved(&song, liked).await?;
                let id = TrackId::from(song);
                let mut state = inner.state();
                match liked {
                    true => state.liked.insert(id),
                    false => state.liked.remove(&id),
                };
                drop(state);
                inner.keep_liked();
                inner.announce();
                Ok(())
            })
            .await
    }

    /// Makes a playlist and answers its id.
    pub async fn create_playlist(&self, name: String) -> Result<String, Failure> {
        self.inner
            .ask(|_, api| async move { api.create_playlist(&name).await })
            .await
    }

    pub async fn add_to_playlist(
        &self,
        playlist: String,
        songs: Vec<String>,
    ) -> Result<(), Failure> {
        let about = playlist.clone();
        self.inner
            .ask_about(&about, |_, api| async move {
                api.add_tracks_to_playlist(&playlist, &songs).await
            })
            .await
    }

    pub async fn remove_from_playlist(
        &self,
        playlist: String,
        song: String,
    ) -> Result<(), Failure> {
        let about = playlist.clone();
        self.inner
            .ask_about(&about, |_, api| async move {
                api.remove_track_from_playlist(&playlist, &song).await
            })
            .await
    }

    /// The playlists of files on the phone, which need neither an account nor a network.
    pub async fn local_playlists(&self) -> Result<Vec<LocalPlaylist>, Failure> {
        self.inner
            .run(|inner| async move {
                let playlists = inner.shelf.api.playlists().await?;
                Ok(playlists.iter().map(LocalPlaylist::from).collect())
            })
            .await
    }

    /// Makes a playlist of the music files at `paths`, which may be none yet.
    pub async fn create_local_playlist(
        &self,
        name: String,
        paths: Vec<String>,
    ) -> Result<Added, Failure> {
        self.inner
            .run(|inner| async move {
                let id = inner.shelf.api.create_playlist(&name).await?;
                inner.add_files(id, paths).await
            })
            .await
    }

    /// Adds the music files at `paths` to a local playlist, at its end. One it holds already
    /// stays where it is.
    pub async fn add_files(&self, playlist: String, paths: Vec<String>) -> Result<Added, Failure> {
        self.inner
            .run(|inner| async move { inner.add_files(playlist, paths).await })
            .await
    }

    pub async fn rename_local_playlist(&self, id: String, name: String) -> Result<(), Failure> {
        self.inner
            .run(|inner| async move { inner.shelf.api.rename_playlist(&id, &name).await })
            .await
    }

    /// Deletes a local playlist. Its files stay on the phone.
    pub async fn delete_local_playlist(&self, id: String) -> Result<(), Failure> {
        self.inner
            .run(|inner| async move { inner.shelf.api.delete_playlist(&id).await })
            .await
    }

    /// Puts the songs of a local playlist, which the screen shows in the order `seen`, into the
    /// order `wanted`.
    pub async fn reorder_local_playlist(
        &self,
        id: String,
        seen: Vec<String>,
        wanted: Vec<String>,
    ) -> Result<(), Failure> {
        self.inner
            .run(|inner| async move {
                let order = inner.shelf.features.get::<dyn PlaylistOrder>();
                match order {
                    Some(order) => order.reorder_playlist(&id, &seen, &wanted).await,
                    None => anyhow::bail!("local playlists cannot be put in order"),
                }
            })
            .await
    }

    /// The best lyrics any source has for `song`.
    pub async fn lyrics(&self, song: Song) -> Result<Option<LyricsPage>, Failure> {
        self.inner
            .run(|inner| async move {
                let owner = match song.local {
                    true => lyrics::LOCAL,
                    false => PROVIDER,
                };
                let key = song.id.clone().map(|id| TrackKey {
                    provider: owner,
                    kind: owner,
                    id,
                });
                let query = LyricsQuery {
                    title: song.title,
                    artist: song.artists,
                    album: Some(song.album).filter(|album| !album.is_empty()),
                    duration: Duration::from_millis(song.duration_ms),
                    track: key,
                };
                let (sender, mut answers) = tokio::sync::mpsc::unbounded_channel();
                let asking = logic::lyrics::gather(inner.lyrics.clone(), query.clone(), sender);
                tokio::time::timeout(LYRICS_PATIENCE, asking).await.ok();
                let mut hits = Vec::new();
                while let Ok((_, found)) = answers.try_recv() {
                    hits.extend(found);
                }
                let priority: Vec<String> = inner
                    .lyrics
                    .iter()
                    .map(|source| source.name().to_owned())
                    .collect();
                Ok(logic::lyrics::ordered(&query, hits, &priority, false)
                    .into_iter()
                    .find(|hit| !hit.instrumental)
                    .map(|hit| LyricsPage::of(hit.source, &hit.lyrics)))
            })
            .await
    }
}

impl State {
    /// Where the song is now, with the time since the last report counted in.
    fn live_position(&self) -> Duration {
        let length = self.order.current().map(|track| track.duration);
        let position = match self.phase {
            Phase::Playing => self.position + self.heard_at.elapsed().mul_f64(self.speed.rate()),
            Phase::Idle | Phase::Loading | Phase::Paused => self.position,
        };
        match length {
            Some(length) if !length.is_zero() => position.min(length),
            _ => position,
        }
    }

    /// Sets the clock to `position` as of now.
    fn settle(&mut self, position: Duration) {
        self.position = position;
        self.heard_at = Instant::now();
    }

    fn now(&self) -> Now {
        let track = self.order.current();
        Now {
            song: track.map(Song::from),
            phase: self.phase,
            position_ms: self.live_position().as_millis() as u64,
            duration_ms: track.map_or(0, |track| track.duration.as_millis() as u64),
            shuffle: self.order.shuffle(),
            repeat: self.repeat,
            liked: track
                .and_then(|track| track.id.as_ref())
                .is_some_and(|id| self.liked.contains(id)),
            has_next: self.order.has_next() || self.repeat == Repeat::All,
            has_previous: track.is_some(),
            last: self.last,
            speed: self.speed.hundredths().into(),
            from: self.order.origin().filter(|from| !from.is_empty()).cloned(),
        }
    }

    /// Takes what is blocked out of what comes next.
    fn sift(&mut self) {
        if self.blocked.is_empty() {
            return;
        }
        let gone: Vec<String> = self
            .order
            .places()
            .filter(|(_, track, kind, _)| self.blocked.drops(track, *kind, false))
            .map(|(uid, ..)| uid.to_owned())
            .collect();
        if gone.is_empty() {
            return;
        }
        self.order.remove_places(&gone);
        if self.lined_up.take().is_some()
            && let Some(player) = &self.player
        {
            player.unline();
        }
    }

    /// What the engine is to do, as the settings and the network say.
    fn tuning(&self) -> Tuning {
        let quality = match self.metered {
            true => self.settings.metered_quality,
            false => self.settings.wifi_quality,
        };
        Tuning {
            normalisation: self.settings.normalisation,
            gapless: true,
            ask: Ask {
                quality: quality.into(),
                ..Ask::default()
            },
            crossfade: Duration::from_secs(self.settings.crossfade_seconds.into()),
            speed: self.speed,
        }
    }

    /// Hands the engine the settings as they are now. A change of quality reaches the next song
    /// fetched, and drops one that was lined up at the old.
    fn retune(&mut self) {
        let tuning = self.tuning();
        if let Some(player) = &self.player {
            player.retune(tuning);
        }
        self.lined_up = None;
    }

    /// Why downloads would not go on now.
    fn hold(&self) -> Hold {
        // an engine without a provider's playback plays only files
        if !self.online || self.player.is_none() || self.playback.is_none() {
            Hold::Offline
        } else if self.metered && self.settings.download_on_wifi_only {
            Hold::Metered
        } else {
            Hold::Nothing
        }
    }

    /// The song that plays once this one ends.
    fn following(&self) -> Option<&Track> {
        match self.repeat {
            _ if self.last => None,
            Repeat::One => None,
            Repeat::All if self.order.ahead() == 0 => self
                .order
                .first_again(|track, kind, _| self.blocked.drops(track, kind, false)),
            Repeat::Off | Repeat::All => self.order.upcoming().find(|track| track.playable),
        }
    }
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    /// Runs `work` on the core's runtime and waits for it from wherever this is polled.
    async fn run<T, F>(self: &Arc<Self>, work: impl FnOnce(Arc<Self>) -> F) -> Result<T, Failure>
    where
        T: Send + 'static,
        F: Future<Output = anyhow::Result<T>> + Send + 'static,
    {
        let done = self.runtime.spawn(work(self.clone())).await;
        Ok(done.map_err(anyhow::Error::from)??)
    }

    /// Runs `work` with the signed-in session's api.
    async fn ask<T, F>(
        self: &Arc<Self>,
        work: impl FnOnce(Arc<Self>, Arc<dyn MusicApi>) -> F,
    ) -> Result<T, Failure>
    where
        T: Send + 'static,
        F: Future<Output = anyhow::Result<T>> + Send + 'static,
    {
        let api = {
            let state = self.state();
            match (&state.session, &state.playback) {
                (Some(session), _) => session.api.clone(),
                (None, Some(_)) => return Err(Failure::Offline),
                (None, None) => return Err(Failure::SignedOut),
            }
        };
        self.run(|inner| work(inner, api)).await
    }

    /// Runs `work` with the api of whoever keeps the playlist `id`, the phone or YouTube.
    async fn ask_about<T, F>(
        self: &Arc<Self>,
        id: &str,
        work: impl FnOnce(Arc<Self>, Arc<dyn MusicApi>) -> F,
    ) -> Result<T, Failure>
    where
        T: Send + 'static,
        F: Future<Output = anyhow::Result<T>> + Send + 'static,
    {
        match is_local(id) {
            true => {
                let api = self.shelf.api.clone();
                self.run(|inner| work(inner, api)).await
            }
            false => self.ask(work).await,
        }
    }

    /// Adds files to the local playlist `id`, leaving out what is gone or is no music.
    async fn add_files(self: &Arc<Self>, id: String, paths: Vec<String>) -> anyhow::Result<Added> {
        let inner = self.clone();
        let asked = paths.len();
        let ids = tokio::task::spawn_blocking(move || {
            paths
                .iter()
                .filter_map(|path| inner.files.track_from_path(Path::new(path)))
                .filter_map(|track| Some(track.id?.to_string()))
                .collect::<Vec<_>>()
        })
        .await?;
        self.shelf.api.add_tracks_to_playlist(&id, &ids).await?;
        Ok(Added {
            id,
            added: ids.len() as u32,
            skipped: (asked - ids.len()) as u32,
        })
    }

    /// Reads the liked songs and remembers which they are.
    async fn read_liked(&self, api: &Arc<dyn MusicApi>) -> anyhow::Result<Vec<Track>> {
        let tracks = api.saved_tracks().await?;
        self.state().liked = tracks.iter().filter_map(|track| track.id.clone()).collect();
        self.announce();
        self.keep_liked();
        Ok(tracks)
    }

    fn keep_liked(&self) {
        let liked = self.state().liked.clone();
        let kept = serde_json::to_vec(&liked)
            .map_err(anyhow::Error::from)
            .and_then(|body| Ok(std::fs::write(&self.likes, body)?));
        if let Err(error) = kept {
            log::warn!("mobile: cannot keep the liked songs: {error:#}");
        }
    }

    /// Asks for the liked songs once a day, so the heart of a song says whether it is one.
    fn refresh_liked(self: &Arc<Self>, api: Arc<dyn MusicApi>) {
        let fresh = std::fs::metadata(&self.likes)
            .and_then(|file| file.modified())
            .ok()
            .and_then(|at| SystemTime::now().duration_since(at).ok())
            .is_some_and(|age| age < LIKED_FOR);
        if fresh {
            return;
        }
        let inner = self.clone();
        self.runtime.spawn(async move {
            if let Err(error) = inner.read_liked(&api).await {
                log::warn!("mobile: cannot read the liked songs: {error:#}");
            }
        });
    }

    /// Takes a fresh session and starts its engine.
    fn open(self: &Arc<Self>, session: ProviderSession) -> Profile {
        let profile = Profile {
            name: session.profile.display_name.clone(),
            avatar: session.profile.avatar.clone(),
            guest: !session.authenticated,
        };
        if session.authenticated {
            self.refresh_liked(session.api.clone());
        }
        let mut state = self.state();
        state.playback = Some(session.playback.clone());
        state.session = Some(Arc::new(session));
        // a song from the downloads that plays already goes on in the engine it is in
        if matches!(state.phase, Phase::Playing) && state.loaded {
            state.outdated = true;
        } else {
            self.start_engine(&mut state);
            self.take_up(&mut state);
        }
        drop(state);
        self.downloads.retry();
        self.announce();
        profile
    }

    /// Plays the current song in a fresh engine, when play was pressed before there was one.
    fn take_up(self: &Arc<Self>, state: &mut State) {
        if !state.wanted || state.loaded {
            return;
        }
        let at = state.position;
        if let Some(track) = state.order.current().cloned() {
            self.load(state, &track, at, false);
        }
    }

    /// The player to download with, when the network and the settings allow it now.
    pub fn download_player(&self) -> Option<Arc<dyn Player>> {
        let state = self.state();
        match state.hold() {
            Hold::Nothing => state.player.clone(),
            _ => None,
        }
    }

    /// The downloaded copy of a page YouTube could not be reached for, or the `failure` again.
    fn downloaded_page(
        &self,
        kind: CardKind,
        id: &str,
        failure: Failure,
    ) -> Result<CollectionPage, Failure> {
        match &failure {
            Failure::Offline => self.downloads.collection(kind, id).ok_or(failure),
            _ => Err(failure),
        }
    }

    /// Starts an engine of the session in place of the running one. The current song has to be
    /// loaded into it again.
    fn start_engine(self: &Arc<Self>, state: &mut State) {
        // files play without YouTube
        let playback = state
            .playback
            .clone()
            .unwrap_or_else(|| self.shelf.playback.clone());
        let _runtime = self.runtime.enter();
        let (player, events) = playback.start(PlaybackConfig {
            tuning: state.tuning(),
            position_interval: POSITION_INTERVAL,
            gain: 1.,
            equalizer: self.equalizer.reader(),
            meter: Default::default(),
            analyzer: Default::default(),
            vault: Some(self.downloads.vault()),
        });
        state.engine += 1;
        state.player = Some(Arc::from(player));
        state.outdated = false;
        state.loaded = false;
        state.lined_up = None;
        self.runtime
            .spawn(listen(Arc::downgrade(self), events, state.engine));
    }

    /// Plays `track` from `at`. With `seamless` the engine joins it to what it has queued.
    fn load(self: &Arc<Self>, state: &mut State, track: &Track, at: Duration, seamless: bool) {
        state.wanted = true;
        state.phase = Phase::Loading;
        state.settle(at);
        state.lined_up = None;
        let file = track.id.as_ref().is_some_and(|id| id.local().is_some());
        if (state.outdated && !seamless) || (state.player.is_none() && file) {
            self.start_engine(state);
        }
        let (Some(player), Some(id)) = (state.player.clone(), track.id.clone()) else {
            return;
        };
        if let Err(error) = player.load(&id, at, seamless) {
            log::warn!("mobile: cannot load {}: {error:#}", track.name);
        }
        state.loaded = true;
        self.count_play(state, id);
    }

    /// Tells YouTube the song started, so it joins the account's history.
    fn count_play(&self, state: &State, id: TrackId) {
        let Some(session) = state
            .session
            .clone()
            .filter(|session| session.authenticated)
        else {
            return;
        };
        self.runtime.spawn(async move {
            let Some(id) = id.provider() else {
                return;
            };
            if let Err(error) = session.api.report_play(id, None).await {
                log::warn!("mobile: cannot count a play: {error:#}");
            }
        });
    }

    /// Moves on to the next song, or ends the queue when there is none. `ended` says the song ran
    /// out by itself, which joins the next one to it and is what repeating one song waits for.
    fn advance(self: &Arc<Self>, state: &mut State, ended: bool) {
        let next = match state.repeat {
            Repeat::One if ended => state.order.current().cloned(),
            Repeat::All if state.order.ahead() == 0 && !state.order.next_is_suggested() => {
                let blocked = state.blocked.clone();
                state
                    .order
                    .rewind(|track, kind, _| blocked.drops(track, kind, false))
            }
            Repeat::Off | Repeat::All | Repeat::One => loop {
                match state.order.advance() {
                    Some(track) if !track.playable => {}
                    next => break next,
                }
            },
        };
        match next {
            Some(track) => self.load(state, &track, Duration::ZERO, ended),
            None => {
                state.phase = Phase::Idle;
                state.wanted = false;
                state.loaded = false;
                state.settle(Duration::ZERO);
                if let Some(player) = &state.player {
                    player.stop();
                }
            }
        }
    }

    /// Lines the next song up behind the current one. `segue` queues it to join without a gap,
    /// which is asked only near the end.
    fn line_up(&self, state: &mut State, segue: bool) {
        let Some(id) = state.following().and_then(|track| track.id.clone()) else {
            return;
        };
        if segue && state.lined_up.as_ref() == Some(&id) {
            return;
        }
        let Some(player) = &state.player else {
            return;
        };
        if let Err(error) = player.preload(&id, segue) {
            log::warn!("mobile: cannot fetch the next song: {error:#}");
        }
        if segue {
            state.lined_up = Some(id);
        }
    }

    /// Tells the app what plays.
    fn announce(&self) {
        let now = self.state().now();
        self.listener.on_now(now);
    }

    /// What follows a change of the order: a song already lined up may no longer be next.
    fn edited(self: &Arc<Self>) {
        let mut state = self.state();
        if state.lined_up.take().is_some()
            && let Some(player) = &state.player
        {
            player.unline();
        }
        drop(state);
        self.changed();
    }

    /// Starts `tracks` at `index`. Where every one of them is blocked they were opened on purpose,
    /// as an artist's own page is, and all of them play.
    fn begin(
        self: &Arc<Self>,
        mut state: MutexGuard<'_, State>,
        tracks: Vec<Track>,
        index: usize,
        from: Option<String>,
    ) {
        let theirs = tracks.iter().all(|track| state.blocked.blocks(track));
        state.radio = None;
        state.failures = 0;
        let Some(track) = state.order.start(tracks, index, from) else {
            return;
        };
        if theirs {
            state.order.choose_all();
        }
        self.load(&mut state, &track, Duration::ZERO, false);
        drop(state);
        self.changed();
    }

    /// Adds to what is blocked, and moves on when that takes in the current song.
    /// A paused song stays, since blocking is no reason to start the music.
    fn block(self: &Arc<Self>, add: impl Fn(&mut Blocklist) -> bool) {
        let mut state = self.state();
        if !add(&mut state.blocked) {
            return;
        }
        let mut only = Blocklist::default();
        add(&mut only);
        state.sift();
        let playing = state
            .order
            .current()
            .is_some_and(|track| only.blocks(track));
        if playing && state.wanted {
            state.failures = 0;
            self.advance(&mut state, false);
        }
        drop(state);
        self.changed();
    }

    /// What follows every change of song or queue.
    fn changed(self: &Arc<Self>) {
        self.state().sift();
        self.announce();
        self.listener.on_queue();
        self.suggest();
        self.keep();
    }

    /// Saves the queue and the settings for the next run.
    fn keep(&self) {
        let mut state = self.state();
        state.kept_at = Instant::now();
        let kept = Kept {
            settings: state.settings,
            blocked: state.blocked.clone(),
            shuffle: state.order.shuffle(),
            repeat: state.repeat,
            queue: state.order.record(PROVIDER).map(|queue| Resume {
                position: state.live_position().as_secs_f32(),
                ..queue
            }),
        };
        drop(state);
        let path = self.kept.clone();
        self.runtime.spawn_blocking(move || {
            static WRITING: Mutex<()> = Mutex::new(());
            let _writing = lock(&WRITING);
            let partial = path.with_extension("partial");
            let saved = serde_json::to_vec(&kept)
                .map_err(anyhow::Error::from)
                .and_then(|body| Ok(std::fs::write(&partial, body)?))
                .and_then(|()| Ok(std::fs::rename(&partial, &path)?));
            if let Err(error) = saved {
                log::warn!("mobile: cannot save the queue: {error:#}");
            }
        });
    }

    /// Adds similar songs once the queue runs low, from a radio of the song that plays.
    fn suggest(self: &Arc<Self>) {
        let mut state = self.state();
        if !state.settings.autoplay
            || state.asking_radio
            || state.repeat != Repeat::Off
            || !station::runs_low(state.order.upcoming().len())
        {
            return;
        }
        let Some(radio) = state
            .session
            .as_ref()
            .and_then(|session| session.features.get::<dyn Radio>())
        else {
            return;
        };
        // a file is nothing YouTube could find songs like
        let current = state
            .order
            .current()
            .and_then(|track| track.id.clone())
            .filter(|id| id.provider().is_some());
        let Some((seed, from)) = state
            .radio
            .clone()
            .filter(|(_, from)| from.is_some())
            .or_else(|| current.map(|id| (id, None)))
        else {
            return;
        };
        state.asking_radio = true;
        drop(state);

        let inner = self.clone();
        self.runtime.spawn(async move {
            let id = seed.provider().unwrap_or_default();
            let answer = radio.track_radio(id, from.as_deref()).await;
            let mut state = inner.state();
            state.asking_radio = false;
            match answer {
                Ok((mut tracks, next)) => {
                    station::unheard(&mut tracks, &state.order.ids());
                    tracks.retain(|track| !state.blocked.blocks(track));
                    let fresh = !tracks.is_empty();
                    // the listener may have turned it off while the songs were on their way
                    if fresh && state.settings.autoplay {
                        // suggestions come from no place with a name
                        state.order.extend_similar(tracks, String::new());
                    }
                    state.radio = Some((seed.clone(), next));
                    drop(state);
                    if fresh {
                        inner.announce();
                        inner.listener.on_queue();
                        inner.keep();
                    }
                }
                Err(error) => log::warn!("mobile: cannot load similar songs: {error:#}"),
            }
        });
    }

    /// Acts on one event of the engine `engine`.
    fn heard(self: &Arc<Self>, event: PlaybackEvent, engine: u64) {
        let mut state = self.state();
        if state.engine != engine {
            return;
        }
        match event {
            PlaybackEvent::Loading { at, .. } => {
                state.phase = Phase::Loading;
                state.settle(at);
            }
            PlaybackEvent::Playing { at, .. } => {
                state.phase = Phase::Playing;
                state.failures = 0;
                state.settle(at);
                // a pause that came in while the song was still loading holds
                if !state.wanted
                    && let Some(player) = &state.player
                {
                    player.pause();
                }
            }
            PlaybackEvent::Paused { at, .. } => {
                state.phase = Phase::Paused;
                state.settle(at);
            }
            PlaybackEvent::Seeked { at, .. } => state.settle(at),
            PlaybackEvent::Position { at, .. } => {
                // the clock runs by itself, so it is put right only once it has strayed
                let strayed = at.abs_diff(state.live_position()) > STRAY;
                if strayed {
                    state.settle(at);
                }
                let fade = Duration::from_secs(state.settings.crossfade_seconds.into());
                // at a higher speed the end comes that much sooner
                let lead = (PRELOAD_BEFORE_END + fade * 2).mul_f64(state.speed.rate().max(1.));
                let length = state.order.current().map(|track| track.duration);
                if let Some(length) = length
                    && !length.is_zero()
                    && length.saturating_sub(at) <= lead
                {
                    self.line_up(&mut state, true);
                }
                let due = state.kept_at.elapsed() >= KEEP_EVERY;
                drop(state);
                if due {
                    self.keep();
                }
                if strayed {
                    self.announce();
                }
                return;
            }
            PlaybackEvent::Downloaded { .. } => {
                self.line_up(&mut state, false);
                return;
            }
            PlaybackEvent::Length { duration, .. } => {
                let Some(mut track) = state.order.current().cloned() else {
                    return;
                };
                let Some(id) = track.id.clone().filter(|_| !duration.is_zero()) else {
                    return;
                };
                track.duration = duration;
                state
                    .order
                    .refresh(|wanted| (*wanted == id).then_some(&track));
            }
            PlaybackEvent::Ended { .. } => {
                match std::mem::take(&mut state.last) {
                    true => self.rest(&mut state),
                    false => self.advance(&mut state, true),
                }
                drop(state);
                return self.changed();
            }
            PlaybackEvent::Unavailable { .. } if !state.online => {
                // only what is on the phone can play, so the queue goes on from there
                match self.next_downloaded(&state) {
                    Some(position) => {
                        if let Some(track) = state.order.select(position) {
                            self.load(&mut state, &track, Duration::ZERO, false);
                        }
                        drop(state);
                    }
                    None => {
                        self.halt(&mut state);
                        drop(state);
                        self.listener.on_trouble(String::new(), true);
                    }
                }
                return self.changed();
            }
            PlaybackEvent::Unavailable { .. } | PlaybackEvent::Throttled { .. } => {
                let title = state
                    .order
                    .current()
                    .map(|track| track.name.clone())
                    .unwrap_or_default();
                state.failures += 1;
                let stopped = state.failures >= FAILURE_LIMIT
                    || !state.wanted
                    || matches!(event, PlaybackEvent::Throttled { .. });
                match stopped {
                    true => self.halt(&mut state),
                    false => {
                        let repeat = std::mem::take(&mut state.repeat);
                        self.advance(&mut state, false);
                        state.repeat = repeat;
                    }
                }
                drop(state);
                self.listener.on_trouble(title, stopped);
                return self.changed();
            }
            PlaybackEvent::Refused
            | PlaybackEvent::Gated
            | PlaybackEvent::Blocked
            | PlaybackEvent::Unsubscribed { .. } => {
                self.halt(&mut state);
                drop(state);
                self.listener.on_trouble(String::new(), true);
                return self.announce();
            }
            PlaybackEvent::OutputChanged { heard } => {
                let at = heard.map_or_else(|| state.live_position(), |(_, at)| at);
                let wanted = state.wanted;
                self.start_engine(&mut state);
                state.settle(at);
                match (wanted, state.order.current().cloned()) {
                    (true, Some(track)) => self.load(&mut state, &track, at, false),
                    _ => state.phase = Phase::Paused,
                }
            }
            PlaybackEvent::Titled { .. }
            | PlaybackEvent::SteppedBack { .. }
            | PlaybackEvent::Commanded(_)
            | PlaybackEvent::Signal { .. } => return,
        }
        drop(state);
        self.announce();
    }

    /// Where the next song that is on the phone stands in the queue.
    fn next_downloaded(&self, state: &State) -> Option<QueuePosition> {
        state
            .order
            .upcoming()
            .position(|track| {
                track
                    .id
                    .as_ref()
                    .is_some_and(|id| id.local().is_some() || self.downloads.holds(&id.to_string()))
            })
            .map(QueuePosition::Upcoming)
    }

    /// Ends the evening: the next song stands ready at its start, and waits for a play.
    fn rest(&self, state: &mut State) {
        if state.repeat != Repeat::One {
            state.order.advance();
        }
        if let Some(player) = &state.player {
            player.stop();
        }
        state.position = Duration::ZERO;
        self.halt(state);
    }

    /// Stops on the current song, which the next play tries again.
    fn halt(&self, state: &mut State) {
        state.wanted = false;
        state.loaded = false;
        state.phase = Phase::Paused;
        let at = state.position;
        state.settle(at);
    }
}

/// Hands every event of one engine over until it or the core is gone.
async fn listen(inner: Weak<Inner>, mut events: Box<dyn PlaybackEvents>, engine: u64) {
    while let Some(event) = events.next().await {
        let Some(inner) = inner.upgrade() else {
            return;
        };
        inner.heard(event, engine);
    }
}

/// Passes on every ask for a proof-of-origin token.
async fn watch_tokens(inner: Weak<Inner>) {
    loop {
        music::potoken::asked().await;
        let Some(inner) = inner.upgrade() else {
            return;
        };
        if let Some(binding) = music::potoken::wanted() {
            inner.listener.on_token_wanted(binding);
        }
    }
}

/// Whether the playlist `id` is one of files on the phone.
fn is_local(id: &str) -> bool {
    ItemId::read(id).is_local()
}

/// The lock, whatever became of the thread that held it last.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
