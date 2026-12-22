//! The light on liquid glass: a rim that catches it, a sheen that follows the pointer and the
//! colour of the cover that is playing. It is laid over a surface that already blurs what is
//! behind it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    App, Bounds, DispatchPhase, Global, Hsla, MouseMoveEvent, Pixels, Point, ShaderInstance,
    Window, canvas, px,
};

use crate::motion::animates;
use crate::shader::Effect;
use crate::theme::ActiveTheme as _;

/// How far outside a pane the pointer still lights it.
const REACH: f32 = 140.;
/// How strong the light is on a dark theme, and on a light one, whose panes are bright already.
const LIGHT_ON_DARK: f32 = 1.;
const LIGHT_ON_LIGHT: f32 = 0.9;
/// How strong the light is at its brightest, over a rim that is lit all the way.
const RIM: f32 = 1.5;
/// How dark the far edge is drawn on either.
const SHADE_ON_DARK: f32 = 0.22;
const SHADE_ON_LIGHT: f32 = 0.12;

static LIQUID: Effect = Effect::new("sonora-liquid", include_str!("../shaders/liquid.wgsl"));

/// Whether surfaces are drawn as liquid glass. It is a look of the blur, so it goes with it.
pub fn liquid(cx: &App) -> bool {
    cx.theme().liquid && cx.theme().blur
}

/// The colour that glows through liquid glass, the playing cover's.
#[derive(Default)]
pub struct LiquidGlow(Option<Hsla>);

impl Global for LiquidGlow {}

impl LiquidGlow {
    pub fn set(color: Option<Hsla>, cx: &mut App) {
        cx.set_global(Self(color));
    }

    pub(crate) fn get(cx: &App) -> Option<Hsla> {
        cx.try_global::<Self>().and_then(|glow| glow.0)
    }
}

/// The light over one pane. It fills its positioned parent and goes between the pane's fill and
/// what stands on it.
#[derive(IntoElement)]
pub struct Liquid {
    radius: Pixels,
    edged: bool,
    /// Whether the light follows the pointer.
    follows: bool,
}

impl Liquid {
    /// The light on a pane rounded by `radius`, or by half its height where that is less.
    pub fn new(radius: Pixels) -> Self {
        Self {
            radius,
            edged: true,
            follows: true,
        }
    }

    /// The light on a small pane, a button or a row of tabs. It stands still, since a page has
    /// many of them and each would draw the page again as the pointer moves.
    pub fn still(radius: Pixels) -> Self {
        Self {
            follows: false,
            ..Self::new(radius)
        }
    }

    /// The light on a stretch of chrome that runs to the window's edges and has none of its own.
    pub fn flat() -> Self {
        Self {
            radius: Pixels::ZERO,
            edged: false,
            follows: true,
        }
    }
}

impl RenderOnce for Liquid {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self {
            radius,
            edged,
            follows,
        } = self;
        canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                let follows = follows && animates(cx);
                let pointer = window.mouse_position();
                let near = match follows {
                    true => nearness(bounds, pointer),
                    false => 0.,
                };
                draw(bounds, radius, near, edged, window, cx);
                if follows {
                    follow(bounds, near > 0., window);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

/// The light on a small pane at `bounds`, standing still, for an element that paints itself.
pub(crate) fn paint(bounds: Bounds<Pixels>, radius: Pixels, window: &mut Window, cx: &App) {
    draw(bounds, radius, 0., true, window, cx);
}

/// Paints the light over `bounds`, with the pointer as `near` as `nearness` says.
fn draw(
    bounds: Bounds<Pixels>,
    radius: Pixels,
    near: f32,
    edged: bool,
    window: &mut Window,
    cx: &App,
) {
    let (light, shade) = match cx.theme().background.l < 0.5 {
        true => (LIGHT_ON_DARK, SHADE_ON_DARK),
        false => (LIGHT_ON_LIGHT, SHADE_ON_LIGHT),
    };
    let look = cx.theme().glass;
    let glow = look
        .color(LiquidGlow::get(cx))
        .unwrap_or(gpui::transparent_black());
    let at = window.mouse_position() - bounds.origin;
    let instance = ShaderInstance::at(0.)
        .params(
            0,
            &[
                f32::from(at.x),
                f32::from(at.y),
                near,
                light * look.rim * RIM,
            ],
        )
        .params(
            4,
            &[
                shade,
                f32::from(u8::from(edged)),
                f32::from(u8::from(look.rainbow)),
            ],
        )
        .color(0, glow);
    let radius = radius.min(bounds.size.height / 2.);
    LIQUID.paint_rounded(bounds, radius, instance, window);
}

/// Draws the view this is painted in again as the pointer moves over the pane or leaves it, and
/// leaves it alone while the pointer is elsewhere.
fn follow(bounds: Bounds<Pixels>, lit: bool, window: &mut Window) {
    let view = window.current_view();
    let lit = Rc::new(Cell::new(lit));
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let near = nearness(bounds, event.position) > 0.;
        if near || lit.replace(near) {
            cx.notify(view);
        }
    });
}

/// How near `pointer` is to `bounds`, from 0 out of reach to 1 over them.
fn nearness(bounds: Bounds<Pixels>, pointer: Point<Pixels>) -> f32 {
    let gap =
        |low: Pixels, high: Pixels, at: Pixels| f32::from((low - at).max(at - high).max(px(0.)));
    let x = gap(bounds.left(), bounds.right(), pointer.x);
    let y = gap(bounds.top(), bounds.bottom(), pointer.y);
    (1. - x.hypot(y) / REACH).max(0.)
}

#[cfg(test)]
mod tests {
    use gpui::{point, size};

    use super::*;

    #[test]
    fn the_light_fades_with_the_pointers_distance() {
        let pane = Bounds::new(point(px(100.), px(100.)), size(px(200.), px(50.)));
        let at = |x: f32, y: f32| nearness(pane, point(px(x), px(y)));

        assert_eq!(at(150., 120.), 1.);
        assert!((at(150., 150. + REACH / 2.) - 0.5).abs() < 1e-5);
        assert_eq!(at(100. - REACH, 120.), 0.);
        assert_eq!(at(900., 900.), 0.);
    }
}
