//! Plays sound faster or slower without changing its pitch. It cuts the sound into short pieces,
//! takes them closer together or further apart than they stand in the track, and joins each to the
//! last where the two waves fit best (waveform similarity overlap-add).

use std::ops::Range;

/// How fast sound plays, in hundredths of its own speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Speed(u16);

impl Speed {
    pub const NORMAL: Self = Self(100);
    pub const SLOWEST: Self = Self(50);
    pub const FASTEST: Self = Self(200);

    /// The speed of `hundredths` of the track's own, held between the slowest and the fastest.
    pub fn of(hundredths: u16) -> Self {
        Self(hundredths.clamp(Self::SLOWEST.0, Self::FASTEST.0))
    }

    pub fn hundredths(self) -> u16 {
        self.0
    }

    /// How many seconds of the track pass in one second.
    pub fn rate(self) -> f64 {
        f64::from(self.0) / 100.
    }
}

impl Default for Speed {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// How long the join of two pieces lasts, in seconds.
const JOIN: f64 = 0.010;
/// How long a piece is at the slowest and at the fastest speed. Slow sound needs long pieces, or
/// the same bit of it is heard twice as a flutter, and fast sound short ones, or whole beats fall
/// between them.
const PIECE: [f64; 2] = [0.090, 0.040];
/// How far a piece may start from where it should, at the slowest and at the fastest speed.
const SEEK: [f64; 2] = [0.020, 0.015];
/// The rate the fit of two waves is judged at. The pitch of nearly all music lies far below it.
const JUDGED_RATE: u32 = 12_000;

/// The lengths one speed works with, in frames.
#[derive(Clone, Copy, Debug)]
struct Cut {
    join: usize,
    piece: usize,
    seek: usize,
    /// How far the next piece starts after this one.
    advance: f64,
}

impl Cut {
    fn of(speed: Speed, rate: u32) -> Self {
        let (slow, fast) = (Speed::SLOWEST.rate(), Speed::FASTEST.rate());
        let along = (speed.rate() - slow) / (fast - slow);
        let frames = |seconds: f64| (seconds * f64::from(rate)).round() as usize;
        let between = |[from, to]: [f64; 2]| frames(from + (to - from) * along);
        let join = frames(JOIN).max(1);
        let piece = between(PIECE).max(join * 2 + 1);
        Self {
            join,
            piece,
            seek: between(SEEK),
            advance: speed.rate() * (piece - join) as f64,
        }
    }

    /// How many frames have to be waiting before a piece can be cut.
    fn needed(&self) -> usize {
        self.piece.max(self.advance.ceil() as usize + self.join) + self.seek
    }
}

/// A piece of stretched sound and how much of the track went into it, in samples across every
/// channel, which is what the position is counted in.
pub(crate) struct Stretched {
    pub(crate) samples: Vec<f32>,
    pub(crate) covers: usize,
}

/// Sound on its way through a change of speed. It holds back up to a piece of it, until more
/// arrives or `finish` lets the rest out.
pub(crate) struct Stretch {
    speed: Speed,
    rate: u32,
    channels: usize,
    cut: Cut,
    /// What is waiting, interleaved.
    input: Vec<f32>,
    /// The end of the last piece, which fades into the next one. Empty before the first.
    tail: Vec<f32>,
    /// The part of a frame the last advances left over.
    left_over: f64,
    /// Samples taken out of `input` that no output has been counted for.
    owed: usize,
}

impl Stretch {
    pub(crate) fn new(rate: u32) -> Self {
        Self {
            speed: Speed::NORMAL,
            rate,
            channels: 2,
            cut: Cut::of(Speed::NORMAL, rate),
            input: Vec::new(),
            tail: Vec::new(),
            left_over: 0.,
            owed: 0,
        }
    }

    /// Whether sound can go past it untouched.
    pub(crate) fn idle(&self) -> bool {
        self.speed == Speed::NORMAL && self.input.is_empty() && self.tail.is_empty()
    }

    pub(crate) fn speed(&self) -> Speed {
        self.speed
    }

    pub(crate) fn channels(&self) -> usize {
        self.channels
    }

    pub(crate) fn set_speed(&mut self, speed: Speed) {
        self.speed = speed;
        self.cut = Cut::of(speed, self.rate);
    }

    /// Drops everything held, for sound from another place in the track or another track.
    pub(crate) fn reset(&mut self) {
        self.input.clear();
        self.tail.clear();
        self.left_over = 0.;
        self.owed = 0;
    }

    /// Samples of the track taken in and not yet covered by what came out.
    pub(crate) fn held(&self) -> usize {
        self.input.len() + self.owed
    }

    /// Takes in `samples` of `channels` channels and hands back what is ready in `out`, an empty
    /// buffer, which stays empty until enough has come in. Sound of another channel count has to
    /// follow a `finish`.
    pub(crate) fn push(
        &mut self,
        samples: &[f32],
        channels: usize,
        mut out: Vec<f32>,
    ) -> Stretched {
        self.channels = channels.max(1);
        self.input.extend_from_slice(samples);
        let mut taken = 0;
        while self.waiting() - taken >= self.cut.needed() {
            taken += self.piece(taken, &mut out);
        }
        self.take_out(taken);
        self.hand_out(out)
    }

    /// Lets out what is held into `out`, an empty buffer, at the track's own speed, as when nothing follows or the speed goes
    /// back to normal.
    pub(crate) fn finish(&mut self, mut out: Vec<f32>) -> Stretched {
        let channels = self.channels;
        let waiting = self.waiting();
        let join = (self.tail.len() / channels).min(waiting);
        // a fit is judged over the whole of the tail, so there has to be as much to judge it by
        let start = match join > 0 && join * channels == self.tail.len() {
            true => self.fit(0, self.cut.seek.min(waiting - join)),
            false => 0,
        };
        self.join(start, join, &mut out);
        if join * channels < self.tail.len() {
            // nothing is left to fade into, so the end fades out by itself
            let rest = self.tail.len() / channels - join;
            let from = join * channels;
            out.extend(
                self.tail[from..]
                    .iter()
                    .enumerate()
                    .map(|(at, sample)| sample * (1. - (at / channels) as f32 / rest as f32)),
            );
        }
        out.extend_from_slice(&self.input[(start + join) * channels..waiting * channels]);
        self.tail.clear();
        self.left_over = 0.;
        self.take_out(waiting);
        self.hand_out(out)
    }

    fn waiting(&self) -> usize {
        self.input.len() / self.channels
    }

    fn take_out(&mut self, frames: usize) {
        let samples = frames * self.channels;
        self.input.drain(..samples);
        self.owed += samples;
    }

    /// What came out with everything taken in since the last time, so no part of the track is
    /// ever left out of the count.
    fn hand_out(&mut self, samples: Vec<f32>) -> Stretched {
        let covers = match samples.is_empty() {
            true => 0,
            false => std::mem::take(&mut self.owed),
        };
        Stretched { samples, covers }
    }

    /// Cuts the piece that belongs `from` frames into what is waiting, joins it to the last one
    /// and returns how far the next one starts after it.
    fn piece(&mut self, from: usize, out: &mut Vec<f32>) -> usize {
        let Cut {
            join, piece, seek, ..
        } = self.cut;
        let channels = self.channels;
        let start = match self.tail.is_empty() {
            true => from,
            false => from + self.fit(from, seek),
        };
        let joined = self.tail.len() / channels;
        self.join(start, joined, out);
        let body: Range<usize> = (start + joined) * channels..(start + piece - join) * channels;
        out.extend_from_slice(&self.input[body]);
        self.tail.clear();
        self.tail.extend_from_slice(
            &self.input[(start + piece - join) * channels..(start + piece) * channels],
        );

        let advance = self.cut.advance + self.left_over;
        self.left_over = advance.fract();
        advance as usize
    }

    /// Fades the last piece's end out and what starts `start` frames in, in, over `frames`.
    fn join(&self, start: usize, frames: usize, out: &mut Vec<f32>) {
        let channels = self.channels;
        for frame in 0..frames {
            let into = (frame as f32 + 0.5) / frames as f32;
            for channel in 0..channels {
                let old = self.tail[frame * channels + channel];
                let new = self.input[(start + frame) * channels + channel];
                out.push(old * (1. - into) + new * into);
            }
        }
    }

    /// How many frames after `from`, within `seek`, the sound fits the last piece's end best. It
    /// looks in coarse steps first and then around the best of them.
    fn fit(&self, from: usize, seek: usize) -> usize {
        let step = (self.rate / JUDGED_RATE).max(1) as usize;
        let coarse = step * 4;
        let best = |offsets: &mut dyn Iterator<Item = usize>| {
            offsets
                .map(|offset| (offset, self.likeness(from + offset, step)))
                .fold((0, f32::MIN), |best, next| match next.1 > best.1 {
                    true => next,
                    false => best,
                })
                .0
        };
        let near = best(&mut (0..=seek).step_by(coarse));
        best(
            &mut (near.saturating_sub(coarse)..=(near + coarse).min(seek))
                .step_by(step.div_ceil(2)),
        )
    }

    /// How alike the last piece's end and the sound `start` frames in are, from -1 to 1, judged on
    /// every `step`th frame with the channels taken together.
    fn likeness(&self, start: usize, step: usize) -> f32 {
        let channels = self.channels;
        let mono = |samples: &[f32], frame: usize| -> f32 {
            samples[frame * channels..(frame + 1) * channels]
                .iter()
                .sum()
        };
        let (mut product, mut energy) = (0f32, 0f32);
        for frame in (0..self.tail.len() / channels).step_by(step) {
            let new = mono(&self.input, start + frame);
            product += mono(&self.tail, frame) * new;
            energy += new * new;
        }
        product / energy.max(1e-9).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    const RATE: u32 = 48_000;

    fn tone(hertz: f64, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|at| {
                let sample = (at as f64 * hertz * TAU / f64::from(RATE)).sin() as f32 * 0.5;
                [sample, sample * 0.5]
            })
            .collect()
    }

    /// Runs `samples` through in packets the size a decoder hands over.
    fn run(stretch: &mut Stretch, samples: &[f32]) -> (Vec<f32>, usize) {
        let mut out = Vec::new();
        let mut covered = 0;
        for packet in samples.chunks(2_304) {
            let done = stretch.push(packet, 2, Vec::new());
            covered += done.covers;
            out.extend(done.samples);
        }
        let done = stretch.finish(Vec::new());
        covered += done.covers;
        out.extend(done.samples);
        (out, covered)
    }

    /// The pitch of the left channel, from how often it rises through zero.
    fn pitch(samples: &[f32]) -> f64 {
        let left: Vec<f32> = samples.iter().step_by(2).copied().collect();
        let rises = left
            .windows(2)
            .filter(|pair| pair[0] < 0. && pair[1] >= 0.)
            .count();
        rises as f64 * f64::from(RATE) / left.len() as f64
    }

    #[test]
    fn a_change_of_speed_changes_the_length_and_not_the_pitch() {
        let seconds = 4;
        let source = tone(440., RATE as usize * seconds);
        for hundredths in [50, 75, 125, 150, 200] {
            let speed = Speed::of(hundredths);
            let mut stretch = Stretch::new(RATE);
            stretch.set_speed(speed);
            let (out, covered) = run(&mut stretch, &source);
            let wanted = source.len() as f64 / speed.rate();
            assert!(
                (out.len() as f64 / wanted - 1.).abs() < 0.03,
                "{hundredths}: {} samples for {wanted}",
                out.len()
            );
            assert!(
                (pitch(&out) - 440.).abs() < 5.,
                "{hundredths}: {}",
                pitch(&out)
            );
            // every sample of the track is counted once, so the position ends where the track does
            assert_eq!(covered, source.len(), "{hundredths}");
            assert_eq!(stretch.held(), 0);
        }
    }

    #[test]
    fn the_joins_neither_click_nor_dip() {
        let source = tone(220., RATE as usize * 3);
        for hundredths in [60, 130, 200] {
            let mut stretch = Stretch::new(RATE);
            stretch.set_speed(Speed::of(hundredths));
            let (out, _) = run(&mut stretch, &source);
            let left: Vec<f32> = out.iter().step_by(2).copied().collect();
            // the steepest a 220 Hz wave this loud gets from one sample to the next is 0.0144
            let step = left
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).abs())
                .fold(0., f32::max);
            assert!(step < 0.03, "{hundredths}: a step of {step}");
            // each of these windows holds whole waves, so none of them is ever quiet
            let quietest = left[..left.len() - 960]
                .as_chunks::<480>()
                .0
                .iter()
                .map(|window| {
                    window
                        .iter()
                        .fold(0f32, |peak, sample| peak.max(sample.abs()))
                })
                .fold(f32::MAX, f32::min);
            assert!(quietest > 0.4, "{hundredths}: a dip to {quietest}");
        }
    }

    #[test]
    fn a_reset_drops_what_is_held() {
        let mut stretch = Stretch::new(RATE);
        stretch.set_speed(Speed::of(150));
        stretch.push(&tone(440., 1_000), 2, Vec::new());
        assert_eq!(stretch.held(), 2_000);
        stretch.reset();
        assert_eq!(stretch.held(), 0);
        assert!(stretch.finish(Vec::new()).samples.is_empty());
        stretch.set_speed(Speed::NORMAL);
        assert!(stretch.idle());
    }

    #[test]
    fn the_end_comes_out_whole_however_little_is_left() {
        for left in [1, 30, 200, 480, 481, 1_500, 5_000] {
            let mut stretch = Stretch::new(RATE);
            stretch.set_speed(Speed::of(150));
            let source = tone(440., 20_000 + left);
            let ready = stretch.push(&source, 2, Vec::new());
            let rest = stretch.finish(Vec::new());
            assert_eq!(ready.covers + rest.covers, source.len());
            assert!(stretch.input.is_empty() && stretch.tail.is_empty());
        }
    }
}
