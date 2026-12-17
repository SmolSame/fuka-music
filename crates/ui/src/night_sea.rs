//! A sea at night that fills its place: the moon with its light on the water, waves in layers,
//! and whoever swims there. The owner keeps the time and says where each of them is.

use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use gpui::prelude::*;
use gpui::{
    App, Bounds, BoxShadow, Corners, Hsla, PathBuilder, Pixels, Point, RenderImage, Window, canvas,
    div, fill, hsla, linear_color_stop, linear_gradient, point, px, size,
};

use crate::motion::mix;

/// How many layers of waves there are, the farthest first.
const LAYERS: usize = 7;
/// The nearest layer anyone swims on.
pub const NEAREST: usize = 5;
/// Where the water starts, as a share of the height, under a sky of its own and over a picture.
const SHORE: f32 = 0.56;
const SHORE_OVER: f32 = 0.66;
/// How far the water laid over a picture hides it.
const OVER: f32 = 0.66;
/// How far apart the points of a wave are.
const STEP: f32 = 8.;
/// The least and most the lines shrink and grow with the height, against a height of 900.
const FINE: (f32, f32) = (0.5, 1.4);
const USUAL: f32 = 900.;
/// Where the moon stands and how large it is, as shares of the width and the height.
const MOON: (f32, f32) = (0.73, 0.27);
const MOON_SIZE: f32 = 0.085;
const STARS: usize = 110;
/// The stretch of sky the clock stands in, which has no stars.
const CLOCK: ((f32, f32), (f32, f32)) = ((0.05, 0.42), (0.16, 0.72));

/// The colours of one night.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Night {
    pub top: Hsla,
    pub middle: Hsla,
    pub horizon: Hsla,
    pub moon: Hsla,
    pub far: Hsla,
    pub near: Hsla,
}

impl Night {
    /// The night in the family of `hue`. However pale or dark the hue is, the sky stays a night
    /// sky and the moon stands out from it.
    pub fn of(hue: Hsla) -> Self {
        let dark = hsla(0.636, 0.58, 0.037, 1.);
        let lit = Hsla {
            s: hue.s.clamp(0.3, 0.62),
            l: 0.42,
            a: 1.,
            ..hue
        };
        let mixed = |dim: f32| mix(lit, dark, dim);
        Self {
            top: mixed(0.93),
            middle: mixed(0.7),
            horizon: mixed(0.1),
            moon: mix(lit, gpui::white(), 0.88),
            far: mixed(0.42),
            near: mixed(0.95),
        }
    }

    /// `share` of the way from this night to `other`.
    pub fn toward(&self, other: &Self, share: f32) -> Self {
        Self {
            top: mix(self.top, other.top, share),
            middle: mix(self.middle, other.middle, share),
            horizon: mix(self.horizon, other.horizon, share),
            moon: mix(self.moon, other.moon, share),
            far: mix(self.far, other.far, share),
            near: mix(self.near, other.near, share),
        }
    }
}

/// Who swims.
#[derive(Clone)]
pub enum Kind {
    /// The shark's fin, `under` the water from 0 afloat to 1 out of sight.
    Fin { under: f32 },
    /// A duck with three ducklings behind it.
    Ducks,
    /// A whale, `puff` of the way through a spout from 0 to 1, or past it.
    Whale { puff: f32 },
    /// Two dolphins, `leap` of the way through a leap out of the water and back.
    Dolphins { leap: f32 },
    /// A paper boat.
    Boat,
    /// A picture of the listener's own.
    Picture(Arc<RenderImage>),
}

/// One of those out at sea.
#[derive(Clone)]
pub struct Swimmer {
    pub kind: Kind,
    /// Where it is across the sea, from 0 at the left to 1.
    pub at: f32,
    /// How far it stands over the water, as a share of the height.
    pub up: f32,
    /// How large it is against its usual size.
    pub size: f32,
    /// Which water it is on, from 1 far away to `NEAREST`.
    pub water: usize,
    /// Whether it goes to the left, and whether its drawing is turned around on top of that.
    pub left: bool,
    pub flip: bool,
    /// Whether a ring marks it as the one being arranged.
    pub picked: bool,
}

/// Where each swimmer was drawn, as the middle and the reach of it, in the order they were given.
pub type Spots = Rc<RefCell<Vec<(Point<Pixels>, Pixels)>>>;

/// The sea and everyone in it.
#[derive(IntoElement)]
pub struct NightSea {
    night: Night,
    /// How long the water has run, in seconds.
    time: f32,
    /// How high the waves stand against the usual.
    swell: f32,
    /// Whether the sea has a sky of its own. Without one it lies over whatever is behind it.
    sky: bool,
    moon: bool,
    water: bool,
    swimmers: Vec<Swimmer>,
    spots: Option<Spots>,
}

impl NightSea {
    pub fn new(night: Night, time: f32) -> Self {
        Self {
            night,
            time,
            swell: 1.,
            sky: true,
            moon: true,
            water: true,
            swimmers: Vec::new(),
            spots: None,
        }
    }

    pub fn swell(mut self, swell: f32) -> Self {
        self.swell = swell;
        self
    }

    /// Leaves the sky out, for a sea laid over a picture.
    pub fn sky(mut self, sky: bool) -> Self {
        self.sky = sky;
        self
    }

    pub fn moon(mut self, moon: bool) -> Self {
        self.moon = moon;
        self
    }

    pub fn water(mut self, water: bool) -> Self {
        self.water = water;
        self
    }

    pub fn swimmers(mut self, swimmers: Vec<Swimmer>) -> Self {
        self.swimmers = swimmers;
        self
    }

    /// Writes down where each swimmer is drawn.
    pub fn spots(mut self, spots: Spots) -> Self {
        self.spots = Some(spots);
        self
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        if width < 8. || height < 8. {
            return;
        }
        let sea = Sea {
            origin: bounds.origin,
            width,
            height,
            shore: height
                * match self.sky {
                    true => SHORE,
                    false => SHORE_OVER,
                },
            time: self.time,
            swell: self.swell,
            fine: (height / USUAL).clamp(FINE.0, FINE.1),
            night: self.night,
            solid: self.sky,
        };
        if self.sky {
            sea.paint_sky(self.moon, window);
        }
        if let Some(spots) = &self.spots {
            *spots.borrow_mut() = vec![(Point::default(), Pixels::ZERO); self.swimmers.len()];
        }
        if !self.water {
            return;
        }
        let first = usize::from(!self.sky);
        for layer in first..LAYERS {
            let here = || {
                self.swimmers
                    .iter()
                    .enumerate()
                    .filter(move |(_, swimmer)| swimmer.water.clamp(1, NEAREST) == layer)
            };
            for (_, swimmer) in here() {
                sea.paint_swimmer(swimmer, window);
            }
            sea.paint_water(layer, window);
            for (index, swimmer) in here() {
                let spot = sea.paint_wake(swimmer, window);
                if let Some(spots) = &self.spots {
                    spots.borrow_mut()[index] = spot;
                }
            }
            if self.sky && self.moon && layer + 1 < LAYERS {
                sea.paint_glitter(layer, window);
            }
        }
    }
}

impl RenderOnce for NightSea {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().size_full().child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    let mask = gpui::ContentMask { bounds };
                    window.with_content_mask(Some(mask), |window| self.paint(bounds, window));
                },
            )
            .size_full(),
        )
    }
}

/// A number from 0 to 1 that is always the same for `n` and looks like any other.
fn scatter(n: f32) -> f32 {
    ((n * 127.1 + 11.7).sin() * 43_758.547).rem_euclid(1.)
}

struct Sea {
    origin: Point<Pixels>,
    width: f32,
    height: f32,
    shore: f32,
    time: f32,
    swell: f32,
    fine: f32,
    night: Night,
    /// Whether the water hides what is under it.
    solid: bool,
}

impl Sea {
    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        self.origin + point(px(x), px(y))
    }

    fn quad(&self, x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(self.at(x, y), size(px(width), px(height)))
    }

    fn dot(&self, x: f32, y: f32, radius: f32, color: Hsla, window: &mut Window) {
        let at = self.quad(x - radius, y - radius, radius * 2., radius * 2.);
        window.paint_quad(fill(at, color).corner_radii(px(radius)));
    }

    fn paint_sky(&self, moon: bool, window: &mut Window) {
        let night = &self.night;
        let bands = [
            (0., night.top),
            (0.55, night.middle),
            (0.9, mix(night.middle, night.horizon, 0.62)),
            (1., mix(night.middle, night.horizon, 0.85)),
        ];
        for pair in bands.windows(2) {
            let ((from, above), (to, below)) = (pair[0], pair[1]);
            let top = (self.shore * from).floor();
            let foot = (self.shore * to).floor() + 1.;
            window.paint_quad(fill(
                self.quad(0., top, self.width, foot - top),
                linear_gradient(
                    180.,
                    linear_color_stop(above, 0.),
                    linear_color_stop(below, 1.),
                ),
            ));
        }
        if moon {
            self.paint_moon(window);
        }
        window.paint_quad(fill(
            self.quad(0., self.shore, self.width, self.height - self.shore),
            linear_gradient(
                180.,
                linear_color_stop(mix(night.far, night.horizon, 0.35), 0.),
                linear_color_stop(night.near, 1.),
            ),
        ));
    }

    fn moon(&self) -> (f32, f32, f32) {
        (
            self.width * MOON.0,
            self.height * MOON.1,
            self.width.min(self.height) * MOON_SIZE,
        )
    }

    fn paint_moon(&self, window: &mut Window) {
        for star in 0..STARS {
            let star = star as f32;
            let (x, y) = (scatter(star), scatter(star + 500.).powf(1.3));
            let ((left, right), (top, foot)) = CLOCK;
            if (left..right).contains(&x) && (top..foot).contains(&y) {
                continue;
            }
            let twinkle = 0.5 + 0.5 * (self.time * 0.9 + scatter(star + 1300.) * TAU).sin();
            let alpha = (0.28 + 0.5 * twinkle) * (1. - y * 0.8);
            let radius = (0.5 + scatter(star + 900.) * 1.1) * self.fine;
            let color = hsla(0.6, 1., 0.97, alpha);
            self.dot(x * self.width, y * self.shore * 0.86, radius, color, window);
        }
        let (x, y, radius) = self.moon();
        let disc = self.quad(x - radius, y - radius, radius * 2., radius * 2.);
        let round = Corners::all(px(radius));
        let halo = mix(self.night.horizon, self.night.moon, 0.35);
        let glow = |blur: f32, spread: f32, alpha: f32| BoxShadow {
            color: halo.opacity(alpha),
            offset: Point::default(),
            blur_radius: px(radius * blur),
            spread_radius: px(radius * spread),
            inset: false,
        };
        window.paint_drop_shadows(
            disc,
            round,
            0.,
            &[glow(4.4, 1.2, 0.3), glow(1.6, 0.35, 0.4)],
        );
        let white = mix(self.night.moon, gpui::white(), 0.4);
        let shade = mix(self.night.moon, self.night.horizon, 0.16);
        window.paint_quad(
            fill(
                disc,
                linear_gradient(
                    135.,
                    linear_color_stop(white, 0.),
                    linear_color_stop(shade, 1.),
                ),
            )
            .corner_radii(px(radius)),
        );
        let sea = mix(self.night.moon, self.night.horizon, 0.22).opacity(0.5);
        for (left, top, large) in [
            (-0.3, -0.2, 0.2),
            (0.28, 0.12, 0.14),
            (-0.08, 0.42, 0.17),
            (0.16, -0.46, 0.1),
        ] {
            self.dot(
                x + left * radius,
                y + top * radius,
                large * radius,
                sea,
                window,
            );
        }
    }

    /// Where the still water of `layer` lies.
    fn level(&self, layer: usize) -> f32 {
        let share = layer as f32 / (LAYERS - 1) as f32;
        self.shore + (self.height - self.shore) * (0.03 + 0.86 * share.powf(1.35))
    }

    /// The height of the water of `layer` at `x`.
    fn water(&self, layer: usize, x: f32) -> f32 {
        let share = layer as f32 / (LAYERS - 1) as f32;
        let tall = self.height * (0.003 + 0.024 * share.powf(1.2)) * self.swell;
        let long = self.height * (0.13 + 0.62 * share);
        let start = scatter(layer as f32 + 40.) * 9.;
        let along = (x / long + self.time * (0.1 + 0.05 * share) + start) * TAU;
        self.level(layer)
            + tall
                * (along.sin()
                    + 0.42 * (along * 0.57 + 1.3 + start).sin()
                    + 0.22 * (along * 2.3 - self.time * 0.9 + start).sin())
    }

    /// The line of the water of `layer` from one `x` to another, `down` below it.
    fn line(&self, layer: usize, from: f32, to: f32, down: f32) -> Vec<Point<Pixels>> {
        let steps = ((to - from) / STEP).ceil().max(1.) as usize;
        (0..=steps)
            .map(|step| {
                let x = from + (to - from) * step as f32 / steps as f32;
                self.at(x, self.water(layer, x) + down)
            })
            .collect()
    }

    fn paint_water(&self, layer: usize, window: &mut Window) {
        let night = &self.night;
        let share = layer as f32 / (LAYERS - 1) as f32;
        let body = mix(night.far, night.near, 0.12 + 0.88 * share.powf(0.75));
        let crest = mix(body, night.horizon, 0.16 * (1. - share) + 0.05);
        let alpha = match self.solid {
            true => 1.,
            false => OVER,
        };
        let line = self.line(layer, 0., self.width, 0.);
        let mut outline = line.clone();
        outline.push(self.at(self.width, self.height + 2.));
        outline.push(self.at(0., self.height + 2.));
        let reach = (self.height - self.shore) * 0.3 / (self.height - self.level(layer)).max(1.);
        polygon(
            &outline,
            linear_gradient(
                180.,
                linear_color_stop(crest.opacity(alpha), 0.),
                linear_color_stop(body.opacity(alpha), reach.min(1.)),
            ),
            window,
        );
        let rim = mix(night.horizon, night.moon, 0.3).opacity(0.34 - 0.16 * share);
        stroke(&line, (1. + 0.8 * share) * self.fine, rim, window);
    }

    /// The moon's light between the water of `layer` and the next.
    fn paint_glitter(&self, layer: usize, window: &mut Window) {
        let (from, to) = (self.level(layer) + 5., self.level(layer + 1) - 2.);
        let (moon, _, radius) = self.moon();
        let count = 2 + layer;
        let salt = layer as f32 * 13.;
        for step in 0..count {
            let n = step as f32;
            let y = from + (to - from) * (n + 0.5) / count as f32;
            let deep = (y - self.shore) / (self.height - self.shore);
            let flicker = (self.time * (0.7 + scatter(n + salt)) + n * 2.1 + salt).sin();
            let wide = radius * (0.35 + 1.9 * deep) * (0.35 + 0.65 * flicker.abs());
            let x = moon + (self.time * 0.8 + n * 1.7 + salt).sin() * radius * (0.12 + 0.6 * deep);
            let bright = 0.5 + 0.5 * (self.time * 1.1 + n + salt).sin().abs();
            let thick = (1.4 + 3. * deep) * self.fine;
            let dash = self.quad(x - wide, y, wide * 2., thick);
            let color = self.night.moon.opacity((0.62 - 0.5 * deep) * bright);
            window.paint_quad(fill(dash, color).corner_radii(px(thick / 2.)));
        }
    }

    /// `hex` as it looks by this night's light.
    fn lit(&self, hex: u32, dim: f32) -> Hsla {
        let own: Hsla = gpui::rgb(hex).into();
        mix(mix(own, self.night.near, dim), self.night.moon, 0.08)
    }

    /// How tall one unit of the drawings is for `swimmer`.
    fn unit(&self, swimmer: &Swimmer) -> f32 {
        let usual = match swimmer.kind {
            Kind::Fin { .. } => 0.15 / FIN,
            Kind::Dolphins { .. } => 0.001_35,
            Kind::Picture(_) => 0.001_3,
            Kind::Ducks | Kind::Whale { .. } | Kind::Boat => 0.001_25,
        };
        self.height * usual * swimmer.size
    }

    fn paint_swimmer(&self, swimmer: &Swimmer, window: &mut Window) {
        let unit = self.unit(swimmer);
        let x = swimmer.at * self.width;
        match &swimmer.kind {
            Kind::Fin { under } => self.paint_fin(swimmer, *under, window),
            Kind::Ducks => {
                for (place, (behind, large)) in TRAIN.into_iter().enumerate() {
                    let x = x + way(swimmer) * behind * unit;
                    let pen = self.afloat(swimmer, x, unit * large, place as f32 * 1.9);
                    paint_duck(&pen, window);
                }
            }
            Kind::Whale { puff } => {
                let pen = self.afloat(swimmer, x, unit, 1.);
                paint_whale(&pen, *puff, window);
            }
            Kind::Dolphins { leap } => {
                for (place, behind) in [0., 0.22].into_iter().enumerate() {
                    let share = leap - behind;
                    if share <= 0. || share >= 1. {
                        continue;
                    }
                    let back = place as f32;
                    let x = x + way(swimmer)
                        * self.height
                        * swimmer.size
                        * ((share - 0.5) * 0.3 - back * 0.05);
                    let turn = (-(share * PI).cos() * PI * 0.2).atan2(0.3);
                    let leapt = ((share * PI).sin() * 0.2 - 0.05) * swimmer.size;
                    let pen = Pen {
                        sea: self,
                        layer: swimmer.water.clamp(1, NEAREST),
                        at: (x, self.surface(swimmer, x) - self.height * leapt),
                        unit: unit * (1. - back * 0.14),
                        turn,
                        mirrored: swimmer.left != swimmer.flip,
                    };
                    paint_dolphin(&pen, window);
                }
            }
            Kind::Boat => paint_boat(&self.afloat(swimmer, x, unit, 4.), window),
            Kind::Picture(image) => self.paint_picture(swimmer, image, x, unit, window),
        }
    }

    /// Where the water is under `swimmer` at `x`, or the air it is lifted to.
    fn surface(&self, swimmer: &Swimmer, x: f32) -> f32 {
        self.water(swimmer.water.clamp(1, NEAREST), x) - swimmer.up * self.height
    }

    /// A pen for a drawing that floats at `x`, rocking with the waves.
    fn afloat(&self, swimmer: &Swimmer, x: f32, unit: f32, sway: f32) -> Pen<'_> {
        let layer = swimmer.water.clamp(1, NEAREST);
        let reach = 30. * unit;
        let slope = (self.water(layer, x + reach) - self.water(layer, x - reach)).atan2(reach * 2.);
        let bob = 2. * unit * (self.time * 1.3 + x * 0.01).sin();
        let mirrored = swimmer.left != swimmer.flip;
        let lean = slope * 0.8 + (self.time * 1.1 + sway).sin() * 0.045;
        Pen {
            sea: self,
            layer,
            at: (x, self.surface(swimmer, x) + bob),
            unit,
            turn: match mirrored {
                true => -lean,
                false => lean,
            },
            mirrored,
        }
    }

    fn paint_fin(&self, swimmer: &Swimmer, under: f32, window: &mut Window) {
        if under >= 1. {
            return;
        }
        let unit = self.unit(swimmer);
        let x = swimmer.at * self.width;
        let tall = unit * FIN;
        let dipped = match swimmer.at < 0.5 {
            true => -0.25,
            false => 0.35,
        };
        let pen = Pen {
            sea: self,
            layer: swimmer.water.clamp(1, NEAREST),
            at: (
                x,
                self.surface(swimmer, x)
                    + tall * (0.07 + 0.05 * (self.time * 1.5).sin() + 1.25 * under),
            ),
            unit,
            turn: (self.time * 1.5).cos() * 0.06 + under * dipped,
            mirrored: swimmer.left != swimmer.flip,
        };
        let shapes = shapes();
        let (near, far) = (self.night.near, self.night.far);
        let (dark, light) = (mix(near, far, 0.1), mix(near, far, 0.5));
        let angle = match pen.mirrored {
            true => 270.,
            false => 90.,
        };
        pen.fill(
            &shapes.fin,
            linear_gradient(
                angle,
                linear_color_stop(dark, 0.),
                linear_color_stop(light, 1.),
            ),
            window,
        );
        let edge: Vec<_> = pen.place(&shapes.edge);
        stroke(&edge, 2. * self.fine, self.night.moon.opacity(0.55), window);
    }

    fn paint_picture(
        &self,
        swimmer: &Swimmer,
        image: &Arc<RenderImage>,
        x: f32,
        unit: f32,
        window: &mut Window,
    ) {
        let taken = image.size(0);
        let (wide, tall) = (taken.width.0 as f32, taken.height.0 as f32);
        if wide < 1. || tall < 1. {
            return;
        }
        let height = PICTURE * unit;
        let width = height * wide / tall;
        let bob = 2. * unit * (self.time * 1.3 + x * 0.01).sin();
        let foot = self.surface(swimmer, x) + bob + height * SUNK;
        let place = self.quad(x - width / 2., foot - height, width, height);
        // a picture cannot be cut along a wave, so it stops where the water is in its middle
        let water = self.water(swimmer.water.clamp(1, NEAREST), x);
        let shown = Bounds::new(self.at(0., 0.), size(px(self.width), px(water + 1.)));
        let mask = gpui::ContentMask { bounds: shown };
        window.with_content_mask(Some(mask), |window| {
            if let Err(error) =
                window.paint_image(place, place, Corners::default(), image.clone(), 0, false)
            {
                log::debug!("night sea: cannot draw a picture: {error}");
            }
        });
    }

    /// The water `swimmer` stirs up, and where it is for whoever wants to take hold of it.
    fn paint_wake(&self, swimmer: &Swimmer, window: &mut Window) -> (Point<Pixels>, Pixels) {
        let unit = self.unit(swimmer);
        let x = swimmer.at * self.width;
        let layer = swimmer.water.clamp(1, NEAREST);
        let afloat = (-0.02..0.025).contains(&swimmer.up);
        let ripple = |x: f32, wide: f32, strong: f32, lines: usize, window: &mut Window| {
            for line in 0..lines {
                let n = line as f32;
                let back = x - way(swimmer) * wide * (1.2 + n * 0.45);
                let front = x + way(swimmer) * wide * (0.55 - n * 0.14);
                let color = self.night.moon;
                let (from, to) = (back.min(front), back.max(front));
                let (left, right) = match back < front {
                    true => (0., strong - 0.14 * n),
                    false => (strong - 0.14 * n, 0.),
                };
                let points = self.line(layer, from, to, 1. + n * 4. * self.fine);
                stroke(
                    &points,
                    (2.4 - 0.5 * n) * self.fine,
                    linear_gradient(
                        90.,
                        linear_color_stop(color.opacity(left), 0.),
                        linear_color_stop(color.opacity(right), 1.),
                    ),
                    window,
                );
            }
        };
        let (middle, reach) = match &swimmer.kind {
            Kind::Fin { under } => {
                if afloat && *under < 0.98 {
                    ripple(x, unit * FIN * 1.4, 0.75 * (1. - under), 4, window);
                }
                ((x, -0.42 * FIN), 0.75 * FIN)
            }
            Kind::Ducks => {
                if afloat {
                    for (behind, large) in TRAIN {
                        let x = x + way(swimmer) * behind * unit;
                        ripple(x, unit * large * 60., 0.5, 3, window);
                    }
                }
                ((x, -30.), 66.)
            }
            Kind::Whale { .. } => {
                if afloat {
                    ripple(x, unit * 110., 0.5, 3, window);
                }
                ((x, -20.), 130.)
            }
            Kind::Dolphins { .. } => ((x, -60.), 110.),
            Kind::Boat => {
                if afloat {
                    ripple(x, unit * 52., 0.5, 3, window);
                }
                ((x, -34.), 64.)
            }
            Kind::Picture(image) => {
                let taken = image.size(0);
                let ratio = taken.width.0 as f32 / taken.height.0.max(1) as f32;
                if afloat {
                    ripple(x, unit * PICTURE * ratio * 0.5, 0.5, 3, window);
                }
                ((x, -36.), PICTURE * ratio.max(1.) * 0.62)
            }
        };
        let at = self.at(middle.0, self.surface(swimmer, x) + middle.1 * unit);
        let reach = px(reach * unit);
        if swimmer.picked {
            let ring = Bounds::new(at - point(reach, reach), size(reach * 2., reach * 2.));
            window.paint_quad(
                gpui::outline(ring, gpui::white().opacity(0.8), gpui::BorderStyle::Dashed)
                    .corner_radii(reach)
                    .border_widths(px(1.5)),
            );
        }
        (at, reach)
    }
}

/// 1 for a swimmer that goes to the right and -1 for one that goes to the left.
fn way(swimmer: &Swimmer) -> f32 {
    match swimmer.left {
        true => -1.,
        false => 1.,
    }
}

/// Places a drawing made facing right, with the water at 0 and up at negative heights.
struct Pen<'a> {
    sea: &'a Sea,
    layer: usize,
    at: (f32, f32),
    unit: f32,
    turn: f32,
    mirrored: bool,
}

impl Pen<'_> {
    /// Where `outline` lies at sea, cut off where it goes under the water.
    fn place(&self, outline: &[(f32, f32)]) -> Vec<Point<Pixels>> {
        let (sin, cos) = self.turn.sin_cos();
        outline
            .iter()
            .map(|(u, v)| {
                let along = (u * cos - v * sin) * self.unit;
                let x = self.at.0
                    + match self.mirrored {
                        true => -along,
                        false => along,
                    };
                let y = self.at.1 + (u * sin + v * cos) * self.unit;
                self.sea.at(x, y.min(self.sea.water(self.layer, x) + 1.))
            })
            .collect()
    }

    fn fill(
        &self,
        outline: &[(f32, f32)],
        color: impl Into<gpui::Background>,
        window: &mut Window,
    ) {
        polygon(&self.place(outline), color, window);
    }

    fn fill_all(&self, outlines: &[Vec<(f32, f32)>], color: Hsla, window: &mut Window) {
        for outline in outlines {
            self.fill(outline, color, window);
        }
    }

    fn dot(&self, at: (f32, f32), radius: f32, color: Hsla, window: &mut Window) {
        let ring: Vec<_> = (0..20)
            .map(|step| {
                let (sin, cos) = (step as f32 / 20. * TAU).sin_cos();
                (at.0 + cos * radius, at.1 + sin * radius)
            })
            .collect();
        self.fill(&ring, color, window);
    }
}

fn polygon(outline: &[Point<Pixels>], color: impl Into<gpui::Background>, window: &mut Window) {
    let mut path = PathBuilder::fill();
    path.add_polygon(outline, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn stroke(
    line: &[Point<Pixels>],
    width: f32,
    color: impl Into<gpui::Background>,
    window: &mut Window,
) {
    let mut path = PathBuilder::stroke(px(width));
    path.add_polygon(line, false);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

const INK: u32 = 0x10131c;

fn paint_duck(pen: &Pen, window: &mut Window) {
    let shapes = shapes();
    let yellow = pen.sea.lit(0xffcf3f, 0.2);
    let shine = mix(pen.sea.night.moon, gpui::rgb(0xffd65a).into(), 0.45).opacity(0.35);
    pen.fill_all(&shapes.duck, yellow, window);
    pen.dot((18., -57.), 20.5, yellow, window);
    pen.dot((22., -62.), 13., shine, window);
    pen.fill_all(&shapes.duck_wing, pen.sea.lit(0xe9a52a, 0.2), window);
    pen.fill_all(&shapes.duck_beak, pen.sea.lit(0xf2752f, 0.2), window);
    pen.dot((25., -61.), 3.2, gpui::rgb(INK).into(), window);
    pen.dot((26.2, -62.2), 1.1, gpui::white(), window);
}

fn paint_whale(pen: &Pen, puff: f32, window: &mut Window) {
    let shapes = shapes();
    pen.fill_all(&shapes.whale_tail, pen.sea.lit(0x4d7396, 0.34), window);
    pen.fill_all(&shapes.whale, pen.sea.lit(0x5b84a8, 0.3), window);
    pen.fill_all(&shapes.whale_belly, pen.sea.lit(0xbcd3e2, 0.3), window);
    pen.dot((66., -19.), 3.4, gpui::rgb(INK).into(), window);
    if !(0. ..1.).contains(&puff) {
        return;
    }
    let mist = pen.sea.night.moon.opacity(0.8 * (1. - puff));
    for drop in 0..14 {
        let n = drop as f32;
        let flown = (puff * 1.5 + scatter(n) * 0.2).min(1.);
        let aside = (scatter(n + 70.) - 0.5) * 2.;
        let high = (flown * PI * 0.72).sin() * (46. + 14. * scatter(n + 30.));
        pen.dot((34. + aside * 26. * flown, -54. - high), 2.6, mist, window);
    }
}

fn paint_dolphin(pen: &Pen, window: &mut Window) {
    let shapes = shapes();
    pen.fill_all(&shapes.dolphin_fin, pen.sea.lit(0x54799c, 0.3), window);
    pen.fill_all(&shapes.dolphin, pen.sea.lit(0x6f97ba, 0.24), window);
    pen.fill_all(&shapes.dolphin_belly, pen.sea.lit(0xcfe0ec, 0.2), window);
    pen.fill_all(&shapes.dolphin_arm, pen.sea.lit(0x4a6d8e, 0.3), window);
    pen.dot((33., -6.), 1.9, gpui::rgb(INK).into(), window);
}

fn paint_boat(pen: &Pen, window: &mut Window) {
    let shapes = shapes();
    pen.fill_all(&shapes.sail, pen.sea.lit(0xffffff, 0.12), window);
    pen.fill_all(&shapes.sail_shade, pen.sea.lit(0xc9d3e2, 0.2), window);
    pen.fill_all(&shapes.hull, pen.sea.lit(0xf4f7fb, 0.14), window);
    pen.fill_all(&shapes.hull_shade, pen.sea.lit(0xd3dce9, 0.2), window);
}

/// How tall the fin stands in its own drawing.
const FIN: f32 = 62.;
/// How tall a picture stands, and how much of it is under the water.
const PICTURE: f32 = 100.;
const SUNK: f32 = 0.14;
/// How far behind the duck each of the train swims and how large it is against it.
const TRAIN: [(f32, f32); 4] = [(0., 1.), (-98., 0.5), (-156., 0.46), (-212., 0.42)];

type Outline = Vec<(f32, f32)>;

/// The drawings, cut into lines once.
struct Shapes {
    fin: Outline,
    /// The fin's front, which the moon lights.
    edge: Outline,
    duck: Vec<Outline>,
    duck_wing: Vec<Outline>,
    duck_beak: Vec<Outline>,
    whale: Vec<Outline>,
    whale_belly: Vec<Outline>,
    whale_tail: Vec<Outline>,
    dolphin: Vec<Outline>,
    dolphin_fin: Vec<Outline>,
    dolphin_belly: Vec<Outline>,
    dolphin_arm: Vec<Outline>,
    hull: Vec<Outline>,
    hull_shade: Vec<Outline>,
    sail: Vec<Outline>,
    sail_shade: Vec<Outline>,
}

fn shapes() -> &'static Shapes {
    static SHAPES: OnceLock<Shapes> = OnceLock::new();
    SHAPES.get_or_init(|| {
        // the fin is drawn from its foot at (32, 62)
        let foot = |outline: Outline| -> Outline {
            outline
                .into_iter()
                .map(|(u, v)| (u - 32., v - FIN))
                .collect()
        };
        let edge = "M-9 3C11 1 33 12 38 32C42 48 51 57 64 62C70 64 76 67 82 72";
        let back = "L82 100L-2 100L-2 62C3 52 5 46 6 41C4.5 39 4.5 37 6.5 35C6 22 0 10 -9 3";
        let one = |path: &str| outlines(path).remove(0);
        Shapes {
            fin: foot(one(&format!("{edge}{back}"))),
            edge: foot(one(edge)),
            duck: outlines(
                "M-52 -36C-46 -24 -32 -24 -20 -26C-6 -28 2 -34 4 -44L32 -44\
                 C32 -36 40 -30 40 -16C40 4 24 14 -6 14C-38 14 -54 -8 -52 -36",
            ),
            duck_wing: outlines("M-32 -15C-24 -25 -2 -24 9 -12C2 1 -22 5 -32 -15"),
            duck_beak: outlines("M35 -61C44 -63 54 -59 57 -53C51 -47 41 -46 34 -49"),
            whale: outlines(
                "M-100 14C-92 -18 -50 -52 6 -54C56 -55 98 -40 100 -14C101 -2 96 8 90 14",
            ),
            whale_belly: outlines("M34 14C44 0 70 -9 99 -8C101 2 96 8 90 14"),
            whale_tail: outlines(
                "M-132 14C-130 -12 -138 -28 -162 -42C-144 -47 -130 -41 -123 -31\
                 C-115 -43 -101 -47 -84 -41C-106 -29 -114 -12 -112 14",
            ),
            dolphin: outlines(
                "M-46 4C-34 -16 -4 -26 24 -15C33 -11 42 -8 55 -4C49 1 40 4 30 4\
                 C10 8 -16 2 -35 11C-37 20 -44 27 -55 27C-50 18 -51 13 -62 8C-55 3 -50 2 -46 4",
            ),
            dolphin_fin: outlines("M-4 -20C-8 -31 -17 -36 -25 -36C-20 -29 -20 -23 -21 -15"),
            dolphin_belly: outlines("M50 -3C40 3 10 5 -16 4C8 10 36 8 50 -3"),
            dolphin_arm: outlines("M14 2C10 12 2 19 -7 21C-5 13 -2 7 2 3"),
            hull: outlines("M-54 -28L0 -20L0 12L-34 12"),
            hull_shade: outlines("M54 -28L0 -20L0 12L34 12"),
            sail: outlines("M0 -76L0 -22L-29 -25"),
            sail_shade: outlines("M0 -76L0 -22L29 -25"),
        }
    })
}

/// Into how many lines a curve is cut, and how long a straight line is left in one piece, so
/// every outline follows the water it dips into.
const CUTS: usize = 10;
const PIECE: f32 = 8.;

/// Cuts a path of `M`, `L` and `C` commands with absolute points into outlines of short lines.
fn outlines(path: &str) -> Vec<Outline> {
    let mut outlines: Vec<Outline> = Vec::new();
    let mut rest = path;
    while let Some(command) = rest.chars().next() {
        let body = &rest[1..];
        let end = body
            .find(|letter: char| letter.is_ascii_alphabetic())
            .unwrap_or(body.len());
        let numbers: Vec<f32> = body[..end]
            .split_whitespace()
            .filter_map(|number| number.parse().ok())
            .collect();
        rest = &body[end..];
        let points: Vec<(f32, f32)> = numbers
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[x, y]| (*x, *y))
            .collect();
        match (command, points.as_slice()) {
            ('M', [start, ..]) => outlines.push(vec![*start]),
            ('L', [end, ..]) => {
                if let Some(outline) = outlines.last_mut() {
                    straight(outline, *end);
                }
            }
            ('C', [first, second, end, ..]) => {
                if let Some(outline) = outlines.last_mut() {
                    curve(outline, *first, *second, *end);
                }
            }
            _ => log::debug!("night sea: {command} is not a command of these drawings"),
        }
    }
    outlines
}

fn straight(outline: &mut Outline, end: (f32, f32)) {
    let Some(start) = outline.last().copied() else {
        return;
    };
    let long = (end.0 - start.0).hypot(end.1 - start.1);
    let pieces = (long / PIECE).ceil().max(1.) as usize;
    for piece in 1..=pieces {
        let share = piece as f32 / pieces as f32;
        outline.push((
            start.0 + (end.0 - start.0) * share,
            start.1 + (end.1 - start.1) * share,
        ));
    }
}

fn curve(outline: &mut Outline, first: (f32, f32), second: (f32, f32), end: (f32, f32)) {
    let Some(start) = outline.last().copied() else {
        return;
    };
    for cut in 1..=CUTS {
        let t = cut as f32 / CUTS as f32;
        let u = 1. - t;
        let along = |a: f32, b: f32, c: f32, d: f32| {
            u * u * u * a + 3. * u * u * t * b + 3. * u * t * t * c + t * t * t * d
        };
        outline.push((
            along(start.0, first.0, second.0, end.0),
            along(start.1, first.1, second.1, end.1),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sea(night: &Night) -> Sea {
        Sea {
            origin: Point::default(),
            width: 1440.,
            height: 900.,
            shore: 900. * SHORE,
            time: 3.,
            swell: 1.,
            fine: 1.,
            night: *night,
            solid: true,
        }
    }

    #[test]
    fn any_hue_makes_a_night_the_clock_reads_on() {
        for hue in [
            hsla(0.12, 1., 0.9, 1.),
            hsla(0.6, 0., 0.02, 1.),
            hsla(0.9, 0.5, 0.5, 1.),
        ] {
            let night = Night::of(hue);
            for sky in [night.top, night.middle] {
                assert!(crate::theme::contrast(gpui::white(), sky) > 7.);
            }
            assert!(night.moon.l > 0.85);
        }
    }

    #[test]
    fn every_drawing_is_one_closed_outline() {
        let shapes = shapes();
        for drawing in [&shapes.duck, &shapes.whale, &shapes.dolphin, &shapes.sail] {
            assert_eq!(drawing.len(), 1);
            assert!(drawing[0].len() > 8);
        }
        assert!(shapes.fin.len() > shapes.edge.len());
    }

    #[test]
    fn the_water_comes_nearer_layer_by_layer() {
        let night = Night::of(hsla(0.55, 0.6, 0.4, 1.));
        let sea = sea(&night);
        for layer in 1..LAYERS {
            assert!(sea.level(layer) > sea.level(layer - 1));
        }
    }

    #[test]
    fn nothing_shows_under_the_water() {
        let night = Night::of(hsla(0.55, 0.6, 0.4, 1.));
        let sea = sea(&night);
        let swimmer = Swimmer {
            kind: Kind::Ducks,
            at: 0.5,
            up: 0.,
            size: 1.,
            water: 3,
            left: true,
            flip: false,
            picked: false,
        };
        let pen = sea.afloat(&swimmer, 720., sea.unit(&swimmer), 0.);
        for at in pen.place(&shapes().duck[0]) {
            assert!(f32::from(at.y) <= sea.water(3, f32::from(at.x)) + 1.01);
        }
    }
}
