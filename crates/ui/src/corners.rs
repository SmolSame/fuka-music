use gpui::prelude::*;
use gpui::{App, Hsla, PathBuilder, Pixels, Window, canvas, point};

use crate::theme::ActiveTheme as _;

/// Gives a drawing that fills a rounded place its round corners.
pub trait Cornered: Styled + ParentElement + Sized {
    /// Cuts off what lies outside `radius`. On a page with a solid ground the corners are painted
    /// over, which is the cheaper of the two. On one that shows what is behind the window there is
    /// no colour to paint them in, so there the whole is drawn aside and cut. Comes after every
    /// other child.
    fn cut_round(self, radius: Pixels, cx: &App) -> Self {
        let theme = cx.theme();
        match theme.transparent {
            true => self.overflow_hidden().rounded(radius).clip_corners(),
            false => self
                .overflow_hidden()
                .child(CornerCover::new(radius, theme.background)),
        }
    }
}

impl<E: Styled + ParentElement> Cornered for E {}

/// Covers the corners of its place outside a `radius` in `ground`, the colour of what is around
/// it. GPUI cuts what it draws along straight lines only, so a drawing that fills a rounded place
/// is given its round corners by this laid over it.
#[derive(IntoElement)]
struct CornerCover {
    radius: Pixels,
    ground: Hsla,
}

impl CornerCover {
    fn new(radius: Pixels, ground: Hsla) -> Self {
        Self { radius, ground }
    }
}

impl RenderOnce for CornerCover {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { radius, ground } = self;
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                if radius <= Pixels::ZERO {
                    return;
                }
                let corners = [
                    (bounds.origin, 1., 1.),
                    (bounds.top_right(), -1., 1.),
                    (bounds.bottom_left(), 1., -1.),
                    (bounds.bottom_right(), -1., -1.),
                ];
                for (corner, along, down) in corners {
                    let across = corner + point(radius * along, Pixels::ZERO);
                    let below = corner + point(Pixels::ZERO, radius * down);
                    let mut path = PathBuilder::fill();
                    path.move_to(corner);
                    path.line_to(across);
                    // the share of a quarter circle's side its curve's handles stand at
                    let handle = radius * (1. - 0.552_285);
                    path.cubic_bezier_to(
                        below,
                        corner + point(handle * along, Pixels::ZERO),
                        corner + point(Pixels::ZERO, handle * down),
                    );
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, ground);
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }
}
