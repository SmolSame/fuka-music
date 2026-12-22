//! How liquid glass is made: how clear it is, how hard it blurs, how far its edge bends what lies
//! behind it and how brightly that edge catches the light.

use gpui::{Hsla, Pixels, px, rgb};

use crate::motion::mix;

/// How wide the bent edge is at its widest.
const BEND_WIDEST: Pixels = px(28.);
/// How much of its colour a tinted pane keeps.
const TINTED: f32 = 0.42;
/// The same for a pane that holds many words, which have to stay easy to read.
const TINTED_PANEL: f32 = 0.2;
/// How light the colour may be in a dark pane, and how dark in a light one.
const TINT_ON_DARK: f32 = 0.42;
const TINT_ON_LIGHT: f32 = 0.7;

/// Where liquid glass takes its colour from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum GlassTint {
    /// The colour of the theme's own menus and nothing more.
    Clear,
    /// The cover that is playing.
    #[default]
    Cover,
    /// A colour the listener chose, as `0xrrggbb`.
    Own(u32),
}

/// What the glass is made of. Every measure but the blur runs from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassLook {
    /// How much of what is behind it comes through.
    pub clear: f32,
    /// How hard it blurs that, in pixels.
    pub blur: f32,
    /// How far its edge bends it, where the renderer can. See `BENDS`.
    pub bend: f32,
    /// How brightly the edge catches the light.
    pub rim: f32,
    /// How much of the cover's colour lies behind the whole window.
    pub wash: f32,
    /// Whether the edge splits light into colours, as thick glass does.
    pub rainbow: bool,
    pub tint: GlassTint,
}

/// Whether the renderer of this platform bends what is behind a pane of glass.
pub const BENDS: bool = cfg!(target_os = "linux");

impl GlassLook {
    /// The strongest blur glass may have.
    pub const MOST_BLUR: f32 = 24.;

    /// Frosted, for those who want every word to stand out.
    pub const SOFT: Self = Self {
        clear: 0.4,
        blur: 18.,
        bend: 0.,
        rim: 0.4,
        rainbow: false,
        ..Self::FULL
    };
    pub const MEDIUM: Self = Self {
        clear: 0.66,
        blur: 11.,
        bend: 0.4,
        rim: 0.6,
        rainbow: false,
        ..Self::FULL
    };
    /// The clearest of the three, with the full play of light.
    pub const FULL: Self = Self {
        clear: 0.84,
        blur: 5.,
        bend: 0.78,
        rim: 0.85,
        wash: 0.52,
        rainbow: true,
        tint: GlassTint::Cover,
    };

    /// Whether the pane itself is made as `other`'s is, whatever lies behind the two.
    pub fn made_as(&self, other: &Self) -> bool {
        Self {
            wash: other.wash,
            tint: other.tint,
            ..*self
        } == *other
    }

    /// How much of its colour a pane keeps, from the thinnest film up: chrome over the page, then a
    /// menu, then a dialog, which holds the most words.
    pub(crate) fn bar_fill(&self) -> f32 {
        0.08 + 0.86 * (1. - self.clear)
    }

    /// The same for chrome over something that covers the whole window, whose colours are the point
    /// of the glass, so the clearest keeps next to nothing of its own.
    pub(crate) fn floating_fill(&self) -> f32 {
        0.02 + 0.92 * (1. - self.clear).powf(1.3)
    }

    pub(crate) fn popover_fill(&self) -> f32 {
        0.24 + 0.74 * (1. - self.clear)
    }

    pub(crate) fn panel_fill(&self) -> f32 {
        0.46 + 0.52 * (1. - self.clear)
    }

    /// How hard chrome over the page blurs it.
    pub(crate) fn bar_blur(&self) -> Pixels {
        px(self.blur.max(1.))
    }

    /// How hard a menu or a dialog blurs what it covers, or that would tangle with its words.
    pub(crate) fn panel_blur(&self) -> Pixels {
        px(4. + self.blur * 1.5)
    }

    /// How wide the bent edge is.
    pub(crate) fn bend_width(&self) -> Pixels {
        BEND_WIDEST * self.bend
    }

    /// The glass's colour, where it has one. `cover` is the colour of the cover that is playing.
    pub(crate) fn color(&self, cover: Option<Hsla>) -> Option<Hsla> {
        match self.tint {
            GlassTint::Clear => None,
            GlassTint::Cover => cover,
            GlassTint::Own(color) => Some(rgb(color).into()),
        }
    }

    /// `film`, the theme's own colour for a pane, with some of the glass's colour in it. The colour
    /// is taken about as dark or as light as the film, so the words on it read as they did. A
    /// `wordy` pane takes less of it.
    pub(crate) fn tinted(&self, film: Hsla, cover: Option<Hsla>, wordy: bool) -> Hsla {
        let Some(tint) = self.color(cover) else {
            return film;
        };
        let amount = match wordy {
            true => TINTED_PANEL,
            false => TINTED,
        };
        let tint = Hsla {
            l: match film.l < 0.5 {
                true => tint.l.min(TINT_ON_DARK),
                false => tint.l.max(TINT_ON_LIGHT),
            },
            a: film.a,
            ..tint
        };
        mix(film, tint, amount)
    }
}

impl Default for GlassLook {
    fn default() -> Self {
        Self::FULL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clearer_glass_keeps_less_of_its_colour() {
        for fill in [
            GlassLook::bar_fill,
            GlassLook::floating_fill,
            GlassLook::popover_fill,
            GlassLook::panel_fill,
        ] {
            assert!(fill(&GlassLook::FULL) < fill(&GlassLook::MEDIUM));
            assert!(fill(&GlassLook::MEDIUM) < fill(&GlassLook::SOFT));
            assert!(fill(&GlassLook::SOFT) < 1.);
        }
    }

    #[test]
    fn a_level_stays_itself_whatever_colour_it_takes() {
        let pink = GlassLook {
            tint: GlassTint::Own(0xff00aa),
            wash: 0.1,
            ..GlassLook::MEDIUM
        };

        assert!(pink.made_as(&GlassLook::MEDIUM));
        assert!(!pink.made_as(&GlassLook::FULL));
    }
}
