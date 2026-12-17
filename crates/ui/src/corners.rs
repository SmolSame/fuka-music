use gpui::prelude::*;
use gpui::{App, Hsla, PathBuilder, Pixels, Window, canvas, point};

/// Covers the corners of its place outside a `radius` in `ground`, the colour of what is around
/// it. GPUI cuts what it draws along straight lines only, so a drawing that fills a rounded place
/// is given its round corners by this laid over it.
#[derive(IntoElement)]
pub struct CornerCover {
    radius: Pixels,
    ground: Hsla,
}

impl CornerCover {
    pub fn new(radius: Pixels, ground: Hsla) -> Self {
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
