//! How much Fuka puts on, picked in one step: light on the computer, balanced as it ships,
//! everything on, or the listener's own mix. A preset is only a set of ordinary settings, so
//! changing any of them by hand leaves it for the listener's own.

use serde::{Deserialize, Serialize};

/// One of the mixes on offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Light,
    Balanced,
    Full,
    Own,
}

impl Preset {
    pub const ALL: [Self; 4] = [Self::Light, Self::Balanced, Self::Full, Self::Own];

    pub fn id(self) -> &'static str {
        match self {
            Self::Light => "preset-light",
            Self::Balanced => "preset-balanced",
            Self::Full => "preset-full",
            Self::Own => "preset-own",
        }
    }

    /// The Fluent key of its name. Its explanation stands under the same key and `-detail`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Light => "settings-preset-light",
            Self::Balanced => "settings-preset-balanced",
            Self::Full => "settings-preset-full",
            Self::Own => "settings-preset-own",
        }
    }

    /// The mix it stands for, or none for the listener's own.
    fn mix(self) -> Option<Mix> {
        let every = |on| Mix {
            blur: on,
            liquid: on,
            ambient_motion: on,
            wave_motion: on,
            visualizer: on,
            blur_lyrics: on,
            screensaver: on,
        };
        match self {
            Self::Light => Some(every(false)),
            Self::Balanced => Some(Mix::default()),
            Self::Full => Some(every(true)),
            Self::Own => None,
        }
    }
}

/// The settings a preset decides, each named after the one it stands for: those that make the
/// computer work the most for how things look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Mix {
    pub blur: bool,
    pub liquid: bool,
    pub ambient_motion: bool,
    pub wave_motion: bool,
    pub visualizer: bool,
    pub blur_lyrics: bool,
    pub screensaver: bool,
}

impl Default for Mix {
    /// What every one of them is before anyone touches it.
    fn default() -> Self {
        Self {
            blur: true,
            liquid: false,
            ambient_motion: true,
            wave_motion: true,
            visualizer: true,
            blur_lyrics: true,
            screensaver: true,
        }
    }
}

impl Mix {
    /// The preset this mix is, which is the listener's own when it is none of the others.
    pub(crate) fn preset(self) -> Preset {
        Preset::ALL
            .into_iter()
            .find(|preset| preset.mix() == Some(self))
            .unwrap_or(Preset::Own)
    }
}

/// The `[presets]` table: the mix the listener made, kept while a preset is on so it can be
/// taken up again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Presets {
    own: Option<Mix>,
}

impl Presets {
    pub(crate) fn has_own(&self) -> bool {
        self.own.is_some()
    }

    /// The mix to move to from `now` for `preset`, keeping `now` when the listener made it. None
    /// when there is nothing of their own to go back to.
    pub(crate) fn choose(&mut self, preset: Preset, now: Mix) -> Option<Mix> {
        if now.preset() == Preset::Own {
            self.own = Some(now);
        }
        preset.mix().or(self.own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_told_apart_from_the_others() {
        for preset in [Preset::Light, Preset::Balanced, Preset::Full] {
            assert_eq!(preset.mix().unwrap().preset(), preset);
        }
    }

    #[test]
    fn the_listeners_own_mix_comes_back_after_a_preset() {
        let mut presets = Presets::default();
        assert_eq!(presets.choose(Preset::Own, Mix::default()), None);

        let own = Mix {
            visualizer: false,
            ..Mix::default()
        };
        assert_eq!(own.preset(), Preset::Own);
        let light = presets.choose(Preset::Light, own).unwrap();
        let full = presets.choose(Preset::Full, light).unwrap();
        assert_eq!(full.preset(), Preset::Full);
        assert_eq!(presets.choose(Preset::Own, full), Some(own));
    }
}
