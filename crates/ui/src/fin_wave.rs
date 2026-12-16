use gpui::prelude::*;
use gpui::{
    App, Bounds, Corners, Hsla, Pixels, SharedString, TransformationMatrix, Window, canvas, div,
    fill, point, px, size,
};

/// How many heights a wave has before they are spread over the bars there is room for.
const HEIGHTS: usize = 96;
/// The least of the height a bar keeps, so the wave never breaks off.
const FLOOR: f32 = 0.16;
/// How much of the fin's height the tallest bar takes.
const BARS: f32 = 0.72;
/// The fin of the app icon, and how wide it is for its height.
const FIN: Fin = Fin {
    name: "fin-wave",
    svg: br#"<svg xmlns="http://www.w3.org/2000/svg" width="26" height="160" viewBox="84 48 26 160"><path d="M84 48 Q104 50 108 56 Q110 60 110 66 L110 194 Q110 200 108 203 Q104 206 84 208 Q98 172 98 128 Q98 84 84 48 Z"/></svg>"#,
    across: 26. / 160.,
};
/// The same fin for a low wave: wider, with part of its hollow back filled, so it does not read as
/// a bracket.
const FIN_LOW: Fin = Fin {
    name: "fin-wave-low",
    svg: br#"<svg xmlns="http://www.w3.org/2000/svg" width="45" height="160" viewBox="0 0 45 160"><path d="M0 0 Q34.6 2 41.5 8 Q45 12 45 18 L45 146 Q45 152 41.5 155 Q34.6 158 0 160 Q14 124 14 80 Q14 36 0 0 Z"/></svg>"#,
    across: 45. / 160.,
};
/// The height below which a wave takes the fin for a low one.
const LOW: Pixels = px(28.);
/// How far a moving wave's bars swell and shrink, and how quickly.
const SWAY: f32 = 0.22;
const PACE: f32 = 1.6;

/// A drawing of the fin, painted as an icon is.
struct Fin {
    name: &'static str,
    svg: &'static [u8],
    across: f32,
}

/// The sound wave of the app icon with the shark's fin cutting through it. As a timeline the fin
/// stands where the song is. The bars are a drawing made up from `seed`, the same for the same
/// song every time, and not how loud the song is.
///
/// It paints a handful of quads and one icon, and only when its owner draws it again.
#[derive(IntoElement)]
pub struct FinWave {
    seed: u64,
    /// Where the fin stands from 0 to 1, or `None` for a wave with no fin.
    fin: Option<f32>,
    /// How far in from each end the fin's travel starts.
    inset: Pixels,
    /// How tall the fin stands. The bars follow it.
    tall: Pixels,
    bar: Pixels,
    played: Hsla,
    rest: Hsla,
    /// Stretches drawn in a colour of their own.
    ranges: Vec<(f32, f32, Hsla)>,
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
            fin: None,
            inset: Pixels::ZERO,
            tall: px(24.),
            bar: px(2.),
            played: gpui::white(),
            rest: gpui::black(),
            ranges: Vec::new(),
            fade: 0.,
            gap: Pixels::ZERO,
            time: None,
        }
    }

    /// Stands the fin at `fraction` of the way, its travel starting `inset` in from each end. The
    /// bars it has passed draw in the played colour.
    pub fn fin(mut self, fraction: f32, inset: Pixels) -> Self {
        self.fin = Some(fraction.clamp(0., 1.));
        self.inset = inset;
        self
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

    pub fn colors(mut self, played: Hsla, rest: Hsla) -> Self {
        self.played = played;
        self.rest = rest;
        self
    }

    pub fn ranges(mut self, ranges: Vec<(f32, f32, Hsla)>) -> Self {
        self.ranges = ranges;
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

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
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
        let fin = self.fin.map(|at| {
            let travel = bounds.size.width - self.inset * 2.;
            bounds.left() + self.inset + travel * at
        });
        let heights = heights(self.seed);
        for index in 0..count {
            let left = snap(start + pitch * index as f32);
            let centre = left + self.bar / 2.;
            // the fin takes the room of the bars it stands on
            if fin.is_some_and(|fin| (centre - fin).abs() < pitch) {
                continue;
            }
            if (centre - middle.x).abs() < self.gap / 2. {
                continue;
            }
            let along = (centre - bounds.left()) / bounds.size.width;
            let sway = self.time.map_or(1., |time| {
                1. - SWAY + SWAY * (time * PACE + index as f32 * 0.55).sin()
            });
            let height = heights[index * HEIGHTS / count] * sway;
            let tall = snap((self.tall * BARS * height).max(self.bar));
            let color = match (
                self.ranges
                    .iter()
                    .find(|(from, to, _)| (*from..*to).contains(&along)),
                fin,
            ) {
                (Some((_, _, color)), _) => *color,
                (None, Some(fin)) if centre < fin => self.played,
                _ => self.rest,
            };
            let shown = match self.fade > 0. {
                true => (along.min(1. - along) / self.fade).clamp(0., 1.),
                false => 1.,
            };
            let quad = Bounds::new(point(left, middle.y - tall / 2.), size(self.bar, tall));
            window.paint_quad(
                fill(quad, color.opacity(shown)).corner_radii(Corners::all(self.bar / 2.)),
            );
        }
        if let Some(at) = fin {
            let fin = match self.tall < LOW {
                true => FIN_LOW,
                false => FIN,
            };
            let shape = size(self.tall * fin.across, self.tall);
            let corner = point(at - shape.width / 2., middle.y - shape.height / 2.);
            window
                .paint_svg(
                    Bounds::new(corner, shape),
                    SharedString::new_static(fin.name),
                    Some(fin.svg),
                    TransformationMatrix::unit(),
                    self.played,
                    cx,
                )
                .inspect_err(|error| log::debug!("fin: cannot draw the fin: {error}"))
                .ok();
        }
    }
}

impl RenderOnce for FinWave {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().size_full().child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, cx| self.paint(bounds, window, cx),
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
