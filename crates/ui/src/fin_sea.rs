use std::f32::consts::TAU;

use gpui::prelude::*;
use gpui::{App, Bounds, Hsla, PathBuilder, Pixels, Point, Window, canvas, div, point, px};

/// Where the water lies under the middle of its room, and how high its waves run, as shares of the
/// fin's height. It lies low, since the fin needs the room over it.
const LEVEL: f32 = 0.34;
const SWELL: f32 = 0.2;
/// How long a wave is, in heights of the fin, and the least and most it may be.
const LENGTH: f32 = 2.3;
const SHORTEST: Pixels = px(32.);
const LONGEST: Pixels = px(64.);
/// How thick the line of water is, as a share of the fin's height, and the least and most.
const LINE: f32 = 0.13;
const THINNEST: Pixels = px(2.);
const THICKEST: Pixels = px(3.);
/// How far apart the points of the line are.
const STEP: Pixels = px(1.5);
/// How high the waves stand while nothing plays, and the least they keep with the music in them.
const AT_REST: f32 = 0.6;
const LEAST: f32 = 0.35;
/// How much a band at full level adds to the wave it is in.
const LIFT: f32 = 1.15;
/// How much of its waves the water ahead of the fin has. The fin leaves them behind it.
const AHEAD: f32 = 0.4;
/// A second, longer wave under the first, so no two look alike.
const ROLL: f32 = 0.22;
const ROLL_LENGTH: f32 = 1.73;
/// How quickly the water runs past the fin, in waves a second.
const FLOW: f32 = 0.6;
/// How deep the fin sinks at the bottom of each bob, as a share of its height, how quickly it bobs,
/// and how far the beat pushes it up again.
const SINK: f32 = 0.42;
const BOB_PACE: f32 = 2.5;
const KICK: f32 = 0.3;
/// How far the fin tips forward and back as it goes, in radians.
const TIP: f32 = 0.16;
/// How far the fin goes down to be out of sight, in its own heights, with the waves over it.
const DIVE: f32 = 1.3;
/// How much further the fin leans while a hand rushes it along, in radians.
const LEAN: f32 = 0.24;
/// How much higher the water stands around a fin that is rushed along, and how far out from it
/// that reaches, in wakes.
const CHURN: f32 = 0.9;
const CHURN_REACH: f32 = 1.6;
/// How many of the lowest bands make the beat.
const BEAT_BANDS: usize = 6;
/// How far past the fin's middle its own colour goes on along the water, as a share of its height.
const PROW: f32 = 0.45;
/// How tall the fin stands in its own drawing, and where the middle of its foot is.
const FIN: f32 = 62.;
const FOOT: f32 = 32.;
/// The fin from the tip down its front, under the water and up the edge behind with the nick in it.
/// It swims to the right. Each curve is its control points and its end.
const FRONT: [[(f32, f32); 3]; 3] = [
    [(22., -2.), (33., 14.), (38., 32.)],
    [(42., 48.), (51., 57.), (64., 62.)],
    // runs on under the water, which can lie lower here than at the foot
    [(70., 64.), (76., 67.), (82., 72.)],
];
const BEHIND: [(f32, f32); 5] = [(82., 92.), (2., 92.), (3., 40.), (11., 32.), (4., 25.)];
const BACK: [(f32, f32); 3] = [(5., 16.), (3., 8.), (0., 2.)];
const TOP: (f32, f32) = (0., 2.);
/// Into how many lines a curve of the fin is cut.
const CUTS: usize = 8;

/// The music in the water: what makes its waves rise and the fin bob.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surge {
    /// The level of each band from 0 to 1, lowest first. Empty where nothing hears the music, and
    /// then the water only runs.
    pub levels: Vec<f32>,
    /// How many seconds the water has run.
    pub time: f32,
    /// How far it has come alive, from 0 for still water to 1.
    pub life: f32,
    /// How far the fin has dived, from 0 afloat to 1 out of sight.
    pub under: f32,
    /// How hard the fin is rushed along by a hand, from -1 back to 1 forward.
    pub rush: f32,
    /// The water it throws up.
    pub drops: Vec<Drop>,
}

/// A drop in the air over the water. All but `from` is in heights of the fin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drop {
    /// Where on the fin's way it was thrown up, from 0 to 1.
    pub from: f32,
    /// How far along and how high it has flown since.
    pub x: f32,
    pub y: f32,
    /// How large it is across.
    pub size: f32,
}

impl Surge {
    /// How hard the beat hits, from 0 to 1.
    fn beat(&self) -> f32 {
        let low = &self.levels[..self.levels.len().min(BEAT_BANDS)];
        match low.is_empty() {
            true => 0.,
            false => (low.iter().sum::<f32>() / low.len() as f32).clamp(0., 1.),
        }
    }

    /// How far under the water the fin is, as a share of its height.
    fn sunk(&self) -> f32 {
        let bob = 0.5 - 0.5 * (self.time * BOB_PACE).cos();
        let afloat = (bob * SINK - self.beat() * KICK).clamp(0., SINK) * self.life;
        afloat + (DIVE - afloat) * self.under
    }

    /// How far the fin tips: forward on its way down, back on its way up, and into a rush.
    fn tip(&self) -> f32 {
        (self.time * BOB_PACE).sin() * TIP * self.life + self.rush * LEAN
    }

    /// The level `away` bands out from the fin, between two bands where it falls between them. The
    /// lowest are at the fin, and they run out and back again past the last.
    fn level(&self, away: f32) -> f32 {
        let count = self.levels.len();
        if count == 0 {
            return 0.5;
        }
        let at = |step: usize| {
            let step = step % (count * 2);
            self.levels[step.min(count * 2 - 1 - step)]
        };
        let from = away.max(0.) as usize;
        let between = away.max(0.) - from as f32;
        // eased, so the waves grow into one another without a corner
        let between = between * between * (3. - 2. * between);
        at(from) + (at(from + 1) - at(from)) * between
    }

    /// How high the waves stand `away` bands out from the fin.
    fn height(&self, away: f32) -> f32 {
        let music = LEAST + LIFT * self.level(away);
        AT_REST + (music - AT_REST) * self.life
    }
}

/// A seek bar of water with a shark's fin cutting through it where the song is. The water runs and
/// rises with the music, and the fin bobs on it.
#[derive(Clone, IntoElement, PartialEq)]
pub struct FinSea {
    /// Where the fin is from 0 to 1, or `None` for water with no fin.
    fin: Option<f32>,
    /// How far in from each end the fin's way starts.
    inset: Pixels,
    /// How tall the fin stands. The water follows it.
    tall: Pixels,
    played: Hsla,
    rest: Hsla,
    /// Stretches drawn in a colour of their own.
    ranges: Vec<(f32, f32, Hsla)>,
    surge: Surge,
}

impl FinSea {
    /// Still water for a fin `tall` high, in the colour of what has `played` and of the `rest`.
    pub fn new(tall: Pixels, played: Hsla, rest: Hsla) -> Self {
        Self {
            fin: None,
            inset: Pixels::ZERO,
            tall,
            played,
            rest,
            ranges: Vec::new(),
            surge: Surge::default(),
        }
    }

    /// Puts the fin at `fraction` of the way, which starts `inset` in from each end.
    pub fn fin(mut self, fraction: f32, inset: Pixels) -> Self {
        self.fin = Some(fraction.clamp(0., 1.));
        self.inset = inset;
        self
    }

    /// Where the fin is from 0 to 1, if there is one.
    pub fn fraction(&self) -> Option<f32> {
        self.fin
    }

    /// Moves the fin, if there is one, to `fraction` of the way.
    pub fn moved(mut self, fraction: f32) -> Self {
        self.fin = self.fin.map(|_| fraction.clamp(0., 1.));
        self
    }

    /// The colour of the fin and the water behind it.
    pub fn ink(&self) -> Hsla {
        self.played
    }

    /// Draws the fin and the water behind it in `played`.
    pub fn inked(mut self, played: Hsla) -> Self {
        self.played = played;
        self
    }

    pub fn ranges(mut self, ranges: Vec<(f32, f32, Hsla)>) -> Self {
        self.ranges = ranges;
        self
    }

    /// Puts the music in the water. The owner eases it and asks for the frames.
    pub fn surge(mut self, surge: Surge) -> Self {
        self.surge = surge;
        self
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        if bounds.size.width <= self.tall || self.tall <= Pixels::ZERO {
            return;
        }
        let way = |at: f32| bounds.left() + self.inset + (bounds.size.width - self.inset * 2.) * at;
        let fin = self.fin.map(way);
        let sea = Sea {
            left: bounds.left(),
            right: bounds.right(),
            level: bounds.center().y + self.tall * LEVEL,
            swell: self.tall * SWELL,
            length: (self.tall * LENGTH).clamp(SHORTEST, LONGEST),
            wake: self.tall * 1.6,
            fin,
            surge: &self.surge,
        };
        let line = (self.tall * LINE).clamp(THINNEST, THICKEST);

        // each stretch in its own colour, cut where the fin is and where the ranges start and end
        let along = |share: f32| bounds.left() + bounds.size.width * share.clamp(0., 1.);
        let mut cuts = vec![bounds.left(), bounds.right()];
        let prow = fin.map(|fin| (fin + self.tall * PROW).min(bounds.right()));
        cuts.extend(prow);
        cuts.extend(
            self.ranges
                .iter()
                .flat_map(|(from, to, _)| [along(*from), along(*to)]),
        );
        cuts.sort();
        for stretch in cuts.windows(2) {
            let (from, to) = (stretch[0], stretch[1]);
            if to - from < px(0.5) {
                continue;
            }
            let middle = from + (to - from) / 2.;
            let ranged = self
                .ranges
                .iter()
                .find(|(from, to, _)| middle > along(*from) && middle < along(*to));
            let color = match (ranged, prow) {
                (Some((_, _, color)), _) => *color,
                (None, Some(prow)) if middle < prow => self.played,
                _ => self.rest,
            };
            let mut path = PathBuilder::stroke(line);
            path.move_to(sea.at(from));
            let steps = ((to - from) / STEP).ceil().max(1.);
            for step in 1..=steps as usize {
                path.line_to(sea.at(from + (to - from) * (step as f32 / steps)));
            }
            draw(path, color, window);
        }
        if let Some(fin) = fin.filter(|_| self.surge.under < 1.) {
            let mut path = PathBuilder::fill();
            path.add_polygon(&sea.fin(fin, self.tall), true);
            draw(path, self.played, window);
        }
        for drop in &self.surge.drops {
            let x = way(drop.from) + self.tall * drop.x;
            let size = self.tall * drop.size;
            let top = sea.at(x).y - self.tall * drop.y - size;
            let at = Bounds::new(point(x - size / 2., top), gpui::size(size, size));
            window.paint_quad(gpui::fill(at, self.played).corner_radii(size / 2.));
        }
    }
}

impl RenderOnce for FinSea {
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

fn draw(path: PathBuilder, color: Hsla, window: &mut Window) {
    match path.build() {
        Ok(path) => window.paint_path(path, color),
        Err(error) => log::debug!("fin: cannot draw the sea: {error}"),
    }
}

/// The water of one drawing: where it lies at every point along the bar.
struct Sea<'a> {
    left: Pixels,
    right: Pixels,
    level: Pixels,
    swell: Pixels,
    length: Pixels,
    /// Over how far behind the fin its waves grow to their full height.
    wake: Pixels,
    fin: Option<Pixels>,
    surge: &'a Surge,
}

impl Sea<'_> {
    /// The point of the water at `x`.
    fn at(&self, x: Pixels) -> Point<Pixels> {
        let along = (x - self.left) / self.length;
        let (share, away) = match self.fin {
            Some(fin) => {
                let eased = |behind: f32| {
                    let behind = (0.5 + behind).clamp(0., 1.);
                    behind * behind * (3. - 2. * behind)
                };
                let off = (fin - x) / self.wake;
                // a fin that is dragged back leaves its wake on the other side
                let back = (-self.surge.rush).clamp(0., 1.);
                let wake = eased(off) * (1. - back) + eased(-off) * back;
                let churn = CHURN * self.surge.rush.abs() * (-(off / CHURN_REACH).powi(2)).exp();
                (
                    (AHEAD + (1. - AHEAD) * wake) * (1. + churn),
                    ((fin - x) / self.length).abs(),
                )
            }
            None => (AHEAD, along),
        };
        // it lies flat at both ends, beside the clocks
        let ends = ((x - self.left).min(self.right - x) / self.length).clamp(0., 1.);
        let run = self.surge.time * FLOW;
        let wave =
            ((along + run) * TAU).sin() + ROLL * ((along / ROLL_LENGTH + run * 0.7) * TAU).sin();
        let height = self.surge.height(away * 2.) * share * ends;
        point(x, self.level + self.swell * (wave * height))
    }

    /// The outline of the fin with its foot at `x`, cut off where it goes under the water.
    fn fin(&self, x: Pixels, tall: Pixels) -> Vec<Point<Pixels>> {
        let unit = tall / FIN;
        let (sin, cos) = self.surge.tip().sin_cos();
        let foot = self.at(x).y + tall * self.surge.sunk();
        let place = |(u, v): (f32, f32)| {
            let (u, v) = (u - FOOT, v - FIN);
            let placed = point(
                x + unit * (u * cos - v * sin),
                foot + unit * (u * sin + v * cos),
            );
            point(placed.x, placed.y.min(self.at(placed.x).y))
        };
        let mut outline = vec![TOP];
        for curve in FRONT {
            cut(&mut outline, curve);
        }
        // the foot follows the water, so it is cut as finely as the curves are
        let [under, foot_behind, rest @ ..] = BEHIND;
        for step in 0..=CUTS {
            let share = step as f32 / CUTS as f32;
            outline.push((under.0 + (foot_behind.0 - under.0) * share, under.1));
        }
        outline.extend(rest);
        cut(&mut outline, BACK);
        outline.into_iter().map(place).collect()
    }
}

/// Adds the curve from the last point of `outline` through two control points to its end.
fn cut(outline: &mut Vec<(f32, f32)>, [first, second, end]: [(f32, f32); 3]) {
    let start = outline.last().copied().unwrap_or(first);
    for step in 1..=CUTS {
        let t = step as f32 / CUTS as f32;
        let s = 1. - t;
        let (a, b, c, d) = (s * s * s, 3. * s * s * t, 3. * s * t * t, t * t * t);
        outline.push((
            a * start.0 + b * first.0 + c * second.0 + d * end.0,
            a * start.1 + b * first.1 + c * second.1 + d * end.1,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sea(surge: &Surge) -> Sea<'_> {
        Sea {
            left: px(0.),
            right: px(300.),
            level: px(20.),
            swell: px(3.),
            length: px(30.),
            wake: px(20.),
            fin: Some(px(150.)),
            surge,
        }
    }

    fn surge(levels: Vec<f32>, time: f32, life: f32) -> Surge {
        Surge {
            levels,
            time,
            life,
            ..Surge::default()
        }
    }

    #[test]
    fn the_fin_bobs_but_never_goes_under() {
        let depths: Vec<f32> = (0..200)
            .map(|step| surge(Vec::new(), step as f32 * 0.02, 1.).sunk())
            .collect();
        let deepest = depths.iter().copied().fold(0., f32::max);
        assert!(deepest <= SINK);
        assert!(depths.iter().any(|depth| *depth < 0.01));
    }

    #[test]
    fn no_part_of_the_fin_shows_under_the_water() {
        for step in 0..50 {
            let surge = surge(vec![0.7; 32], step as f32 * 0.1, 1.);
            let sea = sea(&surge);
            let outline = sea.fin(px(150.), px(20.));
            assert!(outline.iter().all(|at| at.y <= sea.at(at.x).y));
            let top = outline.iter().map(|at| at.y).fold(px(99.), Pixels::min);
            assert!(top < px(20.) - px(20.) * (1. - SINK) * 0.7);
        }
    }

    #[test]
    fn a_fin_that_dived_is_out_of_sight() {
        for step in 0..50 {
            let mut surge = surge(vec![0.7; 32], step as f32 * 0.1, 1.);
            surge.under = 1.;
            let sea = sea(&surge);
            let outline = sea.fin(px(150.), px(20.));
            assert!(outline.iter().all(|at| at.y >= sea.at(at.x).y - px(0.01)));
        }
    }

    #[test]
    fn a_fin_dragged_back_leaves_its_wake_ahead() {
        let mut surge = surge(vec![1.; 32], 0.3, 1.);
        surge.rush = -1.;
        let sea = sea(&surge);
        let highest = |from: usize, to: usize| {
            (from..to)
                .map(|x| (sea.at(px(x as f32)).y - px(20.)).abs())
                .fold(px(0.), Pixels::max)
        };
        assert!(highest(170, 260) > highest(40, 130) * 1.5);
    }

    #[test]
    fn the_water_lies_flat_at_the_ends_and_higher_behind_the_fin() {
        let surge = surge(vec![1.; 32], 0.3, 1.);
        let sea = sea(&surge);
        assert_eq!(sea.at(px(0.)).y, px(20.));
        assert_eq!(sea.at(px(300.)).y, px(20.));
        let highest = |from: usize, to: usize| {
            (from..to)
                .map(|x| (sea.at(px(x as f32)).y - px(20.)).abs())
                .fold(px(0.), Pixels::max)
        };
        assert!(highest(40, 130) > highest(170, 260) * 1.5);
    }

    #[test]
    fn still_water_hears_no_music() {
        let loud = surge(vec![1.; 32], 0., 0.);
        let silent = surge(vec![0.; 32], 0., 0.);
        assert_eq!(sea(&loud).at(px(70.)), sea(&silent).at(px(70.)));
    }
}
