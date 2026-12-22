use gpui::{App, Context, Entity};
use logic::blocklist::Blocklist;
use music::{Track, TrackId};

use crate::{AppSettings, Outcome, Playback, Queue, Sonora, Toast, Toasts};

/// Keeps the songs and artists the listener blocked out of what is still to come in the queue.
/// The song playing stays unless it is the one being blocked, and a batch that starts playing by
/// itself is sifted before it reaches the queue.
pub struct Blocks {
    playback: Entity<Playback>,
    queue: Entity<Queue>,
    settings: Entity<AppSettings>,
}

impl Blocks {
    pub fn new(
        playback: Entity<Playback>,
        queue: Entity<Queue>,
        settings: Entity<AppSettings>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&queue, |this, _, cx| this.sift(cx)).detach();
        cx.observe(&settings, |this, _, cx| this.sift(cx)).detach();
        Self {
            playback,
            queue,
            settings,
        }
    }

    /// Takes the blocked songs out of what comes next. A queue that belongs to another device is
    /// that device's own business.
    fn sift(&mut self, cx: &mut Context<Self>) {
        let list = self.settings.read(cx).blocklist();
        if list.is_empty() || self.playback.read(cx).steered(cx).is_some() {
            return;
        }
        let gone = self.queue.read(cx).dropped(list);
        if !gone.is_empty() {
            self.playback
                .update(cx, |playback, cx| playback.leave_out_places(&gone, cx));
        }
    }

    /// Blocks the song, with an Undo, and moves on when it is the one playing.
    pub fn block_song(track: &Track, cx: &mut App) {
        let Some(id) = track.id.clone() else {
            return;
        };
        if update(cx, |list| list.block_song(track)) {
            told("toast-song-blocked", &track.name, cx, move |cx| {
                Self::allow_song(&id, cx)
            });
            let mut only = Blocklist::default();
            only.block_song(track);
            leave(&only, cx);
        }
    }

    pub fn allow_song(id: &TrackId, cx: &mut App) {
        update(cx, |list| list.allow_song(id));
    }

    /// Blocks the artist called `name` on every service, with an Undo, and moves on when a song
    /// of theirs is playing.
    pub fn block_artist(name: &str, cx: &mut App) {
        if update(cx, |list| list.set_artist(name, true)) {
            let undone = name.to_owned();
            told("toast-artist-blocked", name, cx, move |cx| {
                Self::allow_artist(&undone, cx)
            });
            let mut only = Blocklist::default();
            only.set_artist(name, true);
            leave(&only, cx);
        }
    }

    pub fn allow_artist(name: &str, cx: &mut App) {
        update(cx, |list| list.set_artist(name, false));
    }
}

/// Changes the saved list and says whether `change` did anything.
fn update(cx: &mut App, change: impl FnOnce(&mut Blocklist) -> bool) -> bool {
    Sonora::global(cx)
        .settings
        .clone()
        .update(cx, |settings, cx| settings.change_blocklist(change, cx))
}

fn told(key: &'static str, name: &str, cx: &mut App, undo: impl Fn(&mut App) + 'static) {
    let toast = Toast::new(Outcome::Done, key)
        .name(name.to_owned())
        .undo(undo);
    Toasts::post(toast, cx);
}

/// Takes what was just blocked, and nothing else, out of the queue here, even from an album of its
/// own, and then moves on when it is what plays.
fn leave(only: &Blocklist, cx: &mut App) {
    let sonora = Sonora::global(cx);
    let (playback, queue) = (sonora.playback.clone(), sonora.queue.clone());
    playback.update(cx, |playback, cx| {
        if playback.steered(cx).is_some() {
            return;
        }
        let gone = queue.read(cx).holding(only);
        if !gone.is_empty() {
            playback.leave_out_places(&gone, cx);
        }
        if playback.track().is_some_and(|playing| only.blocks(playing)) {
            playback.leave_blocked(cx);
        }
    });
}
