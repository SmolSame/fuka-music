//! Files on disk beside what a provider streams, in one engine, so a queue that holds both fades
//! from one into the other like any two songs.

use std::any::Any;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use music::vault::Shelf;
use music::{Ask, Encoding, TrackId};
use sound::decode::Decoded;
use tokio::sync::watch::Receiver;

use crate::{Fetch, Loudness};

/// What a [`Files`] fetch produced, for that fetch alone to look into.
type Opened = Arc<dyn Any + Send + Sync>;

/// A fetch that plays files, handed to a provider without naming the crate it comes from.
#[derive(Clone)]
pub struct Files(Arc<dyn Erased>);

impl Files {
    pub fn new<F>(fetch: F) -> Self
    where
        F: Fetch,
        F::Loaded: Sync,
    {
        Self(Arc::new(fetch))
    }
}

/// The part of [`Fetch`] a file needs, with what it loaded hidden.
#[async_trait]
trait Erased: Send + Sync {
    async fn load(&self, id: &TrackId, ask: Ask) -> Result<Opened>;
    fn length(&self, opened: &Opened) -> Option<Duration>;
    fn loudness(&self, opened: &Opened) -> Option<Loudness>;
    fn encoding(&self, opened: &Opened) -> Option<Encoding>;
    fn titles(&self, opened: &Opened) -> Option<Receiver<Option<String>>>;
    fn open(&self, id: &TrackId, opened: &Opened, at: Duration) -> Option<Decoded>;
}

#[async_trait]
impl<F> Erased for F
where
    F: Fetch,
    F::Loaded: Sync,
{
    async fn load(&self, id: &TrackId, ask: Ask) -> Result<Opened> {
        Ok(Arc::new(Fetch::load(self, id, ask).await?))
    }

    fn length(&self, opened: &Opened) -> Option<Duration> {
        Fetch::length(self, opened.downcast_ref()?)
    }

    fn loudness(&self, opened: &Opened) -> Option<Loudness> {
        Fetch::loudness(self, opened.downcast_ref()?)
    }

    fn encoding(&self, opened: &Opened) -> Option<Encoding> {
        Fetch::encoding(self, opened.downcast_ref()?)
    }

    fn titles(&self, opened: &Opened) -> Option<Receiver<Option<String>>> {
        Fetch::titles(self, opened.downcast_ref()?)
    }

    fn open(&self, id: &TrackId, opened: &Opened, at: Duration) -> Option<Decoded> {
        Fetch::open(self, id, opened.downcast_ref()?, at)
    }
}

/// A provider's fetch that hands files to another one. Without one it is the provider's alone.
pub struct Beside<P> {
    provider: P,
    files: Option<Files>,
}

impl<P: Fetch> Beside<P> {
    pub fn new(provider: P, files: Option<Files>) -> Self {
        Self { provider, files }
    }

    /// The fetch that plays `id` when it names a file.
    fn files(&self, id: &TrackId) -> Option<&Files> {
        self.files.as_ref().filter(|_| id.local().is_some())
    }
}

/// What either fetch produced.
#[derive(Clone)]
pub enum Loaded<L> {
    Provider(L),
    File(Opened),
}

impl<L> Loaded<L> {
    fn provider(&self) -> Option<&L> {
        match self {
            Self::Provider(loaded) => Some(loaded),
            Self::File(_) => None,
        }
    }
}

#[async_trait]
impl<P: Fetch> Fetch for Beside<P>
where
    P::Loaded: Sync,
{
    type Loaded = Loaded<P::Loaded>;

    fn name(&self) -> &'static str {
        self.provider.name()
    }

    fn shelf(&self) -> Option<&Shelf> {
        self.provider.shelf()
    }

    fn plays_offline(&self) -> bool {
        self.provider.plays_offline()
    }

    async fn load(&self, id: &TrackId, ask: Ask) -> Result<Self::Loaded> {
        match self.files(id) {
            Some(files) => files.0.load(id, ask).await.map(Loaded::File),
            None => self.provider.load(id, ask).await.map(Loaded::Provider),
        }
    }

    fn length(&self, loaded: &Self::Loaded) -> Option<Duration> {
        match loaded {
            Loaded::Provider(loaded) => self.provider.length(loaded),
            Loaded::File(opened) => self.files.as_ref()?.0.length(opened),
        }
    }

    fn loudness(&self, loaded: &Self::Loaded) -> Option<Loudness> {
        match loaded {
            Loaded::Provider(loaded) => self.provider.loudness(loaded),
            Loaded::File(opened) => self.files.as_ref()?.0.loudness(opened),
        }
    }

    fn encoding(&self, loaded: &Self::Loaded) -> Option<Encoding> {
        match loaded {
            Loaded::Provider(loaded) => self.provider.encoding(loaded),
            Loaded::File(opened) => self.files.as_ref()?.0.encoding(opened),
        }
    }

    fn gated(&self, error: &anyhow::Error) -> bool {
        self.provider.gated(error)
    }

    fn refused(&self, error: &anyhow::Error) -> bool {
        self.provider.refused(error)
    }

    fn blocked(&self, error: &anyhow::Error) -> bool {
        self.provider.blocked(error)
    }

    async fn label(&self, id: &TrackId) -> Option<String> {
        self.provider.label(id).await
    }

    async fn downloaded(&self, loaded: &Self::Loaded) {
        if let Some(loaded) = loaded.provider() {
            self.provider.downloaded(loaded).await;
        }
    }

    fn abandon(&self, loaded: &Self::Loaded) {
        if let Some(loaded) = loaded.provider() {
            self.provider.abandon(loaded);
        }
    }

    fn spoiled(&self, loaded: &Self::Loaded) -> bool {
        loaded
            .provider()
            .is_some_and(|loaded| self.provider.spoiled(loaded))
    }

    fn titles(&self, loaded: &Self::Loaded) -> Option<Receiver<Option<String>>> {
        match loaded {
            Loaded::Provider(loaded) => self.provider.titles(loaded),
            Loaded::File(opened) => self.files.as_ref()?.0.titles(opened),
        }
    }

    fn progress(&self, loaded: &Self::Loaded) -> Option<f32> {
        self.provider.progress(loaded.provider()?)
    }

    fn open(&self, id: &TrackId, loaded: &Self::Loaded, at: Duration) -> Option<Decoded> {
        match loaded {
            Loaded::Provider(loaded) => self.provider.open(id, loaded, at),
            Loaded::File(opened) => self.files.as_ref()?.0.open(id, opened, at),
        }
    }

    fn open_near(
        &self,
        id: &TrackId,
        loaded: &Self::Loaded,
        at: Duration,
    ) -> Option<(Decoded, Duration)> {
        match loaded {
            Loaded::Provider(loaded) => self.provider.open_near(id, loaded, at),
            Loaded::File(_) => Fetch::open(self, id, loaded, at).map(|source| (source, at)),
        }
    }

    /// A file opened again at the target lands where a seek in it would, so what the provider
    /// needs holds for both.
    fn reopen_to_seek(&self) -> bool {
        self.provider.reopen_to_seek()
    }
}
