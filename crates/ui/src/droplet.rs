//! A drop of glass under the chosen one of a row or a column, which runs over to the next one that
//! is chosen. Its leading edge gets there first, so it stretches on the way as water does.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, Corners, ElementId, Pixels, SpringConfig, Window, canvas, fill, point,
    px, size,
};

use crate::glass::{drop_fill, drop_shadow};
use crate::liquid;
use crate::motion::{Sprung, spring};

/// How the edge ahead runs to the new place, and the one behind.
const AHEAD: SpringConfig = spring(0.3, 0.14);
const BEHIND: SpringConfig = spring(0.42, 0.1);
/// How near its place, in pixels, an edge counts as there.
const REST: f32 = 0.3;

/// Where the drop stands, in the row's own pixels: its left, top, right and bottom edges.
#[derive(Default)]
struct Trail {
    edges: Option<[Sprung; 4]>,
    /// Where the chosen one was laid out this frame, in the window's pixels.
    chosen: Option<Bounds<Pixels>>,
    /// Where it was last frame, in the row's.
    last: Option<[f32; 4]>,
}

/// The drop of one row. Its `layer` goes first in the row, which must be positioned, and its `mark`
/// into the chosen one, which must be as well.
#[derive(Clone)]
pub struct Droplet(Rc<RefCell<Trail>>);

impl Default for Droplet {
    fn default() -> Self {
        Self(Rc::new(RefCell::default()))
    }
}

impl Droplet {
    /// The drop of the row `id`, or none while liquid glass is off.
    pub fn of(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Option<Self> {
        if !liquid(cx) {
            return None;
        }
        let state = window.use_keyed_state((id.into(), "droplet"), cx, |_, _| Self::default());
        Some(state.read(cx).clone())
    }

    /// What says where the chosen one is. It draws nothing.
    pub fn mark(&self) -> AnyElement {
        let trail = self.0.clone();
        canvas(
            move |bounds, _, _| trail.borrow_mut().chosen = Some(bounds),
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element()
    }

    /// The drop itself, rounded by `radius` or by half its height where that is less.
    pub fn layer(&self, radius: Pixels) -> AnyElement {
        let (before, trail) = (self.0.clone(), self.0.clone());
        canvas(
            move |_, _, _| before.borrow_mut().chosen = None,
            move |row, _, window, cx| {
                let Some(bounds) = trail.borrow_mut().step(row, window, cx) else {
                    return;
                };
                let radius = radius
                    .min(bounds.size.height / 2.)
                    .min(bounds.size.width / 2.);
                window.paint_drop_shadows(bounds, Corners::all(radius), 0., &[drop_shadow()]);
                window.paint_quad(fill(bounds, drop_fill(cx)).corner_radii(radius));
                liquid::paint(bounds, radius, window, cx);
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element()
    }
}

impl Trail {
    /// Where the drop is drawn this frame, on its way to the chosen one in `row`.
    fn step(&mut self, row: Bounds<Pixels>, window: &Window, cx: &App) -> Option<Bounds<Pixels>> {
        let Some(chosen) = self.chosen else {
            self.edges = None;
            self.last = None;
            return None;
        };
        let target = [
            chosen.left() - row.left(),
            chosen.top() - row.top(),
            chosen.right() - row.left(),
            chosen.bottom() - row.top(),
        ]
        .map(f32::from);
        let last = self.last.replace(target);
        let edges = self.edges.get_or_insert_with(|| target.map(Sprung::at));
        // a row laid out anew, wider or with others before the chosen one, takes the drop along
        if last.is_some_and(|last| resized(last, target)) {
            for (edge, to) in edges.iter_mut().zip(target) {
                edge.jump(to);
            }
        }
        let at = edges.each_ref().map(Sprung::position);
        let ahead = leading(at, target);
        let mut placed = [0.; 4];
        for (index, edge) in edges.iter_mut().enumerate() {
            let config = match ahead[index] {
                true => AHEAD,
                false => BEHIND,
            };
            placed[index] = edge.follow(target[index], config, REST, window, cx);
        }
        let [left, top, right, bottom] = placed.map(px);
        Some(Bounds::new(
            row.origin + point(left, top),
            size((right - left).max(px(1.)), (bottom - top).max(px(1.))),
        ))
    }
}

/// Whether the chosen one kept its place but changed its size, which no choice does.
fn resized(last: [f32; 4], now: [f32; 4]) -> bool {
    let still = |a: usize| (last[a] - now[a]).abs() < REST;
    last != now && ((still(0) && still(1)) || (still(2) && still(3)))
}

/// Which of the edges lead the way from `at` to `target`.
fn leading(at: [f32; 4], target: [f32; 4]) -> [bool; 4] {
    let along = target[0] + target[2] - at[0] - at[2];
    let down = target[1] + target[3] - at[1] - at[3];
    [along < 0., down < 0., along >= 0., down >= 0.]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edge_ahead_leads() {
        let at = [0., 0., 40., 20.];
        assert_eq!(
            leading(at, [60., 0., 100., 20.]),
            [false, false, true, true]
        );
        assert_eq!(
            leading(at, [0., -50., 40., -30.]),
            [false, true, true, false]
        );
    }

    #[test]
    fn a_wider_choice_is_not_another_one() {
        assert!(resized([0., 0., 40., 20.], [0., 0., 50., 20.]));
        assert!(!resized([0., 0., 40., 20.], [44., 0., 90., 20.]));
        assert!(!resized([0., 0., 40., 20.], [0., 0., 40., 20.]));
    }
}
