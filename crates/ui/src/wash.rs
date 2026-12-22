//! A cover melted into plain colour, to lay behind the whole window under liquid glass. It is a
//! picture of a few kilobytes stretched over the window, so it costs next to no memory and,
//! standing still, no work at all.

use std::sync::Arc;

use gpui::prelude::*;
use gpui::{App, RenderImage, SharedString, Task};
use image::{Frame, Rgb32FImage, RgbaImage, imageops};

use crate::artwork::sample;

/// The side the cover is decoded at and melted.
const EDGE: u32 = 64;
/// How far the colours run into each other, in pixels of that side. Under four the stretched
/// pixels would show as squares.
const MELT: f32 = 7.;
/// How much of its distance from grey a colour keeps. A blur averages the colours of a cover
/// towards grey, and most of what is left has to survive the band below.
const VIVID: f32 = 0.9;
/// The band the lightness is squeezed into for a dark theme and a light one, so the words over
/// it read whatever the cover is.
const ON_DARK: (f32, f32) = (0.10, 0.46);
const ON_LIGHT: (f32, f32) = (0.70, 0.94);

/// Melts the cover at `url` for a theme that is `dark` or not. `None` when it does not load.
pub fn wash(
    url: impl Into<SharedString>,
    dark: bool,
    cx: &mut App,
) -> Task<Option<Arc<RenderImage>>> {
    let load = sample(url.into(), EDGE, cx);
    cx.background_spawn(async move {
        let cover = load.await?;
        let size = cover.size(0);
        let pixels = RgbaImage::from_raw(
            u32::try_from(size.width.0).ok()?,
            u32::try_from(size.height.0).ok()?,
            cover.as_bytes(0)?.to_vec(),
        )?;
        Some(Arc::new(RenderImage::new(vec![Frame::new(melted(
            &pixels, dark,
        ))])))
    })
}

/// `cover` melted and toned for the theme. It is reckoned in fractions to the end, since a pale
/// cover has too little colour in it to survive being rounded to bytes before it is made livelier.
fn melted(cover: &RgbaImage, dark: bool) -> RgbaImage {
    let small = imageops::resize(cover, EDGE, EDGE, imageops::FilterType::Triangle);
    let exact = Rgb32FImage::from_fn(EDGE, EDGE, |x, y| {
        let [first, second, third, _] = small.get_pixel(x, y).0;
        image::Rgb([first, second, third].map(|value| f32::from(value) / 255.))
    });
    let melted = imageops::blur(&exact, MELT);
    let (least, most) = match dark {
        true => ON_DARK,
        false => ON_LIGHT,
    };
    RgbaImage::from_fn(EDGE, EDGE, |x, y| {
        let color = melted.get_pixel(x, y).0;
        let grey = color.iter().sum::<f32>() / 3.;
        let light = least + (most - least) * grey;
        let [first, second, third] = color.map(|value| {
            let toned = light + (value - grey) * VIVID;
            (toned.clamp(0., 1.) * 255.).round() as u8
        });
        image::Rgba([first, second, third, 255])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba as Pixel;

    #[test]
    fn a_cover_stays_in_the_band_words_read_over() {
        let mut cover = RgbaImage::from_pixel(40, 40, Pixel([255, 255, 255, 255]));
        for (x, _, pixel) in cover.enumerate_pixels_mut() {
            if x < 20 {
                *pixel = Pixel([0, 0, 0, 255]);
            }
        }
        for (dark, band) in [(true, ON_DARK), (false, ON_LIGHT)] {
            let melted = melted(&cover, dark);
            assert_eq!(melted.dimensions(), (EDGE, EDGE));
            for pixel in melted.pixels() {
                let lightness = f32::from(pixel.0[0]) / 255.;
                assert!(lightness > band.0 - 0.01 && lightness < band.1 + 0.01);
            }
        }
    }

    #[test]
    fn a_red_cover_washes_red() {
        let cover = RgbaImage::from_pixel(8, 8, Pixel([40, 40, 200, 255]));
        let [b, g, r, a] = melted(&cover, true).get_pixel(30, 30).0;
        assert!(r > b * 2 && r > g * 2 && a == 255);
    }
}
