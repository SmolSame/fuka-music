//! The small player that floats over every other window: the cover, the song, and the buttons
//! worth having without the app open. The binary opens its window, since how a window stays on
//! top is up to the platform.

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    App, Context, Entity, FocusHandle, Pixels, Render, SharedString, Size, Window,
    WindowControlArea, div, px, relative, size,
};
use i18n::t;
use input::WORKSPACE_CONTEXT;
use state::{Playback, Sonora};
use ui::{ActiveTheme as _, Artwork, Button, Text, Theme};

/// How large the window stands.
pub const MINI_SIZE: Size<Pixels> = size(px(380.), px(76.));
/// The cover at its left.
const COVER: Pixels = px(52.);
/// The line around it, which the backdrop lies inside.
const EDGE: Pixels = px(1.);
/// The line along the foot that says how far the song is.
const LINE: Pixels = px(2.);
/// How much of the theme's background lies over the softened cover behind the words, under a dark
/// theme and a light one. A dark cover turns a light theme's dark words muddy sooner.
const VEIL_DARK: f32 = 0.62;
const VEIL_LIGHT: f32 = 0.8;

/// How round the corners of the window are under `theme`.
pub fn mini_radius(theme: &Theme) -> Pixels {
    (theme.radius * 1.5).min(MINI_SIZE.height / 2.)
}

/// What a press on one of the window's own buttons does.
type Press = fn(&mut App);

pub struct MiniPlayer {
    playback: Entity<Playback>,
    /// Holds the keyboard where the platform gives the window one, so the playback keys work here
    /// as they do in the app.
    focus: FocusHandle,
    /// How far along the line is drawn, in device pixels, so a report that moves it by less
    /// redraws nothing.
    filled: i32,
    /// Opens the app's own window.
    open: Press,
    /// Moves this window to the next corner of the screen.
    turn: Press,
    close: Press,
}

impl MiniPlayer {
    pub fn new(
        open: Press,
        turn: Press,
        close: Press,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let sonora = Sonora::global(cx);
        let (playback, queue) = (sonora.playback.clone(), sonora.queue.clone());
        let ticks = playback.read(cx).ticks().clone();
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        cx.observe(&queue, |_, _, cx| cx.notify()).detach();
        cx.observe(&ticks, |this, _, cx| {
            if this.filled != this.fill(cx) {
                cx.notify();
            }
        })
        .detach();
        Self {
            playback,
            focus,
            filled: 0,
            open,
            turn,
            close,
        }
    }

    /// How far the song is, from 0 to 1.
    fn share(&self, cx: &App) -> f32 {
        let (at, length) = self.playback.read(cx).shown_time(cx);
        match length.is_zero() {
            true => 0.,
            false => (at.as_secs_f32() / length.as_secs_f32()).clamp(0., 1.),
        }
    }

    fn fill(&self, cx: &App) -> i32 {
        (self.share(cx) * f32::from(MINI_SIZE.width)) as i32
    }

    /// Previous, play and next.
    fn transport(&self, cx: &Context<Self>) -> impl IntoElement {
        let held = self.playback.read(cx);
        let playing = match Sonora::global(cx).devices.read(cx).steered() {
            Some(remote) => remote.state.playing,
            None => held.wants_playing(),
        };
        let idle = held.shown_track(cx).is_none();
        let (icon, name) = match playing {
            true => ("icons/pause.svg", t!("play-pause")),
            false => ("icons/play.svg", t!("play-resume")),
        };
        let press = |act: fn(&mut Playback, &mut Context<Playback>)| {
            let playback = self.playback.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| playback.update(cx, act)
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .child(
                Button::new("mini-previous")
                    .ghost()
                    .small()
                    .icon("icons/skip-back.svg")
                    .name(t!("player-previous"))
                    .disabled(idle)
                    .on_click(press(Playback::previous)),
            )
            .child(
                Button::new("mini-toggle")
                    .ghost()
                    .small()
                    .icon(icon)
                    .name(name)
                    .disabled(idle)
                    .on_click(press(Playback::toggle_play)),
            )
            .child(
                Button::new("mini-next")
                    .ghost()
                    .small()
                    .icon("icons/skip-forward.svg")
                    .name(t!("player-next"))
                    .disabled(!held.can_next(cx))
                    .on_click(press(Playback::next)),
            )
    }
}

impl Render for MiniPlayer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.filled = self.fill(cx);
        let theme = *cx.theme();
        let track = self.playback.read(cx).shown_track(cx);
        let cover = track.as_ref().and_then(|track| track.cover.clone());
        let (title, artists) = match &track {
            Some(track) => (
                SharedString::from(track.name.clone()),
                SharedString::from(track.artists.to_string()),
            ),
            None => (t!("player-nothing-playing"), SharedString::default()),
        };
        // the cover softened once and stretched under everything, with enough of the theme's own
        // background over it for the words to read on any cover
        let radius = mini_radius(&theme);
        let veil = match theme.background.l < 0.5 {
            true => VEIL_DARK,
            false => VEIL_LIGHT,
        };
        let backdrop = cover.clone().map(|cover| {
            div()
                .absolute()
                .inset_0()
                .p(EDGE)
                .child(
                    // a hair inside the veil, so no dark cover shows through its soft rim
                    Artwork::new(Some(SharedString::from(cover.to_string())))
                        .size(MINI_SIZE.width - EDGE * 4.)
                        .wide(MINI_SIZE.height - EDGE * 4.)
                        .sampled_at(COVER)
                        .corner_radius((radius - EDGE * 2.).max(Pixels::ZERO))
                        .soft(true)
                        .overlay(),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded((radius - EDGE).max(Pixels::ZERO))
                        .bg(theme.background.opacity(veil)),
                )
        });
        let (open, turn, close) = (self.open, self.turn, self.close);

        div()
            .id("mini-player")
            .key_context(WORKSPACE_CONTEXT)
            .track_focus(&self.focus)
            .role(Role::Group)
            .aria_label(t!("mini-player"))
            .relative()
            .size_full()
            .flex()
            .items_center()
            .gap_2()
            .pl_3()
            .pr_2()
            .rounded(radius)
            .border(EDGE)
            .border_color(theme.border)
            .bg(theme.background)
            .text_color(theme.foreground)
            .overflow_hidden()
            .children(backdrop)
            .child(
                div()
                    .id("mini-cover")
                    .role(Role::Button)
                    .aria_label(t!("mini-player-open"))
                    .flex_none()
                    .cursor_pointer()
                    .on_click(move |_, _, cx| open(cx))
                    .child(
                        Artwork::new(cover.map(|cover| SharedString::from(cover.to_string())))
                            .size(COVER),
                    ),
            )
            .child(
                // the words move the window, where the platform lets it move
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .truncate()
                            .text_size(theme.text(Text::Body))
                            .child(title),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(theme.text(Text::Small))
                            .text_color(theme.muted_foreground)
                            .child(artists),
                    ),
            )
            .child(self.transport(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .child(
                        Button::new("mini-close")
                            .ghost()
                            .small()
                            .backgroundless()
                            .icon("icons/x.svg")
                            .tint(theme.muted_foreground)
                            .name(t!("mini-player-close"))
                            .on_click(move |_, _, cx| close(cx)),
                    )
                    .child(
                        Button::new("mini-turn")
                            .ghost()
                            .small()
                            .backgroundless()
                            .icon("icons/arrow-right-left.svg")
                            .tint(theme.muted_foreground)
                            .name(t!("mini-player-turn"))
                            .on_click(move |_, _, cx| turn(cx)),
                    ),
            )
            .child(
                // it keeps to the straight of the foot, clear of the round corners
                div()
                    .absolute()
                    .left(radius)
                    .right(radius)
                    .bottom_0()
                    .h(LINE)
                    .child(
                        div()
                            .h_full()
                            .w(relative(self.share(cx)))
                            .rounded_full()
                            .bg(theme.primary),
                    ),
            )
    }
}
