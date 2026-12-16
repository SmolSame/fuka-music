//! One track fading into the next. The audio thread keeps the last seconds of what it decodes in
//! a [`Holdback`] before they reach the output, so when a track's decoder runs out its end is
//! still there to be mixed with the start of the track lined up behind it. A track the listener
//! picks while another plays fades in the same way, over what the old one plays from where it is
//! heard.
//!
//! The rules follow Limusic's (<https://github.com/SimoHypers/limusic>, GPL-3.0-or-later): the
//! two sides follow a quarter turn of cosine and sine, so their power adds up to the same all the
//! way through and the middle of a fade does not dip; a fade is never longer than half of either
//! track, nor longer than what is left of the outgoing one; and one too short to hear is no fade.
//!
//! The mix is written in the incoming track's format, since that is what plays on once the fade
//! ends. The outgoing end is converted to it first, channels and rate, so the only change of
//! format is where the fade starts, the same seam a gapless join between two formats has.

use std::collections::VecDeque;
use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

use ardftsrc::{InterleavedResampler, PRESET_GOOD};

/// The shortest fade worth hearing. Anything shorter is a cut.
pub(crate) const SHORTEST: Duration = Duration::from_millis(200);

/// The gains of the outgoing and the incoming track a fraction `t` of the way through a fade.
pub(crate) fn gains(t: f32) -> (f32, f32) {
    let angle = t.clamp(0.0, 1.0) * FRAC_PI_2;
    (angle.cos(), angle.sin())
}

/// How many frames a fade at the end of a track lasts: the setting, cut to what the hold has of
/// the outgoing track, to half of the outgoing track and to half of the incoming one when its
/// length is known. `None` when that leaves less than [`SHORTEST`].
pub(crate) fn fade_frames(
    setting: Duration,
    held: usize,
    rate: u32,
    outgoing: Duration,
    incoming: Option<Duration>,
) -> Option<usize> {
    let mut fade = setting.min(outgoing / 2);
    if let Some(incoming) = incoming.filter(|incoming| !incoming.is_zero()) {
        fade = fade.min(incoming / 2);
    }
    let frames = frames(fade, rate).min(held);
    (frames > 0 && frames >= frames_of(SHORTEST, rate)).then_some(frames)
}

/// How long a fade the listener starts by picking a track lasts: the setting, cut to what is left
/// of the track playing when its length is known. `None` when that is under [`SHORTEST`].
pub(crate) fn manual_fade(
    setting: Duration,
    heard: Duration,
    length: Option<Duration>,
) -> Option<Duration> {
    let left = length.map_or(Duration::MAX, |length| length.saturating_sub(heard));
    let fade = setting.min(left);
    (!setting.is_zero() && fade >= SHORTEST).then_some(fade)
}

/// `duration` in frames at `rate`.
pub(crate) fn frames(duration: Duration, rate: u32) -> usize {
    (duration.as_secs_f64() * f64::from(rate)) as usize
}

fn frames_of(duration: Duration, rate: u32) -> usize {
    frames(duration, rate).max(1)
}

/// The last seconds a track decoded, held back from the output so a fade can still change them.
/// It holds interleaved samples in the format of the track that made them.
pub(crate) struct Holdback {
    samples: VecDeque<f32>,
    channels: u16,
    rate: u32,
}

impl Holdback {
    pub(crate) fn new() -> Self {
        Self {
            samples: VecDeque::new(),
            channels: 1,
            rate: 1,
        }
    }

    /// Empties the hold for a track in `channels` at `rate`.
    pub(crate) fn reset(&mut self, channels: u16, rate: u32) {
        self.samples.clear();
        self.channels = channels.max(1);
        self.rate = rate.max(1);
    }

    pub(crate) fn clear(&mut self) {
        self.samples.clear();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub(crate) fn channels(&self) -> u16 {
        self.channels
    }

    pub(crate) fn rate(&self) -> u32 {
        self.rate
    }

    /// How many frames the hold has.
    pub(crate) fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels)
    }

    pub(crate) fn push(&mut self, samples: &[f32]) {
        self.samples.extend(samples);
    }

    /// Takes up to `frames` frames off the front, the oldest, into `into`, which starts empty.
    pub(crate) fn take(&mut self, frames: usize, mut into: Vec<f32>) -> Vec<f32> {
        let count = (frames * usize::from(self.channels)).min(self.samples.len());
        into.extend(self.samples.drain(..count));
        into
    }

    /// Takes the last `frames` frames off the back, the newest, leaving the rest.
    pub(crate) fn take_last(&mut self, frames: usize) -> Vec<f32> {
        let count = (frames * usize::from(self.channels)).min(self.samples.len());
        let at = self.samples.len() - count;
        self.samples.drain(at..).collect()
    }
}

/// `samples` in `from` channels at `from_rate`, converted to `to` channels at `to_rate`. Mono and
/// stereo turn into each other; any other change of channels has no conversion and answers
/// `None`, which plays the tracks one after the other instead of fading.
pub(crate) fn convert(
    samples: Vec<f32>,
    from: u16,
    from_rate: u32,
    to: u16,
    to_rate: u32,
) -> Option<Vec<f32>> {
    let samples = match (from, to) {
        (from, to) if from == to => samples,
        (1, 2) | (2, 1) => remix(samples, from, to),
        _ => return None,
    };
    if from_rate == to_rate || samples.is_empty() {
        return Some(samples);
    }
    let config = PRESET_GOOD
        .with_input_rate(from_rate as usize)
        .with_output_rate(to_rate as usize)
        .with_channels(usize::from(to));
    let resampled = InterleavedResampler::<f32>::new(config)
        .and_then(|mut resampler| resampler.process_all(&samples))
        .inspect_err(|error| log::warn!("playback: cannot resample a fade: {error}"))
        .ok()?;
    Some(resampled.interleave())
}

/// `samples` in `from` channels as `to` channels, for the two conversions a fade makes, mono to
/// stereo and back. Any other pair is returned as it is.
fn remix(samples: Vec<f32>, from: u16, to: u16) -> Vec<f32> {
    match (from, to) {
        (1, 2) => samples
            .iter()
            .flat_map(|&sample| [sample, sample])
            .collect(),
        (2, 1) => samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[left, right]| (left + right) * 0.5)
            .collect(),
        _ => samples,
    }
}

/// A fade under way: the end of the outgoing track, already at the incoming track's rate, and
/// how far into it the mix has got. The mix is in `channels`, which for a fade the listener
/// started is the outgoing track's count, since that is what the output was playing when the
/// queue was cleared for it.
pub(crate) struct Fade {
    tail: Vec<f32>,
    /// The channels of the mix and of `tail`.
    channels: u16,
    /// The channels of the incoming track, turned into `channels` as they are mixed.
    incoming: u16,
    /// Frames mixed so far.
    done: usize,
}

impl Fade {
    /// A fade over `tail`, interleaved in `channels`, of an incoming track in `incoming`
    /// channels. A tail with no frames, or a pair of channel counts other than mono and stereo,
    /// is no fade.
    pub(crate) fn new(tail: Vec<f32>, channels: u16, incoming: u16) -> Option<Self> {
        let channels = channels.max(1);
        let incoming = incoming.max(1);
        let converts = channels == incoming || matches!((incoming, channels), (1, 2) | (2, 1));
        (converts && tail.len() >= usize::from(channels)).then_some(Self {
            tail,
            channels,
            incoming,
            done: 0,
        })
    }

    pub(crate) fn channels(&self) -> u16 {
        self.channels
    }

    fn width(&self) -> usize {
        usize::from(self.channels)
    }

    fn total(&self) -> usize {
        self.tail.len() / self.width()
    }

    /// Whether every frame of the tail has been mixed.
    pub(crate) fn finished(&self) -> bool {
        self.done >= self.total()
    }

    /// `incoming`, a chunk of the incoming track, in the mix's channels with the next frames of
    /// the tail mixed in, each side at its gain for where in the fade the frame falls. Past the
    /// end of the tail the incoming track plays on as it is.
    pub(crate) fn mix(&mut self, incoming: Vec<f32>) -> Vec<f32> {
        let mut mixed = remix(incoming, self.incoming, self.channels);
        let (total, width) = (self.total(), self.width());
        for frame in mixed.chunks_exact_mut(width) {
            if self.done >= total {
                break;
            }
            let (out, into) = gains(self.done as f32 / total as f32);
            let start = self.done * width;
            for (sample, &old) in frame.iter_mut().zip(&self.tail[start..]) {
                *sample = *sample * into + old * out;
            }
            self.done += 1;
        }
        mixed
    }

    /// What is left of the tail, faded out as it would have been, for an incoming track that
    /// ended before the fade did.
    pub(crate) fn rest(&mut self) -> Vec<f32> {
        let (total, width) = (self.total(), self.width());
        let mut rest = Vec::with_capacity((total - self.done.min(total)) * width);
        while self.done < total {
            let (out, _) = gains(self.done as f32 / total as f32);
            let start = self.done * width;
            rest.extend(
                self.tail[start..start + width]
                    .iter()
                    .map(|sample| sample * out),
            );
            self.done += 1;
        }
        rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_power_of_the_two_sides_stays_the_same() {
        for step in 0..=20 {
            let (out, into) = gains(step as f32 / 20.0);
            assert!((out * out + into * into - 1.0).abs() < 1e-5, "step {step}");
        }
        assert_eq!(gains(0.0), (1.0, 0.0));
        let (out, into) = gains(1.0);
        assert!(out.abs() < 1e-6 && (into - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_fade_is_cut_to_the_tracks() {
        let rate = 48_000;
        let secs = Duration::from_secs;
        // the setting, when everything has room for it
        assert_eq!(
            fade_frames(
                secs(5),
                frames(secs(5), rate),
                rate,
                secs(200),
                Some(secs(200))
            ),
            Some(frames(secs(5), rate))
        );
        // half of a short outgoing track, and half of a short incoming one
        assert_eq!(
            fade_frames(secs(10), frames(secs(10), rate), rate, secs(12), None),
            Some(frames(secs(6), rate))
        );
        assert_eq!(
            fade_frames(
                secs(10),
                frames(secs(10), rate),
                rate,
                secs(200),
                Some(secs(8))
            ),
            Some(frames(secs(4), rate))
        );
        // only what the hold has, as after a seek into the last seconds
        assert_eq!(
            fade_frames(secs(10), frames(secs(3), rate), rate, secs(200), None),
            Some(frames(secs(3), rate))
        );
        // too short to hear, or off
        assert_eq!(fade_frames(secs(10), 100, rate, secs(200), None), None);
        assert_eq!(
            fade_frames(Duration::ZERO, 100_000, rate, secs(200), None),
            None
        );
    }

    #[test]
    fn a_picked_track_fades_for_what_is_left() {
        let secs = Duration::from_secs;
        assert_eq!(
            manual_fade(secs(5), secs(10), Some(secs(200))),
            Some(secs(5))
        );
        assert_eq!(
            manual_fade(secs(5), secs(198), Some(secs(200))),
            Some(secs(2))
        );
        assert_eq!(manual_fade(secs(5), secs(10), None), Some(secs(5)));
        assert_eq!(
            manual_fade(secs(5), Duration::from_millis(199_900), Some(secs(200))),
            None
        );
        assert_eq!(manual_fade(Duration::ZERO, secs(10), Some(secs(200))), None);
    }

    #[test]
    fn the_mix_crosses_from_one_track_to_the_other() {
        let frames = 1_000;
        let tail = vec![1.0; frames * 2];
        let mut fade = Fade::new(tail, 2, 2).unwrap();
        let mut incoming = fade.mix(vec![0.5; 400]);
        incoming.extend(fade.mix(vec![0.5; (frames + 10) * 2 - 400]));
        assert!(fade.finished());
        // the start is all the old track, the middle both at equal power, the end all the new
        assert!((incoming[0] - 1.0).abs() < 1e-6);
        let middle = frames / 2 * 2;
        let (out, into) = gains(0.5);
        assert!((incoming[middle] - (out + 0.5 * into)).abs() < 1e-4);
        assert!((incoming[frames * 2 - 2] - 0.5).abs() < 0.01);
        // past the tail the incoming track is left as it is
        assert_eq!(incoming[frames * 2], 0.5);
        // both channels of a frame take the same gains
        assert_eq!(incoming[2], incoming[3]);
    }

    #[test]
    fn a_short_incoming_track_leaves_the_rest_faded() {
        let mut fade = Fade::new(vec![1.0; 100], 1, 1).unwrap();
        fade.mix(vec![0.0; 40]);
        let rest = fade.rest();
        assert_eq!(rest.len(), 60);
        assert!(rest.windows(2).all(|pair| pair[1] <= pair[0]));
        assert!(fade.finished());
    }

    #[test]
    fn a_stereo_track_fades_in_over_a_mono_one_in_mono() {
        let mut fade = Fade::new(vec![1.0; 10], 1, 2).unwrap();
        assert_eq!(fade.channels(), 1);
        let mixed = fade.mix(vec![0.2, 0.4, 0.2, 0.4]);
        assert_eq!(mixed.len(), 2, "two stereo frames make two mono ones");
        assert!(
            (mixed[0] - 1.0).abs() < 1e-6,
            "the first frame is all the old track"
        );
        assert!(Fade::new(vec![1.0; 12], 2, 6).is_none());
    }

    #[test]
    fn the_hold_gives_back_its_oldest_and_its_newest() {
        let mut hold = Holdback::new();
        hold.reset(2, 44_100);
        hold.push(&[1., 1., 2., 2., 3., 3., 4., 4.]);
        assert_eq!(hold.frames(), 4);
        assert_eq!(hold.take(1, Vec::new()), [1., 1.]);
        assert_eq!(hold.take_last(2), [3., 3., 4., 4.]);
        assert_eq!(hold.frames(), 1);
    }

    #[test]
    fn channels_and_rates_convert() {
        assert_eq!(
            convert(vec![1., 2.], 1, 48_000, 2, 48_000),
            Some(vec![1., 1., 2., 2.])
        );
        assert_eq!(convert(vec![1., 3.], 2, 48_000, 1, 48_000), Some(vec![2.]));
        assert_eq!(convert(vec![0.; 6], 6, 48_000, 2, 48_000), None);
        // a second of a tone at 44.1 kHz comes out about a second long at 48 kHz, as loud
        let tone: Vec<f32> = (0..44_100)
            .flat_map(|at| {
                let sample = (at as f32 * 440.0 * std::f32::consts::TAU / 44_100.0).sin() * 0.5;
                [sample, sample]
            })
            .collect();
        let resampled = convert(tone, 2, 44_100, 2, 48_000).unwrap();
        let frames = resampled.len() / 2;
        assert!((47_500..=48_500).contains(&frames), "{frames} frames");
        let peak = resampled[2_000..resampled.len() - 2_000]
            .iter()
            .fold(0f32, |most, sample| most.max(sample.abs()));
        assert!((peak - 0.5).abs() < 0.02, "peak {peak}");
    }
}
