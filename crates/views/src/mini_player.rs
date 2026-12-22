//! The small player that floats over every other window: the cover, the song, and the buttons
//! worth having without the app open. The binary opens its window, since how a window stays on
//! top is up to the platform.

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    App, Context, Entity, FocusHandle, Font, Pixels, Render, SharedString, Size, Window,
    WindowControlArea, div, px, relative, size,
};
use i18n::t;
use input::WORKSPACE_CONTEXT;
use state::{AppSettings, Playback, Sonora};
use ui::{ActiveTheme as _, Artwork, Button, FinSea, Text, Theme};

use crate::root::window_font;
use crate::shared::wave::WaveView;

/// How large the window stands.
pub const MINI_SIZE: Size<Pixels> = size(px(380.), px(76.));
/// The cover at its left.
const COVER: Pixels = px(52.);
/// The room left of the cover and between it and the words.
const PAD: Pixels = px(12.);
const GAP: Pixels = px(8.);
/// The line around it, which the backdrop lies inside.
const EDGE: Pixels = px(1.);
/// The line along the foot that says how far the song is.
const LINE: Pixels = px(2.);
/// The water that stands there instead where the seek bar is drawn as water: how tall its fin is
/// and how much room it gets, which the cover above ends short of.
const FIN: Pixels = px(12.);
const SEA: Pixels = px(15.);
/// How faint the water still to come is against the words' own colour.
const AHEAD: f32 = 0.3;
/// How much of the theme's background lies over the softened cover behind the words, under a dark
/// theme and a light one. A dark cover turns a light theme's dark words muddy sooner.
const VEIL_DARK: f32 = 0.62;
const VEIL_LIGHT: f32 = 0.8;
/// How much of that is left while the player is liquid glass.
const CLEARER: f32 = 0.8;

/// How round the corners of the window are under `theme`.
pub fn mini_radius(theme: &Theme) -> Pixels {
    (theme.radius * 1.5).min(MINI_SIZE.height / 2.)
}

fn settings_of(cx: &App) -> Entity<AppSettings> {
    Sonora::global(cx).settings.clone()
}

/// What a press on one of the window's own buttons does.
type Press = fn(&mut App);

pub struct MiniPlayer {
    playback: Entity<Playback>,
    /// Holds the keyboard where the platform gives the window one, so the playback keys work here
    /// as they do in the app.
    focus: FocusHandle,
    /// The font the listener chose, which the app's own window is set in too.
    font: Font,
    /// The water along the foot, which moves on its own.
    wave: Entity<WaveView>,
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
        let settings = settings_of(cx);
        cx.observe(&settings, |this, _, cx| {
            this.font = window_font(cx);
            cx.notify();
        })
        .detach();
        let font = window_font(cx);
        let wave = cx.new(|cx| WaveView::new(playback.clone(), cx));
        Self {
            playback,
            focus,
            font,
            wave,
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

    /// How far the song is, along the foot. The water starts beside the cover, and the plain line
    /// keeps to the straight of the foot, clear of the round corners.
    fn progress(&self, theme: &Theme, cx: &mut App) -> impl IntoElement {
        let share = self.share(cx);
        let waves = settings_of(cx).read(cx).player_bar_wave()
            && self.playback.read(cx).has_shown_track(cx);
        let corner = mini_radius(theme);
        let foot = div().absolute().right(corner.max(PAD));
        match waves {
            true => {
                let rest = theme.foreground.opacity(AHEAD);
                let water = FinSea::new(FIN, theme.progress_bar, rest).fin(share, FIN / 2.);
                // its troughs stay over the window's own edge
                foot.left(PAD + COVER + GAP)
                    .bottom(EDGE * 2.)
                    .h(SEA)
                    .child(WaveView::place(&self.wave, water, false, cx))
            }
            false => foot.left(corner).bottom_0().h(LINE).child(
                div()
                    .h_full()
                    .w(relative(share))
                    .rounded_full()
                    .bg(theme.primary),
            ),
        }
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
            .when(ui::liquid(cx), |this| this.gap_1())
            .child(
                Button::new("mini-previous")
                    .ghost()
                    .glass_drop()
                    .small()
                    .icon("icons/skip-back.svg")
                    .name(t!("player-previous"))
                    .disabled(idle)
                    .on_click(press(Playback::previous)),
            )
            .child(
                Button::new("mini-toggle")
                    .ghost()
                    .glass_drop()
                    .small()
                    .icon(icon)
                    .name(name)
                    .disabled(idle)
                    .on_click(press(Playback::toggle_play)),
            )
            .child(
                Button::new("mini-next")
                    .ghost()
                    .glass_drop()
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
        } * match ui::liquid(cx) {
            true => CLEARER,
            false => 1.,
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
                        .bg(theme.ground().opacity(veil)),
                )
        });
        let (open, turn, close) = (self.open, self.turn, self.close);

        div()
            .id("mini-player")
            .font(self.font.clone())
            .key_context(WORKSPACE_CONTEXT)
            .track_focus(&self.focus)
            .role(Role::Group)
            .aria_label(t!("mini-player"))
            .relative()
            .size_full()
            .flex()
            .items_center()
            .gap(GAP)
            .pl(PAD)
            .pr_2()
            .rounded(radius)
            .border(EDGE)
            .border_color(theme.border)
            .bg(theme.ground())
            .text_color(theme.foreground)
            .overflow_hidden()
            .children(backdrop)
            .when(ui::liquid(cx), |this| this.child(ui::Liquid::new(radius)))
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
            .child(self.progress(&theme, cx))
    }
}
