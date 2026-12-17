//! What the screen that shows while the app is left alone looks like, as `[screensaver]` keeps it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The clock's font unless another is chosen. It comes with the app.
pub const CLOCK_FONT: &str = "Mr Dafoe";
/// The choice that sets the clock in the app's own font.
pub const APP_FONT: &str = "app";
/// After how many minutes left alone the screen may show.
pub const WAITS: [u32; 5] = [2, 5, 10, 20, 30];
/// How many pictures of their own a listener may put out to sea.
pub const MOST_PICTURES: usize = 12;

/// The `[screensaver]` table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Screensaver {
    pub enabled: bool,
    /// After how many minutes without a touch it shows.
    pub minutes: u32,
    /// What lies behind it all, by the id of a `Backdrop`.
    pub backdrop: String,
    /// The picture behind it where that is the listener's own.
    pub photo: Option<PathBuf>,
    /// Whether the sea lies over a backdrop that is not a sea itself.
    pub water: bool,
    /// The sea's colours, by the id of a `Tone` or as `#rrggbb`.
    pub tone: String,
    /// How high the waves stand, by the id of a `Swell`.
    pub swell: String,
    pub clock: bool,
    pub date: bool,
    pub song: bool,
    pub moon: bool,
    pub clock_font: String,
    /// Who is out at sea, by id: one of `NATIVES`, or a picture of the listener's own.
    pub animals: BTreeMap<String, Animal>,
}

impl Default for Screensaver {
    fn default() -> Self {
        Self {
            enabled: true,
            minutes: 5,
            backdrop: Backdrop::default().id().to_owned(),
            photo: None,
            water: true,
            tone: Tone::default().id(),
            swell: Swell::default().id().to_owned(),
            clock: true,
            date: true,
            song: true,
            moon: true,
            clock_font: CLOCK_FONT.to_owned(),
            animals: BTreeMap::new(),
        }
    }
}

/// Those the app draws itself, in the order they are offered. Only the fin swims until others
/// are let out.
pub const NATIVES: [&str; 5] = [FIN, "duck", "whale", "dolphin", "boat"];
const FIN: &str = "fin";

/// How one of those out at sea is arranged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Animal {
    /// Whether it is out at all. `None` follows the default, which lets only the fin out.
    pub shown: Option<bool>,
    /// The picture's file among the app's own data, for one the listener brought.
    pub file: Option<String>,
    pub name: Option<String>,
    /// How far it is moved along and up, in percent of the screen.
    pub along: f32,
    pub up: f32,
    /// Its size and its pace, in percent of the usual. A pace of 0 holds it still.
    pub size: f32,
    pub pace: f32,
    /// How much nearer than usual it is, or farther away below 0.
    pub nearer: i32,
    pub leftward: bool,
    pub flipped: bool,
}

impl Default for Animal {
    fn default() -> Self {
        Self {
            shown: None,
            file: None,
            name: None,
            along: 0.,
            up: 0.,
            size: 100.,
            pace: 100.,
            nearer: 0,
            leftward: false,
            flipped: false,
        }
    }
}

impl Animal {
    /// The least and most each of its measures may be.
    pub const ALONG: (f32, f32) = (-60., 60.);
    pub const UP: (f32, f32) = (-15., 60.);
    pub const SIZE: (f32, f32) = (30., 300.);
    pub const PACE: (f32, f32) = (0., 300.);
    pub const NEARER: (i32, i32) = (-3, 3);

    /// It with every measure within its bounds, whatever the file says.
    fn kept(mut self) -> Self {
        let within = |value: f32, (least, most): (f32, f32), usual: f32| match value.is_finite() {
            true => value.clamp(least, most),
            false => usual,
        };
        self.along = within(self.along, Self::ALONG, 0.);
        self.up = within(self.up, Self::UP, 0.);
        self.size = within(self.size, Self::SIZE, 100.);
        self.pace = within(self.pace, Self::PACE, 100.);
        self.nearer = self.nearer.clamp(Self::NEARER.0, Self::NEARER.1);
        self
    }

    /// It as it was before it was arranged, still out or not, and still the same picture.
    pub fn settled(&self) -> Self {
        Self {
            shown: self.shown,
            file: self.file.clone(),
            name: self.name.clone(),
            ..Self::default()
        }
    }
}

impl Screensaver {
    /// The one with `id` as it is arranged, whether or not the file says anything of it.
    pub fn animal(&self, id: &str) -> Animal {
        self.animals.get(id).cloned().unwrap_or_default().kept()
    }

    pub fn is_out(&self, id: &str) -> bool {
        self.animals
            .get(id)
            .and_then(|animal| animal.shown)
            .unwrap_or(id == FIN)
    }

    /// The listener's own pictures, by id.
    pub fn pictures(&self) -> impl Iterator<Item = (&str, &Animal)> {
        self.animals
            .iter()
            .filter(|(_, animal)| animal.file.is_some())
            .map(|(id, animal)| (id.as_str(), animal))
    }

    /// Everyone out at sea: the app's own first, then the listener's pictures.
    pub fn out(&self) -> Vec<String> {
        NATIVES
            .into_iter()
            .chain(self.pictures().map(|(id, _)| id))
            .filter(|id| self.is_out(id))
            .map(str::to_owned)
            .collect()
    }

    pub fn backdrop(&self) -> Backdrop {
        Backdrop::from_id(&self.backdrop)
    }

    pub fn tone(&self) -> Tone {
        Tone::from_id(&self.tone)
    }

    pub fn swell(&self) -> Swell {
        Swell::from_id(&self.swell)
    }
}

/// What lies behind the clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    #[default]
    Sea,
    Photo,
    Cover,
}

impl Backdrop {
    pub const ALL: [Self; 3] = [Self::Sea, Self::Photo, Self::Cover];

    pub fn id(self) -> &'static str {
        match self {
            Self::Sea => "sea",
            Self::Photo => "photo",
            Self::Cover => "cover",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Sea => "screensaver-backdrop-sea",
            Self::Photo => "screensaver-backdrop-photo",
            Self::Cover => "screensaver-backdrop-cover",
        }
    }

    fn from_id(id: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|backdrop| backdrop.id() == id)
            .unwrap_or_default()
    }
}

/// Where the sea takes its colours from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Cover,
    Theme,
    Blue,
    Gold,
    Pink,
    Violet,
    /// A colour of the listener's own, as red, green and blue.
    Own(u32),
}

impl Tone {
    /// Every one but the listener's own.
    pub const NAMED: [Self; 6] = [
        Self::Cover,
        Self::Theme,
        Self::Blue,
        Self::Gold,
        Self::Pink,
        Self::Violet,
    ];

    pub fn id(self) -> String {
        match self {
            Self::Cover => "cover".to_owned(),
            Self::Theme => "theme".to_owned(),
            Self::Blue => "blue".to_owned(),
            Self::Gold => "gold".to_owned(),
            Self::Pink => "pink".to_owned(),
            Self::Violet => "violet".to_owned(),
            Self::Own(color) => format!("#{:06x}", color & 0xff_ffff),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Cover => "screensaver-tone-cover",
            Self::Theme => "screensaver-tone-theme",
            Self::Blue => "screensaver-tone-blue",
            Self::Gold => "screensaver-tone-gold",
            Self::Pink => "screensaver-tone-pink",
            Self::Violet => "screensaver-tone-violet",
            Self::Own(_) => "screensaver-tone-own",
        }
    }

    pub fn from_id(id: &str) -> Self {
        if let Some(hex) = id.trim().strip_prefix('#')
            && hex.len() == 6
            && let Ok(color) = u32::from_str_radix(hex, 16)
        {
            return Self::Own(color);
        }
        Self::NAMED
            .into_iter()
            .find(|tone| tone.id() == id)
            .unwrap_or_default()
    }
}

/// How high the waves stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Swell {
    Calm,
    #[default]
    Usual,
    Rough,
}

impl Swell {
    pub const ALL: [Self; 3] = [Self::Calm, Self::Usual, Self::Rough];

    pub fn id(self) -> &'static str {
        match self {
            Self::Calm => "calm",
            Self::Usual => "usual",
            Self::Rough => "rough",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Calm => "screensaver-swell-calm",
            Self::Usual => "screensaver-swell-usual",
            Self::Rough => "screensaver-swell-rough",
        }
    }

    /// How high against the usual.
    pub fn height(self) -> f32 {
        match self {
            Self::Calm => 0.5,
            Self::Usual => 1.,
            Self::Rough => 1.7,
        }
    }

    fn from_id(id: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|swell| swell.id() == id)
            .unwrap_or_default()
    }
}

/// The folder the listener's own pictures are copied into, so one moved or deleted at its old
/// place still swims.
pub fn pictures_dir() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("fuka").join("screensaver"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_fin_is_out_at_first() {
        assert_eq!(Screensaver::default().out(), [FIN]);
    }

    #[test]
    fn tones_come_back_as_they_were_written() {
        for tone in Tone::NAMED.into_iter().chain([Tone::Own(0x2a_a58f)]) {
            assert_eq!(Tone::from_id(&tone.id()), tone);
        }
        assert_eq!(Tone::from_id("#nothex"), Tone::Cover);
    }

    #[test]
    fn a_measure_out_of_bounds_is_brought_back() {
        let wild = Animal {
            size: 9000.,
            along: f32::NAN,
            nearer: 40,
            ..Animal::default()
        };
        let mut saver = Screensaver::default();
        saver.animals.insert("duck".to_owned(), wild);
        let duck = saver.animal("duck");
        assert_eq!((duck.size, duck.along, duck.nearer), (300., 0., 3));
    }

    #[test]
    fn settling_keeps_the_picture() {
        let animal = Animal {
            file: Some("a.png".to_owned()),
            up: 20.,
            ..Animal::default()
        };
        let settled = animal.settled();
        assert_eq!(settled.file, animal.file);
        assert_eq!(settled.up, 0.);
    }
}
