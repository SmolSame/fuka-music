//! The chrome under liquid glass: panes that float over one ground, in place of a sheet that lies
//! between two sidebars.

use gpui::prelude::*;
use gpui::{AnyElement, App, Div, Pixels, div, px};
use ui::{ActiveTheme as _, Glass as _, Liquid};

/// How far a floating sidebar keeps from the window's edges and from the page.
pub(crate) const PANE_GAP: Pixels = px(8.);
/// How far it keeps from the title bar, whose own buttons float.
const PANE_TOP: Pixels = px(4.);
/// How much further down what stands on it starts, clear of its round corners.
const PANE_LEAD: Pixels = px(6.);
/// How round its corners are, over the theme's radius, and at most.
const PANE_ROUNDING: f32 = 2.;
const PANE_ROUNDEST: Pixels = px(26.);

/// Whether the chrome floats as panes of liquid glass. It does wherever something with colours in
/// it lies behind the whole window. Over the desktop the sidebars and the page keep to grounds of
/// their own.
pub(crate) fn floats(cx: &App) -> bool {
    ui::liquid(cx) && ui::Backed::get(cx)
}

/// A sidebar's pane, inset into the room the sidebar has, and the padding that keeps what stands
/// on it off its edges. An `overlaid` one lies over the page's words, so it is thicker.
pub(crate) trait Floating: Styled + ParentElement + Sized {
    fn floating(self, overlaid: bool, cx: &App) -> Self {
        let radius = (cx.theme().radius * PANE_ROUNDING).min(PANE_ROUNDEST);
        let pane = div()
            .absolute()
            .top(PANE_TOP)
            .left(PANE_GAP)
            .right(PANE_GAP)
            .bottom(PANE_GAP)
            .rounded(radius);
        let pane = match overlaid {
            true => pane.popover_surface(cx),
            false => pane.bar_surface(cx),
        };
        self.pt(PANE_TOP + PANE_LEAD)
            .px(PANE_GAP)
            .pb(PANE_GAP)
            .child(pane.child(Liquid::new(radius)))
    }
}

impl<E: Styled + ParentElement> Floating for E {}

/// A row of controls in the title bar as one capsule of glass, while the chrome floats.
pub(crate) fn capsule(row: Div, cx: &App) -> Div {
    match floats(cx) {
        true => {
            let round = cx.theme().metrics.control_bar;
            row.relative()
                .rounded(round)
                .capsule_surface(cx)
                .edge_lit(round, cx)
        }
        false => row,
    }
}

/// Lays `child` where the page's picture lies, across the whole window from its top.
pub(crate) fn ground(child: AnyElement) -> Div {
    div().absolute().top_0().left_0().right_0().child(child)
}
