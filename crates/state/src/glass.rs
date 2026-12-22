//! What liquid glass is made of, as `[liquid_glass]` keeps it.

use serde::{Deserialize, Serialize};
use ui::{GlassLook, GlassTint};

/// The `[liquid_glass]` table. Every measure but the blur is in percent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiquidGlass {
    /// How much of what is behind the glass comes through.
    pub clear: f32,
    /// How hard the glass blurs it, in pixels.
    pub blur: f32,
    /// How far the edge of the glass bends it.
    pub bend: f32,
    /// How brightly that edge catches the light.
    pub rim: f32,
    /// How much of the cover's colour lies behind the whole window.
    pub wash: f32,
    /// Whether the edge splits light into colours.
    pub rainbow: bool,
    /// The glass's colour: `cover`, `clear` or `#rrggbb`.
    pub tint: String,
}

/// The ids of the two tints that are not a colour of their own.
const COVER: &str = "cover";
const CLEAR: &str = "clear";

impl Default for LiquidGlass {
    fn default() -> Self {
        Self::from(GlassLook::default())
    }
}

impl From<GlassLook> for LiquidGlass {
    fn from(look: GlassLook) -> Self {
        let percent = |share: f32| (share * 100.).round();
        Self {
            clear: percent(look.clear),
            blur: look.blur.round(),
            bend: percent(look.bend),
            rim: percent(look.rim),
            wash: percent(look.wash),
            rainbow: look.rainbow,
            tint: match look.tint {
                GlassTint::Cover => COVER.to_owned(),
                GlassTint::Clear => CLEAR.to_owned(),
                GlassTint::Own(color) => format!("#{color:06x}"),
            },
        }
    }
}

impl LiquidGlass {
    /// The glass it describes, with every measure within its bounds whatever the file says.
    pub fn look(&self) -> GlassLook {
        let usual = GlassLook::default();
        let share = |value: f32, usual: f32| match value.is_finite() {
            true => (value / 100.).clamp(0., 1.),
            false => usual,
        };
        GlassLook {
            clear: share(self.clear, usual.clear),
            blur: match self.blur.is_finite() {
                true => self.blur.clamp(0., GlassLook::MOST_BLUR),
                false => usual.blur,
            },
            bend: share(self.bend, usual.bend),
            rim: share(self.rim, usual.rim),
            wash: share(self.wash, usual.wash),
            rainbow: self.rainbow,
            tint: match self.tint.trim() {
                CLEAR => GlassTint::Clear,
                tint => tint
                    .strip_prefix('#')
                    .filter(|digits| digits.len() == 6)
                    .and_then(|digits| u32::from_str_radix(digits, 16).ok())
                    .map_or(GlassTint::Cover, GlassTint::Own),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_reads_back_as_it_was_written() {
        for tint in [GlassTint::Cover, GlassTint::Clear, GlassTint::Own(0x0fa3b1)] {
            for look in [GlassLook::SOFT, GlassLook::MEDIUM, GlassLook::FULL] {
                let look = GlassLook { tint, ..look };
                assert_eq!(LiquidGlass::from(look).look(), look);
            }
        }
    }

    #[test]
    fn a_broken_file_still_makes_glass() {
        let look = LiquidGlass {
            clear: 900.,
            blur: f32::NAN,
            bend: -4.,
            tint: "#12".to_owned(),
            ..LiquidGlass::default()
        }
        .look();

        assert_eq!(look.clear, 1.);
        assert_eq!(look.blur, GlassLook::default().blur);
        assert_eq!(look.bend, 0.);
        assert_eq!(look.tint, GlassTint::Cover);
    }
}
