//! The wave of a seek bar, kept moving with the music.

use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, Hsla, StyleRefinement, Window, div};
use music::TrackId;
use state::{Playback, PlaybackState, Sonora};
use ui::{ActiveTheme as _, FinSea, SeaDrop, Surge};

use crate::shared::cover_hue::CoverHue;
use crate::shared::visualizer::VisualizerDrive;

/// Every how many ticks of 120 a second the wave moves, with the window in use and while the
/// listener is in another. Each time puts the window on screen again, which is most of what the
/// wave costs, so it is 40 times a second where it is looked at and 10 where it is not.
const FRAMES: u32 = 3;
const FRAMES_AWAY: u32 = 12;
/// How long the fin takes to swim 63% of the way to a place it was sent to.
const GLIDE: Duration = Duration::from_millis(140);
/// The longest gap between two draws the fin still glides over.
const STALL: Duration = Duration::from_millis(250);
/// The least the fin travels in one go, as a share of the bar, that counts as being sent there
/// rather than carried along by the song.
const SENT: f32 = 0.004;
/// How long the loudest a band was lately takes to fall to a third. Each band is drawn against its
/// own, so all of them jump, as high at a low volume as at a high one.
const LOUD: Duration = Duration::from_millis(2500);
/// The least a band's loudest counts as, as a share of the loudest of them all and outright, so
/// one that holds next to nothing does not flicker at full height.
const FAINT: f32 = 0.25;
const QUIETEST: f32 = 0.01;
/// Bends the levels so the beat stands out over what hums along under it.
const PUNCH: f32 = 1.4;
/// How long a wave takes to close 63% of the way up to the music and back down from it. Water is
/// heavy: it swells with a beat and sinks slower than it rose.
const RISE: Duration = Duration::from_millis(130);
const FALL: Duration = Duration::from_millis(380);
/// How long the water takes to close 63% of the way to the colour of a new cover.
const DYE: Duration = Duration::from_millis(420);

/// On a new song the fin dives where it is, goes back under the water and comes up at the start.
const DOWN: f32 = 0.3;
const BACK: f32 = 0.22;
const UP: f32 = 0.45;
/// A fin that has to go back further than this has started the same song over.
const STARTED_OVER: f32 = 0.5;

/// How fast a hand drags the fin for the fullest splash, in bars a second, and the share of it
/// that throws up drops at all.
const RUSHED: f32 = 0.7;
const SPLASHES: f32 = 0.12;
/// How long the water takes to close 63% of the way to a rush, and to calm down after it.
const STIRS: Duration = Duration::from_millis(60);
const CALMS: Duration = Duration::from_millis(320);
/// Under this the water counts as calm again.
const CALM: f32 = 0.01;
/// How many drops the fullest splash throws up in a second, and how many fly at once at most.
const DROPS: f32 = 90.;
const FLYING: usize = 32;
/// What pulls them down again, in heights of the fin a second, every second.
const GRAVITY: f32 = 18.;

/// The fin on its way under the water from where the last song left it.
struct Dive {
    from: f32,
    since: Instant,
}

impl Dive {
    /// How far under the fin is `time` seconds in, from 0 afloat to 1 out of sight.
    fn under(time: f32) -> f32 {
        match time {
            time if time < DOWN => smooth(time / DOWN),
            time if time < DOWN + BACK => 1.,
            time => 1. - smooth((time - DOWN - BACK) / UP),
        }
    }

    /// How far it has come along, from 0 where it dived to 1 where it comes up.
    fn along(time: f32) -> f32 {
        smooth((time - DOWN) / BACK)
    }

    fn over(time: f32) -> bool {
        time >= DOWN + BACK + UP
    }
}

fn smooth(share: f32) -> f32 {
    let share = share.clamp(0., 1.);
    share * share * (3. - 2. * share)
}

/// A drop in the air, with how fast it flies.
struct Fleck {
    drop: SeaDrop,
    along: f32,
    up: f32,
}

/// What a hand that drags the fin does to the water.
#[derive(Default)]
struct Churn {
    /// How hard the fin is rushed along, from -1 back to 1 forward.
    rush: f32,
    flecks: Vec<Fleck>,
    /// The share of the next drop that is due.
    due: f32,
    /// Counts the drops, which gives each its own way to fly.
    thrown: u32,
}

impl Churn {
    /// Goes `since` seconds on, with the fin at `at` and dragged along by `speed` bars a second.
    fn step(&mut self, at: f32, speed: f32, since: f32) {
        let target = (speed / RUSHED).clamp(-1., 1.);
        let pace = match target.abs() > self.rush.abs() {
            true => STIRS,
            false => CALMS,
        };
        self.rush += (target - self.rush) * (1. - (-since / pace.as_secs_f32()).exp());
        if target.abs() > SPLASHES {
            self.due += DROPS * target.abs() * since;
            while self.due >= 1. {
                self.due -= 1.;
                self.throw(at, target);
            }
        }
        for fleck in &mut self.flecks {
            fleck.up -= GRAVITY * since;
            fleck.drop.x += fleck.along * since;
            fleck.drop.y += fleck.up * since;
        }
        self.flecks.retain(|fleck| fleck.drop.y > 0.);
    }

    /// Throws one drop up from the fin's front, most of them back over it.
    fn throw(&mut self, at: f32, rush: f32) {
        if self.flecks.len() >= FLYING {
            return;
        }
        self.thrown = self.thrown.wrapping_add(1);
        // an even spread without a random number generator, by the golden ratio and friends
        let [wide, high, large] = [0.618_034, 0.754_877_7, 0.569_840_3]
            .map(|step: f32| (self.thrown as f32 * step).fract());
        self.flecks.push(Fleck {
            drop: SeaDrop {
                from: at,
                x: rush.signum() * 0.2,
                y: 0.05,
                size: 0.11 + 0.13 * large,
            },
            along: rush * (1.2 - 4. * wide),
            up: (2.4 + 3. * high) * rush.abs().sqrt(),
        });
    }

    /// Whether anything still moves.
    fn stirred(&self) -> bool {
        self.rush.abs() > CALM || !self.flecks.is_empty()
    }
}

/// The wave as a view of its own, so the music moves it without the bar around it being drawn
/// again. The scrubber hands it what to draw, and it adds the music.
pub(crate) struct WaveView {
    playback: Entity<Playback>,
    drive: VisualizerDrive,
    wave: Option<FinSea>,
    /// Where the fin was last drawn and when.
    fin: Option<(f32, Instant)>,
    /// Whether a drag holds the fin, which then stays under the pointer.
    held: bool,
    /// How many seconds the wave has moved.
    time: f32,
    /// The loudest each band was lately.
    loudest: Vec<f32>,
    /// The level each band is drawn at, on its way to the one heard.
    levels: Vec<f32>,
    hue: Entity<CoverHue>,
    /// The colour the water was last drawn in, on its way to the cover's.
    dye: Option<Hsla>,
    /// The song that was shown last.
    track: Option<TrackId>,
    dive: Option<Dive>,
    churn: Churn,
}

impl WaveView {
    pub fn new(playback: Entity<Playback>, cx: &mut Context<Self>) -> Self {
        let drive = VisualizerDrive::restless(FRAMES, FRAMES_AWAY);
        drive.draw_through(cx.entity_id());
        cx.observe(&playback, |this, _, cx| this.follow(cx))
            .detach();
        let hue = CoverHue::shared(cx);
        cx.observe(&hue, |_, _, cx| cx.notify()).detach();
        let settings = Sonora::global(cx).settings.clone();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        let track = playback.read(cx).shown_track(cx).and_then(|track| track.id);
        Self {
            playback,
            drive,
            wave: None,
            fin: None,
            held: false,
            time: 0.,
            loudest: Vec::new(),
            levels: Vec::new(),
            hue,
            dye: None,
            track,
            dive: None,
            churn: Churn::default(),
        }
    }

    /// Sends the fin diving when another song starts.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let track = self
            .playback
            .read(cx)
            .shown_track(cx)
            .and_then(|track| track.id);
        if track != self.track {
            if self.track.is_some() && track.is_some() {
                self.dive();
            }
            self.track = track;
        }
        cx.notify();
    }

    fn dive(&mut self) {
        if let Some((from, _)) = self.fin {
            self.dive = Some(Dive {
                from,
                since: Instant::now(),
            });
        }
    }

    /// Draws `wave` from here on, with the fin under the pointer while `held`.
    pub fn place(view: &Entity<Self>, wave: FinSea, held: bool, cx: &mut App) -> AnyElement {
        let changed = view.update(cx, |this, _| {
            let changed = this.wave.as_ref() != Some(&wave) || this.held != held;
            this.wave = Some(wave);
            this.held = held;
            changed
        });
        // one that changed is drawn along with the bar, and otherwise it draws alone
        match changed {
            true => div().size_full().child(view.clone()).into_any_element(),
            false => view
                .clone()
                .cached(StyleRefinement::default().size_full())
                .island()
                .into_any_element(),
        }
    }

    /// Whether the music plays, here or on a device playback was handed to.
    fn playing(&self, cx: &App) -> bool {
        match Sonora::global(cx).devices.read(cx).steered() {
            Some(remote) => remote.state.playing,
            None => *self.playback.read(cx).state() == PlaybackState::Playing,
        }
    }

    /// Where to draw a fin that belongs at `target`, and how far under the water.
    fn glide(&mut self, target: f32, alive: bool, moves: bool) -> (f32, f32) {
        let now = Instant::now();
        if let Some((from, _)) = self.fin
            && self.dive.is_none()
            && !self.held
            && from - target > STARTED_OVER
            && target < 1. - STARTED_OVER
        {
            self.dive();
        }
        if !moves || self.held {
            self.dive = None;
        }
        let diving = self.dive.as_ref().and_then(|dive| {
            let time = now.duration_since(dive.since).as_secs_f32();
            let at = dive.from + (target - dive.from) * Dive::along(time);
            (!Dive::over(time)).then(|| (at, Dive::under(time)))
        });
        let (at, under) = match (diving, self.fin) {
            (Some(diving), _) => diving,
            (None, Some((from, then))) if alive && !self.held && (target - from).abs() > SENT => {
                let since = now.duration_since(then).min(STALL);
                let share = 1. - (-since.as_secs_f32() / GLIDE.as_secs_f32()).exp();
                (from + (target - from) * share, 0.)
            }
            _ => (target, 0.),
        };
        if diving.is_none() {
            self.dive = None;
        }
        self.fin = Some((at, now));
        (at, under)
    }

    /// The colour to draw the water in: the cover's where that is asked for and it has one, and
    /// `own` otherwise. It takes it on over `since` seconds of moving.
    fn dye(&mut self, own: Hsla, since: f32, moves: bool, cx: &App) -> Hsla {
        let dyed = Sonora::global(cx).settings.read(cx).player_bar_wave_color();
        let target = dyed
            .then(|| self.hue.read(cx).ink(cx.theme()))
            .flatten()
            .unwrap_or(own);
        let drawn = match self.dye {
            Some(drawn) if moves => ui::mix(drawn, target, 1. - (-since / DYE.as_secs_f32()).exp()),
            _ => target,
        };
        self.dye = Some(drawn);
        drawn
    }
}

impl Render for WaveView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let moves = !cx.reduce_motion()
            && Sonora::global(cx)
                .settings
                .read(cx)
                .player_bar_wave_motion();
        let me = cx.entity_id();
        match moves && self.playing(cx) {
            true => {
                let spectrum = self.playback.read(cx).spectrum(cx).unwrap_or_default();
                self.drive.show(me, spectrum, true, window);
            }
            false => self.drive.hide(me, window),
        }
        let life = match moves {
            true => self.drive.presence(),
            false => 0.,
        };
        let last = self.fin;
        let since = match last {
            Some((_, then)) => then.elapsed().min(STALL).as_secs_f32(),
            None => 0.,
        };
        self.time += since * life;
        let Some(wave) = self.wave.clone() else {
            return div();
        };
        let target = wave.fraction().unwrap_or_default();
        let (at, under) = self.glide(target, life > 0., moves);
        let speed = match (last, since > 0.) {
            (Some((from, _)), true) if self.held && moves => (at - from) / since,
            _ => 0.,
        };
        self.churn.step(at, speed, since);
        if !moves {
            self.churn = Churn::default();
        }
        // the music draws these along, but a paused song or one that still loads has none
        if self.dive.is_some() || self.churn.stirred() {
            window.request_animation_frame();
        }
        let ink = self.dye(wave.ink(), since, life > 0., cx);
        let heard = self.drive.levels();
        let levels: Vec<f32> = heard
            .left
            .iter()
            .zip(&heard.right)
            .map(|(left, right)| left.max(*right))
            .collect();
        let fading = (-since / LOUD.as_secs_f32()).exp();
        self.loudest.resize(levels.len(), 0.);
        for (loudest, level) in self.loudest.iter_mut().zip(&levels) {
            *loudest = (*loudest * fading).max(*level);
        }
        let faintest = self.loudest.iter().copied().fold(QUIETEST, f32::max) * FAINT;
        self.levels.resize(levels.len(), 0.);
        for ((drawn, level), loudest) in self.levels.iter_mut().zip(levels).zip(&self.loudest) {
            let target = (level / loudest.max(faintest)).powf(PUNCH);
            let pace = match target > *drawn {
                true => RISE,
                false => FALL,
            };
            *drawn += (target - *drawn) * (1. - (-since / pace.as_secs_f32()).exp());
        }
        div()
            .size_full()
            .child(wave.moved(at).inked(ink).surge(Surge {
                levels: self.levels.clone(),
                time: self.time,
                life,
                under,
                rush: self.churn.rush,
                drops: self.churn.flecks.iter().map(|fleck| fleck.drop).collect(),
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dive_goes_under_before_it_goes_back() {
        assert_eq!(Dive::under(0.), 0.);
        assert_eq!(Dive::along(DOWN), 0.);
        assert_eq!(Dive::under(DOWN + BACK / 2.), 1.);
        assert_eq!(Dive::along(DOWN + BACK), 1.);
        assert!(Dive::over(DOWN + BACK + UP));
        assert!(Dive::under(DOWN + BACK + UP) < 1e-3);
    }

    #[test]
    fn a_rush_throws_up_drops_that_come_down_again() {
        let mut churn = Churn::default();
        for step in 0..10 {
            churn.step(0.2 + step as f32 * 0.02, 1., 0.02);
        }
        assert!(churn.rush > 0.8);
        assert!(!churn.flecks.is_empty() && churn.flecks.len() <= FLYING);
        for _ in 0..200 {
            churn.step(0.4, 0., 0.02);
        }
        assert!(!churn.stirred());
    }

    #[test]
    fn a_slow_hand_does_not_splash() {
        let mut churn = Churn::default();
        for _ in 0..50 {
            churn.step(0.2, RUSHED * SPLASHES * 0.5, 0.02);
        }
        assert!(churn.flecks.is_empty());
    }
}
