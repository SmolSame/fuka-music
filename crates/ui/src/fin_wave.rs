use gpui::prelude::*;
use gpui::{App, Bounds, Corners, Hsla, Pixels, Window, canvas, div, fill, point, px, size};

/// How many heights a wave has before they are spread over the bars there is room for.
const HEIGHTS: usize = 96;
/// The least of the height a bar keeps, so the wave never breaks off.
const FLOOR: f32 = 0.16;
/// How much of the wave's height the tallest bar takes.
const BARS: f32 = 0.72;
/// How far a moving wave's bars swell and shrink, and how quickly.
const SWAY: f32 = 0.22;
const PACE: f32 = 1.6;

/// The bars of the app icon as a wave, for decoration. They are made up from `seed` and are the
/// same for it every time. It paints a handful of quads, and only when its owner draws it again.
#[derive(IntoElement)]
pub struct FinWave {
    seed: u64,
    /// How tall a wave of full height would stand. The bars follow it.
    tall: Pixels,
    bar: Pixels,
    color: Hsla,
    /// How far from each end the bars fade in, as a share of the width.
    fade: f32,
    /// How wide a gap the middle leaves for something that stands in front of it.
    gap: Pixels,
    /// How many seconds the wave has moved, or `None` for a still one.
    time: Option<f32>,
}

impl FinWave {
    pub fn new(seed: impl AsRef<str>) -> Self {
        Self {
            seed: hash(seed.as_ref()),
            tall: px(24.),
            bar: px(2.),
            color: gpui::white(),
            fade: 0.,
            gap: Pixels::ZERO,
            time: None,
        }
    }

    pub fn tall(mut self, tall: Pixels) -> Self {
        self.tall = tall;
        self
    }

    /// How wide each bar is. Twice that stands between two of them.
    pub fn bar(mut self, bar: Pixels) -> Self {
        self.bar = bar;
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = color;
        self
    }

    pub fn fade(mut self, share: f32) -> Self {
        self.fade = share;
        self
    }

    pub fn gap(mut self, gap: Pixels) -> Self {
        self.gap = gap;
        self
    }

    /// Lets the bars swell as if sounding. The owner advances `time` and asks for the frames.
    pub fn time(mut self, time: f32) -> Self {
        self.time = Some(time);
        self
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let scale = window.scale_factor();
        let snap = |value: Pixels| px((value / px(1.) * scale).round() / scale);
        let pitch = self.bar * 3.;
        let count = (bounds.size.width / pitch) as usize;
        if count < 2 || self.tall <= Pixels::ZERO {
            return;
        }
        let spread = pitch * (count - 1) as f32 + self.bar;
        let start = bounds.left() + (bounds.size.width - spread) / 2.;
        let middle = bounds.center();
        let heights = heights(self.seed);
        for index in 0..count {
            let left = snap(start + pitch * index as f32);
            let centre = left + self.bar / 2.;
            if (centre - middle.x).abs() < self.gap / 2. {
                continue;
            }
            let along = (centre - bounds.left()) / bounds.size.width;
            let sway = self.time.map_or(1., |time| {
                1. - SWAY + SWAY * (time * PACE + index as f32 * 0.55).sin()
            });
            let height = heights[index * HEIGHTS / count] * sway;
            let tall = snap((self.tall * BARS * height).max(self.bar));
            let shown = match self.fade > 0. {
                true => (along.min(1. - along) / self.fade).clamp(0., 1.),
                false => 1.,
            };
            let quad = Bounds::new(point(left, middle.y - tall / 2.), size(self.bar, tall));
            window.paint_quad(
                fill(quad, self.color.opacity(shown)).corner_radii(Corners::all(self.bar / 2.)),
            );
        }
    }
}

impl RenderOnce for FinWave {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().size_full().child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| self.paint(bounds, window),
            )
            .size_full(),
        )
    }
}

/// The heights of the wave `seed` names, each from `FLOOR` to 1: a slow swell with a rough edge.
fn heights(seed: u64) -> [f32; HEIGHTS] {
    let mut state = seed | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f32 / (1u64 << 24) as f32
    };
    let phase = next() * std::f32::consts::TAU;
    std::array::from_fn(|index| {
        let swell = 0.6 + 0.3 * (phase + index as f32 * 0.21).sin();
        (swell * (0.55 + 0.45 * next()) * 1.15).clamp(FLOOR, 1.)
    })
}

/// FNV-1a, which is all it takes for two songs to look different.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_always_gets_the_same_wave() {
        assert_eq!(heights(hash("a song")), heights(hash("a song")));
        assert_ne!(heights(hash("a song")), heights(hash("another")));
    }

    #[test]
    fn every_bar_shows_and_none_stands_over_the_top() {
        for song in ["", "a", "dQw4w9WgXcQ", "spotify:track:1"] {
            assert!(
                heights(hash(song))
                    .iter()
                    .all(|height| (FLOOR..=1.).contains(height))
            );
        }
    }
}
