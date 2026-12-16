//! Playlists brought over from Spotify, from a shared link or a file, with no Spotify account.
//! `transfer` does the work, the same way as for the desktop app.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Result;
use music::MusicApi;
use transfer::carry::{self, Progress};
use transfer::{List, Trouble};

use crate::model::{ImportOutcome, ImportProgress};

/// The one import that may be under way.
#[derive(Default)]
pub struct Imports(Mutex<Option<Running>>);

#[derive(Clone, Default)]
struct Running {
    stop: Arc<AtomicBool>,
    progress: Arc<Progress>,
}

impl Imports {
    fn slot(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn progress(&self) -> Option<ImportProgress> {
        self.slot().as_ref().map(|running| ImportProgress {
            looked: running.progress.looked.load(Ordering::Relaxed) as u32,
            total: running.progress.total.load(Ordering::Relaxed) as u32,
            waiting: running.progress.waiting.load(Ordering::Relaxed),
        })
    }

    /// Stops the import after the song it is looking for, and writes nothing.
    pub fn stop(&self) {
        if let Some(running) = self.slot().as_ref() {
            running.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Reads `source`, a link or a path, and writes its playlists through `api`. The saved songs
    /// become a playlist named `liked`.
    pub async fn run(
        &self,
        source: String,
        liked: &str,
        api: Arc<dyn MusicApi>,
    ) -> Result<ImportOutcome> {
        let running = Running::default();
        {
            let mut slot = self.slot();
            anyhow::ensure!(slot.is_none(), "an import is already under way");
            *slot = Some(running.clone());
        }
        let done = carry_over(source, liked, api, &running).await;
        *self.slot() = None;
        done
    }
}

async fn carry_over(
    source: String,
    liked: &str,
    api: Arc<dyn MusicApi>,
    running: &Running,
) -> Result<ImportOutcome> {
    let lists = match read(source).await {
        Ok(lists) => lists,
        Err(error) => {
            return match Trouble::of(&error) {
                Some(why) => Ok(ImportOutcome::Unreadable { why: why.into() }),
                None => Err(error),
            };
        }
    };
    let done = carry::run(lists, api, None, liked, &running.stop, &running.progress).await?;
    if done.cancelled {
        return Ok(ImportOutcome::Cancelled);
    }
    let cut_short = done.cut_short.is_some();
    let Some((first, _)) = done.made.first().cloned() else {
        return Ok(ImportOutcome::Nothing { cut_short });
    };
    Ok(ImportOutcome::Made {
        first,
        names: done.made.into_iter().map(|(_, name)| name).collect(),
        found: done.found as u32,
        missing: done.missing as u32,
        truncated: done.truncated,
        cut_short,
    })
}

async fn read(source: String) -> Result<Vec<List>> {
    if source.starts_with('/') {
        let path = PathBuf::from(source);
        return tokio::task::spawn_blocking(move || transfer::read_file(&path)).await?;
    }
    Ok(vec![transfer::spotify::fetch(&source).await?])
}
