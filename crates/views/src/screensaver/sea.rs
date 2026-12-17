use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    App, Bounds, Context, Entity, FontWeight, Hsla, ImageSource, ObjectFit, Pixels, Render,
    RenderImage, SharedString, Size, Task, Window, canvas, div, hsla, img, px,
};
use i18n::t;
use jiff::ZonedDateTime;
use state::{Animal, Backdrop, Playback, PlaybackState, Screensaver, Sonora, Tone, pictures_dir};
use ui::{ActiveTheme as _, Artwork, NEAREST_WATER, Night, NightSea, Spots, Swimmer, SwimmerKind};

use super::clock;
use crate::shared::cover_hue::CoverHue;
use crate::shared::visualizer::VisualizerDrive;

/// Every how many ticks of 120 a second the sea moves, with the window in use and while the
/// listener is in another: 30 times a second and 15.
const FRAMES: u32 = 4;
const FRAMES_AWAY: u32 = 8;
/// The longest gap between two draws the sea moves on by.
const STALL: Duration = Duration::from_millis(250);
/// How long the sea takes to close 63% of the way to the colours of a new song.
const DYE: f32 = 1.2;
/// How long the waves take to rise with the beat and to sink again, and how far it lifts them.
const RISE: f32 = 0.35;
const FALL: f32 = 1.4;
const LIFT: f32 = 0.55;
/// How many of the lowest bands make the beat.
const BEAT_BANDS: usize = 8;
/// Where in its time the sea starts, with the fin well out on the water.
const START: f32 = 12.2;
/// The share of the fin's way it dives and comes up over, at either end of it.
const DIVE: f32 = 0.07;
/// How dark a picture behind the clock is made, from the top down.
const DIM: (f32, f32) = (0.5, 0.36);

/// The hues of the nights that can be chosen by name.
const BLUE: Hsla = Hsla {
    h: 0.548,
    s: 0.54,
    l: 0.4,
    a: 1.,
};
const GOLD: Hsla = Hsla {
    h: 0.033,
    s: 0.5,
    l: 0.54,
    a: 1.,
};
const PINK: Hsla = Hsla {
    h: 0.907,
    s: 0.44,
    l: 0.55,
    a: 1.,
};
const VIOLET: Hsla = Hsla {
    h: 0.687,
    s: 0.42,
    l: 0.54,
    a: 1.,
};

/// A picture of the listener's own, on its way or here.
enum Picture {
    Loading(#[expect(dead_code)] Task<()>),
    Ready(Arc<RenderImage>),
    Missing,
}

/// The sea as `[screensaver]` describes it, with the clock and the song over it. It fills its
/// place and moves while music plays.
pub(crate) struct SeaView {
    playback: Entity<Playback>,
    hue: Entity<CoverHue>,
    drive: VisualizerDrive,
    /// Whether it is the small one in the settings, which moves without music too.
    preview: bool,
    /// Which of those out at sea is being arranged there.
    picked: Option<String>,
    spots: Spots,
    time: f32,
    drawn: Option<Instant>,
    night: Option<Night>,
    /// How far the beat lifts the waves.
    beat: f32,
    /// How far along its way each one is, in rounds. It is summed up as time goes, so one whose
    /// pace changes never leaps.
    gone: HashMap<String, f32>,
    /// The listener's pictures by file, with whether they are turned around.
    pictures: HashMap<(String, bool), Picture>,
    photo: Option<(PathBuf, Picture)>,
    area: Rc<Cell<Size<Pixels>>>,
    _minutes: Task<()>,
}

impl SeaView {
    pub(crate) fn new(playback: Entity<Playback>, preview: bool, cx: &mut Context<Self>) -> Self {
        let hue = CoverHue::shared(cx);
        let settings = Sonora::global(cx).settings.clone();
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        cx.observe(&hue, |_, _, cx| cx.notify()).detach();
        // the clock goes on while the sea stands still
        let minutes = cx.spawn(async move |this, cx| {
            loop {
                let left = 60 - ZonedDateTime::now().second().unsigned_abs() as u64;
                cx.background_executor()
                    .timer(Duration::from_secs(left))
                    .await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        Self {
            playback,
            hue,
            drive: VisualizerDrive::restless(FRAMES, FRAMES_AWAY),
            preview,
            picked: None,
            spots: Spots::default(),
            time: START,
            drawn: None,
            night: None,
            beat: 0.,
            gone: HashMap::new(),
            pictures: HashMap::new(),
            photo: None,
            area: Rc::default(),
            _minutes: minutes,
        }
    }

    /// Marks `picked` with a ring.
    pub(crate) fn pick(&mut self, picked: Option<String>, cx: &mut Context<Self>) {
        if self.picked != picked {
            self.picked = picked;
            cx.notify();
        }
    }

    /// Who is under `position` in the window, the nearest to it if there are several.
    pub(crate) fn hit(&self, position: gpui::Point<Pixels>, cx: &App) -> Option<String> {
        let out = Sonora::global(cx).settings.read(cx).screensaver().out();
        self.spots
            .borrow()
            .iter()
            .zip(out)
            .filter(|((_, reach), _)| *reach > Pixels::ZERO)
            .map(|((at, reach), id)| {
                let away = *at - position;
                let far = f32::from(away.x).hypot(f32::from(away.y));
                (far / f32::from(*reach).max(18.), id)
            })
            .filter(|(far, _)| *far < 1.1)
            .min_by(|(one, _), (other, _)| one.total_cmp(other))
            .map(|(_, id)| id)
    }

    pub(crate) fn area(&self) -> Size<Pixels> {
        self.area.get()
    }

    fn playing(&self, cx: &App) -> bool {
        match Sonora::global(cx).devices.read(cx).steered() {
            Some(remote) => remote.state.playing,
            None => *self.playback.read(cx).state() == PlaybackState::Playing,
        }
    }

    /// The colours the sea is to have.
    fn colours(&self, saver: &Screensaver, cx: &App) -> Night {
        Night::of(match saver.tone() {
            Tone::Cover => self.hue.read(cx).palette().primary.unwrap_or(BLUE),
            Tone::Theme => cx.theme().primary,
            Tone::Blue => BLUE,
            Tone::Gold => GOLD,
            Tone::Pink => PINK,
            Tone::Violet => VIOLET,
            Tone::Own(color) => gpui::rgb(color).into(),
        })
    }

    /// The rounds `id` has gone, after `since` seconds more of one that takes `secs` a round.
    fn advance(&mut self, id: &str, secs: f32, pace: f32, since: f32) -> f32 {
        let gone = self.gone.entry(id.to_owned()).or_default();
        *gone += since / secs * pace / 100.;
        *gone
    }

    /// Where `id` is now, `since` seconds after it was last asked. `None` for a picture that is
    /// not here yet.
    fn swimmer(
        &mut self,
        id: &str,
        place: usize,
        animal: &Animal,
        since: f32,
        own_sky: bool,
        cx: &mut Context<Self>,
    ) -> Option<Swimmer> {
        let way = match animal.leftward {
            true => -1.,
            false => 1.,
        };
        let along = animal.along / 100.;
        // one that drifts goes off one edge and comes back in at the other
        let drift = |gone: f32, start: f32| {
            let share = (gone + start + way * along / 1.32).rem_euclid(1.);
            match animal.leftward {
                true => 1.16 - 1.32 * share,
                false => -0.16 + 1.32 * share,
            }
        };
        let pace = animal.pace;
        let (kind, at, water) = match id {
            "fin" => {
                let share =
                    (self.advance(id, 38., pace, since) + 0.32 + way * along / 0.88).rem_euclid(1.);
                let up = smooth(share / DIVE) * smooth((1. - share) / DIVE);
                let at = match animal.leftward {
                    true => 0.94 - 0.88 * share,
                    false => 0.06 + 0.88 * share,
                };
                (SwimmerKind::Fin { under: 1. - up }, at, 4)
            }
            "duck" => {
                let gone = self.advance(id, 85., pace, since);
                (SwimmerKind::Ducks, drift(gone, 0.54), 3)
            }
            "whale" => {
                let gone = self.advance(id, 120., pace, since);
                let puff = (self.time % 7.) / 2.6;
                (SwimmerKind::Whale { puff }, drift(gone, 0.54), 1)
            }
            "dolphin" => {
                let gone = self.advance(id, 5.5, pace, since) + 2.22;
                let leap = gone.rem_euclid(1.) / 0.42;
                let start = 0.42 + 0.4 * scatter(gone.floor());
                (SwimmerKind::Dolphins { leap }, start + along, 2)
            }
            "boat" => {
                let gone = self.advance(id, 150., pace, since);
                (SwimmerKind::Boat, drift(gone, 0.19), 2)
            }
            _ => {
                let image = self.picture(animal, cx)?;
                let gone = self.advance(id, 100., pace, since);
                let start = 0.72 + 0.17 * place as f32;
                (SwimmerKind::Picture(image), drift(gone, start), 3)
            }
        };
        // a sea laid over a picture is shallower, so everyone moves one water back
        let water = water + animal.nearer - i32::from(!own_sky);
        Some(Swimmer {
            kind,
            at,
            up: animal.up / 100.,
            size: animal.size / 100.,
            water: water.clamp(1, NEAREST_WATER as i32) as usize,
            left: animal.leftward,
            flip: animal.flipped,
            picked: self.picked.as_deref() == Some(id),
        })
    }

    /// The picture of `animal`, read at the first call.
    fn picture(&mut self, animal: &Animal, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        let file = animal.file.clone()?;
        // the drawing is turned by which way it goes and by whether it is flipped on top
        let mirrored = animal.leftward != animal.flipped;
        let key = (file.clone(), mirrored);
        match self.pictures.get(&key) {
            Some(Picture::Ready(image)) => return Some(image.clone()),
            Some(_) => return None,
            None => {}
        }
        let path = pictures_dir()?.join(&file);
        let read = cx.background_spawn(async move {
            let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
            ui::cutout(&bytes, mirrored).map_err(|error| error.to_string())
        });
        let task = cx.spawn({
            let key = key.clone();
            async move |this, cx| {
                let read = read.await;
                this.update(cx, |this, cx| {
                    let picture = match read {
                        Ok(image) => Picture::Ready(Arc::new(image)),
                        Err(error) => {
                            log::warn!("screensaver: cannot show {}: {error}", key.0);
                            Picture::Missing
                        }
                    };
                    this.pictures.insert(key, picture);
                    cx.notify();
                })
                .ok();
            }
        });
        self.pictures.insert(key, Picture::Loading(task));
        None
    }

    /// The listener's photo at the size it is shown, read when it is another than before.
    fn photo(
        &mut self,
        path: Option<&PathBuf>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        let path = path?;
        match &self.photo {
            Some((of, Picture::Ready(image))) if of == path => return Some(image.clone()),
            Some((of, _)) if of == path => return None,
            _ => {}
        }
        let room = match self.preview {
            true => (960, 600),
            false => crate::chrome::wallpaper::room(window, cx),
        };
        let wanted = path.clone();
        let read = cx.background_spawn({
            let path = path.clone();
            async move { crate::chrome::wallpaper::read(&path, room) }
        });
        let task = cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                if this.photo.as_ref().is_none_or(|(of, _)| *of != wanted) {
                    return;
                }
                let picture = match read {
                    Ok(image) => Picture::Ready(Arc::new(image)),
                    Err(error) => {
                        log::warn!("screensaver: cannot show {}: {error}", wanted.display());
                        Picture::Missing
                    }
                };
                this.photo = Some((wanted, picture));
                cx.notify();
            })
            .ok();
        });
        self.photo = Some((path.clone(), Picture::Loading(task)));
        None
    }

    /// What lies behind the sea, dimmed enough for the clock to read on it.
    fn backdrop(
        &mut self,
        saver: &Screensaver,
        area: Size<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Div> {
        let layer = match saver.backdrop() {
            Backdrop::Sea => return None,
            Backdrop::Photo => {
                let image = self.photo(saver.photo.as_ref(), window, cx);
                div().children(image.map(|image| {
                    img(ImageSource::Render(image))
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                }))
            }
            Backdrop::Cover => {
                let cover = self
                    .playback
                    .read(cx)
                    .shown_track(cx)
                    .and_then(|track| track.cover)
                    .map(|cover| SharedString::from(cover.to_string()));
                div().child(
                    Artwork::new(cover)
                        .size(area.width)
                        .wide(area.height)
                        .sampled_at(px(64.))
                        .corner_radius(Pixels::ZERO)
                        .soft(true)
                        .overlay(),
                )
            }
        };
        let night = self.night.unwrap_or_else(|| Night::of(BLUE));
        let dark = |share: f32| night.top.opacity(share);
        Some(
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .bg(night.middle)
                .child(layer.absolute().inset_0())
                .child(div().absolute().inset_0().bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(dark(DIM.0), 0.),
                    gpui::linear_color_stop(dark(DIM.1), 1.),
                ))),
        )
    }

    /// The song that plays, with its cover, in the corner.
    fn song(&self, area: Size<Pixels>, cx: &App) -> Option<impl IntoElement + use<>> {
        let track = self.playback.read(cx).shown_track(cx)?;
        let side = (area.width * 0.05).clamp(px(34.), px(84.));
        let cover = track
            .cover
            .map(|cover| SharedString::from(cover.to_string()));
        Some(
            div()
                .flex()
                .items_center()
                .gap(side * 0.25)
                .max_w(area.width * 0.8)
                .child(
                    Artwork::new(cover)
                        .size(side)
                        .corner_radius(side * 0.19)
                        .flex_none(),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::BOLD)
                                .text_size(side * 0.33)
                                .line_height(side * 0.46)
                                .child(SharedString::from(track.name.clone())),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(side * 0.23)
                                .line_height(side * 0.34)
                                .text_color(soft())
                                .child(SharedString::from(track.artists.to_string())),
                        ),
                ),
        )
    }
}

/// The words over the sea that matter less than the clock.
fn soft() -> Hsla {
    hsla(0.58, 0.3, 0.87, 1.)
}

fn smooth(share: f32) -> f32 {
    let share = share.clamp(0., 1.);
    share * share * (3. - 2. * share)
}

/// A number from 0 to 1 that is always the same for `n` and looks like any other.
fn scatter(n: f32) -> f32 {
    ((n * 91.7 + 3.1).sin() * 24_634.634).rem_euclid(1.)
}

impl Render for SeaView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let saver = Sonora::global(cx).settings.read(cx).screensaver().clone();
        let me = cx.entity_id();
        let still = cx.reduce_motion();
        let moves = !still && (self.preview || self.playing(cx));
        match moves {
            true => {
                let spectrum = self.playback.read(cx).spectrum(cx).unwrap_or_default();
                self.drive.show(me, spectrum, true, window);
            }
            false => self.drive.hide(me, window),
        }
        let life = match still {
            true => 0.,
            false => self.drive.presence(),
        };
        let now = Instant::now();
        let since = self
            .drawn
            .replace(now)
            .map_or(0., |then| now.duration_since(then).min(STALL).as_secs_f32())
            * life;
        self.time += since;

        let colours = self.colours(&saver, cx);
        let night = match self.night {
            Some(night) if since > 0. => night.toward(&colours, 1. - (-since / DYE).exp()),
            _ => colours,
        };
        self.night = Some(night);

        let heard = self.drive.levels();
        let low = &heard.left[..heard.left.len().min(BEAT_BANDS)];
        let loud = match low.is_empty() {
            true => 0.,
            false => (low.iter().sum::<f32>() / low.len() as f32).clamp(0., 1.),
        };
        let pace = match loud > self.beat {
            true => RISE,
            false => FALL,
        };
        self.beat += (loud - self.beat) * (1. - (-since / pace).exp());

        let own_sky = saver.backdrop() == Backdrop::Sea;
        let water = own_sky || saver.water;
        let out = match water {
            true => saver.out(),
            false => Vec::new(),
        };
        let mut pictures = 0;
        let mut swimmers = Vec::with_capacity(out.len());
        for id in &out {
            let animal = saver.animal(id);
            let place = pictures;
            pictures += usize::from(animal.file.is_some());
            // one that is not here yet keeps its place in the list, out of sight, so whoever is
            // taken hold of is the one that was meant
            let swimmer = self.swimmer(id, place, &animal, since, own_sky, cx);
            swimmers.push(swimmer.unwrap_or(Swimmer {
                kind: SwimmerKind::Fin { under: 1. },
                at: -9.,
                up: 0.,
                size: 1.,
                water: 1,
                left: false,
                flip: false,
                picked: false,
            }));
        }

        let area = match self.area.get() {
            area if area.width > Pixels::ZERO => area,
            _ => window.viewport_size(),
        };
        let backdrop = self.backdrop(&saver, area, window, cx);
        let sea = NightSea::new(night, self.time)
            .swell(saver.swell().height() * (0.78 + LIFT * self.beat))
            .sky(own_sky)
            .moon(saver.moon)
            .water(water)
            .swimmers(swimmers)
            .spots(self.spots.clone());
        let today = ZonedDateTime::now();
        let font = clock::font_of(&saver.clock_font).to_owned();
        let edge = area.width * 0.07;
        let tall = clock::height(area.width);
        let measured = self.area.clone();

        div()
            .id("night-sea")
            .role(gpui::accesskit::Role::Image)
            .aria_label(t!("screensaver-title"))
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(night.top)
            .text_color(hsla(0.58, 0.6, 0.97, 1.))
            .child(
                canvas(
                    move |bounds: Bounds<Pixels>, window, _| {
                        if measured.replace(bounds.size) != bounds.size {
                            window.request_animation_frame();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .children(backdrop)
            .child(div().absolute().inset_0().child(sea))
            .child(
                div()
                    .absolute()
                    .left(edge)
                    .top(area.height * 0.1)
                    .flex()
                    .flex_col()
                    .gap(tall * 0.08)
                    .when(saver.clock, |this| {
                        this.child(clock::clock(&font, clock::reading(&today), tall, cx))
                    })
                    .when(saver.date, |this| {
                        this.child(
                            div()
                                .text_size((area.width * 0.015).clamp(px(11.), px(24.)))
                                .text_color(soft())
                                .child(clock::day(&today)),
                        )
                    }),
            )
            .when(saver.song, |this| {
                this.children(self.song(area, cx).map(|song| {
                    div()
                        .absolute()
                        .left(edge)
                        .bottom(area.height * 0.07)
                        .child(song)
                }))
            })
    }
}
