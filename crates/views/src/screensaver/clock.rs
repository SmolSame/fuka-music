//! The clock over the sea, in a handwriting of its own.

use std::borrow::Cow;
use std::cell::RefCell;

use gpui::prelude::*;
use gpui::{App, Pixels, SharedString, div, px};
use i18n::t;
use jiff::ZonedDateTime;
use jiff::civil::Weekday;
use state::{APP_FONT, CLOCK_FONT};

/// A font the clock is offered in.
pub(crate) struct ClockFont {
    pub(crate) name: &'static str,
    face: &'static [u8],
    /// Its size against the clock's height, so all of them stand about as tall.
    pub(crate) size: f32,
    /// The room added between its figures, and around the colon, against that height.
    loose: f32,
    around: f32,
}

macro_rules! font {
    ($name:literal, $file:literal, $size:literal, $loose:literal, $around:literal) => {
        ClockFont {
            name: $name,
            face: include_bytes!(concat!("../../../../assets/fonts/clock/", $file)),
            size: $size,
            loose: $loose,
            around: $around,
        }
    };
}

/// The handwritings that come with the app. See `assets/fonts/clock` for their licences.
pub(crate) const CLOCK_FONTS: [ClockFont; 9] = [
    font!("Mr Dafoe", "MrDafoe-Regular.ttf", 0.97, 0.04, 0.08),
    font!("Kaushan Script", "KaushanScript-Regular.ttf", 1.0, 0., 0.),
    font!("Sacramento", "Sacramento-Regular.ttf", 1.07, 0., 0.),
    font!("Parisienne", "Parisienne-Regular.ttf", 0.98, 0., 0.),
    font!("Oooh Baby", "OoohBaby-Regular.ttf", 1.07, 0., 0.),
    font!("Over the Rainbow", "OvertheRainbow.ttf", 0.86, 0., 0.),
    font!("Zeyada", "Zeyada.ttf", 1.1, 0., 0.),
    font!("Rock Salt", "RockSalt-Regular.ttf", 0.66, 0., 0.),
    font!("Cedarville Cursive", "Cedarville-Cursive.ttf", 0.98, 0., 0.),
];

thread_local! {
    /// The fonts handed to the text system so far. Only the chosen one ever is, until the
    /// settings show them all.
    static LOADED: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// Hands the font called `name` to the text system, if it is one that comes with the app.
pub(crate) fn load_clock_font(name: &str, cx: &App) {
    let Some(font) = CLOCK_FONTS.iter().find(|font| font.name == name) else {
        return;
    };
    if LOADED.with_borrow(|loaded| loaded.contains(&font.name)) {
        return;
    }
    if let Err(error) = cx.text_system().add_fonts(vec![Cow::Borrowed(font.face)]) {
        log::warn!("screensaver: cannot load {name}: {error:#}");
        return;
    }
    LOADED.with_borrow_mut(|loaded| loaded.push(font.name));
}

/// The family the text system finds the font called `name` under. Windows reads a face's style out
/// of its name, where "Cursive" is one more word for italic, and leaves that word off the family.
pub(crate) fn clock_family(name: &str) -> SharedString {
    match name {
        "Cedarville Cursive" if cfg!(windows) => "Cedarville".into(),
        name => name.to_owned().into(),
    }
}

/// `hours` and `minutes` in `font`, `tall` high.
pub(crate) fn clock(
    font: &str,
    (hours, minutes): (SharedString, SharedString),
    tall: Pixels,
    cx: &App,
) -> impl IntoElement + use<> {
    load_clock_font(font, cx);
    let known = CLOCK_FONTS.iter().find(|known| known.name == font);
    let (size, loose, around) = match (known, font) {
        (Some(known), _) => (known.size, known.loose, known.around),
        (None, APP_FONT) => (0.86, 0., 0.),
        (None, _) => (0.86, 0., 0.),
    };
    let figures = |text: SharedString| {
        div().flex().children(
            text.chars()
                .map(|figure| div().mr(tall * loose).child(figure.to_string())),
        )
    };
    div()
        .flex()
        .items_center()
        .h(tall)
        .text_size(tall * size)
        .line_height(tall)
        .whitespace_nowrap()
        .when(font != APP_FONT, |this| {
            this.font_family(clock_family(font))
        })
        .child(figures(hours))
        .child(div().mx(tall * around).child(":"))
        .child(figures(minutes))
}

/// The hours and minutes of `now`, each with two figures.
pub(crate) fn reading(now: &ZonedDateTime) -> (SharedString, SharedString) {
    (
        format!("{:02}", now.hour()).into(),
        format!("{:02}", now.minute()).into(),
    )
}

/// The day of `now` in words.
pub(crate) fn day(now: &ZonedDateTime) -> SharedString {
    let weekday = match now.weekday() {
        Weekday::Monday => t!("screensaver-monday"),
        Weekday::Tuesday => t!("screensaver-tuesday"),
        Weekday::Wednesday => t!("screensaver-wednesday"),
        Weekday::Thursday => t!("screensaver-thursday"),
        Weekday::Friday => t!("screensaver-friday"),
        Weekday::Saturday => t!("screensaver-saturday"),
        Weekday::Sunday => t!("screensaver-sunday"),
    };
    let month = i18n::lookup(MONTHS[usize::from(now.month().unsigned_abs()) - 1], None);
    t!(
        "screensaver-day",
        weekday = weekday.as_ref(),
        day = now.day() as i64,
        month = month.as_ref()
    )
}

const MONTHS: [&str; 12] = [
    "screensaver-month-1",
    "screensaver-month-2",
    "screensaver-month-3",
    "screensaver-month-4",
    "screensaver-month-5",
    "screensaver-month-6",
    "screensaver-month-7",
    "screensaver-month-8",
    "screensaver-month-9",
    "screensaver-month-10",
    "screensaver-month-11",
    "screensaver-month-12",
];

/// The font to draw the clock in for the `chosen` one: the app's own handwriting where nothing
/// is chosen.
pub(crate) fn font_of(chosen: &str) -> &str {
    match chosen.trim() {
        "" => CLOCK_FONT,
        chosen => chosen,
    }
}

/// How tall the clock stands over a sea `width` wide.
pub(crate) fn height(width: Pixels) -> Pixels {
    (width * 0.128).clamp(px(48.), px(210.))
}
