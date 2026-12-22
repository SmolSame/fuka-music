//! The page of liquid glass: a pane of it over a cover, and everything it is made of. The window
//! around the page is made of the same glass, so it changes along.

use gpui::accesskit::{Role, Toggled};
use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Hsla, Pixels, SharedString, Window, div, px};
use i18n::t;
use router::{Destination, SettingsPage, navigate};
use ui::{
    ActiveTheme as _, Artwork, BENDS, Button, Glass as _, GlassLook, GlassTint, Label, Liquid,
    Scrubber, ScrubberState, Switch, TabBar, Text, Theme,
};

use super::rows::told;
use super::screensaver::{own_color, rainbow};
use super::{Group, Row, SettingsView, Slot};
use crate::shared::cover_hue::CoverHue;
use crate::shared::row_button::RowButton as _;

/// How tall the picture of the glass is.
const SAMPLE: Pixels = px(210.);
/// How large the cover behind it is decoded.
const DECODED: Pixels = px(480.);
/// The rounding of the pane in it.
const PANE: Pixels = px(32.);
/// The colours offered beside the cover's and none.
const TINTS: [(&str, u32); 4] = [
    ("glass-tint-blue", 0x2f9fc4),
    ("glass-tint-pink", 0xe0568a),
    ("glass-tint-orange", 0xff8a1f),
    ("glass-tint-violet", 0x7a86f0),
];

/// One measure of the glass that a slider sets.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Dial {
    Clear,
    Blur,
    Bend,
    Rim,
    Wash,
}

impl Dial {
    fn key(self) -> &'static str {
        match self {
            Self::Clear => "glass-clear",
            Self::Blur => "glass-blur",
            Self::Bend => "glass-bend",
            Self::Rim => "glass-rim",
            Self::Wash => "glass-wash",
        }
    }

    /// Where the measure stands on its slider, from 0 to 1.
    fn read(self, look: &GlassLook) -> f32 {
        match self {
            Self::Clear => look.clear,
            Self::Blur => look.blur / GlassLook::MOST_BLUR,
            Self::Bend => look.bend,
            Self::Rim => look.rim,
            Self::Wash => look.wash,
        }
    }

    fn write(self, look: &mut GlassLook, share: f32) {
        let percent = (share * 100.).round() / 100.;
        match self {
            Self::Clear => look.clear = percent,
            Self::Blur => look.blur = (share * GlassLook::MOST_BLUR).round(),
            Self::Bend => look.bend = percent,
            Self::Rim => look.rim = percent,
            Self::Wash => look.wash = percent,
        }
    }

    fn says(self, look: &GlassLook) -> SharedString {
        match self {
            Self::Blur => t!("unit-px", value = look.blur as i64),
            dial => t!(
                "unit-percent",
                value = (dial.read(look) * 100.).round() as i64
            ),
        }
    }
}

/// The page's sliders.
pub(super) struct Dials {
    clear: ScrubberState,
    blur: ScrubberState,
    bend: ScrubberState,
    rim: ScrubberState,
    wash: ScrubberState,
    hue: ScrubberState,
}

impl Default for Dials {
    fn default() -> Self {
        Self {
            clear: ScrubberState::new("glass-clear"),
            blur: ScrubberState::new("glass-blur"),
            bend: ScrubberState::new("glass-bend"),
            rim: ScrubberState::new("glass-rim"),
            wash: ScrubberState::new("glass-wash"),
            hue: ScrubberState::new("glass-hue"),
        }
    }
}

impl Dials {
    fn of(&self, dial: Dial) -> &ScrubberState {
        match dial {
            Dial::Clear => &self.clear,
            Dial::Blur => &self.blur,
            Dial::Bend => &self.bend,
            Dial::Rim => &self.rim,
            Dial::Wash => &self.wash,
        }
    }
}

/// The three ways the glass comes made.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Soft,
    Medium,
    Full,
    /// None of them, once a slider was moved.
    Own,
}

impl Level {
    const OFFERED: [Self; 3] = [Self::Soft, Self::Medium, Self::Full];

    fn of(look: &GlassLook) -> Self {
        Self::OFFERED
            .into_iter()
            .find(|level| level.look().is_some_and(|made| look.made_as(&made)))
            .unwrap_or(Self::Own)
    }

    fn look(self) -> Option<GlassLook> {
        match self {
            Self::Soft => Some(GlassLook::SOFT),
            Self::Medium => Some(GlassLook::MEDIUM),
            Self::Full => Some(GlassLook::FULL),
            Self::Own => None,
        }
    }

    fn label(self) -> SharedString {
        match self {
            Self::Soft => t!("glass-level-soft"),
            Self::Medium => t!("glass-level-medium"),
            Self::Full => t!("glass-level-full"),
            Self::Own => t!("glass-level-own"),
        }
    }
}

impl SettingsView {
    pub(super) fn glass_groups(&self, cx: &App) -> Vec<Group> {
        // off, the page has nothing to shape but what turns it on
        if !self.settings.read(cx).liquid() {
            return vec![Group::untitled().rows([Slot::Liquid])];
        }
        vec![
            Group::untitled().rows([Slot::GlassLevel]),
            Group::new("glass-group-pane").rows(
                [Slot::GlassClear, Slot::GlassBlur]
                    .into_iter()
                    .chain(BENDS.then_some(Slot::GlassBend))
                    .chain([Slot::GlassRim, Slot::GlassRainbow]),
            ),
            Group::new("glass-group-color").rows([Slot::GlassTint, Slot::GlassWash]),
        ]
    }

    fn glass_look(&self, cx: &App) -> GlassLook {
        self.settings.read(cx).liquid_glass().look()
    }

    fn change_glass(&mut self, change: impl FnOnce(&mut GlassLook), cx: &mut Context<Self>) {
        let mut look = self.glass_look(cx);
        change(&mut look);
        let overrides = self.settings.update(cx, |settings, cx| {
            settings.set_liquid_glass(look, cx);
            settings.theme_overrides()
        });
        Theme::set(self.look(cx), &overrides, cx);
        cx.notify();
    }

    /// The row on the Appearance page that opens this one.
    pub(super) fn glass_link_row(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("glass-link")
            .label(t!("glass-link"))
            .detail(Level::of(&self.glass_look(cx)).label())
            .drill(cx)
            .on_click(|_, _, cx| navigate(Destination::Settings(SettingsPage::LiquidGlass), cx))
            .into_any_element()
    }

    /// A pane of the glass over the cover that is playing, with a few buttons to press.
    pub(super) fn glass_sample(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let sample = self.previews.sample(cx);
        let width = super::Layout::of(window, cx).width;
        let round = theme.radius * 1.5;
        let key = |id: &'static str, icon: &'static str, tip: &'static str| {
            Button::new(id).icon(icon).tooltip(tip).large()
        };
        let name = div()
            .relative()
            .flex_1()
            .min_w_0()
            .child(
                Label::new(sample.title.clone())
                    .spoken("glass-sample-title")
                    .truncate()
                    .text_size(theme.text(Text::Heading))
                    .font_weight(gpui::FontWeight::BOLD),
            )
            .child(
                Label::new(sample.artist.clone())
                    .spoken("glass-sample-artist")
                    .truncate()
                    .text_color(theme.foreground.opacity(0.78)),
            );
        let pane = div()
            .relative()
            .w_full()
            .max_w(px(440.))
            .flex()
            .items_center()
            .gap_2()
            .py_3()
            .pl_6()
            .pr_3()
            .rounded(PANE)
            .bar_surface(cx)
            .child(Liquid::new(PANE))
            .child(name)
            .child(
                key(
                    "glass-sample-heart",
                    "icons/heart.svg",
                    "menu-add-to-library",
                )
                .glass_drop(),
            )
            .child(key("glass-sample-play", "icons/play.svg", "play-resume").glass_drop());
        div()
            .id("glass-sample")
            .role(Role::Group)
            .aria_label(t!("glass-sample"))
            .relative()
            .w_full()
            .h(SAMPLE)
            .flex()
            .items_center()
            .justify_center()
            .px_6()
            .rounded(round)
            .bg(gpui::linear_gradient(
                115.,
                gpui::linear_color_stop(theme.primary, 0.),
                gpui::linear_color_stop(theme.primary.opacity(0.35), 1.),
            ))
            .children(sample.large_cover(cx).map(|cover| {
                div().absolute().inset_0().child(
                    Artwork::new(Some(cover))
                        .size(width)
                        .wide(SAMPLE)
                        .sampled_at(DECODED)
                        .corner_radius(round)
                        .overlay(),
                )
            }))
            .child(pane)
            .into_any_element()
    }

    pub(super) fn glass_level_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let tabs = TabBar::segmented(
            "glass-level",
            Level::OFFERED.map(|level| (level, level.label())),
            Level::of(&self.glass_look(cx)),
            cx.listener(|this, level: &Level, _, cx| {
                let Some(made) = level.look() else { return };
                this.change_glass(
                    |look| {
                        *look = GlassLook {
                            wash: look.wash,
                            tint: look.tint,
                            ..made
                        }
                    },
                    cx,
                );
            }),
        )
        .flex_none();
        Row::tabs(told("glass-level"), tabs).into_any_element()
    }

    pub(super) fn glass_dial_row(&self, dial: Dial, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let look = self.glass_look(cx);
        let says = dial.says(&look);
        let control = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div().w(theme.metrics.cover).child(
                    Scrubber::new(self.glass.of(dial), dial.read(&look))
                        .name(i18n::lookup(dial.key(), None))
                        .value(says.clone())
                        .colors(theme.progress_bar, theme.muted, theme.foreground)
                        .on_move(cx.listener(move |this, share: &f32, _, cx| {
                            let share = *share;
                            this.change_glass(|look| dial.write(look, share), cx);
                        })),
                ),
            )
            .child(
                Label::new(says)
                    .spoken(SharedString::from(format!("{}-value", dial.key())))
                    .flex_none()
                    .w(theme.metrics.control * 1.5)
                    .whitespace_nowrap()
                    .text_right(),
            );
        Row::new(told(dial.key()), control).into_any_element()
    }

    pub(super) fn glass_rainbow_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.glass_look(cx).rainbow;
        Row::switch(
            told("glass-rainbow"),
            Switch::new("glass-rainbow", on).on_click(cx.listener(move |this, _, _, cx| {
                this.change_glass(|look| look.rainbow = !on, cx);
            })),
        )
        .into_any_element()
    }

    /// Where the glass takes its colour from, with a line of hues to pick one's own from.
    pub(super) fn glass_tint_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let chosen = self.glass_look(cx).tint;
        let own = match chosen {
            GlassTint::Own(color) if TINTS.iter().all(|(_, offered)| *offered != color) => {
                Some(Hsla::from(gpui::rgb(color)).h)
            }
            _ => None,
        };
        let hue = own.unwrap_or(0.45);
        let cover = CoverHue::shared(cx)
            .read(cx)
            .palette()
            .primary
            .unwrap_or(theme.primary);
        let chip = |key: &'static str, tint: GlassTint, on: bool, dot: Hsla| {
            Button::new(key)
                .small()
                .outline()
                .leading(div().size_3().rounded_full().bg(dot))
                .label(i18n::lookup(key, None))
                .selected(on)
                .aria_toggled(Toggled::from(on))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_glass(|look| look.tint = tint, cx);
                    this.remeasure(cx);
                }))
        };
        let chips = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(chip(
                "glass-tint-cover",
                GlassTint::Cover,
                chosen == GlassTint::Cover,
                cover,
            ))
            .child(chip(
                "glass-tint-clear",
                GlassTint::Clear,
                chosen == GlassTint::Clear,
                theme.popover,
            ))
            .children(TINTS.map(|(key, color)| {
                let tint = GlassTint::Own(color);
                chip(key, tint, chosen == tint, gpui::rgb(color).into())
            }))
            .child(chip(
                "glass-tint-own",
                GlassTint::Own(own_color(hue)),
                own.is_some(),
                gpui::rgb(own_color(hue)).into(),
            ));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .py_2()
            .child(div().child(t!("glass-tint")))
            .child(chips)
            .when(own.is_some(), |this| {
                this.child(
                    div()
                        .relative()
                        .w_full()
                        .max_w(px(420.))
                        .child(rainbow())
                        .child(
                            Scrubber::new(&self.glass.hue, hue)
                                .name(t!("glass-tint-hue"))
                                .colors(
                                    gpui::transparent_black(),
                                    gpui::transparent_black(),
                                    theme.foreground,
                                )
                                .on_move(cx.listener(|this, share: &f32, _, cx| {
                                    let color = own_color(share.min(0.999));
                                    this.change_glass(|look| look.tint = GlassTint::Own(color), cx);
                                })),
                        ),
                )
            })
            .into_any_element()
    }
}
