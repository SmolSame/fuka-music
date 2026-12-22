use std::rc::Rc;

use gpui::accesskit::{Role, Toggled};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Div, ElementId, Hsla, PathBuilder, Pixels, Rems, SharedString, Window, canvas,
    div, point, px, rems, svg,
};
use i18n::t;
use ui::{ActiveTheme as _, Button, Label, OptionCard, Picker, Room, SpokenLabel, Switch, TabBar};

use super::SettingsView;

/// How long the dashes of a dashed outline run, how far apart they stand, and how thick its
/// line is.
const DASH: Pixels = px(6.);
const DASH_GAP: Pixels = px(4.);
const DASH_WIDTH: Pixels = px(1.);
/// The least width an explained setting keeps for its words. A control that leaves less goes to a
/// line of its own under them.
const WORDS: Rems = rems(15.);

/// What a setting is called, with what it does for the listener under it.
pub(crate) struct Titled {
    title: SharedString,
    detail: Option<SharedString>,
}

impl From<SharedString> for Titled {
    fn from(title: SharedString) -> Self {
        Self {
            title,
            detail: None,
        }
    }
}

/// The setting under the Fluent key `key`, explained by the key's own `-detail`.
pub(super) fn told(key: &str) -> Titled {
    told_by(key, &format!("{key}-detail"))
}

/// The setting under the Fluent key `key`, explained by `detail`.
pub(super) fn told_by(key: &str, detail: &str) -> Titled {
    Titled {
        title: i18n::lookup(key, None),
        detail: Some(i18n::lookup(detail, None)),
    }
}

/// A setting label and control with an explanation, a warning and live status.
/// The caller names and disables the control separately from the label.
#[derive(IntoElement)]
pub(crate) struct Row {
    title: SharedString,
    detail: Option<SharedString>,
    cost: Option<SharedString>,
    warning: Option<SharedString>,
    status: Option<SharedString>,
    control: AnyElement,
    disabled: bool,
    yielding: bool,
}

impl Row {
    pub(crate) fn new(titled: impl Into<Titled>, control: impl IntoElement) -> Self {
        let Titled { title, detail } = titled.into();
        Self {
            title,
            detail,
            cost: None,
            warning: None,
            status: None,
            control: control.into_any_element(),
            disabled: false,
            yielding: false,
        }
    }

    /// A row that turns its setting on and off with `switch`, which screen readers hear by the
    /// row's title.
    pub(crate) fn switch(titled: impl Into<Titled>, switch: Switch) -> Self {
        let titled = titled.into();
        let switch = switch.name(titled.title.clone());
        Self::new(titled, switch)
    }

    /// A picker named for the setting it changes.
    pub(crate) fn picker(titled: impl Into<Titled>, picker: Picker) -> Self {
        let titled = titled.into();
        let picker = picker.name(titled.title.clone());
        Self::new(titled, picker)
    }

    /// A segmented choice named for the setting it changes.
    pub(crate) fn tabs(titled: impl Into<Titled>, tabs: TabBar) -> Self {
        let titled = titled.into();
        let tabs = tabs.name(titled.title.clone());
        Self::new(titled, tabs)
    }

    /// Lets the control give up width before the label does, for a text field that still works
    /// narrowed while a cut label says nothing.
    pub(crate) fn yielding(mut self) -> Self {
        self.yielding = true;
        self
    }

    /// Says what the setting does in muted text under the label, in place of what came with the
    /// title.
    pub(crate) fn detail(mut self, detail: SharedString) -> Self {
        self.detail = Some(detail);
        self
    }

    /// Says in a line of its own how much harder the computer works with the setting on. Only for
    /// one whose cost was measured and is worth knowing.
    pub(crate) fn cost(mut self, cost: SharedString) -> Self {
        self.cost = Some(cost);
        self
    }

    /// Puts a warning about the setting behind a red mark before the control, for a setting
    /// something else takes out of use.
    pub(crate) fn warning(mut self, warning: SharedString) -> Self {
        self.warning = Some(warning);
        self
    }

    /// Writes a live status in muted text under the label, for what the listener reads at a
    /// glance rather than looks up.
    pub(crate) fn status(mut self, status: SharedString) -> Self {
        self.status = Some(status);
        self
    }

    /// Mutes an unavailable setting's label. The caller also disables its control.
    pub(crate) fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Mutes a setting Soloist takes out of use while `unavailable`, with the reason behind a
    /// red mark before its control. The caller disables the control.
    pub(crate) fn taken_by_soloist(self, unavailable: bool) -> Self {
        match unavailable {
            true => self
                .disabled(true)
                .warning(t!("settings-soloist-unavailable")),
            false => self,
        }
    }
}

impl RenderOnce for Row {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            title,
            detail,
            cost,
            warning,
            status,
            control,
            disabled,
            yielding,
        } = self;
        let theme = *cx.theme();
        // the explanation is on the page rather than behind a mark, since a listener who does not
        // know what a setting is for does not know to look for one either
        let words = |part: &str, text: SharedString| {
            div()
                .id(SharedString::from(format!("settings-row-{part}-{title}")))
                .role(Role::Paragraph)
                .aria_label(text.clone())
                .pr_8()
                .text_size(theme.text(ui::Text::Small))
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let explained = detail.is_some();
        let warning = warning.map(|warning| {
            ui::Hint::new(
                SharedString::from(format!("settings-row-warning-{title}")),
                warning,
            )
            .warning()
        });

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_x_4()
            .gap_y_2()
            .min_h(theme.metrics.list_row)
            .when(explained, |this| this.py_2())
            .when(explained && !yielding, |this| this.flex_wrap())
            .when(disabled, |this| this.text_color(theme.muted_foreground))
            .child(
                div()
                    .map(|this| match yielding {
                        true => this.flex_none(),
                        false => this.flex_1().min_w_0(),
                    })
                    .when(explained && !yielding, |this| {
                        this.min_w(WORDS).max_w_full()
                    })
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div().flex().items_center().gap_1p5().min_w_0().child(
                            Label::new(title.clone())
                                .spoken(SharedString::from(format!("settings-row-{title}")))
                                .min_w_0()
                                .truncate(),
                        ),
                    )
                    .children(detail.map(|detail| words("detail", detail)))
                    .children(cost.map(|cost| {
                        div()
                            .flex()
                            .items_start()
                            .gap_1p5()
                            .child(
                                svg()
                                    .path(icons::path("icons/gauge.svg"))
                                    .flex_none()
                                    .mt(px(3.))
                                    .size(theme.text(ui::Text::Small))
                                    .text_color(theme.status_warning),
                            )
                            .child(
                                words("cost", cost)
                                    .flex_1()
                                    .min_w_0()
                                    .text_color(theme.foreground),
                            )
                    }))
                    .children(status.map(|status| words("status", status))),
            )
            .child(
                div()
                    .map(|this| match yielding {
                        true => this.flex_1().min_w_0().flex().justify_end(),
                        // at the right edge on a line of its own too
                        false => this.flex_none().ml_auto(),
                    })
                    .flex()
                    .items_center()
                    .gap_2()
                    .children(warning)
                    .child(control),
            )
    }
}

/// What a stepper does with the value a button steps to.
type OnStep<V> = Rc<dyn Fn(&V, &mut Window, &mut App) + 'static>;

/// A value between two step buttons. A missing next value disables its button.
#[derive(IntoElement)]
pub(super) struct Stepper<V: Copy + 'static> {
    value: SpokenLabel,
    group: Option<(ElementId, SharedString)>,
    steps: [(ElementId, SharedString, Option<V>); 2],
    on_step: Option<OnStep<V>>,
}

impl<V: Copy + 'static> Stepper<V> {
    /// Takes the lower button first and the higher button second, each as id, name and next value.
    pub(super) fn new(
        value: SpokenLabel,
        steps: [(impl Into<ElementId>, SharedString, Option<V>); 2],
    ) -> Self {
        Self {
            value,
            group: None,
            steps: steps.map(|(id, name, next)| (id.into(), name, next)),
            on_step: None,
        }
    }

    /// Gathers the buttons and the value into a group that screen readers hear as `name`.
    pub(super) fn group(mut self, id: impl Into<ElementId>, name: SharedString) -> Self {
        self.group = Some((id.into(), name));
        self
    }

    /// Runs `on_step` with the value a button steps to.
    pub(super) fn on_step(mut self, on_step: impl Fn(&V, &mut Window, &mut App) + 'static) -> Self {
        self.on_step = Some(Rc::new(on_step));
        self
    }
}

impl<V: Copy + 'static> RenderOnce for Stepper<V> {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self {
            value,
            group,
            steps: [lower, higher],
            on_step,
        } = self;
        let button = |(id, name, next): (_, _, Option<V>), label: &'static str| {
            let handler = next.zip(on_step.clone());
            Button::new(id)
                .label(label)
                .name(name)
                .small()
                .outline()
                .disabled(next.is_none())
                .when_some(handler, |button, (next, on_step)| {
                    button.on_click(move |_, window, cx| on_step(&next, window, cx))
                })
        };
        let steps = div()
            .flex()
            .items_center()
            .gap_2()
            .child(button(lower, "\u{2212}"))
            .child(value)
            .child(button(higher, "+"));

        match group {
            Some((id, name)) => steps
                .id(id)
                .role(Role::Group)
                .aria_label(name)
                .into_any_element(),
            None => steps.into_any_element(),
        }
    }
}

impl SettingsView {
    /// Whether Soloist plays Spotify right now, which takes some settings out of use.
    pub(super) fn soloist_plays(&self, cx: &App) -> bool {
        self.soloist.read(cx).plays(cx)
    }

    /// The note under a setting of Sonora's own sound path, which Soloist goes around. While
    /// Soloist plays Spotify such a setting still reaches local files, so it stays in use and
    /// says so. `None` while Soloist does not play.
    pub(super) fn local_only(&self, cx: &App) -> Option<SharedString> {
        self.soloist_plays(cx)
            .then(|| t!("settings-soloist-local-only"))
    }
}

/// What an option card says to screen readers. The card draws its name but puts nothing in the
/// accessibility tree by itself, so each settings page announces its cards through this.
pub(super) trait Announced: StatefulInteractiveElement + Sized {
    /// Announces the card as the radio button at `place` among `count` options, named `name`
    /// and checked while `chosen`.
    fn choice(self, name: SharedString, chosen: bool, place: usize, count: usize) -> Self {
        self.role(Role::RadioButton)
            .aria_label(name)
            .aria_toggled(Toggled::from(chosen))
            .aria_position_in_set(place + 1)
            .aria_size_of_set(count)
    }
}

impl Announced for OptionCard {}

/// Draws long dashes over a positioned parent's transparent border without moving its content.
/// GPUI scales border dashes by width, making thin borders look dotted.
#[derive(IntoElement)]
pub(super) struct DashedOutline {
    color: Hsla,
    radius: Pixels,
}

impl DashedOutline {
    pub(super) fn new(color: Hsla, radius: Pixels) -> Self {
        Self { color, radius }
    }
}

impl RenderOnce for DashedOutline {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { color, radius } = self;
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let half = DASH_WIDTH / 2.;
                let (left, top) = (bounds.left() + half, bounds.top() + half);
                let (right, bottom) = (bounds.right() - half, bounds.bottom() - half);
                if right <= left || bottom <= top {
                    return;
                }
                let round = (radius - half)
                    .min((right - left) / 2.)
                    .min((bottom - top) / 2.)
                    .max(Pixels::ZERO);
                let corner = point(round, round);
                let mut path = PathBuilder::stroke(DASH_WIDTH).dash_array(&[DASH, DASH_GAP]);
                path.move_to(point(left + round, top));
                path.line_to(point(right - round, top));
                path.arc_to(corner, Pixels::ZERO, false, true, point(right, top + round));
                path.line_to(point(right, bottom - round));
                path.arc_to(
                    corner,
                    Pixels::ZERO,
                    false,
                    true,
                    point(right - round, bottom),
                );
                path.line_to(point(left + round, bottom));
                path.arc_to(
                    corner,
                    Pixels::ZERO,
                    false,
                    true,
                    point(left, bottom - round),
                );
                path.line_to(point(left, top + round));
                path.arc_to(corner, Pixels::ZERO, false, true, point(left + round, top));
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            },
        )
        // a positioned child stands inside its parent's border, so the outline reaches back over
        // the border's width to trace the edge a border would
        .absolute()
        .top(-DASH_WIDTH)
        .right(-DASH_WIDTH)
        .bottom(-DASH_WIDTH)
        .left(-DASH_WIDTH)
    }
}

/// The grid option cards stand in: `columns` across where the page is wide, fewer as it narrows.
pub(super) fn grid(columns: u16, window: &Window, cx: &App) -> Div {
    let columns = match super::Layout::of(window, cx).room() {
        Room::Tight => columns.min(2),
        Room::Snug => columns.min(3),
        Room::Roomy => columns.min(4),
        Room::Wide | Room::Vast | Room::Grand => columns,
    };
    div().grid().grid_cols(columns.max(1)).gap_3()
}
