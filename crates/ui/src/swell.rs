//! Liquid glass under a finger: a pane that swells while it is held and springs back once let go.

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Div, ElementId, Entity, Hsla, MouseButton, Pixels, SpringConfig, Window, div,
    px,
};

use crate::glass::{Glass as _, puck};
use crate::motion::{Springs, Sprung, spring};

/// How a pane swells, and how it springs back past its size and settles.
const SWELL: SpringConfig = Springs::PRESS;
const EBB: SpringConfig = spring(0.38, 0.42);
/// How near its size a pane counts as settled.
const REST: f32 = 0.004;
/// How far a quick tap carries the pane before it springs back, so a tap is seen too.
const LANDED: f32 = 0.75;
/// How large a held knob grows, and how much of its solid colour is left then.
const KNOB: f32 = 1.55;
const KNOB_LEFT: f32 = 0.1;
/// How far the pane of a held button reaches past it, over its height.
const BODY: f32 = 0.08;

struct State {
    down: bool,
    landing: bool,
    level: Sprung,
}

/// How far a control has swollen under the finger that holds it.
pub(crate) struct Swell {
    state: Entity<State>,
    /// 0 at rest and 1 while held. It runs a little below 0 as the control springs back.
    pub(crate) level: f32,
}

impl Swell {
    /// The swell of the control `id`, stepped to this frame.
    pub(crate) fn of(id: &ElementId, window: &mut Window, cx: &mut App) -> Self {
        let state = window.use_keyed_state((id.clone(), "swell"), cx, |_, _| State {
            down: false,
            landing: false,
            level: Sprung::at(0.),
        });
        let level = state.update(cx, |state, cx| {
            let (target, config) = match state.down || state.landing {
                true => (1., SWELL),
                false => (0., EBB),
            };
            let level = state.level.follow(target, config, REST, window, cx);
            if state.landing && level >= LANDED {
                state.landing = false;
                // it may have come to rest there, where nothing asks for the frame that starts it
                // back
                if !state.down {
                    window.request_animation_frame();
                }
            }
            level
        });
        Self { state, level }
    }

    /// Has a press on `element` swell the control and a release let it go, wherever that lands.
    pub(crate) fn held_by<E: InteractiveElement>(self, element: E) -> E {
        let release = |state: &Entity<State>, cx: &mut App| {
            if state.read(cx).down {
                state.update(cx, |state, cx| {
                    state.down = false;
                    cx.notify();
                });
            }
        };
        let (down, up, out) = (self.state.clone(), self.state.clone(), self.state);
        element
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                down.update(cx, |state, cx| {
                    state.down = true;
                    state.landing = true;
                    cx.notify();
                });
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| release(&up, cx))
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| release(&out, cx))
    }
}

/// The knob of a slider or a switch, `side` across: solid at rest in `color`, clear glass that
/// swells over what it rides on while it is held.
pub(crate) fn knob(side: Pixels, color: Hsla, level: f32, cx: &App) -> Div {
    let held = level.clamp(0., 1.);
    let grown = side * ((KNOB - 1.) * level / 2.);
    let rounding = side / 2. + grown;
    let left = 1. - (1. - KNOB_LEFT) * held;
    div().relative().size(side).child(
        pane(-grown, rounding)
            .when(held > 0., |this| this.lens(cx))
            .bg(color.opacity(left))
            .when(held > 0., |this| this.edge_lit(rounding, cx)),
    )
}

/// What a glass control is laid on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ground {
    /// The page itself, which the control blurs and bends.
    Page,
    /// A pane of glass, which already did. A second blur over the first would show nothing more.
    Glass,
}

/// The glass of a control `height` tall that fills its positioned parent, swollen by `level`. One
/// with a colour of its own is `solid` and only takes the light.
pub(crate) fn glass_body(
    ground: Ground,
    solid: Option<Hsla>,
    rounding: Pixels,
    height: Pixels,
    level: f32,
    cx: &App,
) -> AnyElement {
    let grown = height * BODY * level;
    let rounding = rounding + grown;
    let body = pane(-grown, rounding);
    match (solid, ground) {
        (Some(color), _) => body.bg(color),
        (None, Ground::Page) => body.bar_surface(cx).glass_shadow(),
        (None, Ground::Glass) => body.bg(puck(cx)),
    }
    .edge_lit(rounding, cx)
    .into_any_element()
}

fn pane(inset: Pixels, rounding: Pixels) -> Div {
    div()
        .absolute()
        .top(inset)
        .left(inset)
        .right(inset)
        .bottom(inset)
        .rounded(rounding.max(px(0.)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_springs_back_past_its_size() {
        let mut state = gpui::SpringState {
            position: 1.,
            velocity: 0.,
        };
        let mut least = 1_f32;
        for _ in 0..240 {
            state = EBB.step(state, 0., 1. / 120.);
            least = least.min(state.position);
        }
        assert!(least < 0. && least > -0.4, "{least}");
        assert!(state.position.abs() < REST);
    }
}
