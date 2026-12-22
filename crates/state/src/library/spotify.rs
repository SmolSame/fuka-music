//! Spotify playlists brought over to the provider the listener is signed in to, such as YouTube
//! Music, with no Spotify account. `transfer` reads the lists; this finds each song here with the
//! same matcher a cross-service Session uses, then writes one playlist per list.
//!
//! An import runs in the background for minutes, so it holds its own task rather than the one
//! slot every other playlist change waits on, and a toast follows it with a ring that fills and a
//! button that stops it.
//!
//! [`transfer::carry`] does the searching and the writing, and says why it takes its time.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::Result;
use gpui::{Context, SharedString, Task};
use music::features::IsrcLookup;
use transfer::carry::{self, Done, Progress};
use transfer::{List, Trouble};

use super::{Library, Shelf};
use crate::follows::Home;
use crate::{Follows, Outcome, Target, Toast, Toasts};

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

impl Library {
    /// Whether a Spotify import is under way.
    pub fn importing_spotify(&self) -> bool {
        self.spotify.is_some()
    }

    /// Reads the lists `source` holds, finds their songs on the streaming provider and writes
    /// each list there as a new playlist. One import runs at a time, and a guest or a signed-out
    /// session cannot write playlists, so those are turned down with a toast.
    ///
    /// With `follow` a playlist from a link is kept up to date from then on, see [`Follows`].
    pub fn import_spotify(&mut self, source: SpotifySource, follow: bool, cx: &mut Context<Self>) {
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
        // the account is the one it starts on, whoever is signed in once it is done
        let link = match &source {
            SpotifySource::Link(link) if follow => {
                Home::now(self.session.read(cx)).map(|home| (link.clone(), home))
            }
            _ => None,
        };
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
                carry::run(lists, client, isrc, &liked, &stop, &progress).await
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
                if let (Some((link, home)), Ok(done)) = (link, &result) {
                    Follows::begin(link, home, done, cx);
                }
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

/// Replaces the toast that followed the import with what it came to. The listener may have
/// dismissed that one, so a new toast is shown rather than the old one settled.
fn report(toast: usize, outcome: Toast, cx: &mut Context<Library>) {
    Toasts::close(toast, cx);
    Toasts::post(outcome, cx);
}
