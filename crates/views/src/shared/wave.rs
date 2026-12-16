//! The wave of a seek bar, kept moving with the music.

use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, StyleRefinement, Window, div};
use state::{Playback, PlaybackState, Sonora};
use ui::{FinSea, Surge};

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
}

impl WaveView {
    pub fn new(playback: Entity<Playback>, cx: &mut Context<Self>) -> Self {
        let drive = VisualizerDrive::restless(FRAMES, FRAMES_AWAY);
        drive.draw_through(cx.entity_id());
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        let settings = Sonora::global(cx).settings.clone();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        Self {
            playback,
            drive,
            wave: None,
            fin: None,
            held: false,
            time: 0.,
            loudest: Vec::new(),
            levels: Vec::new(),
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

    /// Where to draw a fin that belongs at `target`.
    fn glide(&mut self, target: f32, alive: bool) -> f32 {
        let now = Instant::now();
        let at = match self.fin {
            Some((from, then)) if alive && !self.held && (target - from).abs() > SENT => {
                let since = now.duration_since(then).min(STALL);
                from + (target - from) * (1. - (-since.as_secs_f32() / GLIDE.as_secs_f32()).exp())
            }
            _ => target,
        };
        self.fin = Some((at, now));
        at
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
        let since = match self.fin {
            Some((_, then)) => then.elapsed().min(STALL).as_secs_f32(),
            None => 0.,
        };
        self.time += since * life;
        let Some(wave) = self.wave.clone() else {
            return div();
        };
        let at = self.glide(wave.fraction().unwrap_or_default(), life > 0.);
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
        div().size_full().child(wave.moved(at).surge(Surge {
            levels: self.levels.clone(),
            time: self.time,
            life,
        }))
    }
}
