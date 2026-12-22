use gpui::prelude::*;
use gpui::{App, Context, Entity, SharedString, Window};
use i18n::t;
use state::{Playback, Speed};
use ui::{MenuItem, Picker, Popovers};

/// The key of the button's popover among the popovers it belongs to.
const KEY: &str = "speed";
/// The speeds offered, in hundredths of the track's own, fastest first as a slider would stand.
pub(crate) const SPEEDS: [u16; 7] = [200, 175, 150, 125, 100, 75, 50];

/// The player bar's button that has tracks play faster or slower. It wears the speed while that is
/// not the track's own, and rests while what plays cannot change it.
pub(crate) struct SpeedButton {
    playback: Entity<Playback>,
    popovers: Popovers,
}

impl SpeedButton {
    pub fn new(playback: Entity<Playback>, cx: &mut Context<Self>) -> Self {
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        Self {
            playback,
            popovers: Popovers::default(),
        }
    }
}

/// A speed as it is read, such as "1.25×".
pub(crate) fn told(speed: Speed) -> SharedString {
    let hundredths = speed.hundredths();
    let (whole, part) = (hundredths / 100, hundredths % 100);
    match part {
        0 => format!("{whole}×"),
        part if part % 10 == 0 => format!("{whole}.{}×", part / 10),
        part => format!("{whole}.{part:02}×"),
    }
    .into()
}

pub(crate) fn items(playback: &Entity<Playback>, cx: &App) -> Vec<MenuItem> {
    let current = playback.read(cx).speed();
    SPEEDS
        .into_iter()
        .map(|hundredths| {
            let speed = Speed::of(hundredths);
            let playback = playback.clone();
            let label = match speed == Speed::NORMAL {
                true => t!("player-speed-normal"),
                false => told(speed),
            };
            MenuItem::new(SharedString::from(format!("speed-{hundredths}")), label)
                .checked(speed == current)
                .on_click(move |_, _, cx| {
                    playback.update(cx, |playback, cx| playback.set_speed(speed, cx));
                })
        })
        .collect()
}

impl Render for SpeedButton {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let playback = self.playback.read(cx);
        let speed = playback.speed();
        let fits = playback.speed_fits(cx);
        let picker = match speed == Speed::NORMAL {
            true => Picker::icon(KEY, &self.popovers, "icons/gauge.svg"),
            false => Picker::plain(KEY, &self.popovers, told(speed)).selected(true),
        };
        picker
            .ghost()
            .name(t!("player-speed"))
            .tooltip_above(match fits {
                true => "player-speed",
                false => "player-speed-unfit",
            })
            .disabled(!fits)
            .items(items(&self.playback, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speed_reads_without_needless_zeros() {
        let read = |hundredths| told(Speed::of(hundredths)).to_string();
        assert_eq!(read(100), "1×");
        assert_eq!(read(150), "1.5×");
        assert_eq!(read(75), "0.75×");
        assert_eq!(read(125), "1.25×");
    }
}
