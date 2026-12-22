//! The picture of the page on show, drawn across the whole window behind the floating panes of
//! liquid glass rather than within the page. The page's stage says what it is and keeps the room.

use gpui::prelude::*;
use gpui::{
    App, Context, Div, Entity, Global, Hsla, Pixels, Task, Window, div, linear_color_stop,
    linear_gradient, px, relative,
};
use music::features::BannerShape;
use ui::{ActiveTheme as _, Artwork, Scrollbar};

use crate::shared::banner::Banner;

/// How far the picture moves for each pixel the page scrolls. It lies deeper than the page.
const DEPTH: f32 = 0.5;
/// How much of the way up the page the picture takes to fade out.
const GONE: f32 = 0.85;
/// How large the picture is decoded. It is stretched over the window and lies under glass, so a
/// larger one would only take more memory.
const DECODED: Pixels = px(720.);
/// The same for a cover that is softened over the whole window.
const SOFTENED: Pixels = px(64.);
/// How much of what the band cannot show of a square cover is cut off above rather than below.
const ANCHOR: f32 = 0.36;
/// Where the picture starts to melt into the ground, as a share of its height.
const MELT: f32 = 0.42;
/// How much of the page's ground lies over the picture, so its colours sit back a little.
const DIM: f32 = 0.12;
/// How dark the parts of a picture may be behind dark words, how light behind light ones, and how
/// far its darkest and lightest parts are taken to be from its mean.
const UNDER_DARK_WORDS: f32 = 0.7;
const UNDER_LIGHT_WORDS: f32 = 0.3;
const SPREAD: f32 = 0.3;
/// The most ground that lies between the panes and the picture.
const THICKEST: f32 = 0.86;
/// How far past a pane that ground fades out, and the least it covers at the window's edges, where
/// the title bar's buttons float.
const EASE: Pixels = px(120.);
const CORNER: Pixels = px(120.);
/// How far above the hero the ground its words need starts to come in, as a share of what lies
/// above it.
const LEAD: f32 = 0.4;
/// How little may be left of the picture for the small panes over it to go without that ground.
const SPENT: f32 = 0.25;

/// What a page lays behind itself.
#[derive(Clone, PartialEq)]
pub(crate) enum Scene {
    /// A square cover.
    Cover(String),
    /// An artist's picture, in the shape its provider draws it.
    Picture(String, Option<BannerShape>),
    /// The theme's accent, for a page with no picture.
    Accent,
    /// A cover softened over the whole window, with this share of the ground over it.
    Soft(Option<String>, f32),
}

impl Scene {
    fn url(&self) -> Option<&str> {
        match self {
            Self::Cover(url) | Self::Picture(url, _) => Some(url),
            Self::Accent | Self::Soft(..) => None,
        }
    }
}

#[derive(Clone, PartialEq)]
struct Set {
    scene: Scene,
    /// How far down the page its hero reaches, and where the hero starts.
    height: Pixels,
    hero: Pixels,
    scrolled: Pixels,
}

impl Set {
    /// How much of the picture the page has not scrolled away yet.
    fn left(&self) -> f32 {
        1. - self.scrolled / (self.height * GONE)
    }
}

/// The one backstage of the window.
#[derive(Default)]
pub(crate) struct Backstage {
    set: Option<Set>,
    /// How wide the panes on the left and on the right stand over the picture.
    panes: (Pixels, Pixels),
    /// The mean lightness of the picture, once it is known.
    lightness: Option<f32>,
    sampling: Option<Task<()>>,
}

struct Installed(Entity<Backstage>);

impl Global for Installed {}

impl Backstage {
    pub(crate) fn shared(cx: &mut App) -> Entity<Self> {
        if let Some(installed) = cx.try_global::<Installed>() {
            return installed.0.clone();
        }
        let stage = cx.new(|_| Self::default());
        cx.set_global(Installed(stage.clone()));
        stage
    }

    /// Shows `scene` behind the page that scrolls with `bar`, whose hero stands from `hero` to
    /// `height` below its top. A page calls it each time it is drawn.
    pub(crate) fn show(
        scene: Scene,
        bar: &Entity<Scrollbar>,
        height: Pixels,
        hero: Pixels,
        cx: &mut App,
    ) {
        let scrolled = {
            let bar = bar.read(cx);
            (bar.offset() - bar.presentation().y).clamp(Pixels::ZERO, height)
        };
        Self::shared(cx).update(cx, |stage, cx| {
            let set = Some(Set {
                scene,
                height,
                hero,
                scrolled,
            });
            if stage.set != set {
                stage.sample(set.as_ref().map(|set| &set.scene), cx);
                stage.set = set;
                stage.tell(cx);
                cx.notify();
            }
        });
    }

    /// Shows `cover` softened behind the whole window under `veil` of the ground, for a page that
    /// does not scroll.
    pub(crate) fn soften(cover: Option<String>, veil: f32, window: &Window, cx: &mut App) {
        let set = Set {
            scene: Scene::Soft(cover, veil),
            height: window.viewport_size().height,
            hero: Pixels::ZERO,
            scrolled: Pixels::ZERO,
        };
        Self::shared(cx).update(cx, |stage, cx| {
            if stage.set.as_ref() != Some(&set) {
                stage.set = Some(set);
                stage.tell(cx);
                cx.notify();
            }
        });
    }

    /// How much of the ground has to lie over the picture on show. Until the picture is known the
    /// panes are ready for one the words would drown in.
    fn thick(&self, cx: &App) -> f32 {
        let ground = cx.theme().ground().l;
        let feared = match ground < 0.5 {
            true => 1.,
            false => 0.,
        };
        veil(ground, self.lightness.unwrap_or(feared))
    }

    /// Tells the small panes that float over the picture, menus and the title bar's buttons, how
    /// thick they have to be there.
    fn tell(&self, cx: &mut App) {
        let shown = self
            .set
            .as_ref()
            .filter(|set| set.scene.url().is_some())
            .is_some_and(|set| set.left() > SPENT);
        let fill = match shown {
            true => self.thick(cx),
            false => 0.,
        };
        ui::set_needed(fill, cx);
    }

    /// Finds out how light the picture of `scene` is, unless it is the one on show.
    fn sample(&mut self, scene: Option<&Scene>, cx: &mut Context<Self>) {
        let url = scene.and_then(Scene::url);
        if url == self.set.as_ref().and_then(|set| set.scene.url()) {
            return;
        }
        self.lightness = None;
        self.sampling = url.map(|url| {
            let palette = ui::palette(url.to_owned(), cx);
            cx.spawn(async move |this, cx| {
                let lightness = palette.await.lightness;
                this.update(cx, |this, cx| {
                    this.lightness = Some(lightness);
                    this.tell(cx);
                    cx.notify();
                })
                .ok();
            })
        });
    }

    /// Says how wide the panes on either side of the page are.
    pub(crate) fn between(left: Pixels, right: Pixels, cx: &mut App) {
        Self::shared(cx).update(cx, |stage, cx| {
            if stage.panes != (left, right) {
                stage.panes = (left, right);
                cx.notify();
            }
        });
    }

    /// Takes the picture away, for a page that has none.
    pub(crate) fn clear(cx: &mut App) {
        Self::shared(cx).update(cx, |stage, cx| {
            if stage.set.take().is_some() {
                stage.tell(cx);
                cx.notify();
            }
        });
    }
}

/// How much of `ground` has to lie over a picture `lightness` light for the words a theme writes on
/// that ground to read there. None does while the picture is as light or as dark as the ground.
fn veil(ground: f32, lightness: f32) -> f32 {
    let (worst, limit) = match ground < 0.5 {
        true => ((lightness + SPREAD).min(1.), UNDER_LIGHT_WORDS),
        false => ((lightness - SPREAD).max(0.), UNDER_DARK_WORDS),
    };
    let short = match ground < 0.5 {
        true => worst - limit,
        false => limit - worst,
    };
    match short > 0. {
        true => (short / (ground - worst).abs()).min(THICKEST),
        false => 0.,
    }
}

/// That ground, `thick` behind a pane `wide` at one side of the window and fading out past it.
fn flank(ground: Hsla, thick: f32, wide: Pixels, left: bool) -> Div {
    let wide = wide.max(CORNER);
    let full = wide / (wide + EASE);
    let (side, angle) = match left {
        true => (div().left_0(), 90.),
        false => (div().right_0(), 270.),
    };
    side.absolute()
        .top_0()
        .bottom_0()
        .w(wide + EASE)
        .bg(linear_gradient(
            angle,
            linear_color_stop(ground.opacity(thick), full),
            linear_color_stop(ground.opacity(0.), 1.),
        ))
}

impl Render for Backstage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let base = div().w_full();
        let Some(set) = self.set.clone() else {
            return base;
        };
        let left = set.left();
        let Set {
            scene,
            height,
            hero,
            scrolled,
        } = set;
        if let Scene::Soft(cover, veil) = &scene {
            let size = window.viewport_size();
            return base
                .h(size.height)
                .relative()
                .child(
                    Artwork::new(cover.clone())
                        .size(size.width)
                        .wide(size.height)
                        .sampled_at(SOFTENED)
                        .corner_radius(Pixels::ZERO)
                        .soft(true)
                        .overlay()
                        .absolute()
                        .top_0()
                        .left_0(),
                )
                .child(div().absolute().inset_0().bg(theme.ground().opacity(*veil)));
        }
        let above = theme.metrics.title_bar;
        let (tall, hero) = (height + above, hero + above);
        if left <= 0. {
            return base;
        }
        let width = window.viewport_size().width;
        let ground = theme.ground();
        let thick = self.thick(cx);
        let (left_pane, right_pane) = self.panes;
        let art = |url: String, high: Pixels, lifted: f32| {
            Artwork::new(Some(url))
                .size(width)
                .wide(high)
                .sampled_at(DECODED)
                .corner_radius(Pixels::ZERO)
                .overlay()
                .absolute()
                .left_0()
                .top(-(high - tall).max(Pixels::ZERO) * lifted)
        };
        let picture = match scene {
            Scene::Soft(..) => return base,
            Scene::Accent => {
                return base.child(
                    Banner::accent(width, tall, hero).when(left < 1., |this| this.opacity(left)),
                );
            }
            Scene::Cover(url) => art(url, width.max(tall), ANCHOR),
            Scene::Picture(url, shape) => {
                let shape = shape.unwrap_or(BannerShape::USUAL);
                art(url, (width / shape.aspect()).max(tall), ANCHOR)
            }
        };
        base.h(tall)
            .top(-(scrolled * DEPTH))
            .relative()
            .overflow_hidden()
            .fade_edges(Pixels::ZERO, tall * (1. - MELT))
            .when(left < 1., |this| this.opacity(left))
            .child(picture)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .h(relative(1.))
                    .bg(ground.opacity(DIM)),
            )
            .when(thick > 0., |this| {
                let start = f32::from(hero * (1. - LEAD)) / f32::from(tall);
                this.child(div().absolute().inset_0().bg(linear_gradient(
                    180.,
                    linear_color_stop(ground.opacity(0.), start),
                    linear_color_stop(ground.opacity(thick), f32::from(hero) / f32::from(tall)),
                )))
                .child(flank(ground, thick, left_pane, true))
                .child(flank(ground, thick, right_pane, false))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_against_the_theme_is_veiled_until_words_read_on_it() {
        for (ground, lightness) in [(0.05, 0.9), (0.05, 0.5), (0.98, 0.1), (0.98, 0.5)] {
            let thick = veil(ground, lightness);
            let seen = lightness + (ground - lightness) * thick;

            assert!(thick > 0.);
            match ground < 0.5 {
                true => assert!(seen <= UNDER_LIGHT_WORDS),
                false => assert!(seen >= UNDER_DARK_WORDS),
            }
        }
    }

    #[test]
    fn a_picture_like_the_theme_stays_bare() {
        assert_eq!(veil(0.05, 0.), 0.);
        assert_eq!(veil(0.98, 1.), 0.);
    }
}
