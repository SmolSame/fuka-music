//! Spotify playlists that are kept up to date on the provider the listener is signed in to. A
//! playlist brought over from a link can be followed: once a day, while the app runs, its public
//! page is read again and the songs added since are added here too. No Spotify account is needed.
//!
//! Songs are only ever added. One taken out of the playlist on Spotify stays here, so nothing the
//! listener kept is lost to a change they did not make.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use gpui::{App, Context, Entity, SharedString, Task};
use music::features::IsrcLookup;
use serde::{Deserialize, Serialize};
use transfer::Trouble;
use transfer::carry::{self, Done, Update};

use crate::{
    Io, Library, Network, Outcome, Session, SessionEvent, Shelf, Sonora, Target, Toast, Toasts,
};

/// How long after a check the next one is due.
const DAY: i64 = 20 * 60 * 60;
/// How often the clock looks for a playlist that is due.
const LOOK: Duration = Duration::from_secs(30 * 60);
/// How long after signing in the first check waits, so it stays out of the way of the start.
const SETTLE: Duration = Duration::from_secs(90);

/// A followed playlist.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Follow {
    /// The link to it on Spotify.
    link: String,
    pub name: String,
    /// The provider it was brought over to, the account there and its id.
    slug: String,
    account: String,
    pub playlist: String,
    /// The songs already looked for, so each is searched for once.
    known: Vec<String>,
    /// When it was last read, in seconds since 1970.
    #[serde(default)]
    checked: i64,
    /// Whether the last check could not read it on Spotify or write it here.
    #[serde(default)]
    pub failed: bool,
}

/// The account a playlist is brought over to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Home {
    slug: String,
    account: String,
}

impl Home {
    pub(crate) fn now(session: &Session) -> Option<Self> {
        Some(Self {
            slug: session.provider_slug()?.to_owned(),
            account: session.own_id().unwrap_or_default().to_owned(),
        })
    }

    fn holds(&self, follow: &Follow) -> bool {
        self.slug == follow.slug && self.account == follow.account
    }
}

impl Follow {
    fn due(&self, now: i64) -> bool {
        // a clock set back must not hold it off for good
        (now - self.checked).abs() >= DAY
    }
}

/// The playlists followed, and the daily check on them.
pub struct Follows {
    list: Vec<Follow>,
    path: PathBuf,
    session: Entity<Session>,
    library: Entity<Library>,
    /// The check under way.
    checking: Option<Task<()>>,
    /// The playlist it is at, and what stops it there before it writes anything.
    at: Option<(String, Arc<AtomicBool>)>,
    saving: Option<Task<()>>,
    _clock: Task<()>,
}

impl Follows {
    pub fn new(
        path: PathBuf,
        session: Entity<Session>,
        library: Entity<Library>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&session, |this, _, event, cx| match event {
            SessionEvent::SignedIn => this.start_clock(cx),
            SessionEvent::SignedOut => {
                this.stop(|_| true);
                this.checking = None;
            }
            _ => {}
        })
        .detach();
        Self {
            list: read(&path),
            path,
            session,
            library,
            checking: None,
            at: None,
            saving: None,
            _clock: Task::ready(()),
        }
    }

    /// The playlists followed on the account signed in to now.
    pub fn shown(&self, cx: &App) -> Vec<&Follow> {
        let home = Home::now(self.session.read(cx));
        self.list
            .iter()
            .filter(|follow| home.as_ref().is_some_and(|home| home.holds(follow)))
            .collect()
    }

    /// Stops the check at a playlist that `wanted` names, which then writes nothing.
    fn stop(&self, wanted: impl Fn(&str) -> bool) {
        if let Some((playlist, stop)) = &self.at
            && wanted(playlist)
        {
            stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn checking(&self) -> bool {
        self.checking.is_some()
    }

    /// Follows the playlist at `link`, which an import just brought over to `home` as `done`.
    pub(crate) fn begin(link: String, home: Home, done: &Done, cx: &mut App) {
        let Some((playlist, name)) = done.made.first().cloned() else {
            return;
        };
        let known = done.answered.clone();
        let follows = Sonora::global(cx).follows.clone();
        follows.update(cx, |this, cx| {
            this.list
                .retain(|follow| follow.link != link || !home.holds(follow));
            this.list.insert(
                0,
                Follow {
                    link,
                    name,
                    slug: home.slug,
                    account: home.account,
                    playlist,
                    known,
                    checked: now(),
                    failed: false,
                },
            );
            this.save(cx);
            cx.notify();
        });
    }

    /// Stops following a playlist, which stays as it is.
    pub fn end(&mut self, playlist: &str, cx: &mut Context<Self>) {
        self.stop(|at| at == playlist);
        self.list.retain(|follow| follow.playlist != playlist);
        self.save(cx);
        cx.notify();
    }

    fn start_clock(&mut self, cx: &mut Context<Self>) {
        self._clock = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            loop {
                if this.update(cx, |this, cx| this.check(false, cx)).is_err() {
                    return;
                }
                cx.background_executor().timer(LOOK).await;
            }
        });
    }

    /// Brings the playlists that are due up to date one after another, or all of them when `asked`
    /// to. It does nothing while one check runs, while an import does, or with no account to
    /// write to.
    pub fn check(&mut self, asked: bool, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        if self.checking.is_some()
            || !session.authenticated()
            || Network::lost(cx)
            || self.library.read(cx).importing_spotify()
        {
            return;
        }
        let Some(client) = session.client_of(Shelf::Streaming) else {
            return;
        };
        let isrc = session
            .features_of(Shelf::Streaming)
            .get::<dyn IsrcLookup>();
        let now = now();
        let due: Vec<Follow> = self
            .shown(cx)
            .into_iter()
            .filter(|follow| asked || follow.due(now))
            .cloned()
            .collect();
        if due.is_empty() {
            return;
        }
        let io = Io::global(cx);
        self.checking = Some(cx.spawn(async move |this, cx| {
            for follow in due {
                let stop = Arc::new(AtomicBool::new(false));
                let still = this.update(cx, |this, _| {
                    this.at = Some((follow.playlist.clone(), stop.clone()));
                    this.list
                        .iter()
                        .any(|held| held.playlist == follow.playlist)
                });
                match still {
                    Ok(true) => {}
                    // the listener stopped following it while it waited its turn
                    Ok(false) => continue,
                    Err(_) => return,
                }
                let (client, isrc) = (client.clone(), isrc.clone());
                let read = follow.clone();
                let work = io.spawn(async move { bring(&read, &*client, isrc, &stop).await });
                let result = crate::join(work).await;
                // a provider that asked to slow down is left alone until the next check
                let refused = matches!(&result, Ok((_, update)) if update.cut_short.is_some());
                if this
                    .update(cx, |this, cx| this.checked(&follow, result, asked, cx))
                    .is_err()
                {
                    return;
                }
                if refused {
                    break;
                }
            }
            this.update(cx, |this, cx| {
                this.at = None;
                this.checking = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn checked(
        &mut self,
        follow: &Follow,
        result: Result<(String, Update)>,
        asked: bool,
        cx: &mut Context<Self>,
    ) {
        if matches!(&result, Ok((_, update)) if update.cancelled) {
            return;
        }
        // the listener may have stopped following it meanwhile
        let Some(held) = self
            .list
            .iter_mut()
            .find(|held| held.playlist == follow.playlist)
        else {
            return;
        };
        held.checked = now();
        held.failed = result.is_err();
        let slowed = asked && matches!(&result, Ok((_, update)) if update.cut_short.is_some());
        match result {
            Ok((name, update)) => {
                held.known.extend(update.answered);
                if !name.is_empty() {
                    held.name = name;
                }
                if update.added > 0 {
                    log::info!("follows: added {} songs to a playlist", update.added);
                    let playlist = Shelf::Streaming.id(&held.playlist);
                    let id = playlist.text().to_string();
                    let toast = Toast::new(Outcome::Done, "spotify-follow-added")
                        .name(held.name.clone())
                        .count(update.added)
                        .target(Some(Target::Playlist(SharedString::from(id))));
                    Toasts::post(toast, cx);
                    self.library
                        .update(cx, |library, cx| library.playlists_changed(&[playlist], cx));
                } else if asked && !slowed {
                    let name = held.name.clone();
                    Toasts::about(Outcome::Info, "spotify-follow-current", name, cx);
                }
            }
            Err(error) => {
                log::warn!("follows: cannot bring a playlist up to date: {error:#}");
                if asked || Trouble::of(&error) == Some(Trouble::Private) {
                    let name = held.name.clone();
                    Toasts::about(Outcome::Failed, "spotify-follow-failed", name, cx);
                }
            }
        }
        if slowed {
            Toasts::show(Outcome::Failed, "spotify-follow-slowed", cx);
        }
        self.save(cx);
        cx.notify();
    }

    /// Writes the list on a background thread.
    fn save(&mut self, cx: &mut Context<Self>) {
        let (list, path) = (self.list.clone(), self.path.clone());
        self.saving = Some(cx.background_executor().spawn(async move {
            if let Err(error) = write(&path, &list) {
                log::error!("follows: cannot save {}: {error:#}", path.display());
            }
        }));
    }
}

/// Reads the playlist again and adds what is new. Returns its name on Spotify now with it.
async fn bring(
    follow: &Follow,
    client: &dyn music::MusicApi,
    isrc: Option<Arc<dyn IsrcLookup>>,
    stop: &AtomicBool,
) -> Result<(String, Update)> {
    let list = transfer::spotify::fetch(&follow.link).await?;
    let known: HashSet<String> = follow.known.iter().cloned().collect();
    let update = carry::update(
        &list,
        &known,
        &follow.playlist,
        client,
        isrc.as_deref(),
        stop,
    )
    .await?;
    Ok((list.name, update))
}

/// Where the list is kept, beside the app's other state.
pub(crate) fn standard() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("fuka")
        .join("spotify-follows.json")
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn read(path: &Path) -> Vec<Follow> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            log::warn!("follows: cannot read {}: {error}", path.display());
            return Vec::new();
        }
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|error| {
        log::warn!("follows: cannot read {}: {error}", path.display());
        Vec::new()
    })
}

/// Replaces the file with a new one beside it, so an interrupted save leaves the last one whole.
fn write(path: &Path, list: &[Follow]) -> Result<()> {
    let folder = path.parent().context("the file has no folder")?;
    std::fs::create_dir_all(folder)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(&serde_json::to_vec(list)?)?;
    file.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playlist_is_due_a_day_after_its_last_check_and_after_the_clock_went_back() {
        let follow = Follow {
            link: "https://open.spotify.com/playlist/a".into(),
            name: "Morning".into(),
            slug: "youtube".into(),
            account: "me".into(),
            playlist: "PL1".into(),
            known: vec!["a".into()],
            checked: 1_000_000,
            failed: false,
        };
        assert!(!follow.due(1_000_000 + 60));
        assert!(follow.due(1_000_000 + DAY));
        assert!(follow.due(1_000_000 - DAY));

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("data").join("follows.json");
        assert!(read(&path).is_empty());
        write(&path, std::slice::from_ref(&follow)).unwrap();
        assert_eq!(read(&path), [follow]);
        std::fs::write(&path, "not json").unwrap();
        assert!(read(&path).is_empty());
    }
}
