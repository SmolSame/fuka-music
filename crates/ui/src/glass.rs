use gpui::prelude::*;
use gpui::{App, BoxShadow, ElementId, Global, Hsla, Pixels, Point, black, div, point, px, white};

use crate::glass_look::{BENDS, GlassLook};
use crate::liquid::{Liquid, LiquidGlow, liquid};
use crate::motion::{Fading as _, Sprouting as _};
use crate::theme::ActiveTheme as _;
use crate::wallpaper::Backed;

/// How much of the popover colour a glass control keeps over what it blurs.
pub const GLASS_FILL: f32 = 0.2;
/// How hard a glass control blurs what is behind it.
pub const GLASS_BLUR: Pixels = px(8.);
/// Raised surfaces retain contrast even over bright artwork, while a faint backdrop remains visible.
const POPOVER_FILL: f32 = 0.82;
/// How far a frosted bar mixes what passes under it towards the popover colour, how far it
/// blurs it and how much it saturates it first. The fill and the blur are thicker than a
/// menu's, since a bar sits over the page for good and its text has to read over whatever
/// scrolls by. The saturation lets the colours under the fill come through as a glow, so the
/// bar still reads as glass.
pub const BAR_FILL: f32 = 0.7;
const BAR_BLUR: Pixels = px(18.);
const BAR_SATURATION: f32 = 1.8;
/// The same for liquid glass, whose thin film lets through nearly all of what a thick one holds.
const LIQUID_SATURATION: f32 = 1.2;

/// What the renderer in `patched/` reads a bend in. The saturation of a backdrop is a small number,
/// so the bend rides in its tens, counted in quarters of the blur, with a hundred of them on top for
/// an edge that splits light into colours. A renderer that does not know of it must not be asked.
const BEND_UNIT: f32 = 10.;
const BEND_STEPS: f32 = 4.;
const BEND_RAINBOW: f32 = 100.;

/// `saturation` with the bent edge of liquid glass over a blur `blur` wide, where the renderer
/// draws one.
fn bent(saturation: f32, blur: Pixels, look: &GlassLook) -> f32 {
    let steps = (look.bend_width() / blur * BEND_STEPS)
        .round()
        .min(BEND_RAINBOW - 1.);
    match BENDS && steps > 0. {
        true => {
            let split = match look.rainbow {
                true => BEND_RAINBOW,
                false => 0.,
            };
            saturation + (steps + split) * BEND_UNIT
        }
        false => saturation,
    }
}

/// How much of its own colour a small pane needs for the words on it to read over the picture that
/// lies behind the page, from 0 where none does or the picture is as dark or as light as the theme.
struct Needed(f32);

impl Global for Needed {}

/// Says how much colour a pane needs over the picture behind the page. See [`Glass::capsule_surface`].
pub fn set_needed(fill: f32, cx: &mut App) {
    if (needed(cx) - fill).abs() < 0.01 {
        return;
    }
    cx.set_global(Needed(fill));
    // the panes are all over the window and none of them watches the page
    cx.defer(App::refresh_windows);
}

fn needed(cx: &App) -> f32 {
    cx.try_global::<Needed>().map_or(0., |needed| needed.0)
}

/// How much white a small pane of glass is made of where it stands on another one.
const PUCK_ON_DARK: f32 = 0.16;
const PUCK_ON_LIGHT: f32 = 0.62;
/// The same for the drop that marks the chosen one of a row, which has to stand out from the rest.
const DROP_ON_DARK: f32 = 0.2;
const DROP_ON_LIGHT: f32 = 0.86;
/// How hard a held knob blurs what it rides over. It is a lens more than it is frosted.
const LENS_BLUR: Pixels = px(1.);
/// The shadow a pane throws on the page.
const SHADOW: f32 = 0.2;
const DROP_SHADOW: f32 = 0.16;
const SHADOW_BLUR: Pixels = px(18.);
const SHADOW_DROP: Pixels = px(6.);
const SHADOW_SPREAD: Pixels = px(-4.);

/// The fill of a small pane that stands on another pane of glass.
pub(crate) fn puck(cx: &App) -> Hsla {
    white().opacity(match cx.theme().background.l < 0.5 {
        true => PUCK_ON_DARK,
        false => PUCK_ON_LIGHT,
    })
}

/// The fill of the drop that marks the chosen one of a row.
pub(crate) fn drop_fill(cx: &App) -> Hsla {
    white().opacity(match cx.theme().background.l < 0.5 {
        true => DROP_ON_DARK,
        false => DROP_ON_LIGHT,
    })
}

/// The shadow under a small pane that stands on another one.
pub(crate) fn drop_shadow() -> BoxShadow {
    BoxShadow {
        color: black().opacity(DROP_SHADOW),
        offset: point(px(0.), px(1.)),
        blur_radius: px(4.),
        spread_radius: px(0.),
        inset: false,
    }
}

/// Whether a surface that only frosts for the look of it should frost at all. A backdrop blur
/// is the priciest thing the renderer does per frame, so the setting turns those off and each
/// one falls back to a flat fill. The settings header and the fullscreen chrome frost whatever
/// it answers: their haze is what keeps text readable over the content passing under it.
pub fn blurring(cx: &App) -> bool {
    cx.theme().blur
}

/// The fill shared by context menus and raised translucent panels. With blur disabled it
/// becomes opaque, since there is no wash behind the text to preserve its contrast.
pub fn popover_fill(cx: &App) -> Hsla {
    let theme = cx.theme();
    match blurring(cx) {
        true if liquid(cx) => theme
            .glass
            .tinted(theme.popover, LiquidGlow::get(cx), true)
            .opacity(theme.glass.popover_fill().max(needed(cx))),
        true => theme.popover.opacity(POPOVER_FILL),
        false => theme.popover,
    }
}

/// The fill of a surface that holds more words than a menu, solid but for liquid glass.
pub(crate) fn panel_fill(cx: &App) -> Hsla {
    let theme = cx.theme();
    match liquid(cx) {
        true => theme
            .glass
            .tinted(theme.popover, LiquidGlow::get(cx), true)
            .opacity(theme.glass.panel_fill().max(needed(cx))),
        false => theme.popover,
    }
}

/// The frosted looks of a surface over what it floats on.
pub trait Glass: Styled + Sized {
    /// Styles the element as frosted glass: a faint popover fill over a hard blur of whatever
    /// it floats on. Over a flat colour the blur shows nothing, so the fill is all that
    /// separates the control from the page there. A site the blur setting reaches asks
    /// `blurring` before calling this, since the thin fill needs the wash to read.
    fn glass(self, cx: &App) -> Self {
        let theme = cx.theme();
        self.bg(theme.popover.opacity(GLASS_FILL))
            .backdrop_blur(GLASS_BLUR)
    }

    /// Gives a raised panel the same fill, foreground and backdrop blur as a context menu.
    fn popover_surface(self, cx: &App) -> Self {
        let element = self
            .bg(popover_fill(cx))
            .text_color(cx.theme().popover_foreground);
        match blurring(cx) {
            true => element.liquid_blur(panel_blur(cx), cx),
            false => element,
        }
    }

    /// Gives a dialog, a notice or a tooltip its fill: the solid popover colour, or liquid glass
    /// while that look is on.
    fn panel_surface(self, cx: &App) -> Self {
        let element = self.bg(panel_fill(cx));
        match liquid(cx) {
            true => element.liquid_blur(panel_blur(cx), cx),
            false => element,
        }
    }

    /// Blurs what is behind the element by `blur`, with the bent edge of liquid glass while that
    /// look is on.
    fn liquid_blur(self, blur: Pixels, cx: &App) -> Self {
        let element = self.backdrop_blur(blur);
        match liquid(cx) {
            true => element.backdrop_saturate(bent(1., blur, &cx.theme().glass)),
            false => element,
        }
    }

    /// Styles chrome that stays over scrolling content, the player bar and a table's head: a
    /// wide, saturated blur mixed most of the way to the popover colour at the window's own
    /// opacity. On a see-through window the bar then hides most of what scrolls under it, and
    /// over the page's own ground lets the desktop through as much as the page does. Artwork
    /// under it hides the desktop itself, and the bar keeps a little of that density there, as
    /// glass would. A window with an image behind it is opaque, so there the bar lets the image
    /// under it through by the share the desktop would have had. That lets more of the page
    /// under the bar through as well, and the saturation tuned for the thick fill is eased by
    /// as much, or covers passing under the bar would glow twice as hard. The caller asks
    /// `blurring` first, since without the blur the text would sit on the bare page.
    fn bar_surface(self, cx: &App) -> Self {
        self.bar_surface_of(0., cx)
    }

    /// The same for a small pane over the picture behind the page, as thick as its words need.
    fn capsule_surface(self, cx: &App) -> Self {
        self.bar_surface_of(needed(cx), cx)
    }

    /// Those two, with at least `least` of the pane's own colour while it is liquid glass.
    fn bar_surface_of(self, least: f32, cx: &App) -> Self {
        let theme = cx.theme();
        let look = theme.glass;
        let (blur, solid, film) = match liquid(cx) {
            true => (
                look.bar_blur(),
                look.bar_fill(),
                look.tinted(theme.popover, LiquidGlow::get(cx), false),
            ),
            false => (BAR_BLUR, BAR_FILL, theme.popover),
        };
        let lively = match liquid(cx) {
            true => LIQUID_SATURATION,
            false => BAR_SATURATION,
        };
        let (tint, fill, saturation) = match Backed::get(cx) {
            // liquid glass says itself how clear it is, whatever the window lets through
            true if liquid(cx) => (film, look.floating_fill().max(least), lively),
            true => {
                let fill = solid * theme.opacity;
                let kept = (1. - solid) / (1. - fill);
                (film, fill, 1. + (lively - 1.) * kept)
            }
            false => (film.opacity(theme.opacity), solid, lively),
        };
        let saturation = match liquid(cx) {
            true => bent(saturation, blur, &look),
            false => saturation,
        };
        self.backdrop_blur(blur)
            .backdrop_saturate(saturation)
            .backdrop_tint(tint, fill)
    }

    /// Styles chrome pinned over a page's scrolling content, a table's head or a page's compact
    /// header. An opaque window takes a context menu's material, and a see-through one the
    /// player bar's, since the menu's would read solid there. The caller asks `blurring` first.
    /// Chrome that fades in fades its opacity rather than the blur's width: the renderer steps
    /// between blur passes as a width grows, while the opacity mixes one blurred copy in evenly.
    fn pinned_glass(self, cx: &App) -> Self {
        match cx.theme().transparent {
            true => self.bar_surface(cx),
            false => self.popover_surface(cx),
        }
    }

    /// Bends what is behind the element and hardly blurs it.
    fn lens(self, cx: &App) -> Self {
        self.liquid_blur(LENS_BLUR, cx)
    }

    /// The shadow under a pane of liquid glass that floats over the page.
    fn glass_shadow(self) -> Self {
        self.shadow(vec![BoxShadow {
            color: black().opacity(SHADOW),
            offset: point(px(0.), SHADOW_DROP),
            blur_radius: SHADOW_BLUR,
            spread_radius: SHADOW_SPREAD,
            inset: false,
        }])
    }

    /// Blurs what is behind the element by the glass width and nothing more, for a hover fill
    /// that is already translucent. Only hovers that float over real content go through it. On
    /// flat paint the blur shows nothing, so those stay plain fills. The caller asks `blurring`
    /// first, since this one has no theme to read.
    fn frost(self) -> Self {
        self.backdrop_blur(GLASS_BLUR)
    }

    /// Lays a glass blur rounded by `radius` under the element's later children, fading in as
    /// `id` the way an entrance does. A surface whose entrance is a paint filter frosts this way,
    /// since the renderer drops a backdrop inside a filtered layer. The element must be relative.
    fn frost_under(self, radius: Pixels, id: impl Into<ElementId>, cx: &App) -> Self
    where
        Self: ParentElement,
    {
        self.child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .liquid_blur(panel_blur(cx), cx)
                .fading(id),
        )
    }

    /// The same for a panel that springs out of `root`, a point of it in fractions of its size.
    fn frost_sprouting(
        self,
        radius: Pixels,
        root: Point<f32>,
        id: impl Into<ElementId>,
        cx: &App,
    ) -> Self
    where
        Self: ParentElement,
    {
        self.child(
            div()
                .absolute()
                .liquid_blur(panel_blur(cx), cx)
                .sprouting_bounds(id, root, radius),
        )
    }

    /// Lays the light of liquid glass over the element's fill and under its later children, while
    /// the look is on. The element is rounded by `radius` and must be relative.
    fn lit(self, radius: Pixels, cx: &App) -> Self
    where
        Self: ParentElement,
    {
        match liquid(cx) {
            true => self.child(Liquid::new(radius)),
            false => self,
        }
    }

    /// The same light standing still, for the small panes a page has many of.
    fn edge_lit(self, radius: Pixels, cx: &App) -> Self
    where
        Self: ParentElement,
    {
        match liquid(cx) {
            true => self.child(Liquid::still(radius)),
            false => self,
        }
    }
}

impl<T: Styled> Glass for T {}

/// How hard a menu or a raised panel blurs what is behind it.
fn panel_blur(cx: &App) -> Pixels {
    match liquid(cx) {
        true => cx.theme().glass.panel_blur(),
        false => GLASS_BLUR,
    }
}
