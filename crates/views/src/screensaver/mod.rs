//! The screen that shows while the app is left alone: a sea at night with a clock over it. The
//! root puts it over the window, and its settings show it small.

use gpui::prelude::*;
use gpui::{App, Context, Entity, FocusHandle, Global, MouseButton, Render, Window, div};
use input::WORKSPACE_CONTEXT;
use state::{Playback, Sonora};

mod clock;
mod sea;

pub(crate) use clock::{CLOCK_FONTS, clock_family, load_clock_font};
pub(crate) use sea::SeaView;

struct Installed(Entity<Screensaver>);

impl Global for Installed {}

/// Whether the screen shows, for the root to draw it and for anything to open it.
pub(crate) struct Screensaver {
    shown: bool,
    sea: Option<Entity<SeaView>>,
    focus: FocusHandle,
}

impl Screensaver {
    /// The one there is, made at the first use.
    pub(crate) fn shared(cx: &mut App) -> Entity<Self> {
        if let Some(installed) = cx.try_global::<Installed>() {
            return installed.0.clone();
        }
        let saver = cx.new(|cx| Self {
            shown: false,
            sea: None,
            focus: cx.focus_handle(),
        });
        cx.set_global(Installed(saver.clone()));
        saver
    }

    /// Shows the screen over the window.
    pub(crate) fn open(cx: &mut App) {
        Self::shared(cx).update(cx, |saver, cx| saver.set_shown(true, cx));
    }

    pub(crate) fn close(cx: &mut App) {
        Self::shared(cx).update(cx, |saver, cx| saver.set_shown(false, cx));
    }

    pub(crate) fn is_shown(&self) -> bool {
        self.shown
    }

    pub(crate) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown == shown {
            return;
        }
        self.shown = shown;
        if shown && self.sea.is_none() {
            let playback = Sonora::global(cx).playback.clone();
            self.sea = Some(cx.new(|cx| SeaView::new(playback, false, cx)));
        }
        cx.notify();
    }

    /// Lets go of the sea and every picture in it, once the last of the screen has faded.
    pub(crate) fn rest(&mut self) {
        if !self.shown {
            self.sea = None;
        }
    }
}

impl Render for Screensaver {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("screensaver")
            .size_full()
            .occlude()
            // the playback keys work over it as they do in the app, and any other key leaves
            .key_context(WORKSPACE_CONTEXT)
            .track_focus(&self.focus)
            .on_key_down(|_, _, cx| Self::close(cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| Self::close(cx))
            .on_mouse_down(MouseButton::Right, |_, _, cx| Self::close(cx))
            .children(self.sea.clone())
    }
}

/// Whether music plays, which is the only time the screen comes by itself.
pub(crate) fn playing(playback: &Entity<Playback>, cx: &App) -> bool {
    match Sonora::global(cx).devices.read(cx).steered() {
        Some(remote) => remote.state.playing,
        None => playback.read(cx).wants_playing(),
    }
}
