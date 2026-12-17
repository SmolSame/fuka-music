//! The page of the screensaver: the sea as it will show, small, and everything it is made of.
//! Whoever swims there is taken hold of in the picture and dragged to where they should be.

use std::path::PathBuf;

use gpui::accesskit::{Role, Toggled};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent,
    PathPromptOptions, Pixels, Point, SharedString, StyleRefinement, Task, Window, div, hsla, px,
};
use i18n::t;
use router::{Destination, SettingsPage, navigate};
use state::{
    APP_FONT, Animal, Backdrop, CLOCK_FONT, MOST_PICTURES, NATIVES, Outcome, Playback, Swell,
    Toasts, Tone, WAITS, pictures_dir,
};
use ui::{
    ActiveTheme as _, Artwork, Button, Checkbox, CornerCover, MenuItem, Night, NightSea,
    OptionCard, Picker, Scrubber, ScrubberState, Swimmer, SwimmerKind, Switch, TabBar, Text,
};

use super::appearance::Faces;
use super::rows::{Announced as _, grid, told};
use super::{Group, Row, SettingsView, Slot};
use crate::screensaver::{CLOCK_FONTS, Screensaver, SeaView, load_clock_font};
use crate::shared::row_button::RowButton as _;

/// The picker of how long the app is left alone before the screen comes.
const WAITING: &str = "screensaver-wait";
/// How wide the picture of the sea is against its height.
const PICTURE: f32 = 16. / 9.;
/// How tall a tile of someone out at sea is, in list rows.
const TILE: f32 = 1.35;
/// How far the tile of one that is not out fades into the page.
const AWAY: f32 = 0.55;
/// The time written on the cards that show a clock's handwriting.
const SAMPLE: &str = "12:34";
/// How saturated and light a colour picked by its hue alone is.
const OWN_SATURATION: f32 = 0.55;
const OWN_LIGHTNESS: f32 = 0.45;

/// What the page keeps while it is open.
pub(super) struct Desk {
    playback: Entity<Playback>,
    sea: Option<Entity<SeaView>>,
    /// Who is being arranged.
    picked: String,
    /// Where the pointer held them last.
    held: Option<Point<Pixels>>,
    dials: [ScrubberState; 5],
    hue: ScrubberState,
    task: Option<Task<()>>,
}

impl Desk {
    pub(super) fn new(playback: Entity<Playback>) -> Self {
        Self {
            playback,
            sea: None,
            picked: NATIVES[0].to_owned(),
            held: None,
            dials: DIALS.map(|dial| ScrubberState::new(dial.key)),
            hue: ScrubberState::new("screensaver-hue"),
            task: None,
        }
    }
}

/// What a press on one of the page's boxes does.
type Change = fn(&mut state::Screensaver);

/// One measure of whoever is being arranged.
#[derive(Clone, Copy)]
struct Dial {
    key: &'static str,
    bounds: (f32, f32),
    step: f32,
    get: fn(&Animal) -> f32,
    set: fn(&mut Animal, f32),
}

const DIALS: [Dial; 5] = [
    Dial {
        key: "screensaver-dial-up",
        bounds: Animal::UP,
        step: 1.,
        get: |animal| animal.up,
        set: |animal, value| animal.up = value,
    },
    Dial {
        key: "screensaver-dial-along",
        bounds: Animal::ALONG,
        step: 1.,
        get: |animal| animal.along,
        set: |animal, value| animal.along = value,
    },
    Dial {
        key: "screensaver-dial-size",
        bounds: Animal::SIZE,
        step: 5.,
        get: |animal| animal.size,
        set: |animal, value| animal.size = value,
    },
    Dial {
        key: "screensaver-dial-pace",
        bounds: Animal::PACE,
        step: 10.,
        get: |animal| animal.pace,
        set: |animal, value| animal.pace = value,
    },
    Dial {
        key: "screensaver-dial-nearer",
        bounds: (Animal::NEARER.0 as f32, Animal::NEARER.1 as f32),
        step: 1.,
        get: |animal| animal.nearer as f32,
        set: |animal, value| animal.nearer = value as i32,
    },
];

impl SettingsView {
    pub(super) fn screensaver_groups(&self, cx: &App) -> Vec<Group> {
        let saver = self.settings.read(cx).screensaver();
        let own = saver.backdrop() != Backdrop::Sea;
        let water = !own || saver.water;
        vec![
            Group::untitled().rows([Slot::SaverIdle]),
            Group::new("screensaver-backdrop")
                .cards(Slot::SaverBackdrop)
                .rows(
                    (saver.backdrop() == Backdrop::Photo)
                        .then_some(Slot::SaverPhoto)
                        .into_iter()
                        .chain(own.then_some(Slot::SaverWater)),
                ),
            Group::new("screensaver-sea").rows(
                [Slot::SaverTone, Slot::SaverSwell]
                    .into_iter()
                    .filter(|_| water),
            ),
            Group::new("screensaver-clock")
                .cards(Slot::SaverClockFont)
                .rows([Slot::SaverClockFace, Slot::SaverShows]),
        ]
    }

    fn change_saver(
        &mut self,
        change: impl FnOnce(&mut state::Screensaver),
        cx: &mut Context<Self>,
    ) {
        self.settings
            .update(cx, |settings, cx| settings.change_screensaver(change, cx));
        self.remeasure(cx);
    }

    /// Changes how `id` is arranged.
    fn arrange(&mut self, id: &str, change: impl FnOnce(&mut Animal), cx: &mut Context<Self>) {
        let mut animal = self.settings.read(cx).screensaver().animal(id);
        change(&mut animal);
        self.settings.update(cx, |settings, cx| {
            settings.change_screensaver(
                |saver| {
                    saver.animals.insert(id.to_owned(), animal);
                },
                cx,
            )
        });
        cx.notify();
    }

    /// The row on the Now playing page that opens this one.
    pub(super) fn screensaver_link_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let saver = self.settings.read(cx).screensaver();
        let value = match saver.enabled {
            true => t!("screensaver-after", minutes = saver.minutes),
            false => t!("screensaver-off"),
        };
        Button::new("screensaver-link")
            .label(t!("screensaver-title"))
            .detail(value)
            .drill(cx)
            .on_click(|_, _, cx| navigate(Destination::Settings(SettingsPage::Screensaver), cx))
            .into_any_element()
    }

    /// The sea as it will show, the buttons under it, who may swim there and how the one taken
    /// hold of is arranged.
    pub(super) fn screensaver_sea(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let saver = self.settings.read(cx).screensaver().clone();
        let water = saver.backdrop() == Backdrop::Sea || saver.water;
        let picked = self.saver.picked.clone();
        let arranging = water && saver.is_out(&picked);
        let playback = self.saver.playback.clone();
        let sea = self
            .saver
            .sea
            .get_or_insert_with(|| cx.new(|cx| SeaView::new(playback, true, cx)))
            .clone();
        sea.update(cx, |sea, cx| {
            sea.pick(arranging.then(|| picked.clone()), cx)
        });
        let width = super::Layout::of(window, cx).width;
        let picture = div()
            .id("screensaver-picture")
            .role(Role::Image)
            .aria_label(t!("screensaver-picture"))
            .w_full()
            .h((width / PICTURE).min(px(460.)))
            .relative()
            .overflow_hidden()
            .cursor_grab()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::take_hold))
            .on_mouse_move(cx.listener(Self::drag_held))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.saver.held = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.saver.held = None),
            )
            .child(sea.cached(StyleRefinement::default().size_full()).island())
            .child(CornerCover::new(theme.radius * 1.5, theme.background));
        let buttons = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("screensaver-try")
                    .primary()
                    .label(t!("screensaver-try"))
                    .on_click(|_, _, cx| Screensaver::open(cx)),
            )
            .child(
                Button::new("screensaver-reset")
                    .ghost()
                    .label(t!("screensaver-reset"))
                    .on_click(cx.listener(|this, _, _, cx| this.reset_screensaver(cx))),
            );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(picture)
            .child(buttons)
            .when(water, |this| {
                this.child(self.swimmers(&saver, &picked, window, cx))
            })
            .when(arranging, |this| {
                this.child(self.arranging(&picked, &saver, cx))
            })
            .into_any_element()
    }

    /// Puts everything back as it came, but for the listener's own pictures, which go in from the
    /// water and stay on offer.
    fn reset_screensaver(&mut self, cx: &mut Context<Self>) {
        self.change_saver(
            |saver| {
                let own = saver
                    .pictures()
                    .map(|(id, animal)| {
                        let mut animal = animal.settled();
                        animal.shown = Some(false);
                        (id.to_owned(), animal)
                    })
                    .collect();
                *saver = state::Screensaver {
                    animals: own,
                    ..state::Screensaver::default()
                };
            },
            cx,
        );
        self.saver.picked = NATIVES[0].to_owned();
        cx.notify();
    }

    /// Takes hold of whoever is under the pointer.
    fn take_hold(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self
            .saver
            .sea
            .as_ref()
            .and_then(|sea| sea.read(cx).hit(event.position, cx))
        else {
            return;
        };
        self.saver.picked = hit;
        self.saver.held = Some(event.position);
        self.remeasure(cx);
    }

    /// Moves the one held along with the pointer. One dragged past an end of the sea comes in at
    /// the other, since that is where its way goes on.
    fn drag_held(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(held) = self.saver.held else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.saver.held = None;
            return;
        }
        let Some(area) = self.saver.sea.as_ref().map(|sea| sea.read(cx).area()) else {
            return;
        };
        if area.width <= Pixels::ZERO || area.height <= Pixels::ZERO {
            return;
        }
        self.saver.held = Some(event.position);
        let moved = event.position - held;
        let (along, up) = (moved.x / area.width * 100., -(moved.y / area.height) * 100.);
        let picked = self.saver.picked.clone();
        self.arrange(
            &picked,
            |animal| {
                let (least, most) = Animal::ALONG;
                animal.along = (animal.along + along - least).rem_euclid(most - least) + least;
                animal.up = (animal.up + up).clamp(Animal::UP.0, Animal::UP.1);
                // a tenth of a percent is under a pixel, and keeps the settings file tidy
                animal.along = (animal.along * 10.).round() / 10.;
                animal.up = (animal.up * 10.).round() / 10.;
            },
            cx,
        );
    }

    /// A tile for each one that may swim, and one that brings in a picture.
    fn swimmers(
        &self,
        saver: &state::Screensaver,
        picked: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let height = theme.metrics.list_row * TILE;
        let night = Night::of(hsla(0.55, 0.5, 0.5, 1.));
        let natives = NATIVES.map(|id| (id.to_owned(), native_name(id)));
        let pictures: Vec<_> = saver
            .pictures()
            .map(|(id, animal)| (id.to_owned(), picture_name(animal)))
            .collect();
        let count = natives.len() + pictures.len();
        let tiles = natives
            .into_iter()
            .chain(pictures)
            .enumerate()
            .map(|(place, (id, name))| {
                let out = saver.is_out(&id);
                let animal = saver.animal(&id);
                let thumb = div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .map(|this| match native_kind(&id) {
                        Some((kind, water, size)) => {
                            this.child(NightSea::new(night, 3.).moon(false).swimmers(vec![
                                Swimmer {
                                    kind,
                                    at: 0.5,
                                    up: 0.,
                                    size,
                                    water,
                                    left: false,
                                    flip: false,
                                    picked: false,
                                },
                            ]))
                        }
                        None => this.bg(night.far).child(own_picture(&animal, height)),
                    })
                    .when(!out, |this| {
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(theme.background.opacity(AWAY)),
                        )
                    })
                    .child(CornerCover::new(theme.radius, theme.background));
                OptionCard::new(SharedString::from(format!("swimmer-{id}")))
                    .choice(name.clone(), id == picked, place, count)
                    .thumb_height(height)
                    .thumb(thumb)
                    .label(name)
                    .selected(id == picked && out)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let shown = this.settings.read(cx).screensaver().is_out(&id);
                        this.saver.picked = id.clone();
                        if !shown {
                            this.arrange(&id, |animal| animal.shown = Some(true), cx);
                        }
                        this.remeasure(cx);
                    }))
            })
            .collect::<Vec<_>>();
        let full = saver.pictures().count() >= MOST_PICTURES;
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(t!("screensaver-swimmers")),
                    )
                    .child(
                        Button::new("screensaver-add")
                            .small()
                            .outline()
                            .icon("icons/square-plus.svg")
                            .label(t!("screensaver-add"))
                            .tooltip("screensaver-add-detail")
                            .disabled(full)
                            .on_click(cx.listener(|this, _, _, cx| this.add_pictures(cx))),
                    ),
            )
            .child(grid(5, window, cx).children(tiles))
            .into_any_element()
    }

    /// How the one taken hold of is arranged: its dials, which way it goes, and the way out.
    fn arranging(
        &self,
        id: &str,
        saver: &state::Screensaver,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let animal = saver.animal(id);
        let own = animal.file.is_some();
        let name = match own {
            true => picture_name(&animal),
            false => native_name(id),
        };
        let dials = DIALS.iter().zip(&self.saver.dials).map(|(dial, state)| {
            let dial = *dial;
            let (least, most) = dial.bounds;
            let value = (dial.get)(&animal);
            let says = dial_says(dial.key, value);
            let title = i18n::lookup(dial.key, None);
            let id = id.to_owned();
            div()
                .flex()
                .flex_col()
                .gap_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .gap_2()
                        .text_size(theme.text(Text::Small))
                        .child(title.clone())
                        .child(div().text_color(theme.muted_foreground).child(says.clone())),
                )
                .child(
                    Scrubber::new(state, (value - least) / (most - least))
                        .name(title)
                        .value(says)
                        .colors(theme.progress_bar, theme.muted, theme.foreground)
                        .on_move(cx.listener(move |this, fraction: &f32, _, cx| {
                            let value = least + (most - least) * fraction;
                            let value = (value / dial.step).round() * dial.step;
                            this.arrange(&id, |animal| (dial.set)(animal, value), cx);
                        })),
                )
        });
        let toggle = |key: &'static str, on: bool, change: fn(&mut Animal)| {
            let id = id.to_owned();
            Button::new(key)
                .small()
                .outline()
                .label(i18n::lookup(key, None))
                .selected(on)
                .aria_toggled(Toggled::from(on))
                .on_click(cx.listener(move |this, _, _, cx| this.arrange(&id, change, cx)))
        };
        let (gone, settled) = (id.to_owned(), id.to_owned());
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(theme.radius * 1.5)
            .bg(theme.secondary)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_baseline()
                    .gap_x_3()
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(t!("screensaver-arrange", name = name.as_ref())),
                    )
                    .child(
                        div()
                            .text_size(theme.text(Text::Small))
                            .text_color(theme.muted_foreground)
                            .child(t!("screensaver-arrange-detail")),
                    ),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_x_6()
                    .gap_y_3()
                    .children(dials),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(toggle("screensaver-leftward", animal.leftward, |animal| {
                        animal.leftward = !animal.leftward
                    }))
                    .child(toggle("screensaver-flipped", animal.flipped, |animal| {
                        animal.flipped = !animal.flipped
                    }))
                    .child(
                        Button::new("screensaver-settle")
                            .small()
                            .ghost()
                            .label(t!("screensaver-settle"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.arrange(&settled, |animal| *animal = animal.settled(), cx);
                            })),
                    )
                    .child(
                        Button::new("screensaver-gone")
                            .small()
                            .ghost()
                            .label(match own {
                                true => t!("screensaver-remove"),
                                false => t!("screensaver-hide"),
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.send_away(&gone, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    /// Takes `id` out of the water. A picture of the listener's own goes for good, along with the
    /// copy of it the app kept.
    fn send_away(&mut self, id: &str, cx: &mut Context<Self>) {
        let file = self.settings.read(cx).screensaver().animal(id).file;
        match file {
            Some(file) => {
                self.change_saver(
                    |saver| {
                        saver.animals.remove(id);
                    },
                    cx,
                );
                if let Some(path) = pictures_dir().map(|dir| dir.join(file)) {
                    cx.background_spawn(async move {
                        if let Err(error) = std::fs::remove_file(&path) {
                            log::warn!("screensaver: cannot remove {}: {error}", path.display());
                        }
                    })
                    .detach();
                }
            }
            None => self.arrange(id, |animal| animal.shown = Some(false), cx),
        }
        let out = self.settings.read(cx).screensaver().out();
        if let Some(next) = out.first() {
            self.saver.picked = next.clone();
        }
        self.remeasure(cx);
    }

    /// Asks for pictures and puts a copy of each out to sea.
    fn add_pictures(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        self.saver.task = Some(cx.spawn(async move |this, cx| {
            let Some(paths) = asked(receiver.await, cx) else {
                return;
            };
            let kept = cx
                .background_spawn(
                    async move { paths.iter().map(|path| keep(path)).collect::<Vec<_>>() },
                )
                .await;
            this.update(cx, |this, cx| {
                for kept in kept {
                    match kept {
                        Ok((id, animal)) => {
                            if this.settings.read(cx).screensaver().pictures().count()
                                >= MOST_PICTURES
                            {
                                break;
                            }
                            this.saver.picked = id.clone();
                            this.change_saver(
                                |saver| {
                                    saver.animals.insert(id, animal);
                                },
                                cx,
                            );
                        }
                        Err(error) => {
                            log::warn!("screensaver: cannot take a picture in: {error}");
                            Toasts::show(Outcome::Failed, "screensaver-picture-failed", cx);
                        }
                    }
                }
            })
            .ok();
        }));
    }

    /// Whether the screen comes by itself, and after how long.
    pub(super) fn screensaver_idle_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let saver = self.settings.read(cx).screensaver();
        let (on, minutes) = (saver.enabled, saver.minutes);
        let picker = Picker::new(
            WAITING,
            &self.popovers,
            t!("screensaver-minutes", minutes = minutes),
        )
        .name(t!("screensaver-wait"))
        .width(Picker::NARROW)
        .disabled(!on)
        .items(WAITS.map(|wait| {
            MenuItem::new(
                SharedString::from(format!("wait-{wait}")),
                t!("screensaver-minutes", minutes = wait),
            )
            .selected(wait == minutes)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change_saver(|saver| saver.minutes = wait, cx);
                this.popovers.close();
            }))
        }));
        let switch = Switch::new("screensaver-enabled", on)
            .name(t!("screensaver-idle"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change_saver(|saver| saver.enabled = !on, cx);
            }));
        Row::new(
            told("screensaver-idle"),
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(picker)
                .child(switch),
        )
        .into_any_element()
    }

    /// What lies behind the clock, as cards.
    pub(super) fn screensaver_backdrop_cards(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let height = theme.metrics.list_row * 1.9;
        let chosen = self.settings.read(cx).screensaver().backdrop();
        let cover = self
            .playback
            .read(cx)
            .shown_track(cx)
            .and_then(|track| track.cover)
            .map(|cover| SharedString::from(cover.to_string()));
        grid(Backdrop::ALL.len() as u16, window, cx)
            .children(
                Backdrop::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(place, backdrop)| {
                        let name = i18n::lookup(backdrop.key(), None);
                        OptionCard::new(backdrop.id())
                            .choice(name.clone(), backdrop == chosen, place, Backdrop::ALL.len())
                            .thumb_height(height)
                            .thumb(
                                div()
                                    .relative()
                                    .size_full()
                                    .overflow_hidden()
                                    .child(match backdrop {
                                        Backdrop::Sea => div().size_full().child(NightSea::new(
                                            Night::of(hsla(0.55, 0.5, 0.5, 1.)),
                                            5.,
                                        )),
                                        Backdrop::Photo => div().size_full().child(dusk()),
                                        Backdrop::Cover => div()
                                            .size_full()
                                            .overflow_hidden()
                                            .bg(gpui::linear_gradient(
                                                150.,
                                                gpui::linear_color_stop(
                                                    hsla(0.93, 0.5, 0.6, 1.),
                                                    0.,
                                                ),
                                                gpui::linear_color_stop(
                                                    hsla(0.6, 0.5, 0.35, 1.),
                                                    1.,
                                                ),
                                            ))
                                            .child(
                                                Artwork::new(cover.clone())
                                                    .size(px(360.))
                                                    .wide(height)
                                                    .sampled_at(px(48.))
                                                    .corner_radius(Pixels::ZERO)
                                                    .soft(true)
                                                    .overlay(),
                                            ),
                                    })
                                    .child(CornerCover::new(theme.radius, theme.background)),
                            )
                            .label(name)
                            .selected(backdrop == chosen)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.change_saver(
                                    |saver| saver.backdrop = backdrop.id().to_owned(),
                                    cx,
                                );
                                let saver = this.settings.read(cx).screensaver();
                                if backdrop == Backdrop::Photo && saver.photo.is_none() {
                                    this.choose_photo(cx);
                                }
                            }))
                    }),
            )
            .into_any_element()
    }

    /// The photo behind the clock: its name and the button that picks another.
    pub(super) fn screensaver_photo_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let name = self
            .settings
            .read(cx)
            .screensaver()
            .photo
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| SharedString::from(name.to_string_lossy().into_owned()));
        let detail = name.unwrap_or_else(|| t!("screensaver-photo-none"));
        Row::new(
            t!("screensaver-photo"),
            Button::new("screensaver-photo")
                .small()
                .outline()
                .label(t!("screensaver-photo-choose"))
                .on_click(cx.listener(|this, _, _, cx| this.choose_photo(cx))),
        )
        .detail(detail)
        .into_any_element()
    }

    fn choose_photo(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.saver.task = Some(cx.spawn(async move |this, cx| {
            let Some(path) = asked(receiver.await, cx).and_then(|paths| paths.into_iter().next())
            else {
                return;
            };
            this.update(cx, |this, cx| {
                this.change_saver(|saver| saver.photo = Some(path), cx);
            })
            .ok();
        }));
    }

    /// Whether the sea lies over a backdrop of another kind.
    pub(super) fn screensaver_water_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).screensaver().water;
        Row::switch(
            told("screensaver-water"),
            Switch::new("screensaver-water", on).on_click(cx.listener(move |this, _, _, cx| {
                this.change_saver(|saver| saver.water = !on, cx);
            })),
        )
        .into_any_element()
    }

    /// Where the sea takes its colours from, with a line of hues to pick one's own from.
    pub(super) fn screensaver_tone_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let chosen = self.settings.read(cx).screensaver().tone();
        let own = match chosen {
            Tone::Own(color) => Some(Hsla::from(gpui::rgb(color))),
            _ => None,
        };
        let chip = |tone: Tone, on: bool, dot: Hsla| {
            Button::new(SharedString::from(format!("tone-{}", tone.key())))
                .small()
                .outline()
                .leading(div().size_3().rounded_full().bg(dot))
                .label(i18n::lookup(tone.key(), None))
                .selected(on)
                .aria_toggled(Toggled::from(on))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_saver(|saver| saver.tone = tone.id(), cx);
                }))
        };
        let dot = |tone: Tone| match tone {
            Tone::Cover => hsla(0.93, 0.6, 0.62, 1.),
            Tone::Theme => theme.primary,
            Tone::Blue => hsla(0.548, 0.54, 0.45, 1.),
            Tone::Gold => hsla(0.033, 0.55, 0.56, 1.),
            Tone::Pink => hsla(0.907, 0.48, 0.58, 1.),
            Tone::Violet => hsla(0.687, 0.45, 0.58, 1.),
            Tone::Own(color) => gpui::rgb(color).into(),
        };
        let hue = own.map_or(0.45, |own| own.h);
        let chips = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .children(Tone::NAMED.map(|tone| chip(tone, tone == chosen, dot(tone))))
            .child(chip(
                Tone::Own(own_color(hue)),
                own.is_some(),
                hsla(hue, OWN_SATURATION, OWN_LIGHTNESS, 1.),
            ));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .py_2()
            .child(div().child(t!("screensaver-tone")))
            .child(chips)
            .when(own.is_some(), |this| {
                this.child(
                    div()
                        .relative()
                        .w_full()
                        .max_w(px(420.))
                        .child(rainbow())
                        .child(
                            Scrubber::new(&self.saver.hue, hue)
                                .name(t!("screensaver-tone-hue"))
                                .colors(
                                    gpui::transparent_black(),
                                    gpui::transparent_black(),
                                    theme.foreground,
                                )
                                .on_move(cx.listener(|this, fraction: &f32, _, cx| {
                                    let tone = Tone::Own(own_color(fraction.min(0.999)));
                                    this.change_saver(|saver| saver.tone = tone.id(), cx);
                                })),
                        ),
                )
            })
            .into_any_element()
    }

    pub(super) fn screensaver_swell_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.settings.read(cx).screensaver().swell();
        let tabs = TabBar::segmented(
            "screensaver-swell",
            Swell::ALL.map(|swell| (swell, i18n::lookup(swell.key(), None))),
            chosen,
            cx.listener(|this, swell: &Swell, _, cx| {
                let swell = *swell;
                this.change_saver(|saver| saver.swell = swell.id().to_owned(), cx);
            }),
        )
        .flex_none();
        Row::tabs(told("screensaver-swell"), tabs).into_any_element()
    }

    /// The handwritings the clock is offered in, each card with a time in its own.
    pub(super) fn screensaver_font_cards(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let height = theme.metrics.list_row * 1.35;
        let chosen = self.settings.read(cx).screensaver().clock_font.clone();
        let names = CLOCK_FONTS
            .iter()
            .map(|font| (font.name, font.size))
            .chain([(APP_FONT, 0.72)])
            .collect::<Vec<_>>();
        let count = names.len();
        grid(5, window, cx)
            .children(names.into_iter().enumerate().map(|(place, (name, size))| {
                load_clock_font(name, cx);
                let label = match name {
                    APP_FONT => t!("screensaver-font-app"),
                    name => SharedString::from(name),
                };
                OptionCard::new(name)
                    .choice(label.clone(), name == chosen, place, count)
                    .thumb_height(height)
                    .thumb(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(height * 0.5 * size)
                            .line_height(height)
                            .when(name != APP_FONT, |this| {
                                this.font_family(SharedString::from(name))
                            })
                            .child(SAMPLE),
                    )
                    .label(label)
                    .selected(name == chosen)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_saver(|saver| saver.clock_font = name.to_owned(), cx);
                    }))
            }))
            .into_any_element()
    }

    /// Any other font on the computer for the clock.
    pub(super) fn screensaver_face_row(&self, cx: &mut Context<Self>) -> AnyElement {
        Row::new(
            told("screensaver-font"),
            self.typeface_picker(Faces::Clock, cx),
        )
        .into_any_element()
    }

    /// What shows over the sea and in its sky.
    pub(super) fn screensaver_shows_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let saver = self.settings.read(cx).screensaver();
        let sky = saver.backdrop() == Backdrop::Sea;
        let parts: [(&'static str, bool, Change); 4] = [
            ("screensaver-show-clock", saver.clock, |saver| {
                saver.clock = !saver.clock
            }),
            ("screensaver-show-date", saver.date, |saver| {
                saver.date = !saver.date
            }),
            ("screensaver-show-song", saver.song, |saver| {
                saver.song = !saver.song
            }),
            ("screensaver-show-moon", saver.moon, |saver| {
                saver.moon = !saver.moon
            }),
        ];
        div()
            .flex()
            .flex_wrap()
            .gap_x_6()
            .gap_y_3()
            .py_3()
            .children(
                parts
                    .into_iter()
                    .filter(|(key, ..)| sky || *key != "screensaver-show-moon")
                    .map(|(key, on, change)| {
                        Checkbox::new(key, on)
                            .label(i18n::lookup(key, None))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.change_saver(change, cx)),
                            )
                    }),
            )
            .into_any_element()
    }

    /// The name of the font the clock is set in where it is none of the cards.
    pub(super) fn clock_face(&self, cx: &App) -> String {
        match self.settings.read(cx).screensaver().clock_font.trim() {
            "" => CLOCK_FONT.to_owned(),
            chosen => chosen.to_owned(),
        }
    }

    pub(super) fn set_clock_face(&mut self, name: String, cx: &mut Context<Self>) {
        self.change_saver(|saver| saver.clock_font = name, cx);
    }
}

/// What the file dialog answered, saying so where it could not open.
fn asked(
    answer: Result<Result<Option<Vec<PathBuf>>, impl std::fmt::Display>, impl std::fmt::Debug>,
    cx: &mut gpui::AsyncApp,
) -> Option<Vec<PathBuf>> {
    match answer {
        Ok(Ok(paths)) => paths,
        Ok(Err(error)) => {
            log::warn!("settings: cannot open the file dialog: {error:#}");
            cx.update(|cx| Toasts::show(Outcome::Failed, "toast-file-dialog-failed", cx));
            None
        }
        Err(_) => None,
    }
}

/// Copies the picture at `path` in among the app's own, no larger than it is drawn.
fn keep(path: &std::path::Path) -> Result<(String, Animal), String> {
    /// The largest file read as a picture.
    const MOST: u64 = 64 * 1024 * 1024;
    let said = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let size = std::fs::metadata(path).map_err(|error| said(&error))?.len();
    if size > MOST {
        return Err(said(&"it is too large"));
    }
    let bytes = std::fs::read(path).map_err(|error| said(&error))?;
    let kept = ui::cutout_file(&bytes).map_err(|error| said(&error))?;
    let dir = pictures_dir().ok_or_else(|| said(&"there is nowhere to keep it"))?;
    std::fs::create_dir_all(&dir).map_err(|error| said(&error))?;
    // the same picture twice is two swimmers, so each copy has a name of its own
    let id = (1..)
        .map(|number| format!("own-{number}"))
        .find(|id| !dir.join(format!("{id}.png")).exists())
        .unwrap_or_default();
    let file = format!("{id}.png");
    std::fs::write(dir.join(&file), kept).map_err(|error| said(&error))?;
    let name = path
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned());
    Ok((
        id,
        Animal {
            shown: Some(true),
            file: Some(file),
            name,
            ..Animal::default()
        },
    ))
}

fn native_name(id: &str) -> SharedString {
    i18n::lookup(&format!("screensaver-{id}"), None)
}

fn picture_name(animal: &Animal) -> SharedString {
    match animal.name.as_deref() {
        Some(name) if !name.trim().is_empty() => SharedString::from(name.to_owned()),
        _ => t!("screensaver-picture-unnamed"),
    }
}

/// The drawing of a native for its tile, with the water it looks best on there and its size.
fn native_kind(id: &str) -> Option<(SwimmerKind, usize, f32)> {
    Some(match id {
        "fin" => (SwimmerKind::Fin { under: 0. }, 4, 3.6),
        "duck" => (SwimmerKind::Ducks, 3, 4.4),
        "whale" => (SwimmerKind::Whale { puff: 0.35 }, 3, 3.6),
        "dolphin" => (SwimmerKind::Dolphins { leap: 0.62 }, 5, 2.6),
        "boat" => (SwimmerKind::Boat, 3, 5.4),
        _ => return None,
    })
}

/// A picture of the listener's own on its tile.
fn own_picture(animal: &Animal, height: Pixels) -> impl IntoElement {
    let path = animal
        .file
        .as_ref()
        .and_then(|file| Some(pictures_dir()?.join(file)));
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .children(path.map(|path| {
            gpui::img(path)
                .h(height * 0.8)
                .max_w_full()
                .object_fit(gpui::ObjectFit::Contain)
        }))
}

/// A landscape at dusk, standing for a photo.
fn dusk() -> impl IntoElement {
    let band = |color: Hsla, top: f32| {
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .top(gpui::relative(top))
            .bg(color)
    };
    div()
        .relative()
        .size_full()
        .bg(gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(hsla(0.62, 0.41, 0.29, 1.), 0.),
            gpui::linear_color_stop(hsla(0.07, 0.8, 0.71, 1.), 0.7),
        ))
        .child(
            div()
                .absolute()
                .left(gpui::relative(0.62))
                .top(gpui::relative(0.38))
                .size_6()
                .rounded_full()
                .bg(hsla(0.1, 1., 0.9, 1.)),
        )
        .child(band(hsla(0.7, 0.23, 0.43, 1.), 0.62))
        .child(band(hsla(0.67, 0.27, 0.31, 1.), 0.74))
        .child(band(hsla(0.63, 0.38, 0.2, 1.), 0.86))
}

/// The hues in a row, behind the handle that picks one.
fn rainbow() -> impl IntoElement {
    const STEPS: usize = 6;
    let hue = |step: usize| {
        hsla(
            step as f32 / STEPS as f32,
            OWN_SATURATION,
            OWN_LIGHTNESS,
            1.,
        )
    };
    div().absolute().inset_0().flex().items_center().child(
        div()
            .flex()
            .w_full()
            .h_2()
            .rounded_full()
            .overflow_hidden()
            .children((0..STEPS).map(|step| {
                div().flex_1().h_full().bg(gpui::linear_gradient(
                    90.,
                    gpui::linear_color_stop(hue(step), 0.),
                    gpui::linear_color_stop(hue(step + 1), 1.),
                ))
            })),
    )
}

/// The colour a hue stands for, as red, green and blue.
fn own_color(hue: f32) -> u32 {
    let color = hsla(hue, OWN_SATURATION, OWN_LIGHTNESS, 1.).to_rgb();
    let byte = |part: f32| (part * 255.).round() as u32;
    byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b)
}

/// What a dial at `value` says in words.
fn dial_says(key: &str, value: f32) -> SharedString {
    let whole = value.round() as i64;
    let signed = |above: &'static str, below: &'static str, at: &'static str| match whole {
        0 => i18n::lookup(at, None),
        whole if whole > 0 => format!("{} {whole}", i18n::lookup(above, None)).into(),
        whole => format!("{} {}", i18n::lookup(below, None), -whole).into(),
    };
    match key {
        "screensaver-dial-up" => signed(
            "screensaver-higher",
            "screensaver-lower",
            "screensaver-afloat",
        ),
        "screensaver-dial-along" => signed(
            "screensaver-right",
            "screensaver-left",
            "screensaver-unmoved",
        ),
        "screensaver-dial-nearer" => signed(
            "screensaver-nearer",
            "screensaver-farther",
            "screensaver-unmoved",
        ),
        "screensaver-dial-pace" if whole == 0 => t!("screensaver-still"),
        _ => t!("unit-percent", value = whole),
    }
}

/// Keeps the sea of the settings from moving on while nobody looks at it.
impl SettingsView {
    pub(super) fn leave_screensaver(&mut self) {
        self.saver.sea = None;
        self.saver.held = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hue_comes_back_out_of_its_colour() {
        for hue in [0.02_f32, 0.3, 0.55, 0.9] {
            let back = Hsla::from(gpui::rgb(own_color(hue))).h;
            assert!((back - hue).abs() < 0.01, "{hue} came back as {back}");
        }
    }

    #[test]
    fn every_native_has_a_drawing() {
        assert!(NATIVES.into_iter().all(|id| native_kind(id).is_some()));
    }
}
