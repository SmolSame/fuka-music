use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{AnyElement, Context, Entity, Pixels, Render, Window, div, px};
use router::{Destination, SETTINGS_INDEX, SettingsPage, SettingsTab, navigate};
use ui::{ActiveTheme as _, Button, Droplet, Label, TabBar, VeilEdge, VeilRamp, effects, veil};

use super::{Layout, SettingsView};
use crate::chrome::Chrome;
use crate::screens::equalizer::EqualizerView;

/// How far the rows are blurred where they pass under the header. One blur pass serves every
/// strip, so this is also the widest the haze gets.
const BLUR: Pixels = px(1.);

/// The search field, with its panel of suggested settings, and the index of the tabs beside the
/// page, or a pill bar of them under the field where the index has no room. They float over every
/// settings page in the workspace. The workspace lays it over the content outside the
/// page's transition, so a page change fades the rows and nothing else. It measures itself so the
/// pages start below it.
pub struct SettingsHeader {
    view: Entity<SettingsView>,
    /// The equalizer page, which starts below the header too and has to hear when it moves.
    equalizer: Entity<EqualizerView>,
    /// The tab clicked last, kept free of the hover shade until the pointer leaves it, so the
    /// change of selection never flashes.
    calm: Option<SettingsTab>,
}

impl SettingsHeader {
    pub fn new(
        view: Entity<SettingsView>,
        equalizer: Entity<EqualizerView>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        cx.observe(&router::trail(cx), |_, _, cx| cx.notify())
            .detach();
        Self {
            view,
            equalizer,
            calm: None,
        }
    }
}

impl SettingsHeader {
    /// The button that opens `tab`, wherever it stands.
    fn opener(
        &self,
        tab: SettingsTab,
        chosen: Option<SettingsTab>,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(tab.id())
            .icon(tab.icon())
            .ghost()
            .selected(chosen == Some(tab))
            .when(self.calm == Some(tab), Button::hoverless)
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if !hovered && this.calm == Some(tab) {
                    this.calm = None;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.calm = Some(tab);
                this.view.update(cx, |view, cx| view.clear_search(cx));
                navigate(Destination::Settings(tab.lead()), cx);
            }))
    }

    /// The tabs in a bar of icons, of which only the chosen one has its name beside it.
    fn bar(&self, chosen: Option<SettingsTab>, cx: &mut Context<Self>) -> TabBar {
        let shown = SettingsTab::ALL.iter().position(|tab| Some(*tab) == chosen);
        TabBar::new("settings-tabs")
            .name(i18n::lookup("nav-settings", None))
            .max_w_full()
            .blurred()
            .reveal(shown)
            .items(SettingsTab::ALL.map(|tab| {
                self.opener(tab, chosen, cx)
                    .small()
                    .map(|button| match chosen == Some(tab) {
                        true => button.label(i18n::lookup(tab.key(), None)),
                        false => button.tooltip(tab.key()),
                    })
            }))
    }

    /// The tabs in a column beside the page, in their groups. It stands still while the page
    /// scrolls, and scrolls by itself only in a window too low for all of it.
    fn index(
        &self,
        (start, width): (Pixels, Pixels),
        chosen: Option<SettingsTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let metrics = cx.theme().metrics;
        let muted = cx.theme().muted_foreground;
        let foreground = cx.theme().foreground;
        let droplet = Droplet::of("settings-index", window, cx);
        let room = window.viewport_size().height - metrics.title_bar - Chrome::track_bottom(cx);
        let count = SettingsTab::ALL.len();
        let mut place = 0;
        let mut rows = Vec::new();
        for (at, (heading, tabs)) in SETTINGS_INDEX.into_iter().enumerate() {
            rows.push(
                div()
                    .px(metrics.pad)
                    .pb_1()
                    .when(at > 0, |heading| heading.pt(metrics.pad * 1.5))
                    .child(Label::new(i18n::lookup(heading, None)).eyebrow())
                    .into_any_element(),
            );
            for tab in tabs {
                let on = chosen == Some(*tab);
                place += 1;
                rows.push(
                    self.opener(*tab, chosen, cx)
                        .label(i18n::lookup(tab.key(), None))
                        .tint(match on {
                            true => foreground,
                            false => muted,
                        })
                        .resting_on(droplet.as_ref(), on)
                        .when(droplet.is_some(), |button| button.rounded_full())
                        .tab()
                        .aria_position_in_set(place)
                        .aria_size_of_set(count)
                        .flex_none()
                        .w_full()
                        .justify_start()
                        .into_any_element(),
                );
            }
        }

        div()
            .id("settings-index")
            .absolute()
            .top_0()
            .left(start)
            .w(width)
            .max_h(room.max(Pixels::ZERO))
            .overflow_y_scroll()
            .block_mouse_except_scroll()
            .child(
                div()
                    .id("settings-index-tabs")
                    .role(Role::TabList)
                    .aria_label(i18n::lookup("nav-settings", None))
                    .relative()
                    .flex()
                    .flex_col()
                    .gap_px()
                    .py(metrics.inset)
                    .children(droplet.map(|droplet| droplet.layer(Pixels::MAX)))
                    .children(rows),
            )
            .into_any_element()
    }
}

impl Render for SettingsHeader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = Layout::of(window, cx);
        let theme = *cx.theme();
        let search = self
            .view
            .update(cx, |view, cx| view.search_field(window, cx));
        let view = self.view.read(cx);
        // a search lights no tab, since its results come from all of them
        let chosen = match view.searching() {
            true => None,
            false => router::trail(cx)
                .read(cx)
                .current()
                .settings_page()
                .map(SettingsPage::tab),
        };
        let index = layout
            .index
            .map(|place| self.index(place, chosen, window, cx));
        let tabs = layout.index.is_none().then(|| self.bar(chosen, cx));

        let view = self.view.clone();
        let equalizer = self.equalizer.clone();

        div()
            .relative()
            .w_full()
            .flex()
            // the column keeps its own height, or the header could never measure itself lower
            // than the height it is cached at
            .items_start()
            .justify_center()
            .px(layout.margin)
            // the veil is absolute and takes the header's own size, so the last child, the
            // column, is the one to measure
            .on_children_prepainted(move |bounds, _, cx| {
                let Some(height) = bounds.last().map(|bounds| bounds.size.height) else {
                    return;
                };
                if Layout::set_header(height, cx) {
                    view.update(cx, |_, cx| cx.notify());
                    equalizer.update(cx, |_, cx| cx.notify());
                }
            })
            // A see-through page has content of its own passing under the header and reads
            // worse without the haze, so only the flat fallback is dropped there, since a solid
            // band over a see-through page is a slab. The haze stops at the sheet's top corners,
            // where a see-through window would show it through the chrome's colour.
            .when(effects() || !theme.transparent, |header| {
                header.child(veil(
                    VeilEdge::Top,
                    VeilRamp::Steep,
                    layout.top,
                    BLUR,
                    theme.background,
                    Chrome::sheet_corners(cx),
                    window,
                ))
            })
            // out of the flow and before the column, which the header measures itself by
            .children(index)
            .child(
                div()
                    .relative()
                    .left(layout.shift)
                    .flex()
                    .flex_col()
                    .items_center()
                    .w_full()
                    .gap_2()
                    .py(theme.metrics.inset)
                    // The field and the pill keep the pointer from the rows passing under them,
                    // which still take the wheel. The block sits on wrappers, since a blocking
                    // hitbox also hides the listeners of the element's own ancestors.
                    .child(
                        div()
                            .w(layout.width)
                            .block_mouse_except_scroll()
                            .child(search),
                    )
                    .children(tabs.map(|tabs| {
                        div().flex().justify_center().w(layout.width).child(
                            div()
                                .flex()
                                .min_w_0()
                                .max_w_full()
                                .block_mouse_except_scroll()
                                .child(tabs),
                        )
                    })),
            )
    }
}
